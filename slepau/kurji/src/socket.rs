use std::{
	cell::RefCell,
	collections::{BTreeSet, HashMap, VecDeque},
	net::SocketAddr,
};

use auth::UserClaims;
use axum::{
	Extension,
	extract::{ConnectInfo, State, WebSocketUpgrade},
	response::Response,
};
use common::{
	socket::{ResourceMessage, ResourceSender, SocketMessage, upgrade_socket},
	utils::{LockRecover, LockedAtomic, get_secs},
};
use lanli::db::DB as Library;
use serde_json::json;
use tokio::sync::{broadcast, watch};

use crate::{
	db::{
		DB, INITIAL_VERSIONS, Media, MediaId, default_version_of,
		version::{VersionPath, VersionReference},
		view::{Cursor, CursorQuery, KindFacet, MediaVec, SortType},
		views::{self, Order, Shape, View, ViewId},
	},
	serve::socket_opts,
};

/// Don't let clients ask for unbounded pages. `pub` so the page's own cell
/// (`web/apps/rilti/shelf.test.js`) reads this number out of the source instead
/// of keeping a second copy of it.
pub const MAX_PAGE_LIMIT: usize = 100;

/// The reason a page carries when the cursor it was asked to resume from
/// left the order between two pages — the record deleted, put away to
/// the attic, or re-resolved away ([`page_of`]). The listing the walk is
/// reading is not the one it started on, so the page is `complete:
/// false` with this, never `[] complete: true`: a truncated listing that
/// reads as the end is the one thing the honesty half exists to stop
/// (`docs/kurji.md`, "What must not happen").
const CURSOR_LEFT: &str =
	"The record the last page ended on isn't in the listing any more.";

/// How many ids one paged ask may name. The same ceiling a batched refs
/// ask carries (`crate::ends`'s `REFS_BATCH_CAP`), and for the same
/// reason: a page's sieve tests every record it lists against the list,
/// so an unbounded one is the caller's frame times the corpus, walked
/// synchronously in the socket task ([`paged_query`]).
const MAX_PAGE_IDS: usize = 512;

/// How long the `search` one paged ask carries may be, in characters —
/// the same ceiling this crate keeps on a key's own text
/// (`DB::path_of`'s 512). A name or an id is short; past this the sieve's
/// per-record substring test is the caller's string walking the corpus.
const MAX_SEARCH_LEN: usize = 512;

/// How many views one socket remembers a resolution for. A person
/// scrolls one view at a time and flips between a handful; past that the
/// oldest goes, because a client that names a thousand views must not
/// make this box remember a thousand membership lists.
///
/// The cost is real and worth naming: a remembered view holds its
/// membership twice over (the set, and the cut's order plus its cursor
/// index), so a hundred-thousand-member view is a few megabytes on this
/// socket until a ping retires it. The page it replaces built the same
/// lists on *every* step and threw them away.
const REMEMBERED_VIEWS: usize = 4;

/// How long a remembered resolution is served before this socket resolves
/// it again, in seconds — the age bound that makes the ping a fast signal
/// rather than the only one ([`ViewPages`]). Thirty is the tree's own
/// short-lived-answer convention (`vreji::safety::SCREEN_TTL_SECS`,
/// `vreji::ends`' cache n), and it is short enough that the two surfaces
/// the seam promises can never disagree for long: a told written straight
/// to lanli is on the mount's next refresh inside half a minute.
const VIEW_TTL_SECS: u64 = 30;

/// The sieve a page asks of a membership: what it sorts by, the kind facet,
/// the search, and the ids a search named (`CursorQuery::ids`). **This is
/// the cut's own key** — a different sieve is a different cut, and the cut
/// is re-made for it off the membership already in hand, so it costs the
/// records and never the corpus, and never a second word to the librarian.
/// That is what makes typing into a view's search box cheap: the question
/// hasn't changed, only the sieve.
#[derive(PartialEq)]
struct Sieve {
	sort: SortType,
	kind: Option<KindFacet>,
	/// Already lowercased and emptied-to-`None`, exactly as the page
	/// filter reads it.
	search: Option<String>,
	/// The ids a search named, exactly as the ask carried them.
	named: BTreeSet<MediaId>,
}

/// One cut of a membership: the sieve that made it, the order that came
/// out, and where every id sits in that order.
struct Cut {
	sieve: Sieve,
	/// The membership, ranked, filtered and sorted. This is the page
	/// order itself, and every page of it is a slice.
	order: Vec<MediaId>,
	/// `order`'s ids, sorted, each beside its place in it: the cursor,
	/// found by binary search instead of walking the list to it.
	by_id: Vec<(MediaId, usize)>,
}

impl Cut {
	fn answers(&self, sieve: &Sieve) -> bool { self.sieve == *sieve }
}

/// One view's resolution, as this socket last made it.
struct CachedView {
	/// When this socket resolved it, unix seconds — [`VIEW_TTL_SECS`]'s
	/// age is measured from here, so a change lanli makes with no ping
	/// behind it still surfaces.
	at: u64,
	/// What was resolved — the whole record, not its id: a membership
	/// edit, a fence tap and an order change all land here, and comparing
	/// it is a few string compares against a page that costs a corpus
	/// walk.
	view: View,
	/// The membership: resolved, fenced, and independent of anything the
	/// page query asks. The librarian's own answer is spent making this
	/// and is not kept — the only thing that could need it again is a
	/// re-resolve, and a re-resolve only happens after a ping has already
	/// retired all of this.
	ids: BTreeSet<MediaId>,
	/// lanli's rank for `order=closest`, kept because a re-cut needs it —
	/// so the second round trip happens once per resolution rather than
	/// once per page.
	ranked: HashMap<MediaId, f32>,
	/// What the page is **actually** ordered in, and why that isn't what
	/// was asked for ([`views::ordered_page`]) — decided with the
	/// membership, so a second page can't claim a different order than
	/// the first.
	ordered: Order,
	order_reason: Option<String>,
	/// The last cut this socket answered from.
	cut: Cut,
}

/// One connection's memory of the view pages it has already resolved.
///
/// A view's page used to re-resolve and re-sort the whole membership on
/// every scroll step — a corpus walk, a lanli round trip or two, a global
/// lock round trip *per member id*, and a cursor that walked the list
/// from the top to find where the last page ended. At a hundred thousand
/// members that is tens of milliseconds per step, all of it re-deriving
/// an answer that hasn't changed since the step before.
///
/// **The invalidation signal is the one already on the wire**: the same
/// resource ping that tells the client to re-ask retires what this socket
/// remembers ([`common::socket::ResourceSender`]). Every ping counts, not
/// just the obviously-relevant ones — `media` and `media/{id}` for
/// records, `tree`/`ingest/tree` for the folder half, `views` for the
/// question itself — because the cheap mistake is re-resolving a page
/// that didn't need it, and the expensive one is answering a page that
/// did. A box mid-conversion pings often and this remembers little; a
/// settled library pings not at all and it remembers everything. Neither
/// is ever worse than resolving every page, which is what happened
/// before.
///
/// Per socket, never shared: no lock, no global state, and it dies with
/// the connection.
///
/// **The ping is the fast signal, never the only one.** Pings retire what
/// this socket remembers, but a judgment written through **kurji's own**
/// doors — the Inspector's `/kurji/correct` — reaches the store
/// without reaching this socket's ear: the row commits into the library
/// kurji holds (`docs/kurji.md`, so a later resolve *sees* it)
/// and the ping rides the library's own fanout, never this one. So on a settled
/// library ("pings not at all and it remembers everything") the mount
/// could serve the old membership for the life of the connection, while
/// the web's own re-ask showed the new one. A resolution older than
/// [`VIEW_TTL_SECS`] is therefore a miss: the answer's age is bounded
/// whatever the ping stream does.
#[derive(Default)]
pub struct ViewPages {
	/// This socket's own ear on the broadcast. `None` (the default) is a
	/// caller with no ping stream at all — the tests, which then get
	/// exactly today's resolve-every-page behavior.
	pings: Option<broadcast::Receiver<ResourceMessage>>,
	/// Most recently asked first.
	views: Vec<CachedView>,
}

impl ViewPages {
	/// This socket's memory, listening on `pings`.
	pub fn new(pings: broadcast::Receiver<ResourceMessage>) -> Self {
		Self {
			pings: Some(pings),
			views: Vec::new(),
		}
	}

	/// Anything pinged since the last page retires everything remembered.
	/// A lagged receiver counts as a ping — we know something happened
	/// and not what, which is exactly when to forget.
	fn settle(&mut self) {
		use broadcast::error::TryRecvError;
		let Some(pings) = self.pings.as_mut() else {
			return;
		};
		let mut moved = false;
		while let Ok(_) | Err(TryRecvError::Lagged(_)) = pings.try_recv() {
			moved = true;
		}
		if moved {
			self.views.clear();
		}
	}

	/// The page `query` names out of `view` — resolving the membership
	/// first if this socket doesn't hold it, and re-cutting it if the
	/// query asks for a different sort, facet or search than the last one
	/// did.
	///
	/// Answers the page's ids, the order it is actually in, and the
	/// reason it isn't the one asked for. `Err` is the honesty line: a
	/// meaning filter needed the library and it couldn't answer, or the
	/// cursor the page was to resume from left the order between two pages
	/// ([`CURSOR_LEFT`]) — either way the page about to be answered is
	/// short of the whole listing, and says so rather than answering an
	/// empty one as the end.
	fn page(
		&mut self,
		db: &LockedAtomic<DB>,
		library: &LockedAtomic<Library>,
		user: &str,
		view: &View,
		query: &CursorQuery,
		now: u64,
	) -> Result<(Vec<MediaId>, Order, Option<String>), String> {
		self.settle();
		// A resolution older than the bound is a miss — and it goes now,
		// not on the next ping: the pings are the fast signal, and this is
		// the one that holds when a judgment was written straight to lanli
		// and no ping ever came.
		self
			.views
			.retain(|c| now.saturating_sub(c.at) < VIEW_TTL_SECS);
		let sieve = Sieve {
			sort: query.sort,
			kind: query.kind.clone(),
			search: query
				.search
				.as_deref()
				.map(str::to_lowercase)
				.filter(|s| !s.is_empty()),
			// The librarian's hits, as the cut's own key: a named record
			// the asker owns answers even when the view's membership
			// leaves it out ([`cut_of`]).
			named: query.ids.iter().copied().collect(),
		};
		let held = match self.views.iter().position(|c| c.view == *view) {
			Some(i) => {
				// Asked for, so it goes to the front of the queue to be
				// forgotten last.
				self.views[..=i].rotate_right(1);
				&mut self.views[0]
			},
			None => {
				let resolved = resolve_fresh(db, library, user, view, &sieve, now)?;
				self.views.insert(0, resolved);
				self.views.truncate(REMEMBERED_VIEWS);
				&mut self.views[0]
			},
		};
		if !held.cut.answers(&sieve) {
			let recut = cut_of(db, user, &held.ids, &held.ranked, &sieve);
			held.cut = recut;
		}
		Ok((
			page_of(&held.cut.order, &held.cut.by_id, query)
				.ok_or_else(|| CURSOR_LEFT.to_string())?,
			held.ordered.clone(),
			held.order_reason.clone(),
		))
	}
}

/// One view, resolved from scratch: the membership's meaning half first
/// (`lanli_resolve_now` — **in-process now** (`docs/kurji.md`),
/// and still asked with no kurji lock in hand, which is the ordering the
/// seam has always kept), then the membership itself, then the first cut
/// of it.
///
/// Both asks the meaning half needs — the membership's scored sets and
/// `closest`'s rank — happen here, once per resolution rather than once
/// per page.
fn resolve_fresh(
	db: &LockedAtomic<DB>,
	library: &LockedAtomic<Library>,
	user: &str,
	view: &View,
	sieve: &Sieve,
	now: u64,
) -> Result<CachedView, String> {
	let meaning = views::meaning_of(&view.membership);
	let answers = views::lanli_resolve_now(library, user, &meaning)?;
	let ids = db
		.rlock()
		.resolve_view(user, view, &views::answered(&answers))?;
	// The view's own order (item 9), which is part of the *question* and
	// not the layout — asked with no kurji lock held, like everything else
	// the library answers. `Closest` is a rank over the membership already
	// decided above, never a second gate, and an order the library can't
	// answer degrades to newest rather than refusing the page: a render
	// falls back, a question does not.
	let asked = view.effective_order();
	let answered = if asked == Order::Closest {
		views::lanli_closest_now(library, user, &meaning)
	} else {
		Ok(Default::default())
	};
	let (ordered, ranked, order_reason) = views::ordered_page(asked, answered);
	let cut = cut_of(db, user, &ids, &ranked, sieve);
	Ok(CachedView {
		at: now,
		view: view.clone(),
		ids,
		ranked,
		ordered,
		order_reason,
		cut,
	})
}

/// A membership, cut into a page order: the records read once, sorted,
/// ranked, then sieved by the facet and the search.
///
/// **One** read guard for the whole membership. This used to be one
/// global lock round trip per member id, which at a hundred thousand
/// members is a hundred thousand of them for one page.
///
/// `sieve.named` is the librarian's own answer (`CursorQuery::ids`): a
/// search that names ids is not a listing, and a named record the asker
/// owns answers from either wing even when the view's membership leaves it
/// out (the chip says "on the counter", and the librarian's hits are attic
/// photos as often as not). Ids without a search change nothing: the union
/// is a search's, never a listing's.
fn cut_of(
	db: &LockedAtomic<DB>,
	user: &str,
	ids: &BTreeSet<MediaId>,
	ranked: &HashMap<MediaId, f32>,
	sieve: &Sieve,
) -> Cut {
	// The named ids this asker actually holds, and only then: someone
	// else's id never joins, whatever the librarian said.
	let union: BTreeSet<MediaId> = if sieve.search.is_some() {
		let db = db.rlock();
		let held = db.owner_ids(user);
		sieve
			.named
			.iter()
			.filter(|id| held.is_some_and(|held| held.contains(*id)))
			.copied()
			.collect()
	} else {
		BTreeSet::new()
	};
	let members: Vec<LockedAtomic<Media>> = {
		let db = db.rlock();
		ids
			.iter()
			.chain(union.iter().filter(|id| !ids.contains(*id)))
			.filter_map(|id| db.get(*id))
			.collect()
	};
	let mut chunks: MediaVec = members.into();
	chunks.sort(sieve.sort);
	// Stable, so every record lanli said nothing about keeps the sort
	// above as its tie-break.
	views::rank_by_closest(&mut chunks.0, ranked);
	let order: Vec<MediaId> = chunks
		.0
		.iter()
		.filter_map(|v| {
			let m = v.rlock();
			let named = union.contains(&m.id);
			let keep = sieve.kind.as_ref().is_none_or(|k| k.matches(&m))
				&& sieve.search.as_ref().is_none_or(|s| {
					named
						|| m.name.to_lowercase().contains(s.as_str())
						|| m.id.to_quint().contains(s.as_str())
				});
			keep.then_some(m.id)
		})
		.collect();
	let mut by_id: Vec<(MediaId, usize)> =
		order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
	by_id.sort_unstable_by_key(|(id, _)| *id);
	Cut {
		sieve: Sieve {
			sort: sieve.sort,
			kind: sieve.kind.clone(),
			search: sieve.search.clone(),
			named: sieve.named.clone(),
		},
		order,
		by_id,
	}
}

/// The slice of `order` a cursor query names, or `None` when the cursor
/// isn't in it at all.
///
/// The cursor is **inclusive** and it always has been (`After(b)` on
/// `[c, b, a]` answers `[b, a]`, `Before(b)` answers `[b, c]`) — but a
/// cursor naming an id this order doesn't hold is not an empty page at
/// the end of a listing: the order the walk started on isn't the one in
/// hand any more (a record deleted, atticked, or re-resolved away between
/// two pages), so what remains to serve is *short* of the whole, and
/// `None` is how the caller hears that — the page answers
/// `complete: false` with a reason rather than an end ([`CURSOR_LEFT`]).
/// `by_id` turns finding the cursor from a walk of the whole list into a
/// binary search.
fn page_of(
	order: &[MediaId],
	by_id: &[(MediaId, usize)],
	query: &CursorQuery,
) -> Option<Vec<MediaId>> {
	let limit = query.limit.min(MAX_PAGE_LIMIT);
	let at = |id: MediaId| {
		by_id
			.binary_search_by(|(seen, _)| seen.cmp(&id))
			.ok()
			.and_then(|i| by_id.get(i).map(|(_, at)| *at))
	};
	match query.cursor {
		Some(Cursor::After(id)) => {
			at(id).map(|i| order[i..].iter().take(limit).copied().collect())
		},
		// Backwards from the cursor, towards the newer end
		Some(Cursor::Before(id)) => {
			at(id).map(|i| order[..=i].iter().rev().take(limit).copied().collect())
		},
		None => Some(order.iter().take(limit).copied().collect()),
	}
}

/// The demand signal (`docs/kurji.md`'s seam 1 gate), split in two so a
/// page never holds the global write lock to find out it had nothing to
/// do.
///
/// A warm page of a hundred records used to end in `db.write()` across
/// ~200 stats and ~200 redb transactions — one write hold, and because
/// std's `RwLock` is effectively write-preferring, a queued writer blocks
/// every reader arriving behind it. That is the convoy that makes the
/// whole box feel slow while a grid scrolls.
///
/// So: a read pass finds what is genuinely missing, and the write lock is
/// taken **only** when there is something to queue — once, for all of it.
/// Nothing here writes a record through: the GETs this page is about to
/// make record their own hits, and the prewarm's write-through was pure
/// amplification on top of them.
///
/// The read pass asks [`DB::version_path`] rather than the wave's
/// [`DB::resolve_version_read`], and the difference is only the answer's
/// shape: both run the same read-only planner core (`DB::resolve`, `&self`,
/// no transaction), but `ReadResolved::StandIn` **drops the reference it
/// resolved**, and a reference is the only thing a prewarm has to say.
/// Standing in is a serving decision — "show something now"; building is
/// this one — "and have the real rung by the time they look again". A
/// version whose sibling rung already stands in for it still has to be
/// built, or the stand-in is what the box shows forever.
///
/// `pub(crate)` for one reader outside this module: seam 1's own gate,
/// `ingest::tests::a_whole_home_ingest_mints_nothing_until_asked`, which
/// has to send the demand signal the real doors send. `DB::prewarm` was
/// that spelling until this replaced it — a `&mut self` door that stat'd
/// its way through a page under the global write lock (the plan's P2) —
/// and it is gone rather than kept beside this one, so there is exactly
/// one way to warm a page and it is the one with no write lock in it.
pub(crate) fn prewarm_page(db: &LockedAtomic<DB>, ids: &[MediaId]) {
	let mut queue: Vec<VersionReference> = Vec::new();
	// The recordings a **waveform** is owed for: a derived artifact, not a
	// conversion, so it cannot ride `INITIAL_VERSIONS` (a derived key never
	// parses as a media version — `VersionString`'s own note). It is marked
	// here, where the audio's poster rung is queued, so a drop's own demand
	// signal is what asks for it and the drawing never waits for someone to
	// open the stage (`DB::request_peaks`, `derive::peaks`).
	let peaks_key = crate::derive::pass::peaks_key();
	let mut peaks: Vec<MediaId> = Vec::new();
	{
		let db = db.rlock();
		for id in ids {
			let Some(media) = db.get(*id) else { continue };
			// Which criteria apply is decided up front, with the media's
			// own read guard scoped to that decision.
			let wanted: Vec<_> = {
				let m = media.rlock();
				if m.is_audio() {
					peaks.push(*id);
				}
				INITIAL_VERSIONS
					.iter()
					.filter(|(criteria, _)| criteria.matches(&m))
					.flat_map(|(_, queries)| queries.iter().map(|q| q.version.clone()))
					// **And the record's own default** — the version a bare URL
					// would serve (`default_version_of`, `DEFAULT_VERSION`'s
					// longest-criteria rule). For audio it is the whole of the
					// rule: a container a browser decodes says `""` (nothing to
					// build, only the waveform queues), while one no browser
					// decodes says the aac/mp4 version — and that is what gets
					// built here, so a first listen is never cold. Reading the
					// default rather than restating the playable list in this
					// table is deliberate: two copies of one policy drift.
					.chain(default_version_of(&m))
					.collect()
			};
			for version in wanted {
				// Not readily servable, so this is the reference to build —
				// the planner's own, never the one the criteria named, since
				// a request normalizes into the key the artifact lands under.
				if let VersionPath::Queue(_ref) = db.version_path((*id, version).into()) {
					queue.push(_ref);
				}
			}
		}
	}
	if queue.is_empty() && peaks.is_empty() {
		return;
	}
	let mut db = db.wlock();
	for id in peaks {
		// Idempotent: a recording already drawn (or already owed) is left
		// alone, so a warm page costs one lookup per audio record
		db.request_peaks(id, &peaks_key);
	}
	for _ref in queue {
		// Priority `0`: nobody is waiting on any of these. A page of a
		// hundred records queued at the viewer-is-waiting priority would sit
		// in front of the GET someone actually opened.
		db.queue_build(0, _ref);
	}
}

pub async fn websocket_handler(
	ws: WebSocketUpgrade,
	Extension(user): Extension<UserClaims>,
	State(db): State<LockedAtomic<DB>>,
	State(library): State<LockedAtomic<Library>>,
	State(tx_resource): State<ResourceSender>,
	State(rx_shutdown): State<watch::Receiver<()>>,
	ConnectInfo(address): ConnectInfo<SocketAddr>,
) -> Response {
	let opts = socket_opts(&user);
	let dispatch_user = user.user.clone();
	// This connection's own memory of the view pages it has resolved,
	// listening on the very broadcast that tells its client to re-ask
	// ([`ViewPages`]). Subscribed before `tx_resource` is handed on, and
	// owned by the dispatch closure, so nothing here is shared with
	// another socket.
	let pages = RefCell::new(ViewPages::new(tx_resource.subscribe()));
	upgrade_socket(
		ws,
		user.user,
		address,
		tx_resource,
		rx_shutdown,
		opts,
		move |m, _ctx| dispatch(m, &db, &library, &dispatch_user, &mut pages.borrow_mut()),
	)
}

/// The `CursorQuery` a paged ask carries — parsed, and **bounded**.
///
/// A paged ask is caller-authored, and two of its fields size the work
/// directly: every record in the corpus is tested against `ids` and
/// against `search`, row by row, in the socket's own task. An unbounded
/// list or an essay of a search is one frame that pins a runtime worker
/// for minutes, so both are refused at this door, at the ceilings the
/// crate already keeps ([`MAX_PAGE_IDS`], [`MAX_SEARCH_LEN`]). A
/// well-formed ask is untouched: the fields mean what they always meant,
/// and an absent or unparseable value still falls back to the default
/// query.
fn paged_query(value: Option<&str>) -> Result<CursorQuery, String> {
	let query = value
		.and_then(|value| serde_json::from_str::<CursorQuery>(value).ok())
		.unwrap_or_default();
	if query.ids.len() > MAX_PAGE_IDS {
		return Err(format!("At most {MAX_PAGE_IDS} ids per ask."));
	}
	if query
		.search
		.as_ref()
		.is_some_and(|search| search.chars().count() > MAX_SEARCH_LEN)
	{
		return Err(format!(
			"At most {MAX_SEARCH_LEN} characters of search per ask."
		));
	}
	Ok(query)
}

/// The longest `path` a nudge may name — `PATH_MAX`, where the paths
/// kurji can have walked stop. A longer one names no directory, so it
/// could only cost one of the queue's slots and evict a name that means
/// something.
const MAX_NUDGE_PATH: usize = 4096;

/// The most a whole nudge value may weigh: a path, a hash, and the JSON
/// around them. Weighed before it is parsed — anyone with a socket can
/// send one, and a megabyte of JSON costs the same whether or not it
/// turns out to name anything.
const MAX_NUDGE_VALUE: usize = MAX_NUDGE_PATH + 256;

/// What a `nudge` may name. Both are optional — a bare `{}` is just the
/// bare nudge — and anything else in the object is ignored, so a newer
/// client's extra hint never costs it the nudge it came for.
#[derive(serde::Deserialize)]
struct Nudge {
	path: Option<String>,
	b3: Option<String>,
}

/// The nudge door's guard (R13): weigh the value, insist on the two words
/// this door knows, and hand the queue only what could match something.
/// The queue itself is bounded and forgets the oldest
/// ([`crate::derive::sweep`]) — this is what keeps it full of real names.
fn read_nudge(value: &str) -> Result<Nudge, String> {
	if value.len() > MAX_NUDGE_VALUE {
		return Err("That's a lot of nudge for one path and a hash.".into());
	}
	let named: Nudge = serde_json::from_str(value)
		.map_err(|_| "A nudge names a path, a b3, or nothing at all.".to_string())?;
	// The reasons never quote what came in: they land in this box's log.
	if let Some(path) = &named.path
		&& path.len() > MAX_NUDGE_PATH
	{
		return Err("That path is too long to nudge.".into());
	}
	if let Some(b3) = &named.b3
		&& !is_b3(b3)
	{
		return Err("That's not a content hash.".into());
	}
	Ok(named)
}

/// A content hash as every door in the house spells one: 64 hex
/// characters. A nudged hash is only ever matched against a record's
/// own, so one that could never be a record's can only take a slot.
fn is_b3(s: &str) -> bool { s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) }

/// Resource dispatch: turns a request into a reply, or an error reason
fn dispatch(
	m: SocketMessage,
	db: &LockedAtomic<DB>,
	library: &LockedAtomic<Library>,
	user: &str,
	pages: &mut ViewPages,
) -> Result<Option<SocketMessage>, String> {
	// A view's own page: resolved through the one definition every door
	// reads (`docs/kurji.md`'s seam 2), then paged with the door's own
	// cursor/limit/sort/kind/search — `CursorQuery`'s shape stays one
	// protocol, per the ratified view contract. `complete: false` is the
	// honesty line: a meaning filter needed lanli and it couldn't answer,
	// or the cursor this page was to resume from left the order between
	// two pages ([`CURSOR_LEFT`]) — either way `data` is empty rather
	// than a plausible subset, and never an empty page presented as the
	// end (`docs/kurji.md`, "What must not happen").
	//
	// Two fields ride beside the records, both about *this page* and
	// neither on the record itself:
	//
	// - `places` — where each record lives, one slash path per place, and
	//   several per record when the same bytes sit on several machines
	//   (item 5's tree layout, `DB::places_of`). Only when the query asks:
	//   the answer costs one lookup per record in the tree's blob index
	//   and a flat grid wants none of it. A `tree` layout's rows also
	//   carry the same readings **on the row** (`paths`), because the
	//   mount walks a page per ask and has no `Map<id, …>` to hand a
	//   renderer: the snapshot's `facts/places` vocabulary, filled from
	//   the same `place_facts_of`, so the two renderers cannot disagree.
	// - `order` and, when it fell back, `reason` — what the page is
	//   *actually* sorted in. A `closest` that couldn't reach the
	//   librarian is newest and says so, with the reason attached;
	//   `complete` stays true because the membership is whole, and only
	//   the render fell back.
	//
	// The resolution itself is **remembered for this socket**
	// ([`ViewPages`]) and retired by the resource pings that already tell
	// the client to re-ask, so a scroll pays for the membership once
	// rather than once per step. The library is still asked with no kurji
	// lock in hand — that ordering is the seam, and the cache sits behind
	// it, never in front of it.
	let get_view_paged = |view: &View, query: CursorQuery, pages: &mut ViewPages| {
		let (ids, ordered, order_reason) =
			match pages.page(db, library, user, view, &query, get_secs()) {
				Ok(page) => page,
				Err(reason) => {
					return json!({
						"query": query,
						"data": Vec::<Media>::new(),
						"complete": false,
						"reason": reason,
					});
				},
			};
		// One read guard for this page's records — the order above already
		// decided who is on it, so this is a slice's worth of lookups, not
		// the membership's.
		let data: Vec<Media> = {
			let db = db.rlock();
			ids
				.iter()
				.filter_map(|id| db.get(*id))
				.map(|m| m.rlock().clone())
				.collect()
		};
		let warm: Vec<MediaId> = data.iter().map(|m| m.id).collect();
		prewarm_page(db, &warm);
		// Where each record on this page lives (item 5), when the render
		// asked: one point lookup per record in the tree's own
		// `blob → entry` index, never a walk of the tree (wave 0a gave it
		// that index; `DB::places_of` used to invert the whole thing per
		// call). A `tree` layout asks implicitly — that is the render
		// that needs it — and the reading lands on each row as `paths`,
		// the snapshot's own vocabulary (`facts/places`' rows, off the
		// same `place_facts_of`), sparse for exactly the records no tree
		// names: a loose cell, never an empty lie.
		let asked = query.places;
		let tree = matches!(view.layout.shape, Shape::Tree);
		let places = (asked || tree).then(|| db.rlock().places_of(user, &warm));
		let data: Vec<serde_json::Value> = data
			.into_iter()
			.map(|m| {
				let mut row = json!(m);
				if tree && let Some(paths) = places.as_ref().and_then(|p| p.get(&m.id)) {
					row["paths"] = json!(paths);
				}
				row
			})
			.collect();
		let mut answer = json!({
			"query": query,
			"data": data,
			"complete": true,
			"order": String::from(ordered),
		});
		if asked && let Some(places) = places {
			answer["places"] = json!(places);
		}
		// A fallback with no reason is a fallback nobody can act on: the
		// membership here is whole (`complete` stays true — the *records*
		// are all of them), and this says why the order isn't the one
		// asked for.
		if let Some(why) = order_reason {
			answer["reason"] = json!(why);
		}
		answer
	};

	let mut res = m.resource.split('/').collect::<VecDeque<_>>();
	let mut piece = res.pop_front();

	// A tail the dispatcher doesn't know is refused, never answered as if
	// it weren't there: a reply lands on whichever subscription shares its
	// resource string, so a typo answered is a subscription that never
	// hears its pings
	let unknown = || -> Result<Option<SocketMessage>, String> {
		Err(format!("Resource '{}' not recognized", m.resource))
	};

	// **The facet views**, the two resources `client/src/facets.rs` asks
	// for (the reads moved here with `docs/kurji.md`): the library's own
	// derived rooms,
	// answered straight out of the store kurji holds.
	//
	// `facets` is `[ {facet, count} ]` — which rooms exist at all; a
	// `facets/<path>` is `{dirs: [{name, count}], files: [{name, b3,
	// media, size, mtime}]}` — leaves are contents, not entries. The JSON
	// is `DB::facets`/`DB::facet` serialized, value for value what lanli's
	// socket answered, so the mount renders the same thing with only the
	// stream's URL to change.
	//
	// `status` and `nudge` stay lanli's, deliberately: `status` is
	// `DBStats`, the sweep's own account (the loop moves in stage 3), and
	// `nudge` queues work only lanli's sweep loop reads — a kurji that
	// answered either would be describing a loop it doesn't run.
	if m.resource == "facets" {
		return Ok(Some((&library.rlock().facets(user)).into()));
	}
	if let Some(path) = m.resource.strip_prefix("facets/") {
		return Ok(Some((&library.rlock().facet(user, path)?).into()));
	}

	// **`status` and `nudge` are kurji's since stage 3**
	// (`docs/kurji.md`): `status` is the store's own account and
	// the loop's, and `nudge` queues work only this process's derivation
	// reads — the loop moved in, so this is the box that can answer both.
	// Before this the two stayed lanli's by name, and the comment here said
	// so; there is no lanli to leave them to any more.
	if m.resource == "status" {
		return Ok(Some((&lanli::db::DBStats::from(&*library.rlock())).into()));
	}
	if m.resource == "nudge" {
		// Fire-and-forget. A named path or hash jumps the queue; a bare
		// nudge just brings the next derivation sooner. A value the door
		// can't read queues nothing at all — not even the bare nudge, so a
		// client that's saying nonsense hears about it once.
		if let Some(value) = m.value.as_deref() {
			let named = read_nudge(value)?;
			if let Some(path) = &named.path {
				crate::derive::sweep::nudge_path(path);
			}
			if let Some(b3) = &named.b3 {
				crate::derive::sweep::nudge_b3(b3);
			}
		}
		crate::derive::sweep::nudge();
		return Ok(None);
	}
	if piece == Some("tasks") {
		if !res.is_empty() {
			return unknown();
		}
		return Ok(Some((&db.rlock().tasks_len()).into()));
	} else if piece == Some("media") {
		let root_id = res.pop_front().map(MediaId::from_quint);
		if let Some(Ok(id)) = root_id {
			if !res.is_empty() {
				return unknown();
			}
			return Ok(Some(
				(&db.rlock().get(id).map(crate::db::Media::from)).into(),
			));
		}
		return Err("Media request needs a valid id".into());
	} else if piece == Some("views") {
		piece = res.pop_front();

		if piece.is_none() {
			// The list, whole — a builder re-renders here on a ping (the
			// ratified view contract, kurji seam 2's socket door). Minting
			// the home view and the starter set on first ask lives inside
			// `views_of`, and only an ask that needs one of those mints
			// needs the write lock (`DB::views_of_read` — `None` for a
			// person with no views *or* no home view yet): every other
			// listing is a read.
			let listed = db.rlock().views_of_read(user);
			let list = match listed {
				Some(views) => views,
				None => db.wlock().views_of(user),
			};
			return Ok(Some((&list).into()));
		}
		// A view by id: `views/{id}/paged` — its members, paged. This is
		// the **one** paged listing door: there is no counter-only road
		// beside it, and `views/all…` is not a resource. The home view
		// (`root`) is the one whose question is everything.
		let Some(Ok(id)) = piece.map(ViewId::from_quint) else {
			return Err(format!("View '{piece:?}' not recognized"));
		};
		if res.pop_front() != Some("paged") || !res.is_empty() {
			return unknown();
		}
		let Some(view) = db.rlock().get_view(id, user) else {
			return Err(format!("View '{piece:?}' not recognized"));
		};
		let cursor_query = paged_query(m.value.as_deref())?;
		return Ok(Some((&get_view_paged(&view, cursor_query, pages)).into()));
	} else if piece == Some("user") {
		if !res.is_empty() {
			return unknown();
		}
		let stats = db.rlock().user_stats(user);

		return Ok(Some((&stats).into()));
	}

	unknown()
}

#[cfg(test)]
mod tests {
	use std::{
		collections::BTreeMap,
		sync::{Arc, RwLock},
	};

	use serde_json::Value;

	use super::*;
	use crate::db::{
		Arrival, Arrived, Media,
		meta::FileMeta,
		probe::{Probe, SourceKind},
		version::{VersionReference, VersionString},
		view::KindFacet,
		views::{Filter, Layout, Membership, NameScheme, Order, Shape},
	};

	/// An in-memory DB (`DB::default` touches no disk)
	fn test_db() -> LockedAtomic<DB> { Arc::new(RwLock::new(DB::default())) }

	/// Shadows `super::dispatch` for every test below: production dispatch
	/// also takes the library kurji holds (the meaning half of a view, and
	/// the facet views) and this socket's own page memory ([`ViewPages`])
	/// — nothing here needs the store, so this shim keeps every existing
	/// 3-arg call site as it was, handing in a library with **no store
	/// attached**: the honest-absent line, which is what every one of
	/// these cells was written against. A fresh, ping-less [`ViewPages`]
	/// per call is a cold cache every time, i.e. exactly the
	/// resolve-every-page behavior these tests were written against.
	fn dispatch(
		m: SocketMessage,
		db: &LockedAtomic<DB>,
		user: &str,
	) -> Result<Option<SocketMessage>, String> {
		super::dispatch(m, db, &no_library(), user, &mut ViewPages::default())
	}

	/// The empty library a boot-less box holds — `AppState::for_test`'s own.
	fn no_library() -> LockedAtomic<Library> { Arc::new(RwLock::new(Library::default())) }

	/// …and the same door with a socket's memory carried across calls,
	/// for the two tests that are about that memory.
	fn dispatch_on(
		m: SocketMessage,
		db: &LockedAtomic<DB>,
		user: &str,
		pages: &mut ViewPages,
	) -> Result<Option<SocketMessage>, String> {
		super::dispatch(m, db, &no_library(), user, pages)
	}

	fn msg(resource: &str) -> SocketMessage {
		SocketMessage {
			resource: resource.into(),
			..Default::default()
		}
	}

	/// Adds a media item for `owner`, returns its id.
	/// `add` stamps `created` with the current time, so we pin it
	/// afterwards to get a deterministic Created-sort order.
	fn add_media(
		db: &LockedAtomic<DB>,
		id: u64,
		name: &str,
		owner: &str,
		created: u64,
	) -> MediaId {
		let mut meta = FileMeta::default();
		meta.size = id * 10;
		let media = Media {
			id: id.into(),
			name: name.into(),
			meta,
			..Default::default()
		};
		let locked = db.wlock().add(media, owner.into());
		locked.wlock().created = created;
		id.into()
	}

	/// Like [`add_media`], with real bytes behind it — the tree names a
	/// record by its blake3, and `FileMeta::default` has none.
	fn add_blobbed(db: &LockedAtomic<DB>, id: u64, name: &str, owner: &str) -> MediaId {
		let media = Media {
			id: id.into(),
			name: name.into(),
			meta: FileMeta::from(&vec![id as u8]),
			..Default::default()
		};
		db.wlock().add(media, owner.into());
		id.into()
	}

	fn flat_layout() -> Layout {
		Layout {
			shape: Shape::Flat,
			name: NameScheme::Given,
		}
	}

	/// Parses a reply's value as JSON
	fn value_json(r: &SocketMessage) -> Value {
		serde_json::from_str(r.value.as_deref().unwrap()).unwrap()
	}

	/// Post-add surgery on a media's meta — the socket layer reads whatever
	/// the DB holds, so tests shape it directly.
	fn edit_meta(db: &LockedAtomic<DB>, id: MediaId, f: impl FnOnce(&mut FileMeta)) {
		let m = db.rlock().get(id).unwrap();
		f(&mut m.wlock().meta);
	}

	/// The asker's home view — the room's floor, the one row of the `views`
	/// list marked `root` (`library` at birth). A listing is a view's own
	/// answer now, and this is the view whose question is "everything you
	/// own, both wings".
	fn home_view(db: &LockedAtomic<DB>, user: &str) -> View {
		db.wlock()
			.views_of(user)
			.into_iter()
			.find(|v| v.root)
			.expect("every owner has a home view")
	}

	/// A paged ask on one view — the one listing door.
	fn view_page(view: &View, query: &CursorQuery) -> SocketMessage {
		SocketMessage {
			resource: format!("views/{}/paged", view.id.to_quint()),
			value: Some(serde_json::to_string(query).unwrap()),
			..Default::default()
		}
	}

	/// [`view_page`] for the home view: the listing every surface renders.
	fn home_page(db: &LockedAtomic<DB>, user: &str, query: &CursorQuery) -> SocketMessage {
		view_page(&home_view(db, user), query)
	}

	/// The names one page answered, in the order it answered them.
	fn page_names(r: &SocketMessage) -> Vec<String> {
		value_json(r)["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap().to_string())
			.collect()
	}

	/// The home view's page is the owner's own corpus, whole — a listing
	/// is a view's answer, and this view's question is "everything you
	/// own, both wings".
	#[test]
	fn the_home_views_page_is_the_owners_own_corpus() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		add_media(&db, 2, "Dog Photo", "john", 2);
		add_media(&db, 3, "Nina's Song", "nina", 3);

		let r = dispatch(home_page(&db, "john", &CursorQuery::default()), &db, "john")
			.unwrap()
			.unwrap();
		assert_eq!(page_names(&r), ["Dog Photo", "Cat Picture"]);

		// Another user's page is their own corpus, and only theirs
		let r = dispatch(home_page(&db, "nina", &CursorQuery::default()), &db, "nina")
			.unwrap()
			.unwrap();
		assert_eq!(page_names(&r), ["Nina's Song"]);

		// A user with no media gets an empty page
		let r = dispatch(home_page(&db, "poca", &CursorQuery::default()), &db, "poca")
			.unwrap()
			.unwrap();
		assert!(page_names(&r).is_empty());
	}

	/// **The attic is in the home view and out of the counter chip.** The
	/// home view's question is everything, so its page holds the attic
	/// record too; the chip (`counted`, `docs/room.md` §5) is a filter,
	/// not a listing, and it narrows the question to the counter. The
	/// quota still counts the counter only — bytes in the attic are not on
	/// it.
	#[test]
	fn the_attic_is_in_the_home_view_and_the_counter_chip_narrows_to_counted() {
		let db = test_db();
		add_media(&db, 1, "Counter Cat", "john", 1); // size 10
		let attic = add_media(&db, 2, "Attic Box", "john", 2); // size 20
		db.wlock().put_on_the_counter(attic, false, "john").unwrap();

		let home = dispatch(home_page(&db, "john", &CursorQuery::default()), &db, "john")
			.unwrap()
			.unwrap();
		assert_eq!(page_names(&home), ["Attic Box", "Counter Cat"]);

		let chip = db.wlock().create_view(
			"john".into(),
			"the counter".into(),
			Membership {
				all_of: vec![Filter::Counted(true)],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);
		let r = dispatch(view_page(&chip, &CursorQuery::default()), &db, "john")
			.unwrap()
			.unwrap();
		assert_eq!(
			page_names(&r),
			["Counter Cat"],
			"the chip narrows the question to the counter"
		);

		// The quota counts the counter, not the attic
		let r = dispatch(msg("user"), &db, "john").unwrap().unwrap();
		assert_eq!(value_json(&r)["size"], json!(10));
	}

	#[test]
	fn a_views_page_applies_limit() {
		let db = test_db();
		for i in 1..=3 {
			add_media(&db, i, &format!("Item {i}"), "john", i);
		}

		let r = dispatch(
			home_page(&db, "john", &CursorQuery {
				limit: 2,
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["data"].as_array().unwrap().len(), 2);
		// The query is echoed back
		assert_eq!(v["query"]["limit"], 2);
	}

	#[test]
	fn a_views_page_caps_limit_at_max() {
		let db = test_db();
		for i in 1..150 {
			add_media(&db, i, "Item", "john", i);
		}

		let r = dispatch(
			home_page(&db, "john", &CursorQuery {
				limit: 500,
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["data"].as_array().unwrap().len(), MAX_PAGE_LIMIT);
	}

	#[test]
	fn a_views_page_search_is_case_insensitive() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		add_media(&db, 2, "Dog Photo", "john", 2);
		add_media(&db, 3, "Wildcat", "john", 3);

		let r = dispatch(
			home_page(&db, "john", &CursorQuery {
				search: Some("CAT".into()),
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		let names = v["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap())
			.collect::<Vec<_>>();
		// 'c' isn't in the proquint alphabet, so no id can accidentally match
		assert_eq!(names, ["Wildcat", "Cat Picture"]);
	}

	/// **The killed road, pinned by its absence.** `views/all/paged` was a
	/// second listing beside the views — the counter-only one — and a
	/// listing is a view's own answer now: the home view when the question
	/// is "everything". Neither spelling is a resource.
	#[test]
	fn the_counter_only_listing_road_is_refused() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		for resource in ["views/all", "views/all/paged", "views/all/paged/search"] {
			let err = dispatch(msg(resource), &db, "john").expect_err(resource);
			assert!(err.contains("all"), "{resource}: {err}");
		}
	}

	/// **A named record joins a view's search.** The librarian's hits ride
	/// the view's own sieve (`CursorQuery.ids`): a named, owned record
	/// answers even when the view's membership leaves it out — the
	/// counter chip is the case, and the attic's photos are what it is for.
	/// A plain search lists the view's members and nothing else, and ids
	/// without a search are not a sieve.
	#[test]
	fn a_named_record_joins_a_views_search() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		let attic = add_media(&db, 2, "Autumn forest", "john", 2);
		db.wlock().put_on_the_counter(attic, false, "john").unwrap();
		let theirs = add_media(&db, 3, "Cat Nap", "jane", 3);
		// The counter chip as a question (`docs/room.md` §5): the attic
		// record is out of this membership.
		let chip = db.wlock().create_view(
			"john".into(),
			"the counter".into(),
			Membership {
				all_of: vec![Filter::Counted(true)],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);
		let names = |query: CursorQuery| {
			let r = dispatch(view_page(&chip, &query), &db, "john")
				.unwrap()
				.unwrap();
			page_names(&r)
		};
		assert_eq!(
			names(CursorQuery {
				search: Some("autumn".into()),
				..Default::default()
			}),
			Vec::<String>::new(),
			"a plain search lists the view's members, and the attic is not one"
		);
		assert_eq!(
			names(CursorQuery {
				search: Some("autumn".into()),
				ids: vec![attic],
				..Default::default()
			}),
			["Autumn forest"],
			"the librarian named it: a named, owned record answers from either wing"
		);
		assert_eq!(
			names(CursorQuery {
				ids: vec![attic],
				..Default::default()
			}),
			["Cat Picture"],
			"ids with no search are not a sieve"
		);
		// Someone else's id never joins, whatever the librarian said
		assert_eq!(
			names(CursorQuery {
				search: Some("cat".into()),
				ids: vec![theirs],
				..Default::default()
			}),
			["Cat Picture"]
		);
	}

	/// **A paged ask is bounded at the door.** `ids` and `search` are
	/// tested against every record in the corpus, row by row, in the
	/// socket's own task — so the ceilings ([`MAX_PAGE_IDS`],
	/// [`MAX_SEARCH_LEN`]) are a refusal, not a clamp: one frame past
	/// either is told no rather than served slowly. At the ceiling the ask
	/// is the ask it always was, and the ids still union into the sieve.
	#[test]
	fn a_paged_ask_is_bounded_at_the_door() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		let ids = |n: usize| (0..n as u64).map(MediaId::from).collect::<Vec<_>>();

		// At both ceilings: served, and `MediaId::from(1)` — the cat — is
		// named by the list, so the union is doing its job
		let r = dispatch(
			home_page(&db, "john", &CursorQuery {
				search: Some("c".repeat(MAX_SEARCH_LEN)),
				ids: ids(MAX_PAGE_IDS),
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		assert_eq!(value_json(&r)["data"].as_array().unwrap().len(), 1);

		// One past the id ceiling: refused, never served
		let err = dispatch(
			home_page(&db, "john", &CursorQuery {
				search: Some("cat".into()),
				ids: ids(MAX_PAGE_IDS + 1),
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap_err();
		assert!(err.contains("ids"), "{err}");
		assert!(err.contains(&MAX_PAGE_IDS.to_string()), "{err}");

		// One past the search ceiling: the same no
		let err = dispatch(
			home_page(&db, "john", &CursorQuery {
				search: Some("c".repeat(MAX_SEARCH_LEN + 1)),
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap_err();
		assert!(err.contains("search"), "{err}");
		assert!(err.contains(&MAX_SEARCH_LEN.to_string()), "{err}");

		// A view's own page reads the same door and gets the same no
		let view = db.wlock().create_view(
			"john".into(),
			"everything".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let err = dispatch(
			SocketMessage {
				resource: format!("views/{}/paged", view.id.to_quint()),
				value: Some(
					serde_json::to_string(&CursorQuery {
						ids: ids(MAX_PAGE_IDS + 1),
						..Default::default()
					})
					.unwrap(),
				),
				..Default::default()
			},
			&db,
			"john",
		)
		.unwrap_err();
		assert!(err.contains("ids"), "{err}");
	}

	#[test]
	fn a_views_page_filters_by_kind_facet() {
		let db = test_db();
		let picture = add_media(&db, 1, "Picture", "john", 1);
		let song = add_media(&db, 2, "Song", "john", 2);
		let mystery = add_media(&db, 3, "Mystery", "john", 3);
		let clip = add_media(&db, 4, "Clip", "john", 4);
		// Kind by mime alone (legacy, unprobed)
		edit_meta(&db, picture, |m| m._type = "image/png".into());
		edit_meta(&db, song, |m| m._type = "audio/mpeg".into());
		// The probe is authoritative over a useless mime...
		edit_meta(&db, clip, |m| {
			m._type = "application/octet-stream".into();
			m.probe = Some(Box::new(Probe {
				kind: SourceKind::Video,
				..Default::default()
			}));
		});
		// ...but an empty (failed) probe falls back to the mime
		edit_meta(&db, mystery, |m| m.probe = Some(Box::new(Probe::default())));

		let names_for = |kind: KindFacet| {
			let r = dispatch(
				home_page(&db, "john", &CursorQuery {
					kind: Some(kind),
					..Default::default()
				}),
				&db,
				"john",
			)
			.unwrap()
			.unwrap();
			value_json(&r)["data"]
				.as_array()
				.unwrap()
				.iter()
				.map(|m| m["name"].as_str().unwrap().to_string())
				.collect::<Vec<_>>()
		};

		assert_eq!(names_for(KindFacet::Image), ["Picture"]);
		assert_eq!(names_for(KindFacet::Audio), ["Song"]);
		assert_eq!(names_for(KindFacet::Video), ["Clip"]);
		assert_eq!(names_for(KindFacet::Other), ["Mystery"]);
		assert!(names_for(KindFacet::Document).is_empty());
	}

	#[test]
	fn a_views_page_sorts_by_size_on_request() {
		let db = test_db();
		let a = add_media(&db, 1, "A", "john", 1);
		let b = add_media(&db, 2, "B", "john", 2);
		let c = add_media(&db, 3, "C", "john", 3);
		// Sizes inverted against creation order, so the two sorts disagree
		edit_meta(&db, a, |m| m.size = 300);
		edit_meta(&db, b, |m| m.size = 200);
		edit_meta(&db, c, |m| m.size = 100);

		let names_for = |query: CursorQuery| {
			let r = dispatch(home_page(&db, "john", &query), &db, "john")
				.unwrap()
				.unwrap();
			value_json(&r)["data"]
				.as_array()
				.unwrap()
				.iter()
				.map(|m| m["name"].as_str().unwrap().to_string())
				.collect::<Vec<_>>()
		};

		// Default stays newest-first
		assert_eq!(names_for(CursorQuery::default()), ["C", "B", "A"]);
		assert_eq!(
			names_for(CursorQuery {
				sort: SortType::Size,
				..Default::default()
			}),
			["A", "B", "C"]
		);
		// The cursor pages within the sorted, filtered list
		assert_eq!(
			names_for(CursorQuery {
				sort: SortType::Size,
				cursor: Some(Cursor::After(b)),
				..Default::default()
			}),
			["B", "C"]
		);
	}

	#[test]
	fn a_views_page_cursor_after_and_before() {
		let db = test_db();
		let a = add_media(&db, 1, "A", "john", 1);
		let b = add_media(&db, 2, "B", "john", 2);
		let c = add_media(&db, 3, "C", "john", 3);
		// Created sort is descending: [C, B, A]

		let data_ids = |query: CursorQuery| {
			let r = dispatch(home_page(&db, "john", &query), &db, "john")
				.unwrap()
				.unwrap();
			value_json(&r)["data"]
				.as_array()
				.unwrap()
				.iter()
				.map(|m| m["id"].as_str().unwrap().to_string())
				.collect::<Vec<_>>()
		};

		// After includes the cursor item and walks towards older entries
		assert_eq!(
			data_ids(CursorQuery {
				cursor: Some(Cursor::After(b)),
				..Default::default()
			}),
			[b.to_quint(), a.to_quint()]
		);
		// Before walks towards newer entries
		assert_eq!(
			data_ids(CursorQuery {
				cursor: Some(Cursor::Before(b)),
				..Default::default()
			}),
			[b.to_quint(), c.to_quint()]
		);
	}

	/// **A cursor that left the order is a short page, never an end.** A
	/// walk pages with `{cursor: {after: <last id>}}`; between two pages a
	/// delete, an attic move or a ping's re-resolve can take that id out of
	/// the order, and the page that finds no cursor used to answer `[]` —
	/// `complete: true`, so a truncated listing read as the whole of it.
	/// The view's page answers `complete: false` with a reason instead, and
	/// the client's walk re-walks rather than taking it for an end
	/// (`client::counter`'s
	/// `a_cursor_that_left_the_order_is_re_walked_not_read_as_the_end`).
	#[test]
	fn a_cursor_that_left_the_order_is_short_not_an_end() {
		let db = test_db();
		let a = add_media(&db, 1, "A", "john", 1);
		let b = add_media(&db, 2, "B", "john", 2);
		add_media(&db, 3, "C", "john", 3);
		// Created sort is descending: [C, B, A]

		// The counter chip as a question, so the attic is out of the
		// membership from the start — and a walk of two pages: the first
		// ends on `b`, and `b` is atticked (the same to the cursor as
		// deleted) before the walk resumes past it.
		let view = db.wlock().create_view(
			"john".into(),
			"the counter".into(),
			Membership {
				all_of: vec![Filter::Counted(true)],
				..Default::default()
			},
			flat_layout(),
			Order::default(),
		);
		let page = |cursor: Option<Cursor>| {
			let r = dispatch(
				view_page(&view, &CursorQuery {
					cursor,
					limit: 2,
					..Default::default()
				}),
				&db,
				"john",
			)
			.unwrap()
			.unwrap();
			value_json(&r)
		};
		let first = page(None);
		assert_eq!(first["complete"], true);
		let last = first["data"].as_array().unwrap().last().unwrap()["id"]
			.as_str()
			.unwrap()
			.to_string();
		let last = MediaId::from_quint(&last).unwrap();
		assert_eq!(last, b, "the page really ended on it");
		db.wlock().put_on_the_counter(b, false, "john").unwrap();
		let second = page(Some(Cursor::After(last)));
		assert_eq!(
			second["complete"], false,
			"a cursor that left the order is not an end"
		);
		assert!(second["data"].as_array().unwrap().is_empty());
		assert!(
			second["reason"].as_str().unwrap().contains("listing"),
			"{second}"
		);
		// …and a cursor the listing still holds is an ordinary page
		let still = page(Some(Cursor::After(a)));
		assert_eq!(still["complete"], true);
		assert_eq!(still["data"].as_array().unwrap().len(), 1);
	}

	#[test]
	fn a_views_page_bad_or_missing_value_uses_default() {
		let db = test_db();
		for i in 1..12 {
			add_media(&db, i, "Item", "john", i);
		}
		let default_limit = CursorQuery::default().limit;
		let resource = format!("views/{}/paged", home_view(&db, "john").id.to_quint());

		// Unparseable value falls back to the default query
		let m = SocketMessage {
			resource: resource.clone(),
			value: Some("not json {".into()),
			..Default::default()
		};
		let r = dispatch(m, &db, "john").unwrap().unwrap();
		let v = value_json(&r);
		assert_eq!(v["data"].as_array().unwrap().len(), default_limit);
		assert_eq!(v["query"]["limit"], json!(default_limit));

		// Absent value behaves the same
		let r = dispatch(msg(&resource), &db, "john").unwrap().unwrap();
		assert_eq!(
			value_json(&r)["data"].as_array().unwrap().len(),
			default_limit
		);
	}

	#[test]
	fn media_by_valid_id_returns_item() {
		let db = test_db();
		let id = add_media(&db, 1, "Portrait", "john", 1);

		let r = dispatch(msg(&format!("media/{id}")), &db, "john")
			.unwrap()
			.unwrap();
		let v = value_json(&r);
		assert_eq!(v["id"], json!(id.to_quint()));
		assert_eq!(v["name"], "Portrait");

		// A well-formed but unknown id replies with null
		let unknown = MediaId::from(999u64);
		let r = dispatch(msg(&format!("media/{unknown}")), &db, "john")
			.unwrap()
			.unwrap();
		assert_eq!(value_json(&r), Value::Null);
	}

	#[test]
	fn media_invalid_id_errors() {
		let db = test_db();
		assert_eq!(
			dispatch(msg("media/garbage-id"), &db, "john"),
			Err("Media request needs a valid id".into())
		);
		// No id at all is the same error
		assert_eq!(
			dispatch(msg("media"), &db, "john"),
			Err("Media request needs a valid id".into())
		);
	}

	#[test]
	fn tasks_replies_with_count() {
		let db = test_db();

		let r = dispatch(msg("tasks"), &db, "john").unwrap().unwrap();
		assert_eq!(value_json(&r), json!(0));

		let _ref =
			VersionReference::from((MediaId::from(1u64), VersionString::from("max=100x100")));
		db.wlock().queue((0, _ref).into());

		let r = dispatch(msg("tasks"), &db, "john").unwrap().unwrap();
		assert_eq!(value_json(&r), json!(1));
	}

	#[test]
	fn user_replies_with_stats() {
		let db = test_db();
		add_media(&db, 1, "A", "john", 1); // size 10
		add_media(&db, 2, "B", "john", 2); // size 20
		add_media(&db, 3, "C", "nina", 3);

		let r = dispatch(msg("user"), &db, "john").unwrap().unwrap();
		assert_eq!(value_json(&r)["size"], json!(30));

		// Stats only cover the requesting user's media
		let r = dispatch(msg("user"), &db, "poca").unwrap().unwrap();
		assert_eq!(value_json(&r)["size"], json!(0));
	}

	/// **The chrome's search rides the view's own door.** The overlay hands
	/// the librarian's named ids to the view on screen (`CursorQuery.ids`);
	/// there is no second resource for it, and no tail the server happens
	/// to ignore — an answer lands on whichever subscription shares its
	/// resource string, and the view's own page is the one resource every
	/// answer about records comes from.
	#[test]
	fn the_search_rides_the_views_own_door() {
		let db = test_db();
		add_media(&db, 1, "Cat Picture", "john", 1);
		add_media(&db, 2, "Dog Photo", "john", 2);
		add_media(&db, 3, "Wildcat", "john", 3);

		let r = dispatch(
			home_page(&db, "john", &CursorQuery {
				search: Some("cat".into()),
				limit: 20,
				..Default::default()
			}),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(page_names(&r), ["Wildcat", "Cat Picture"]);
		assert_eq!(v["query"]["limit"], 20, "the overlay's own page size");
	}

	/// A tail the dispatcher doesn't know is refused, never answered as
	/// if it weren't there: a reply lands on whichever subscription shares
	/// its resource string, so a typo answered is a subscription that
	/// never hears its pings.
	#[test]
	fn a_tail_past_a_known_resource_is_refused() {
		let db = test_db();
		let id = add_media(&db, 1, "Portrait", "john", 1);
		let vid = home_view(&db, "john").id.to_quint();
		for resource in [
			format!("views/{vid}/paged/serach"),
			format!("views/{vid}/paged/search/again"),
			format!("views/{vid}/page"),
			"tasks/all".into(),
			"user/john".into(),
			format!("media/{id}/meta"),
		] {
			let err = dispatch(msg(&resource), &db, "john").expect_err(&resource);
			assert!(err.contains(&resource), "{resource}: {err}");
		}
	}

	#[test]
	fn unknown_view_errors() {
		let db = test_db();
		let err = dispatch(msg("views/bogus"), &db, "john").unwrap_err();
		assert!(
			err.contains("bogus"),
			"error should mention the view: {err}"
		);
	}

	#[test]
	fn unknown_resource_errors() {
		let db = test_db();
		assert_eq!(
			dispatch(msg("nope"), &db, "john"),
			Err("Resource 'nope' not recognized".into())
		);
	}

	/// The library the facet cells read: one dated photo anna owns.
	fn facet_library() -> LockedAtomic<Library> {
		let mut db = Library::default();
		db.replace_facts(BTreeMap::from([(
			crate::test_env::b3("aa"),
			lanli::db::Facts {
				kind: "image".into(),
				date: 1_562_198_400, // 2019-07-04
				// A real source — an mtime dates nothing, so a Default
				// (Mtime) row would sit in no by-date at all.
				source: smuni::rules::DateSource::Name,
				name: "lake.jpg".into(),
				media: "id_a".into(),
				size: 10,
				mtime: 1,
				owners: ["anna".to_string()].into(),
				..Default::default()
			},
		)]));
		Arc::new(RwLock::new(db))
	}

	/// **The facet views** (`client/src/facets.rs`'s two resources): the
	/// library's own derived rooms, answered straight out of the store
	/// kurji holds — `facets` is the list of rooms, `facets/<path>` the next
	/// level of directories or the leaves themselves. lanli's socket was
	/// their home until stage 2 (`docs/kurji.md`), and the answer
	/// is the same value serialized, so the mount renders the same thing
	/// with only its stream URL changed.
	#[test]
	fn the_facet_views_answer_from_the_store_we_hold() {
		let db = test_db();
		let library = facet_library();
		let ask = |resource: &str, user: &str| {
			super::dispatch(
				msg(resource),
				&db,
				&library,
				user,
				&mut ViewPages::default(),
			)
		};

		let listed = ask("facets", "anna").unwrap().unwrap();
		assert_eq!(
			value_json(&listed),
			json!([
				{ "facet": "date", "count": 1 },
				{ "facet": "kind", "count": 1 },
			])
		);
		let level = ask("facets/date", "anna").unwrap().unwrap();
		assert_eq!(value_json(&level)["dirs"][0]["name"], "2019");
		let leaves = ask("facets/date/2019/07", "anna").unwrap().unwrap();
		assert_eq!(value_json(&leaves)["files"][0]["name"], "lake.jpg");

		// Somebody else sees an empty facet, never anna's leaves.
		let theirs = ask("facets/date", "bob").unwrap().unwrap();
		assert_eq!(value_json(&theirs)["dirs"], json!([]));

		// A facet the library doesn't know is its own refusal, said as an
		// error rather than answered as an empty room.
		assert!(ask("facets/nope", "anna").is_err());
	}

	/// The bare `views` resource: the asker's own views, whole — minting
	/// the home view and the starter set on first ask (kurji seam 2's
	/// socket door).
	#[test]
	fn bare_views_lists_the_askers_views_and_mints_starters() {
		let db = test_db();
		let r = dispatch(msg("views"), &db, "john").unwrap().unwrap();
		let v = value_json(&r);
		let items = v.as_array().unwrap();
		assert_eq!(items.len(), 3, "the library, added, recent");
		let names: Vec<&str> = items.iter().map(|v| v["name"].as_str().unwrap()).collect();
		assert!(names.contains(&"added"));
		assert!(names.contains(&"recent"));
		let home = items
			.iter()
			.find(|v| v["root"].as_bool() == Some(true))
			.expect("the home view rides the socket list");
		assert_eq!(home["name"], "library");

		// Someone else's views are theirs alone
		let r = dispatch(msg("views"), &db, "nina").unwrap().unwrap();
		let their_ids: Vec<Value> = value_json(&r)
			.as_array()
			.unwrap()
			.iter()
			.map(|v| v["id"].clone())
			.collect();
		let johns_ids: Vec<Value> = items.iter().map(|v| v["id"].clone()).collect();
		assert!(their_ids.iter().all(|id| !johns_ids.contains(id)));
	}

	/// `views/{id}/paged` — a membership view's own members, paged with
	/// the door's own `CursorQuery` shape.
	#[test]
	fn a_view_by_id_pages_its_members() {
		let db = test_db();
		let dropped = add_media(&db, 1, "By Hand", "john", 1);
		let ingested = add_media(&db, 2, "From A Machine", "john", 2);
		db.rlock().get(dropped).unwrap().wlock().arrival =
			Some(Box::new(Arrival::dropped("b1")));
		db.rlock().get(ingested).unwrap().wlock().arrival =
			Some(Box::new(Arrival::ingested("run1")));
		let view = db.wlock().create_view(
			"john".into(),
			"hand-picked".into(),
			Membership {
				all_of: vec![Filter::Arrival(Arrived::Drop)],
				..Default::default()
			},
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);

		let r = dispatch(
			msg(&format!("views/{}/paged", view.id.to_quint())),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["complete"], true);
		let names: Vec<&str> = v["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap())
			.collect();
		assert_eq!(names, ["By Hand"]);
	}

	/// **The order is a render; the membership is the answer.** Item 11's
	/// first warning, over the door it actually lands on: two views with
	/// the same question and different orders answer the same records.
	/// And `closest` with nothing to be close to — or with no librarian
	/// to ask — falls back to newest and *says* newest, because a page
	/// that claims an order it didn't apply is a page that lies.
	#[test]
	fn a_views_order_never_moves_its_membership() {
		let db = test_db();
		let dropped = add_media(&db, 1, "By Hand", "john", 1);
		let older = add_media(&db, 2, "Also By Hand", "john", 2);
		add_media(&db, 3, "From A Machine", "john", 3);
		for id in [dropped, older] {
			db.rlock().get(id).unwrap().wlock().arrival =
				Some(Box::new(Arrival::dropped("b1")));
		}
		let page = |order: Order| {
			let view = db.wlock().create_view(
				"john".into(),
				String::from(order.clone()),
				Membership {
					all_of: vec![Filter::Arrival(Arrived::Drop)],
					..Default::default()
				},
				Layout {
					shape: Shape::Flat,
					name: NameScheme::Given,
				},
				order,
			);
			let r = dispatch(
				msg(&format!("views/{}/paged", view.id.to_quint())),
				&db,
				"john",
			)
			.unwrap()
			.unwrap();
			value_json(&r)
		};
		let newest = page(Order::Newest);
		let closest = page(Order::Closest);
		assert_eq!(
			newest["data"], closest["data"],
			"changing the order changes nothing about who is in"
		);
		assert_eq!(newest["order"], "newest");
		assert_eq!(
			closest["order"], "newest",
			"nothing to be close to, so the page says what it actually did"
		);
	}

	/// **Item 5's tree half: a record on a view's page says where it
	/// lives.** `Shape::Tree` was on the wire with nothing to build it
	/// from — a `Media` carries no path, and the only other answer was
	/// `GET /{id}/spots`, one request per record.
	///
	/// The headline the play room found is the assertion that matters:
	/// the same bytes on three machines are **three places, one record**,
	/// so this is a list. And the two scopes hold — an entry someone else
	/// journaled never leaks their folder layout, and `.receipts` is an
	/// ingest's audit trail rather than a place.
	#[test]
	fn a_views_page_says_where_each_record_lives() {
		let db = test_db();
		let travelling = add_blobbed(&db, 1, "a.bin", "john");
		let home = add_blobbed(&db, 2, "b.bin", "john");
		add_blobbed(&db, 3, "c.bin", "john"); // no tree ever names it
		let b3 = |id: MediaId| db.rlock().get(id).unwrap().rlock().meta.b3().unwrap();
		// The same bytes on three machines, plus the same record twice on
		// one of them.
		for (machine, dir, name, id, who) in [
			("laptop", "Downloads", "a.bin", travelling, "john"),
			("desktop", "Downloads", "a.bin", travelling, "john"),
			("phone", "Download", "a.bin", travelling, "john"),
			("laptop", "Documents", "copy.bin", travelling, "john"),
			("laptop", "Documents", "b.bin", home, "john"),
			// Nina's own journal of the same blob, and an ingest receipt:
			// neither is a place this asker may see.
			("laptop", "Secrets", "hers.bin", home, "nina"),
			("laptop", ".receipts", "run.json", home, "john"),
		] {
			// The blob first, and out of the way: `b3` takes a read guard,
			// and `RwLock` is not reentrant — reading it inside the write
			// statement below is a deadlock, not a nesting.
			let blob = Some(b3(id));
			let parent = db
				.wlock()
				.tree_mut()
				.ensure_path(crate::db::tree::Tree::root(), ["hosts", machine, dir], who)
				.unwrap();
			db.wlock()
				.tree_mut()
				.upsert(
					parent,
					name,
					crate::db::tree::Stat {
						kind: crate::db::tree::EntryKind::File,
						blob,
						size: 1,
						mtime: 1,
						pool: None,
					},
					who,
				)
				.unwrap();
		}

		let view = db.wlock().create_view(
			"john".into(),
			"everything".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let page = |places: bool| {
			let r = dispatch(
				SocketMessage {
					resource: format!("views/{}/paged", view.id.to_quint()),
					value: Some(
						serde_json::to_string(&CursorQuery {
							limit: 50,
							places,
							..Default::default()
						})
						.unwrap(),
					),
					..Default::default()
				},
				&db,
				"john",
			)
			.unwrap()
			.unwrap();
			value_json(&r)
		};

		// Not asking leaves the key out entirely — "you didn't ask" and
		// "nothing named it" are different answers.
		assert!(page(false).get("places").is_none());

		let v = page(true);
		let places = &v["places"];
		assert_eq!(
			places[travelling.to_quint()],
			json!([
				"hosts/desktop/Downloads/a.bin",
				"hosts/laptop/Documents/copy.bin",
				"hosts/laptop/Downloads/a.bin",
				"hosts/phone/Download/a.bin",
			]),
			"three machines' Downloads are one record — four places, smallest first"
		);
		assert_eq!(
			places[home.to_quint()],
			json!(["hosts/laptop/Documents/b.bin"]),
			"nina's journal of the same bytes is hers, and a receipt is not a place"
		);
		assert!(
			places.get("dabab_zajob").is_none() && places.as_object().unwrap().len() == 2,
			"a record no tree names is absent — a loose cell, never an empty lie"
		);
	}

	/// **Item 5's mount half: a `tree` layout's paged rows carry where they
	/// live.** The web reads places from the snapshot's own door
	/// (`GET /kurji/facts/places`); the mount walks one view's page at a
	/// time and has no second door to dial, so the same readings ride each
	/// row as `paths` — filled off the same `DB::place_facts_of` the
	/// places door answers from. Asserted *against* the places door's own
	/// rows, so the two renderers cannot disagree.
	#[test]
	fn a_tree_views_rows_carry_the_places_the_places_door_names() {
		let db = test_db();
		let travelling = add_blobbed(&db, 1, "a.bin", "john");
		let home = add_blobbed(&db, 2, "b.bin", "john");
		add_blobbed(&db, 3, "loose.bin", "john"); // no tree names it
		let b3 = |id: MediaId| db.rlock().get(id).unwrap().rlock().meta.b3().unwrap();
		for (machine, dir, name, id) in [
			("laptop", "Downloads", "a.bin", travelling),
			("desktop", "Downloads", "a.bin", travelling),
			("laptop", "Documents", "copy.bin", travelling),
			("laptop", "Documents", "b.bin", home),
		] {
			// The blob first, out of the write statement's way (see the
			// places test above: `RwLock` is not reentrant).
			let blob = Some(b3(id));
			let parent = db
				.wlock()
				.tree_mut()
				.ensure_path(
					crate::db::tree::Tree::root(),
					["hosts", machine, dir],
					"john",
				)
				.unwrap();
			db.wlock()
				.tree_mut()
				.upsert(
					parent,
					name,
					crate::db::tree::Stat {
						kind: crate::db::tree::EntryKind::File,
						blob,
						size: 1,
						mtime: 1,
						pool: None,
					},
					"john",
				)
				.unwrap();
		}
		let tree = db.wlock().create_view(
			"john".into(),
			"library".into(),
			Membership::default(),
			Layout {
				shape: Shape::Tree,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		let flat = db.wlock().create_view(
			"john".into(),
			"flat".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		let page = |view: &View, places: bool| {
			let r = dispatch(
				SocketMessage {
					resource: format!("views/{}/paged", view.id.to_quint()),
					value: Some(
						serde_json::to_string(&CursorQuery {
							limit: 50,
							places,
							..Default::default()
						})
						.unwrap(),
					),
					..Default::default()
				},
				&db,
				"john",
			)
			.unwrap()
			.unwrap();
			value_json(&r)
		};
		let row = |v: &Value, id: MediaId| -> Value {
			v["data"]
				.as_array()
				.unwrap()
				.iter()
				.find(|row| row["id"] == json!(id.to_quint()))
				.unwrap_or_else(|| panic!("{id:?} is not on the page"))
				.clone()
		};

		// The tree layout's rows carry the readings without being asked:
		// that is the render that needs them.
		let v = page(&tree, false);
		assert_eq!(
			row(&v, travelling)["paths"],
			json!([
				"hosts/desktop/Downloads/a.bin",
				"hosts/laptop/Documents/copy.bin",
				"hosts/laptop/Downloads/a.bin",
			]),
			"three places, one record, smallest first"
		);
		assert_eq!(
			row(&v, home)["paths"],
			json!(["hosts/laptop/Documents/b.bin"])
		);
		assert!(
			row(&v, MediaId::from(3)).get("paths").is_none(),
			"a record no tree names is sparse on the row — a loose cell, never []"
		);

		// The same ids, the same paths the places door names — one source,
		// two doors, no room to disagree.
		let door = db.rlock().facts_places_page("john", None, 50);
		for row_of in &door.rows {
			assert_eq!(
				row(&v, row_of.id)["paths"],
				json!(row_of.paths),
				"the row and the places door must say the same thing"
			);
		}

		// A layout that doesn't draw places pays nothing and says nothing,
		// even when the query asks for the page's map — the map and the
		// rows are different answers to different questions.
		let v = page(&flat, true);
		assert!(v.get("places").is_some());
		assert!(
			row(&v, travelling).get("paths").is_none(),
			"paths are a tree layout's own vocabulary"
		);
	}

	/// A view id that isn't the asker's own answers the same "not
	/// recognized" refusal an unknown id would — never someone else's data.
	#[test]
	fn a_view_by_id_is_owner_scoped() {
		let db = test_db();
		let view = db.wlock().create_view(
			"john".into(),
			"mine".into(),
			Membership::default(),
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		let err = dispatch(
			msg(&format!("views/{}/paged", view.id.to_quint())),
			&db,
			"mallory",
		)
		.unwrap_err();
		assert!(err.contains("not recognized"), "{err}");
	}

	/// The honesty line, over the socket: a meaning filter with no lanli
	/// configured answers `complete: false` and an empty page, never a
	/// plausible subset (`docs/kurji.md`, "What must not happen").
	#[test]
	fn a_view_needing_a_down_lanli_answers_honestly_incomplete() {
		let db = test_db();
		add_media(&db, 1, "Something", "john", 1);
		let view = db.wlock().create_view(
			"john".into(),
			"wedding".into(),
			Membership {
				all_of: vec![Filter::Label("wedding".into())],
				..Default::default()
			},
			Layout {
				shape: Shape::Flat,
				name: NameScheme::Given,
			},
			Order::default(),
		);
		let r = dispatch(
			msg(&format!("views/{}/paged", view.id.to_quint())),
			&db,
			"john",
		)
		.unwrap()
		.unwrap();
		let v = value_json(&r);
		assert_eq!(v["complete"], false);
		assert_eq!(v["data"].as_array().unwrap().len(), 0);
	}

	/// **A scroll resolves once.** Every page of a view used to re-ask
	/// lanli, re-walk the corpus and re-sort the whole membership; a
	/// socket remembers the order it answered from, and the *one* thing
	/// that retires it is the resource ping that already tells the client
	/// to re-ask (`ViewPages`).
	///
	/// Driven through a change nobody announced, which is the only way to
	/// tell "answered again" from "answered from memory": a record joins
	/// the view with no ping sent, and the page must not notice — then
	/// the ping lands and it must.
	#[test]
	fn a_second_page_reuses_the_resolution_until_a_ping() {
		let db = test_db();
		add_media(&db, 1, "One", "john", 1);
		add_media(&db, 2, "Two", "john", 2);
		let view = db.wlock().create_view(
			"john".into(),
			"everything".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		// The real broadcast, not a stand-in for one: this is the same
		// channel every door already pings on.
		let (tx, _subscribed) = tokio::sync::broadcast::channel::<ResourceMessage>(16);
		let mut pages = ViewPages::new(tx.subscribe());
		let names = |pages: &mut ViewPages| -> Vec<String> {
			let r = dispatch_on(
				msg(&format!("views/{}/paged", view.id.to_quint())),
				&db,
				"john",
				pages,
			)
			.unwrap()
			.unwrap();
			value_json(&r)["data"]
				.as_array()
				.unwrap()
				.iter()
				.map(|m| m["name"].as_str().unwrap().to_string())
				.collect()
		};
		assert_eq!(names(&mut pages), ["Two", "One"]);

		// A record joins the view, silently.
		add_media(&db, 3, "Three", "john", 3);
		assert_eq!(
			names(&mut pages),
			["Two", "One"],
			"the second page came out of the first page's resolution"
		);

		// …and the ping that tells the client to re-ask is what makes this
		// socket resolve again.
		tx.send("media".into()).unwrap();
		assert_eq!(
			names(&mut pages),
			["Three", "Two", "One"],
			"a ping retires what this socket remembered"
		);
	}

	/// **The resolution's age is bounded with no ping at all.** A judgment
	/// written through lanli's own doors (the Inspector's
	/// `/lanli/correct`) lands in kurji's store but pings lanli's socket,
	/// never this one, so a settled mount could serve the old membership
	/// for the life of the connection. The clock is handed in — vreji's
	/// `safety::cached` idiom — so the bound is tested without a
	/// wall-clock wait.
	#[test]
	fn a_resolution_older_than_the_ttl_is_resolved_again() {
		let db = test_db();
		add_media(&db, 1, "One", "john", 1);
		add_media(&db, 2, "Two", "john", 2);
		let view = db.wlock().create_view(
			"john".into(),
			"everything".into(),
			Membership::default(),
			flat_layout(),
			Order::default(),
		);
		// No ping stream: this is the bound alone doing the work.
		let mut pages = ViewPages::default();
		let library = no_library();
		let ids = |pages: &mut ViewPages, now: u64| -> Vec<MediaId> {
			pages
				.page(&db, &library, "john", &view, &CursorQuery::default(), now)
				.unwrap()
				.0
		};
		assert_eq!(ids(&mut pages, 100), vec![2u64.into(), 1u64.into()]);

		// A record joins the view with nobody pinged.
		add_media(&db, 3, "Three", "john", 3);
		assert_eq!(
			ids(&mut pages, 100 + VIEW_TTL_SECS - 1),
			vec![2u64.into(), 1u64.into()],
			"inside the bound the resolution stands"
		);
		assert_eq!(
			ids(&mut pages, 100 + VIEW_TTL_SECS),
			vec![3u64.into(), 2u64.into(), 1u64.into()],
			"past it the page is resolved again"
		);
	}

	/// **The page's demand signal never queues behind the write lock for
	/// work that doesn't exist.** A warm page of a hundred records used to
	/// end in `db.write()` across ~200 stats and ~200 redb transactions,
	/// and std's `RwLock` is effectively write-preferring — so that one
	/// hold stalls every reader arriving behind it, for nothing.
	///
	/// Asserted by holding the global read guard against the door: a page
	/// whose derivables are all built has to answer *while a reader holds
	/// the lock*, which it can only do without taking the writer's side.
	/// The cold page above it is the control — the read pass does find
	/// work, and does escalate, when there is any.
	#[test]
	fn prewarm_never_holds_the_write_lock_for_built_versions() {
		crate::test_env::init();
		let db = test_db();
		// Ids far from every other test's: an artifact's filename is
		// `hash(id:version)` in one shared cache folder.
		let ids = [9_001u64, 9_002];
		for id in ids {
			let media = add_media(&db, id, "Photo", "john", id);
			edit_meta(&db, media, |m| m._type = "image/png".into());
		}
		let query = CursorQuery::default();

		// Cold: the read pass finds the ladder missing and escalates once.
		dispatch(home_page(&db, "john", &query), &db, "john")
			.unwrap()
			.unwrap();
		assert!(
			db.rlock().tasks_len() > 0,
			"a cold page still queues what isn't built"
		);

		// Built, for real: every reference the planner would queue now has
		// its file.
		let built: Vec<VersionReference> = ids
			.iter()
			.flat_map(|id| {
				[
					"type=image/webp&max=125_2",
					"type=image/webp&max=500_2",
					"type=image/webp&max=1000_2",
					"type=image/webp&max=2000_2",
				]
				.iter()
				.filter_map(|v| {
					match db
						.rlock()
						.version_path(((*id).into(), VersionString::from(*v)).into())
					{
						VersionPath::Queue(_ref) => Some(_ref),
						_ => None,
					}
				})
				.collect::<Vec<_>>()
			})
			.collect();
		assert!(!built.is_empty(), "there was something to build");
		for _ref in &built {
			let at = _ref.path_out();
			if let Some(dir) = at.parent() {
				std::fs::create_dir_all(dir).unwrap();
			}
			std::fs::write(at, b"artifact").unwrap();
		}

		// Warm: answered with a reader on the lock the whole time. The ask
		// is built before the guard is taken — resolving the home view
		// needs the writer's side.
		let warm = home_page(&db, "john", &CursorQuery::default());
		let elsewhere = db.clone();
		let (tx, rx) = std::sync::mpsc::channel();
		let held = db.rlock();
		let door = std::thread::spawn(move || {
			let answered = dispatch(warm, &elsewhere, "john");
			tx.send(()).ok();
			answered
		});
		let landed = rx.recv_timeout(std::time::Duration::from_secs(5));
		drop(held);
		let answered = door.join().unwrap();
		assert!(
			landed.is_ok(),
			"a page with nothing to build waited on the global write lock"
		);
		assert!(answered.unwrap().is_some(), "and it answered");
	}

	/// **The poster key is a policy rung, per kind** — a video's own
	/// cell of `ends.rs`'s `an_upload_queues_its_own_policy_rungs`.
	///
	/// The browse flow asks every record for a poster (`web/common/utils/
	/// media.js`'s `poster_q`): the plain `max=500_2` rung for an image, a
	/// waveform or a pdf page — and, for a **video**, that same rung's `ss=1`
	/// frame, because frame 0 of real-world video is routinely black and the
	/// attic's own thumb door asks `ss=1` at every rung (`attic.rs`'s
	/// `thumb_version`). The key the tile asks has to be one the record's own
	/// policy pre-warms: otherwise a video that just landed is *cold* for the
	/// very tile the drop door warmed the record for, and the client's key and
	/// the pre-warm table drift apart.
	#[test]
	fn a_videos_policy_prewarms_the_poster_key() {
		crate::test_env::init();
		let db = test_db();
		let id = add_media(&db, 9_101, "clip.mp4", "john", 1);
		edit_meta(&db, id, |m| {
			m._type = "video/mp4".into();
			m.probe = Some(Box::new(Probe {
				width: Some(1920),
				height: Some(1080),
				duration: Some(30.0),
				c_v: Some("h264".into()),
				c_a: Some("aac".into()),
				b_v: Some(1_500_000),
				b_a: Some(128_000),
				fps: Some(30.0),
				has_audio: true,
				kind: SourceKind::Video,
				..Default::default()
			}));
		});

		// The canonical key (`poster_q`'s video branch): the tile's rung,
		// with the poster frame's `ss=1`.
		let poster: VersionString = "max=500_2&ss=1&type=image/webp".into();
		assert!(
			db.rlock().wants(id, &poster),
			"the record's policy has to pre-warm the key a video's tiles ask"
		);
		// …and the thumb door's own small rung, the key a dense cell asks of a
		// video off the counter (`attic::thumb_version` at `THUMB_SMALL`) —
		// the same `ss=1` frame, one rung down.
		let cell =
			crate::attic::thumb_version(SourceKind::Video, Some(crate::attic::THUMB_SMALL))
				.expect("a video has a thumb");
		assert_eq!(cell, VersionString::from("type=image/webp&max=125_2&ss=1"));
		assert!(
			db.rlock().wants(id, &cell),
			"and the field's attic cells ask the thumb door at 125: the policy has \
			 to pre-warm that key too"
		);

		// And the door queues it. The mp4 default collapses to the original
		// (h264/aac inside the 2M/128k policy), so the three webp grabs are
		// the whole queue — the tile's rung, the stage poster's, and the
		// thumb door's own small one.
		prewarm_page(&db, &[id]);
		assert_eq!(
			db.rlock().tasks_len(),
			3,
			"a video's three still rungs, queued at the door"
		);
	}

	/// **An audio record pre-warms the default it will actually serve** — the
	/// audio cell of `ends.rs`'s `an_upload_queues_its_own_policy_rungs`,
	/// mirroring the video test above.
	///
	/// `db::DEFAULT_VERSION` gives a container a browser decodes `""` (the
	/// original) and a container no browser decodes the aac/mp4 version. The
	/// pre-warm names *that* default — read through `default_version_of`, the
	/// same longest-criteria rule, not restated in a second table — so a
	/// playable container builds nothing but the waveform the gallery's poster
	/// key asks, and only a container that will serve the aac version builds
	/// it, keeping a first listen off a cold build without transcoding every
	/// mp3 and flac for nothing.
	#[test]
	fn an_audios_policy_prewarms_its_waveform_and_version() {
		crate::test_env::init();
		let db = test_db();
		let version: VersionString = "type=audio/mp4&c_a=aac&b_a=256k".into();

		// A wav plays as itself: its policy never serves the aac version, so
		// that key is not protected and only the waveform is queued — 1.
		let wav = add_media(&db, 9_401, "song.wav", "john", 1);
		edit_meta(&db, wav, |m| {
			m._type = "audio/x-wav".into();
			m.probe = Some(Box::new(Probe {
				duration: Some(180.0),
				has_audio: true,
				kind: SourceKind::Audio,
				..Default::default()
			}));
		});
		assert!(
			!db.rlock().wants(wav, &version),
			"a playable container's policy never serves the aac version"
		);
		prewarm_page(&db, &[wav]);
		let after_wav = db.rlock().tasks_len();
		assert_eq!(
			after_wav, 1,
			"a playable container queues its waveform only"
		);

		// A container no browser decodes falls to the family default — the
		// aac/mp4 version — so *that* is what the door queues beside the
		// waveform: 2 more, and the key is policy.
		let midi = add_media(&db, 9_402, "song.mid", "john", 1);
		edit_meta(&db, midi, |m| {
			m._type = "audio/midi".into();
			m.probe = Some(Box::new(Probe {
				duration: Some(180.0),
				has_audio: true,
				kind: SourceKind::Audio,
				..Default::default()
			}));
		});
		assert!(
			db.rlock().wants(midi, &version),
			"a container whose default is the aac version protects that key"
		);
		prewarm_page(&db, &[midi]);
		assert_eq!(
			db.rlock().tasks_len() - after_wav,
			2,
			"…and it queues 2: the waveform and the version"
		);
	}

	/// **The thumb door's own rung is a policy rung too** — the *attic* twin of
	/// the tile test above, and the key the owner's field cells ask.
	///
	/// A picture the counter doesn't hold is a field cell whose picture *is*
	/// the thumb door, asked by content hash at `THUMB_SMALL`
	/// (`Field.svelte`'s attic wing; `attic.js`'s mirror of the constant lives
	/// in `attic.rs`), and the key it asks — `type=image/webp&max=125_2` — is
	/// the same planner key every other rung is. Until the policy named it,
	/// every one of those cells paid a cold derive the first time anything
	/// looked at the grid, and the rung it built was evictable besides: a key
	/// no record's policy names is the first thing the cache's LRU (and the
	/// per-media cap) may take. The key the door's cells ask has to be one the
	/// record's own policy pre-warms, or the next look rebuilds it forever.
	#[test]
	fn a_pictures_policy_prewarms_the_thumb_doors_small_rung() {
		crate::test_env::init();
		let db = test_db();
		let id = add_media(&db, 9_301, "kept.png", "john", 1);
		edit_meta(&db, id, |m| {
			m._type = "image/png".into();
			m.probe = Some(Box::new(Probe {
				width: Some(1920),
				height: Some(1080),
				kind: SourceKind::Raster,
				..Default::default()
			}));
		});

		// The door's own derivation, and the policy it has to meet: the
		// cell's ask is the rung `attic::thumb_version` answers with.
		let cell =
			crate::attic::thumb_version(SourceKind::Raster, Some(crate::attic::THUMB_SMALL))
				.expect("a raster has a thumb");
		assert_eq!(cell, VersionString::from("type=image/webp&max=125_2"));
		assert!(
			db.rlock().wants(id, &cell),
			"the record's policy has to pre-warm the key a field cell's thumb asks"
		);

		// And a page's own demand signal queues it for the ids about to be
		// shown — beside the record's other policy rungs. The 1920×1080 probe
		// keeps all four rungs genuine, distinct builds.
		dispatch(home_page(&db, "john", &CursorQuery::default()), &db, "john")
			.unwrap()
			.unwrap();
		assert_eq!(
			db.rlock().tasks_len(),
			4,
			"the image policy's four rungs — the thumb door's 125 among them — \
			 queued for the page"
		);
	}

	/// **The field's tile key is a policy rung too** — the image's own cell of
	/// `ends.rs`'s `an_upload_queues_its_own_policy_rungs`, mirroring the video
	/// test above.
	///
	/// Every picture's tile is `poster_q`'s plain `max=500_2`
	/// (`web/common/utils/media.js`'s `POSTER_Q`; `Field.svelte`'s cells and
	/// `Room.svelte` render `Media` with exactly that query, sized to
	/// the cell), and a page about to render pre-warms the rungs its records'
	/// policies name ([`prewarm_page`]). Until the image entry carried this rung,
	/// every tile was built on demand the first time it was looked at — one cold
	/// derive per cell, down the scroll — and the 1000/2000 rungs could only
	/// stand in while it landed. The key the tile asks has to be one the record's
	/// own policy pre-warms.
	#[test]
	fn an_images_policy_prewarms_the_field_tile_key() {
		crate::test_env::init();
		let db = test_db();
		let id = add_media(&db, 9_201, "photo.png", "john", 1);
		edit_meta(&db, id, |m| {
			m._type = "image/png".into();
			m.probe = Some(Box::new(Probe {
				width: Some(1920),
				height: Some(1080),
				kind: SourceKind::Raster,
				..Default::default()
			}));
		});

		// The canonical key (`poster_q`'s picture branch): the tile's rung.
		let tile: VersionString = "max=500_2&type=image/webp".into();
		assert!(
			db.rlock().wants(id, &tile),
			"the record's policy has to pre-warm the key a picture's tiles ask"
		);

		// And a page's own demand signal queues it for the ids about to be shown
		// — beside the record's other policy rungs (the 1920×1080 probe keeps all
		// four rungs genuine, distinct builds).
		dispatch(home_page(&db, "john", &CursorQuery::default()), &db, "john")
			.unwrap()
			.unwrap();
		assert_eq!(
			db.rlock().tasks_len(),
			4,
			"the image policy's four rungs — the tile's 500 and the thumb door's \
			 125 among them — queued for the page"
		);
	}

	/// The seam's gate, in miniature: one view — "wedding" (a meaning
	/// filter, faked absent here since B2's `/resolve` is a sibling seam)
	/// and "research" (a folder by reference) — answers the same members
	/// through the socket door dacru will render from and the REST door
	/// the web builder will render from. Both read `DB::resolve_view`
	/// (`resolve_membership` plus the fence, seam 3) through the exact
	/// same `View` record; this pins that they agree. The meaning half
	/// crosses in [`the_socket_and_the_rest_door_agree_on_a_meaning_view_too`]
	/// (the hardening plan's S4), which stands a librarian in at the ask
	/// instead of doing without one.
	#[tokio::test]
	async fn the_socket_and_the_rest_door_agree_on_one_views_definition() {
		use axum::{
			Json,
			extract::{Path, Query},
			response::IntoResponse,
		};

		use crate::db::{
			def::DBData,
			tree::{EntryKind, Stat, Tree},
		};

		let db = test_db();
		let hand = add_media(&db, 1, "By Hand", "john", 1);
		db.rlock().get(hand).unwrap().wlock().arrival =
			Some(Box::new(Arrival::dropped("b1")));
		// A real content hash, unlike `add_media`'s default meta, so the
		// tree can name it by blob and `by_hash` can find it back.
		let filed = db
			.wlock()
			.add(
				Media {
					id: 2u64.into(),
					name: "Filed Away".into(),
					meta: FileMeta::from(&vec![2u8]),
					..Default::default()
				},
				"john".into(),
			)
			.rlock()
			.id;
		let filed_hash = db.rlock().get(filed).unwrap().rlock().meta.b3().unwrap();
		{
			let mut db = db.wlock();
			let dir = db
				.tree_mut()
				.ensure_path(Tree::root(), ["hosts", "laptop", "research"], "john")
				.unwrap();
			db.tree_mut()
				.upsert(
					dir,
					"paper.pdf",
					Stat {
						kind: EntryKind::File,
						blob: Some(filed_hash),
						size: 1,
						mtime: 1,
						pool: None,
					},
					"john",
				)
				.unwrap();
		}

		// A REST create through the exact web-builder door — built off the
		// wire shape (`ViewCreate`'s fields are private, like `media_post`'s
		// own body structs), so this also pins the JSON the builder sends.
		let body: crate::views::ViewCreate = serde_json::from_value(json!({
			"name": "research",
			"membership": {"folders": ["hosts/laptop/research"]},
			"layout": {"shape": "flat", "name": "given"}
		}))
		.unwrap();
		let created = crate::views::views_post(
			State(db.clone()),
			Extension(auth::UserClaims {
				user: "john".into(),
				..Default::default()
			}),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let created: Value = {
			let bytes = axum::body::to_bytes(created.into_body(), usize::MAX)
				.await
				.unwrap();
			serde_json::from_slice(&bytes).unwrap()
		};
		let id: ViewId = created["id"].as_str().unwrap().parse().unwrap();

		// The REST door's own read: one view + its resolved count
		let rest_answer = crate::views::views_get(
			Path(id),
			State(db.clone()),
			Extension(auth::UserClaims {
				user: "john".into(),
				..Default::default()
			}),
			State(no_library()),
			Query(crate::views::ViewGetQuery::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let rest_answer: Value = {
			let bytes = axum::body::to_bytes(rest_answer.into_body(), usize::MAX)
				.await
				.unwrap();
			serde_json::from_slice(&bytes).unwrap()
		};
		assert_eq!(rest_answer["count"], json!(1));

		// The socket door's own read: the same view's members, paged
		let socket_answer =
			dispatch(msg(&format!("views/{}/paged", id.to_quint())), &db, "john")
				.unwrap()
				.unwrap();
		let socket_answer = value_json(&socket_answer);
		let socket_names: Vec<&str> = socket_answer["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["name"].as_str().unwrap())
			.collect();
		assert_eq!(
			socket_names,
			["Filed Away"],
			"the folder-by-reference view, from the socket door"
		);
		// One definition, both surfaces: the REST count and the socket
		// page agree on exactly who's in "research" — never "By Hand",
		// which the folder never held
		assert_eq!(
			socket_names.len(),
			rest_answer["count"].as_u64().unwrap() as usize
		);
		let _ = DBData::from(&*db.rlock()); // touches nothing; keeps the import honest
	}

	/// The seam's gate, the half the test above fakes absent: a
	/// **meaning** view — "wedding", a label nothing local can answer —
	/// crossing the socket door dacru renders from and the REST door the
	/// web builder renders from, on one definition, the way the folder
	/// view already does (the hardening plan's S4).
	///
	/// The librarian is stood in for at the ask itself
	/// ([`views::fake_lanli`], this thread only), which is the whole of
	/// the pretence: the filter's own floor, the asker's corpus, the
	/// fence and the page are all the real thing on both sides. What it
	/// pins is that a librarian's answer means the same membership
	/// whichever door asked — including the two ways it must *narrow*: a
	/// record lanli names that john doesn't own is nobody's to show him,
	/// and one it is only half sure of doesn't clear the floor.
	#[tokio::test]
	async fn the_socket_and_the_rest_door_agree_on_a_meaning_view_too() {
		use axum::{
			Json,
			extract::{Path, Query},
			response::IntoResponse,
		};

		use crate::db::views::{Detent, Scored};

		let db = test_db();
		let one = add_media(&db, 11, "Wedding One", "john", 1);
		let two = add_media(&db, 12, "Wedding Two", "john", 2);
		add_media(&db, 13, "Not The Wedding", "john", 3);
		let hers = add_media(&db, 14, "Someone Else's Wedding", "mallory", 4);
		let hazy = add_media(&db, 15, "Might Be The Wedding", "john", 5);

		// What the librarian says, and nothing else: two certain, one
		// barely (under the `certain` floor the view asks for), and one
		// that isn't john's to see at all.
		let asked = Filter::Label(Scored {
			name: "wedding".into(),
			min: Some(Detent::Certain),
		});
		let _lanli = views::fake_lanli(vec![(
			asked.clone(),
			[
				(one, 0.95f32),
				(two, 0.9f32),
				(hers, 0.99f32),
				(hazy, 0.5f32),
			]
			.into_iter()
			.collect(),
		)]);

		// Created through the exact web-builder door, off the wire shape —
		// the detent rides the filter's value, item 8's own spelling.
		let body: crate::views::ViewCreate = serde_json::from_value(json!({
			"name": "wedding",
			"membership": {
				"all_of": [{"type": "label", "value": {"name": "wedding", "min": "certain"}}]
			},
			"layout": {"shape": "flat", "name": "given"}
		}))
		.unwrap();
		let created = crate::views::views_post(
			State(db.clone()),
			Extension(auth::UserClaims {
				user: "john".into(),
				..Default::default()
			}),
			Json(body),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let created: Value = {
			let bytes = axum::body::to_bytes(created.into_body(), usize::MAX)
				.await
				.unwrap();
			serde_json::from_slice(&bytes).unwrap()
		};
		let id: ViewId = created["id"].as_str().unwrap().parse().unwrap();

		// The REST door: the resolved count and the members themselves
		let rest_answer = crate::views::views_get(
			Path(id),
			State(db.clone()),
			Extension(auth::UserClaims {
				user: "john".into(),
				..Default::default()
			}),
			State(no_library()),
			Query(crate::views::ViewGetQuery::default()),
		)
		.await
		.map(IntoResponse::into_response)
		.unwrap();
		let rest_answer: Value = {
			let bytes = axum::body::to_bytes(rest_answer.into_body(), usize::MAX)
				.await
				.unwrap();
			serde_json::from_slice(&bytes).unwrap()
		};
		let rest_members: Vec<String> = rest_answer["members"]
			.as_array()
			.unwrap()
			.iter()
			.map(|id| id.as_str().unwrap().to_string())
			.collect();
		assert_eq!(
			rest_members,
			[one.to_quint(), two.to_quint()],
			"the certain two, and only john's"
		);
		assert_eq!(rest_answer["count"], json!(2));

		// The socket door: the same view's members, paged
		let socket_answer =
			dispatch(msg(&format!("views/{}/paged", id.to_quint())), &db, "john")
				.unwrap()
				.unwrap();
		let socket_answer = value_json(&socket_answer);
		assert_eq!(
			socket_answer["complete"], true,
			"the librarian answered, so the page is whole"
		);
		let mut socket_members: Vec<String> = socket_answer["data"]
			.as_array()
			.unwrap()
			.iter()
			.map(|m| m["id"].as_str().unwrap().to_string())
			.collect();
		socket_members.sort();

		// One definition, both surfaces — never "Not The Wedding", never
		// "Might Be The Wedding", never Mallory's. Compared as sets: a
		// page is in the cut's order, a REST read in the membership's.
		let mut rest_sorted = rest_members.clone();
		rest_sorted.sort();
		assert_eq!(socket_members, rest_sorted);
		assert_eq!(
			socket_members.len(),
			rest_answer["count"].as_u64().unwrap() as usize
		);
	}
}
