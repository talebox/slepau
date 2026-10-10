//! The wire, interim (`docs/lanli.md`, "The wire — how lanli hears"): a
//! client socket on kurji's `/stream` reacting to resource pings, and a
//! periodic full sweep besides. The self-healing shape is chunk's claims
//! reconciler's: a burst of pings debounces into one pass, a failed pass
//! retries, and the periodic sweep catches anything a lagged subscription
//! dropped — correctness by construction, not by care.
//!
//! What a sweep reads, all through kurji's librarian door (its service
//! token, `lanli:read`): the facts feed (`/facts`, hash-keyed record meta
//! incl. probe + EXIF date) and the hosts tree (`/tree/…`, names,
//! ancestors, mtimes). What it never reads: a byte of content — the
//! `blob_bytes` column in the stats is the promise made countable.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use common::{
	knobs,
	socket::ResourceSender,
	utils::{LockRecover, LockedAtomic, get_secs},
	vreji::log_node,
};
use lazy_static::lazy_static;
use log::{info, warn};
use serde::Deserialize;
use smuni::rules;
use tokio::sync::{Notify, watch};

use crate::{
	db::{B3, DB, DirInfo, Facts, SweepStats, read_db, write_db},
	kurji_url,
	pass::{self, Nudges, PassEnv},
};

/// A burst of pings (or nudges) is one pass.
const DEBOUNCE: std::time::Duration = std::time::Duration::from_secs(2);
/// How long a failed pass waits — short enough that the boot race (lanli
/// can wake before media has bound) heals in one beat.
const RETRY: std::time::Duration = std::time::Duration::from_secs(5);
/// The watcher's first reconnect. kurji restarting under a self-update
/// is the common case and it is back in a second, so the first try is
/// quick.
const RECONNECT_MIN: std::time::Duration = std::time::Duration::from_secs(1);
/// …and the longest it waits. A door that has been gone a minute is not
/// coming back in five seconds, and the watcher only makes the sweep
/// *prompt* — the cadence covers every gap it leaves — so the wait
/// doubles up to here instead of knocking on the same beat forever.
const RECONNECT_MAX: std::time::Duration = std::time::Duration::from_secs(120);
/// Rows per page on the doors lanli reads.
const PAGE: usize = 5_000;
/// How many times one page is asked before the sweep gives up on it. A
/// page that stumbles costs a page: without this, a box flaky at dir
/// #4000 re-walked those 4000 dirs every [`RETRY`] seconds — thousands
/// of sequential GETs a round, a freshly minted token on every one.
const PAGE_TRIES: usize = 3;
/// The wait before asking the same page again, doubled per try (0.25s,
/// then 0.5s). Short on purpose: a half-walked tree is sitting in memory
/// while the sweep waits.
const PAGE_WAIT: std::time::Duration = std::time::Duration::from_millis(250);
/// The most pages one facts feed gets to answer with — 5M records at
/// [`PAGE`], orders past a household, and the memory a walk commits to
/// before it lands anything. A door that still says "more" here is a
/// door that never says it's done.
const FACTS_PAGES: usize = 1_000;
/// The same for the whole tree walk, every directory counted together: a
/// listing that lists its own ancestor is a cycle, and a cycle has no
/// last page. Generous — a 300k-file household walks a few thousand.
const TREE_PAGES: usize = 50_000;
/// How many named nudges wait for the next pass, paths and hashes each.
/// The nudge door is open to anyone with a socket (`socket.rs`), so the
/// queue is bounded like anything else a stranger fills — and it is
/// allowed to forget, because a nudge only reorders what a pass spends.
/// Nothing is lost by dropping one: the sweep re-derives everything, and
/// the queue only says what to reach for first.
const NUDGE_CAP: usize = 256;

lazy_static! {
	static ref NUDGE: Notify = Notify::new();
	/// What the nudge door named since the last pass — judged first.
	static ref NUDGED: std::sync::Mutex<NudgeQueue> =
		std::sync::Mutex::new(NudgeQueue::default());
}

/// A bounded queue of names, deduped, oldest forgotten first.
///
/// Dedup is the set's, not a scan's: a UI that reopens the same unjudged
/// view fifty times a minute costs fifty lookups, not fifty walks of
/// everything named so far.
///
/// Generic over what a name *is* because the two queues no longer agree:
/// a path is a string, and a hash is thirty-two bytes ([`B3`]).
struct Names<T> {
	/// Who is in — the dedup.
	seen: BTreeSet<T>,
	/// …and the order they arrived in, so the cap knows what's oldest.
	order: VecDeque<T>,
}

/// Empty, whatever the names are — `#[derive(Default)]` would ask `T`
/// for one, and a hash has no honest zero.
impl<T> Default for Names<T> {
	fn default() -> Self {
		Self {
			seen: BTreeSet::new(),
			order: VecDeque::new(),
		}
	}
}

impl<T: Ord + Clone> Names<T> {
	fn push(&mut self, name: T) {
		if !self.seen.insert(name.clone()) {
			return;
		}
		self.order.push_back(name);
		while self.order.len() > NUDGE_CAP {
			if let Some(forgotten) = self.order.pop_front() {
				self.seen.remove(&forgotten);
			}
		}
	}
}

/// The two queues the nudge door fills — paths for the judgment's queue,
/// hashes for the embedder.
#[derive(Default)]
struct NudgeQueue {
	paths: Names<String>,
	b3s: Names<B3>,
}

/// The queue, recovered from a poisoned lock the way the db's guards are
/// ([`crate::db::read_db`]): one panic near a nudge must not make every
/// later nudge panic too — least of all over a queue whose whole job is
/// to reorder work that would happen anyway.
fn nudged() -> std::sync::MutexGuard<'static, NudgeQueue> {
	NUDGED
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Judge sooner: a ping arrived, a human touched something, or a consumer
/// opened an unjudged view. Cheap, coalescing, sync — the socket's
/// fire-and-forget `nudge` door and the media watcher both land here.
pub fn nudge() { NUDGE.notify_one(); }

/// A named nudge: this tree path's dirs jump the judgment queue.
pub fn nudge_path(path: &str) {
	let path = path.trim_matches('/');
	// A name of nothing names nothing — the tree's root is every group,
	// and no queue can put "everything" first.
	if path.is_empty() {
		return;
	}
	nudged().paths.push(path.to_string());
	nudge();
}

/// A named nudge: this content embeds first.
///
/// The door is open to anyone with a socket, so what isn't a hash names
/// nothing and is dropped here — a nudge only ever reorders work that
/// would happen anyway, and there is nothing to report to a caller that
/// never waits for an answer.
pub fn nudge_b3(b3: &str) {
	let Ok(b3) = b3.parse() else { return };
	nudged().b3s.push(b3);
	nudge();
}

/// The paths a pass couldn't afford, back on the queue — and its twin
/// [`requeue_b3s`] for hashes. Together they are the other half of what
/// [`take_nudges`] promises: the queue empties into one pass, and a
/// budget that ran out before the names did puts the rest back.
///
/// Silent on purpose — a requeue must never [`nudge`]. A name nobody can
/// afford would otherwise wake the loop the instant the pass that
/// couldn't afford it ends, and the box would sweep every [`DEBOUNCE`]
/// for as long as the budget stayed short. The next sweep serves them:
/// the cadence's, or the next person's.
///
/// Requeued names count as the newest, not the oldest: a name that has
/// already waited a pass shouldn't be the first thing the cap forgets.
pub fn requeue_paths(paths: impl IntoIterator<Item = String>) {
	let mut queue = nudged();
	for path in paths {
		queue.paths.push(path);
	}
}

/// The hashes a pass couldn't afford, back on the queue — see
/// [`requeue_paths`].
pub fn requeue_b3s(b3s: impl IntoIterator<Item = B3>) {
	let mut queue = nudged();
	for b3 in b3s {
		queue.b3s.push(b3);
	}
}

/// The pass takes the whole queue; what it can't afford comes back
/// through [`requeue_paths`] and [`requeue_b3s`].
fn take_nudges() -> Nudges {
	let taken = std::mem::take(&mut *nudged());
	Nudges {
		paths: taken.paths.order.into_iter().collect(),
		b3s: taken.b3s.order.into_iter().collect(),
	}
}

/// The knob the cadence sits on.
const SWEEP_EVERY: &str = "librarian.sweep_every";

/// The periodic full sweep's cadence — the honest half of the loop (pings
/// make it prompt), asked **every tick**, so a keeper who slows the
/// librarian down is heard on the next one rather than at the next
/// restart.
fn period() -> std::time::Duration { every(knobs::secs(SWEEP_EVERY)) }

/// [`period`]'s rule over a number of seconds, so the zero case is pinned
/// without a test having to touch the process's environment.
///
/// Zero is the resting value of every count `common::knobs` hands out, and
/// each caller says what it means for them. For a cadence it can only mean
/// *however often the table says*: a sweep every no-seconds is a hot loop,
/// which is nobody's intent — so the table's own answer stands, and the
/// default still lives in `config/knobs.toml` and nowhere else.
fn every(secs: u64) -> std::time::Duration {
	let secs = if secs > 0 {
		secs
	} else {
		knobs::schema()
			.of(SWEEP_EVERY)
			.and_then(|k| k.default.as_u64())
			.unwrap_or(300)
	};
	std::time::Duration::from_secs(secs)
}

// ── what media answers, as lanli reads it ───────────────────────────────

#[derive(Deserialize, Default)]
#[serde(default)]
struct ProbeIn {
	kind: String,
	taken: Option<u64>,
	width: Option<u64>,
	height: Option<u64>,
	/// An audio file's own tags, when it has them.
	title: Option<String>,
	artist: Option<String>,
	album: Option<String>,
}

impl ProbeIn {
	/// The tags in one line — "Title — Artist · Album", whichever it has.
	fn tagged(&self) -> String {
		[&self.title, &self.artist, &self.album]
			.into_iter()
			.flatten()
			.map(|s| s.trim())
			.filter(|s| !s.is_empty())
			.enumerate()
			.fold(String::new(), |mut out, (i, s)| {
				if i == 1 {
					out.push_str(" — ");
				} else if i == 2 {
					out.push_str(" · ");
				}
				out.push_str(s);
				out
			})
	}
}

/// kurji's own verdict on when a picture was taken: the EXIF header, the
/// name, or what a person told it.
#[derive(Deserialize, Default)]
#[serde(default)]
struct TakenIn {
	ts: i64,
	confidence: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FactsRowIn {
	b3: String,
	id: String,
	name: String,
	#[serde(rename = "type")]
	mime: String,
	size: u64,
	created: u64,
	probe: Option<ProbeIn>,
	owners: BTreeSet<String>,
	taken: Option<TakenIn>,
	/// `curated` (missing means curated) or `kept`.
	tier: String,
	/// How it arrived: `{how: "drop"|"ingest", batch}` — kurji's stamp.
	arrival: Option<ArrivalIn>,
	/// The probe's 64-bit dHash (kurji's `FactsRow::phash`, ask #5) —
	/// pulled to the row's own top the same way media hands it over, so
	/// the near-dup rung never unwraps `probe` for the one field it reads
	/// (`smuni::clusters`, seam 8).
	phash: Option<u64>,
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
struct ArrivalIn {
	how: String,
	batch: String,
	/// The folder inside the drop, when a whole folder was dropped.
	path: String,
}

impl FactsRowIn {
	/// A taken date the rules may trust as the header's: the probe's, else
	/// kurji's row-level one when it came from EXIF or a person.
	fn taken(&self) -> Option<u64> {
		self.probe.as_ref().and_then(|p| p.taken).or_else(|| {
			self
				.taken
				.as_ref()
				.filter(|t| t.ts > 0 && matches!(t.confidence.as_str(), "exif" | "told"))
				.map(|t| t.ts as u64)
		})
	}

	/// …and whether that date is a **person's word** rather than a
	/// camera's. Both rungs ride the one `taken` field, so without this
	/// the wire flattened them into [`rules::DateSource::Exif`] and a
	/// date somebody typed came back out as one the box read off the
	/// bytes. Only the row's own rung can be told — the probe's is the
	/// file's, always.
	fn taken_is_told(&self) -> bool {
		self.probe.as_ref().and_then(|p| p.taken).is_none()
			&& self
				.taken
				.as_ref()
				.is_some_and(|t| t.ts > 0 && t.confidence == "told")
	}

	/// **Bytes are here, the path isn't yet** — kurji's own reading, spelled
	/// the same way (`slepau/kurji/src/db/mod.rs::Media::still_arriving`): an
	/// ingest sends its content first and its paths last, so between the two
	/// legs a record is bytes with no name and no place. kurji holds such a
	/// record out of every view, count and page (`docs/kurji.md`, "A record
	/// the box can't describe is not a member yet"); the shelves are views
	/// too, so the sweep must hold it out as well — filing it is what put a
	/// media id under `name`, where a person reads a filename.
	fn still_arriving(&self) -> bool {
		self.name.is_empty() && self.arrival.as_ref().is_some_and(|a| a.how == "ingest")
	}
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct FactsPageIn {
	rows: Vec<FactsRowIn>,
	more: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TreeRowIn {
	name: String,
	id: String,
	kind: String,
	mtime: u64,
	blake3: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct TreePageIn {
	entries: Vec<TreeRowIn>,
	more: bool,
}

/// One place a hash sits in the tree — the display candidate.
struct Spot {
	/// The whole path, the deterministic tiebreak: smallest wins.
	path: String,
	/// Which walked directory it sits in — an index into
	/// [`Walked::chains`], not a copy of the chain. 278k files live in a
	/// few thousand directories, and a `Vec<String>` of ancestors *per
	/// file* was most of what a sweep held at its peak (docs/ram.md, L-b).
	chain: u32,
	name: String,
	mtime: u64,
	entry: String,
}

/// What one tree walk found — see [`walk_tree`].
struct Walked {
	/// Hash → the one place it is shown from.
	spots: HashMap<B3, Spot>,
	/// Every walked directory's ancestor chain, in walk order; a spot
	/// names its own by index. A household's tree has thousands of these,
	/// never billions, so `u32` is the honest width.
	chains: Vec<Vec<String>>,
	/// Path → the walked directory, for grouping.
	dirs: BTreeMap<String, DirInfo>,
	/// Tree files seen — the stats' own column.
	files: u64,
	/// Hashes met only under a hidden corner.
	hidden: HashSet<B3>,
}

impl Walked {
	/// The ancestor chain a spot sits in — what [`derive_row`] hands the
	/// floor rules.
	fn dirs_of(&self, spot: &Spot) -> &[String] { &self.chains[spot.chain as usize] }
}

/// Why a page didn't answer — and whether asking again could help.
///
/// The asymmetry is the one the semantic pass spends by: a 4xx is the
/// door saying *this ask* is wrong (the token, the path, the query), and
/// repeating it unchanged is the definition of a stall; a 5xx, a timeout
/// or a dropped connection is the door saying it is unwell, which heals.
/// A 429 and a 408 wear a 4xx's number and mean "later" — they wait with
/// the 5xxes.
enum PageErr {
	/// This ask is wrong; asking again buys nothing.
	Wrong(String),
	/// The door is unwell or absent; the same ask is worth repeating.
	Again(String),
}

impl PageErr {
	fn why(self) -> String {
		match self {
			Self::Wrong(why) | Self::Again(why) => why,
		}
	}
}

async fn get_json<T: serde::de::DeserializeOwned>(
	client: &reqwest::Client,
	url: &str,
	query: &[(&str, String)],
) -> Result<T, PageErr> {
	let res = client
		.get(url)
		.query(query)
		.header(
			reqwest::header::AUTHORIZATION,
			format!("Bearer {}", auth::service::mint("lanli")),
		)
		// Services take their client ip from this header when the chain is
		// local (`common::client_ip`); a service speaking for itself says so.
		.header("x-real-ip", "127.0.0.1")
		.send()
		.await
		.map_err(|err| PageErr::Again(err.to_string()))?;
	let status = res.status();
	if !status.is_success() {
		let why = format!("{url}: {status}");
		let mine = status.is_client_error()
			&& status != reqwest::StatusCode::TOO_MANY_REQUESTS
			&& status != reqwest::StatusCode::REQUEST_TIMEOUT;
		return Err(match mine {
			true => PageErr::Wrong(why),
			false => PageErr::Again(why),
		});
	}
	// A body that won't parse is the door's trouble, not the ask's — an
	// answer cut off mid-stream reads exactly like this, and that is the
	// case another ask fixes.
	res
		.json()
		.await
		.map_err(|err| PageErr::Again(err.to_string()))
}

/// One page, asked again when the door is the one at fault: a stumble
/// costs a page and a quarter-second, never the walk behind it.
///
/// Nothing partial is ever kept — half a facts feed diffs in as the
/// other half deleted — so when the tries run out the sweep still gives
/// up whole, and the cadence brings it back. What the retry buys is that
/// the giving up is rare: one bad page out of thousands used to cost
/// every page before it, over and over.
async fn get_page<T: serde::de::DeserializeOwned>(
	client: &reqwest::Client,
	url: &str,
	query: &[(&str, String)],
) -> Result<T, String> {
	let mut wait = PAGE_WAIT;
	for _ in 1..PAGE_TRIES {
		match get_json(client, url, query).await {
			Ok(page) => return Ok(page),
			Err(PageErr::Wrong(why)) => return Err(why),
			Err(PageErr::Again(why)) => {
				info!("{why}; asking again in {}ms.", wait.as_millis());
				tokio::time::sleep(wait).await;
				wait *= 2;
			},
		}
	}
	get_json(client, url, query).await.map_err(PageErr::why)
}

/// Every record's facts, paged by hash.
///
/// The feed is keyed by hash and resumes *past* the cursor, so each page
/// ends on a strictly larger one. A door that says "more" and hands back
/// the cursor it was given is asking for the same page forever — a loop
/// with a walk of every dir behind it. So the cursor must move, and a
/// cursor that doesn't is an error somebody can read.
async fn facts_pages(
	client: &reqwest::Client,
	base: &str,
	mut page_landed: impl FnMut(Vec<FactsRowIn>),
) -> Result<(), String> {
	let url = format!("{base}/facts");
	let mut after = String::new();
	for _ in 0..FACTS_PAGES {
		let page: FactsPageIn = get_page(client, &url, &[
			("after", after.clone()),
			("limit", PAGE.to_string()),
		])
		.await?;
		let next = page.rows.last().map(|r| r.b3.clone()).unwrap_or_default();
		let more = page.more && !page.rows.is_empty();
		page_landed(page.rows);
		if !more {
			return Ok(());
		}
		if next <= after {
			return Err(format!("{url}: the pages stopped moving at '{after}'"));
		}
		after = next;
	}
	Err(format!(
		"{url}: over {FACTS_PAGES} pages and still more to come"
	))
}

/// The whole feed in one `Vec` — the shape the sweep used to work in, and
/// the one the paging tests still assert against. The sweep itself never
/// holds it: it derives a page at a time ([`derive_pages`]).
#[cfg(test)]
async fn fetch_facts(
	client: &reqwest::Client,
	base: &str,
) -> Result<Vec<FactsRowIn>, String> {
	let mut rows = Vec::new();
	facts_pages(client, base, |page| rows.extend(page)).await?;
	Ok(rows)
}

/// Walks the whole tree, keeping one deterministic [`Spot`] per hash
/// (smallest path wins — "lanli picks one for display and heals it on the
/// next ping"), and one [`DirInfo`] per directory — the grouping's raw
/// material: hashed children, subdir and file counts. Never a byte of
/// content. Returns the spots, the dirs, how many files it saw, and the
/// hashes it met only under hidden paths.
///
/// `hosts/<host>/.receipts/` is machine matter — the ingest's audit
/// trail, converged (anchor §seam census) — auditable through the mount,
/// never the librarian's to file. The walk keeps that subtree out of
/// every listing and view, but still notes its hashes so [`derive`] can
/// tell "lives only in the receipts corner" apart from "has no tree spot
/// at all" (an app upload — that one is organized). Only that exact
/// corner: a user who ingests a dot-named folder of their own wants it
/// filed like anything else.
async fn walk_tree(client: &reqwest::Client, base: &str) -> Result<Walked, String> {
	let mut spots: HashMap<B3, Spot> = HashMap::new();
	let mut chains: Vec<Vec<String>> = Vec::new();
	let mut dirs: BTreeMap<String, DirInfo> = BTreeMap::new();
	let mut files = 0u64;
	let mut hidden: HashSet<B3> = HashSet::new();
	// Tree rows whose `blake3` wasn't one — a broken door, named once.
	let mut unreadable = 0u64;
	let mut stack: Vec<(String, Vec<String>, bool)> =
		vec![("root".into(), Vec::new(), false)];
	// One budget for the whole walk, every dir counted together: the tree
	// is a door lanli doesn't own, and a listing that hands back an
	// ancestor is a cycle — pages with no last page, dirs with no bottom.
	let mut pages = 0usize;
	while let Some((id, chain, dark)) = stack.pop() {
		let dir_path = chain.join("/");
		// One entry per walked directory, shared by every file in it
		let chain_idx = chains.len() as u32;
		chains.push(chain.clone());
		let mut info = DirInfo::default();
		let mut after = String::new();
		let url = format!("{base}/tree/{id}/list");
		loop {
			pages += 1;
			if pages > TREE_PAGES {
				return Err(format!(
					"{base}/tree: over {TREE_PAGES} pages — that isn't a household's tree"
				));
			}
			let page: TreePageIn = get_page(client, &url, &[
				("after", after.clone()),
				("limit", PAGE.to_string()),
			])
			.await?;
			for row in &page.entries {
				let dark =
					dark || (row.name == ".receipts" && chain.len() == 2 && chain[0] == "hosts");
				match row.kind.as_str() {
					"dir" => {
						let mut chain = chain.clone();
						chain.push(row.name.clone());
						stack.push((row.id.clone(), chain, dark));
						if dark {
							continue;
						}
						info.subdirs += 1;
					},
					"file" => {
						// The hash is parsed here and nowhere else: kurji's doors
						// spell it in hex, the datasets hold the thirty-two bytes,
						// and a row whose hash is neither could never be looked up
						// again anyway. Counted rather than dropped in silence.
						let b3 = row.blake3.as_deref().map(str::parse::<B3>);
						if matches!(b3, Some(Err(_))) {
							unreadable += 1;
						}
						let b3 = b3.and_then(Result::ok);
						if dark {
							if let Some(b3) = b3 {
								hidden.insert(b3);
							}
							continue;
						}
						files += 1;
						info.total_files += 1;
						let Some(b3) = b3 else { continue };
						info.files.insert(b3);
						let path = format!("{dir_path}/{}", row.name);
						let better = spots.get(&b3).is_none_or(|spot| path < spot.path);
						if better {
							spots.insert(b3, Spot {
								path,
								chain: chain_idx,
								name: row.name.clone(),
								mtime: row.mtime,
								entry: row.id.clone(),
							});
						}
					},
					_ => {},
				}
			}
			let next = page
				.entries
				.last()
				.map(|r| r.name.clone())
				.unwrap_or_default();
			if !page.more || next.is_empty() {
				break;
			}
			// Sorted by name, resumed past the last one — same rule as the
			// facts feed ([`fetch_facts`]): the cursor moves or the walk
			// stops with something a person can read.
			if next <= after {
				return Err(format!("{url}: the pages stopped moving at '{after}'"));
			}
			after = next;
		}
		if dark {
			continue;
		}
		dirs.insert(dir_path, info);
	}
	if unreadable > 0 {
		warn!("{unreadable} files came back without a readable content hash; skipped.");
	}
	Ok(Walked {
		spots,
		chains,
		dirs,
		files,
		hidden,
	})
}

/// The deterministic join: kurji's rows × the tree's spots → facts, one
/// per hash. Pure, so regeneration is idempotent by construction. Content
/// media holds no record for is skipped — no owner could see it anyway.
/// Content living *only* under hidden paths (receipts, machine matter) is
/// skipped too: auditable through the mount, never filed into a view.
fn derive_row(b3: B3, row: &FactsRowIn, walked: &Walked) -> Option<Facts> {
	{
		let spot = walked.spots.get(&b3);
		if spot.is_none() && walked.hidden.contains(&b3) {
			return None;
		}
		// A record the box can't describe is not a member yet
		// ([`FactsRowIn::still_arriving`]): an ingest's blobs leg lands the
		// bytes and its tree leg names them, so in between the row is
		// crossing — kurji holds it out of every view and count, and a shelf
		// is a view too.
		if row.still_arriving() {
			return None;
		}
		let dirs: &[String] = spot.map(|s| walked.dirs_of(s)).unwrap_or(&[]);
		let name = spot
			.map(|s| s.name.clone())
			.filter(|n| !n.is_empty())
			.or_else(|| Some(row.name.clone()).filter(|n| !n.is_empty()))
			.unwrap_or_else(|| row.id.clone());
		// The tree's own report, or nothing: a web drop, a phone upload, a
		// tavla attachment has no spot and therefore no mtime — `created`
		// is when kurji's *record* was made, which is "now" for every one
		// of them. Lending it out as an mtime would tell `pass::settled`
		// the bytes are newborn and hold every drop for `SETTLE_SECS`
		// before a single look — verbatim the failure `docs/kurji.md`'s
		// churn discipline says the gate avoids. A fact with no mtime is
		// honestly `0`, and `0` is never gated.
		let mtime = spot.map(|s| s.mtime).unwrap_or(0);
		let verdict = rules::judge(&rules::Input {
			name: &name,
			dirs,
			mime: &row.mime,
			probe_kind: row.probe.as_ref().map(|p| p.kind.as_str()),
			taken: row.taken(),
			taken_told: row.taken_is_told(),
			// Dating is the one place `created` still stands in: EXIF and
			// the name go first, and a drop with neither is better dated
			// the day it arrived than at the epoch (`rules::judge`'s
			// precedence, and `DateSource::Mtime` says it was the fallback).
			mtime_secs: if mtime > 0 {
				mtime / 1_000_000_000
			} else {
				row.created
			},
		});
		Some(Facts {
			kind: verdict.kind.into(),
			date: verdict.date_secs,
			source: verdict.date_source,
			labels: verdict.labels,
			name,
			entry: spot.map(|s| s.entry.clone()).unwrap_or_default(),
			media: row.id.clone(),
			size: row.size,
			mtime,
			owners: row.owners.clone(),
			rules: verdict.rules,
			created: row.created,
			kept: row.tier == "kept",
			arrived: row
				.arrival
				.as_ref()
				.map(|a| a.how.clone())
				.unwrap_or_default(),
			drop: row
				.arrival
				.as_ref()
				.filter(|a| a.how == "drop")
				.map(|a| a.batch.clone())
				.unwrap_or_default(),
			drop_path: row
				.arrival
				.as_ref()
				.filter(|a| a.how == "drop")
				.map(|a| a.path.clone())
				.unwrap_or_default(),
			ingest: row
				.arrival
				.as_ref()
				.filter(|a| a.how == "ingest")
				.map(|a| a.batch.clone())
				.unwrap_or_default(),
			phash: row.phash,
			pixels: row
				.probe
				.as_ref()
				.and_then(|p| Some(p.width? * p.height?))
				.unwrap_or(0),
			tagged: row.probe.as_ref().map(ProbeIn::tagged).unwrap_or_default(),
			..Default::default()
		})
	}
}

/// [`derive_row`] over a whole feed at once — the shape the join is
/// proved deterministic in, and the one the fixtures use. The sweep
/// itself never builds this map: it derives a page at a time and keeps
/// only what changed ([`derive_pages`]).
#[cfg(test)]
fn derive(rows: &[FactsRowIn], walked: &Walked) -> BTreeMap<B3, Facts> {
	rows
		.iter()
		.filter_map(|row| {
			let b3 = row.b3.parse::<B3>().ok()?;
			Some((b3, derive_row(b3, row, walked)?))
		})
		.collect()
}

/// The facts feed, derived and diffed **at the door**: one page of rows
/// in memory at a time, and out of it only the rows the live table
/// disagrees with, plus one hash per record the feed named at all.
///
/// This is L2 (docs/ram.md). The sweep used to hold four corpus-sized
/// structures at once — every feed row, every spot, a whole replacement
/// `facts` map, and the live one — about 1.3 GB at 274k records, most of
/// which glibc then kept. What it holds now is a page, the changed rows,
/// and a `BTreeSet<B3>` (9 MB at 274k): a sweep that finds nothing new
/// allocates the seen set and little else.
///
/// The read guard is taken **per page**, not per row and not for the
/// walk: a row's look is filled from the cache before the comparison —
/// the live row carries looks a fresh derivation lacks, and comparing
/// without them would call every row changed — and both reads want the
/// same guard. Nothing writes through it, so no door waits on the sweep
/// until it lands ([`DB::land_sweep`]).
async fn derive_pages(
	client: &reqwest::Client,
	base: &str,
	db: &LockedAtomic<DB>,
	walked: &Walked,
) -> Result<(BTreeMap<B3, Facts>, BTreeSet<B3>), String> {
	let mut changed: BTreeMap<B3, Facts> = BTreeMap::new();
	let mut seen: BTreeSet<B3> = BTreeSet::new();
	let mut unreadable = 0u64;
	facts_pages(client, base, |rows| {
		let db = read_db(db);
		for row in &rows {
			// The facts feed's own edge — same rule as the tree walk's
			let Ok(b3) = row.b3.parse::<B3>() else {
				unreadable += 1;
				continue;
			};
			let Some(mut facts) = derive_row(b3, row, walked) else {
				continue;
			};
			db.fill_look(&b3, &mut facts);
			seen.insert(b3);
			if db.get(&b3) != Some(&facts) {
				changed.insert(b3, facts);
			}
		}
	})
	.await?;
	if unreadable > 0 {
		warn!("{unreadable} records came back without a readable content hash; skipped.");
	}
	Ok((changed, seen))
}

/// One full pass: walk the tree, derive the feed against it page by
/// page, land what moved, reindex.
async fn sweep_once(
	client: &reqwest::Client,
	base: &str,
	db: &LockedAtomic<DB>,
	env: &PassEnv,
) -> Result<(SweepStats, u64, bool), String> {
	let start = std::time::Instant::now();
	// The tree first, then the feed: the feed's rows are derived against
	// the walk as each page lands, so nothing here ever holds the whole
	// feed or a whole replacement `facts` map (docs/ram.md, L2).
	let walked = walk_tree(client, base).await?;
	let files = walked.files;
	let (new, seen) = derive_pages(client, base, db, &walked).await?;
	// Only the listings land; nothing below reads the walk itself. Letting
	// the spots and the interned chains go here keeps them out of the
	// sweep's peak, which is the write guard just below.
	let Walked { dirs, .. } = walked;
	// One write lands the whole sweep ([`DB::land_sweep`]): the changed
	// rows' looks refilled from the cache, the rows and the dirs landed
	// together, one index rebuild, one regrouping. It used to be three
	// calls under this same guard, and the middle one derived every group
	// against the *previous* sweep's dirs before throwing them away — a
	// second walk of every member, paid for by every reader on the box.
	//
	// Every door reads through this guard, so what it holds is measured
	// rather than assumed: `lock_ms` is the sweep's own account of how
	// long the box was busy landing it.
	let (changed, lock_ms) = {
		let mut db = write_db(db);
		let held = std::time::Instant::now();
		let changed = db.land_sweep(new, seen, dirs);
		(changed, held.elapsed().as_millis() as u64)
	};
	// The sweep's peak — the walk, the changed rows, the seen set — has
	// just gone, and glibc keeps what a peak asked for unless it is told
	// otherwise. After the write guard drops, never inside it
	// (docs/ram.md, A2; the contract's one extra `trim` site).
	common::alloc::trim();
	// The free rungs belong to the derivation, not to the budgeted pass
	// behind it: the shelves a person reads the moment this sweep is
	// accounted for are this sweep's own folds (`pass::derive_free`) — run
	// off the async runtime, because the embedder and the ladder are plain
	// CPU for as long as a big corpus takes, and a worker that runs them
	// inline holds the I/O driver: every door on the box goes deaf until
	// the folds land.
	let (vectored, folded) = {
		let (env, db, settled) = (env.clone(), db.clone(), changed == 0);
		let derived =
			tokio::task::spawn_blocking(move || pass::derive_free(&env, &db, settled)).await;
		match derived {
			Ok(derived) => derived,
			Err(err) => {
				warn!("The free rungs didn't finish ({err}); the next sweep re-derives them.");
				(0, false)
			},
		}
	};
	let stats = SweepStats {
		files,
		uniques: read_db(db).facts_len() as u64,
		changed,
		// No code path here fetches content; stated, not measured. Tier 3's
		// size-capped byte lease lives in the semantic pass and is counted
		// there (`PassStats::blob_bytes`) — the deterministic sweep judges
		// from facts alone, forever.
		blob_bytes: 0,
		ms: start.elapsed().as_millis() as u64,
		lock_ms,
		when: get_secs(),
	};
	write_db(db).last_sweep = Some(stats);
	Ok((stats, vectored, folded))
}

/// What the sweep remembers about the store between ticks — where it stood
/// when lanli last read it, and, when the boot found no door at all, when
/// that door was last knocked on ([`refresh`]).
#[derive(Default)]
struct Reading {
	/// The store's op-log end, as last read. `None` until something has read
	/// it: every write is invisible until then.
	seen: Option<u64>,
	/// When the missing door was last knocked on — `None` while the store is
	/// here, which is every tick but a boot race's first few.
	knocked: Option<std::time::Instant>,
}

/// What one tick's look at the store did — [`refresh`]'s answer, one arm per
/// sentence the loop says about it.
enum Moved {
	/// Nothing to do: no door to ask, or a seq that hasn't moved.
	Nothing,
	/// The store moved under lanli: the whole state was pulled from the door
	/// and the in-memory DB rebased onto it.
	Reloaded,
	/// A box that booted with no store found one, and took it whole.
	Adopted,
}

/// **Has the store moved since lanli last read it?** `Moved::Nothing` is
/// nothing to do: a `Local` handle (the store is right here, and its writes
/// already landed in this DB) or a seq that hasn't moved. `Reloaded` means
/// the whole state was pulled from the door and the in-memory DB rebased onto
/// it, exactly as a union's own rebase does. `Adopted` is a box that booted
/// with no store at all finding one — see [`reboot`].
///
/// The door calls block (`reqwest::blocking`), which stage 1 accepts for
/// every write lanli makes: they are loopback asks to the sibling service
/// on this box, and nothing else is waiting on this task while it asks.
fn refresh(
	db: &LockedAtomic<DB>,
	reading: &mut Reading,
	base: &str,
) -> Result<Moved, String> {
	// Two bindings, on purpose: the read guard is dropped at the end of the
	// first statement, so nothing below takes the write lock while holding it.
	let spine = db.rlock().spine();
	let Some(spine) = spine else {
		return Ok(reboot(db, reading, base));
	};
	// The door is here: whatever a boot race left behind is behind us.
	reading.knocked = None;
	let Some(door) = spine.remote() else {
		return Ok(Moved::Nothing);
	};
	let seq = door.seq()?;
	if reading.seen == Some(seq) {
		return Ok(Moved::Nothing);
	}
	let data = door.state()?;
	reading.seen = Some(seq);
	db.wlock().rebase_from(data);
	Ok(Moved::Reloaded)
}

/// **[`refresh`]'s missing-handle half.** `db::spine::boot` answers a
/// *spineless* `DB::default()` whenever the door didn't answer at boot — and
/// in the one binary kurji and lanli wake in the same pid, so lanli's boot
/// regularly runs before kurji's listener is bound. Nothing else ever tried
/// again: such a box stayed spineless for ever, every commit a no-op and the
/// store never refilled by the loop, however long the door stood there
/// afterwards. So the boot is tried again here, on the sweep's own beat.
///
/// **One knock per [`RETRY`], and one line with it**: a tick is a nudge as
/// often as it is the cadence, and a door still not there must not cost a
/// boot (and its own two error lines) per person who touches the box.
///
/// A store that answers is taken **whole** — the same load a boot lands, with
/// `seen` set to where its log ends, so the next tick's seq ask has nothing
/// to pull. The door round trip is outside every guard, so a slow or absent
/// door never holds the box's locks while it fails.
fn reboot(db: &LockedAtomic<DB>, reading: &mut Reading, base: &str) -> Moved {
	let now = std::time::Instant::now();
	if reading
		.knocked
		.is_some_and(|at| now.duration_since(at) < RETRY)
	{
		return Moved::Nothing;
	}
	reading.knocked = Some(now);
	let fresh = crate::db::spine::boot_from(base);
	let Some(spine) = fresh.spine() else {
		return Moved::Nothing;
	};
	reading.seen = Some(spine.oplog_end());
	// Which models are in force is **this process's** knowledge, not the
	// store's, so it rides over the swap — the same set a reload keeps
	// (`DB::rebase_from`), and for the same reason: the guard that decides
	// whose row is an answer must not be deafened by taking a store.
	let in_force = db.rlock().in_force.clone();
	let mut db = db.wlock();
	*db = fresh;
	db.set_in_force(in_force);
	Moved::Adopted
}

/// The reconciler: wake on [`nudge`], debounce, sweep; open with a boot
/// sweep; keep a periodic one going regardless.
pub async fn sweep_service(
	db: LockedAtomic<DB>,
	resource_tx: ResourceSender,
	mut shutdown_rx: watch::Receiver<()>,
) {
	let Some(base) = kurji_url() else {
		warn!(
			"No KURJI_URL/KURJI_SOCKET; there are no facts to read, so nothing gets judged."
		);
		return;
	};

	// Patient, not infinite: a household model answers one request at a
	// time, so a call queued behind a person's own question can take
	// minutes — and one that never answers must not hold the next sweep,
	// the told facts or a shutdown hostage. A timeout is a transport
	// error: nothing cached, asked again next sweep.
	let client = reqwest::Client::builder()
		.connect_timeout(std::time::Duration::from_secs(pass::CONNECT_SECS))
		.timeout(std::time::Duration::from_secs(pass::REQUEST_SECS))
		.build()
		.expect("a plain http client builds");
	// When the next pass is due; the boot sweep is immediate.
	let mut due = Some(tokio::time::Instant::now());
	// Failures repeat on the retry cadence; say so once, not once per try.
	let mut failing = false;
	// Where the store stood when lanli last read it, and whether a missing
	// door has been knocked on since. The boot load asked the same question
	// ([`crate::db::spine::load`]) — `Local` here is a plain read, `Remote` one
	// cheap door call — and every tick below compares.
	let mut reading = Reading {
		seen: db.rlock().spine().map(|spine| spine.oplog_end()),
		knocked: None,
	};
	// The door being down repeats on every tick; say so once, not once per
	// tick.
	let mut door_down = false;

	loop {
		let deadline = due.unwrap_or_else(|| {
			tokio::time::Instant::now() + std::time::Duration::from_secs(3600)
		});
		tokio::select! {
			_ = shutdown_rx.changed() => break,
			_ = NUDGE.notified() => {
				let prompt = tokio::time::Instant::now() + DEBOUNCE;
				due = Some(due.map_or(prompt, |d| d.min(prompt)));
			},
			_ = tokio::time::sleep_until(deadline), if due.is_some() => {
				// **The store may have moved under this process**
				// (`docs/lanli_plan.md` §5.1): facts a peer unioned into kurji,
				// or a row another writer landed, reach a running lanli here
				// and nowhere else. One cheap ask per tick — the store's
				// op-log seq, `GET /librarian/seq` — and the whole state is
				// pulled only when that number moved. A `Local` handle asks
				// nothing: the store is right there, and its writes already
				// landed in this DB.
				match refresh(&db, &mut reading, &base) {
					Ok(Moved::Reloaded) => {
						info!("The store moved under lanli; reloaded its state.")
					},
					Ok(Moved::Adopted) => info!(
						"The store answered at last; lanli's state is loaded from it."
					),
					Ok(Moved::Nothing) => door_down = false,
					Err(why) => {
						if !door_down {
							warn!(
								"Couldn't ask the store where it stands ({why}); \
								 carrying on."
							);
							door_down = true;
						}
					},
				}
				// A round runs *inside* this arm, so nothing below is watching
				// the shutdown any more — and a call to a busy household model
				// is allowed 300s (`pass::REQUEST_SECS`) to answer. The lane
				// gives a service 5s to go before SIGKILL, so a plain `.await`
				// here is exactly the hostage the client's comment above swears
				// off: TERM arrives, `Slepau::run` joins this task, and the
				// process is killed mid-seal with `finish()` never run. Race
				// both long awaits instead. Nothing earned is lost by losing
				// the race: every judgment is `remember`ed into the db as it
				// lands, and the in-flight call was already a transport
				// failure's worth of work — asked again next boot.

				// Tiers 2–3's settings, asked fresh every sweep: a keeper who
				// points the big model somewhere else from a phone is heard on
				// the next one, with nothing to restart. The sweep reads them
				// too, for the free rungs it derives with the facts.
				//
				// **And the same sweep lays down which models are in force**
				// (`db::InForce`): one resolution per sweep, where the loop
				// already resolves them, so a cache read never has to ask the
				// knobs — and a model the keeper swapped is what makes an
				// answer written by the old one stop counting.
				write_db(&db).set_in_force(crate::db::InForce::of_env());
				let pass_env = PassEnv::from_env();
				let swept = tokio::select! {
					_ = shutdown_rx.changed() => break,
					r = sweep_once(&client, &base, &db, &pass_env) => r,
				};
				match swept {
					Ok((stats, _vectored, folded)) => {
						if stats.changed > 0 || folded {
							// Facets moved — open views re-request off this
							resource_tx.send("facets".into()).ok();
						}
						if stats.changed > 0 {
							info!(
								"Swept {} files: {} judged contents, {} changed, 0 bytes fetched.",
								stats.files, stats.uniques, stats.changed
							);
							// The sweep's account for the honesty widget:
							// files seen, uniques, changed, blob bytes, ms
							log_node("lanli_sweep", [
								stats.files,
								stats.uniques,
								stats.changed,
								stats.blob_bytes,
								stats.ms,
							]);
						}
						// The semantic pass — evidence and judgment, budgeted,
						// nudged dirs and hashes first. Idles without
						// upstreams; the free cluster rung and the
						// deterministic floor stand regardless.
						let nudges = take_nudges();
						let token = auth::service::mint("lanli");
						let (p, moved) = tokio::select! {
							_ = shutdown_rx.changed() => break,
							r = pass::pass_once(&pass_env, &token, &client, &db, &nudges) => r,
						};
						// Nothing to write down here: the pass's judgments, leases
						// and box-local tables all ride the spine, which commits
						// each of them before the call that took it returns
						if moved {
							resource_tx.send("facets".into()).ok();
						}
						if p.judge_calls + p.judge_hits + p.judge_refusals > 0 {
							// The judgment's meter — the landlord clause,
							// watched: calls, cache hits, refusals, budget
							log_node("lanli_judge", [
								p.judge_calls,
								p.judge_hits,
								p.judge_refusals,
								p.judge_budget,
								0,
							]);
						}
						if p.look_calls + p.look_hits + p.look_refusals > 0 {
							// The look's meter: photos shown, cache hits,
							// refusals, budget
							log_node("lanli_look", [
								p.look_calls,
								p.look_hits,
								p.look_refusals,
								p.look_budget,
								0,
							]);
						}
						if p.hear_calls + p.hear_hits + p.hear_refusals > 0 {
							// The listen's meter: excerpts sent, cache hits,
							// refusals, budget
							log_node("lanli_hear", [
								p.hear_calls,
								p.hear_hits,
								p.hear_refusals,
								p.hear_budget,
								0,
							]);
						}
						if p.embedded + p.embed_skipped > 0 {
							// embedded, skipped (too big), lease bytes, groups
							log_node("lanli_tier3", [
								p.embedded,
								p.embed_skipped,
								p.blob_bytes,
								p.clusters,
								p.ms,
							]);
						}
						failing = false;
						due = Some(tokio::time::Instant::now() + period());
					},
					Err(err) => {
						if !failing {
							warn!(
								"Couldn't read kurji's facts ({err}); retrying every {}s.",
								RETRY.as_secs()
							);
							failing = true;
						}
						due = Some(tokio::time::Instant::now() + RETRY);
					},
				}
			}
		}
	}
}

/// The prompt half: a client socket on kurji's `/stream` (the service
/// token opens it — kurji's `librarian::stream_auth`). Any resource ping
/// is a nudge; the sweep decides what actually moved. Reconnects forever;
/// the periodic sweep covers the gaps.
pub async fn watch_service(mut shutdown_rx: watch::Receiver<()>) {
	use futures_util::StreamExt;
	use tokio_tungstenite::tungstenite::client::IntoClientRequest;

	let Some(base) = kurji_url() else { return };
	let url = format!("{}/stream", base.replacen("http", "ws", 1));
	let mut failing = false;
	let mut wait = RECONNECT_MIN;

	loop {
		let request = url.as_str().into_client_request().ok().and_then(|mut req| {
			let token = format!("Bearer {}", auth::service::mint("lanli"))
				.parse()
				.ok()?;
			req
				.headers_mut()
				.insert(reqwest::header::AUTHORIZATION, token);
			Some(req)
		});
		let Some(request) = request else {
			warn!("'{url}' isn't a socket address; the watcher is off (the sweep still runs).");
			return;
		};

		tokio::select! {
			_ = shutdown_rx.changed() => return,
			connected = tokio_tungstenite::connect_async(request) => {
				match connected {
					Ok((mut stream, _)) => {
						info!("Listening to kurji's stream.");
						failing = false;
						// A stream that said something was a real one, and the
						// curve starts over for it. One that opens and drops
						// without a word — a door still coming up, a proxy
						// answering in its place — keeps the curve going, or
						// "connected" alone would reconnect forever on the
						// shortest beat.
						let mut heard = false;
						// Anything said is a reason to look; the sweep
						// re-derives, so over-nudging costs a debounce.
						loop {
							tokio::select! {
								_ = shutdown_rx.changed() => return,
								m = stream.next() => match m {
									Some(Ok(m)) => {
										heard = true;
										if m.is_text() {
											nudge();
										}
									},
									_ => break,
								},
							}
						}
						if heard {
							wait = RECONNECT_MIN;
						}
					},
					Err(err) => {
						if !failing {
							warn!(
								"Couldn't listen to kurji's stream ({err}); \
								 trying again, then less and less often."
							);
							failing = true;
						}
					},
				}
			},
		}
		tokio::select! {
			_ = shutdown_rx.changed() => return,
			_ = tokio::time::sleep(wait) => {},
		}
		wait = (wait * 2).min(RECONNECT_MAX);
	}
}

#[cfg(test)]
mod tests {
	use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

	use super::*;
	use crate::db::b3;

	/// Zero seconds is not a hot loop. It is the resting value of every
	/// count the box hands out, and for a cadence it can only mean
	/// *however often the table says*.
	#[test]
	fn a_cadence_of_no_seconds_is_the_tables_own() {
		assert_eq!(every(0), std::time::Duration::from_secs(300));
		assert_eq!(every(0), every(300), "and 300 is what the table says");
		assert_eq!(every(60), std::time::Duration::from_secs(60));
		assert_eq!(every(3600), std::time::Duration::from_secs(3600));
	}

	/// …and the 300 above is the table's, not a second copy living here.
	#[test]
	fn the_cadences_default_lives_in_the_table() {
		let (value, origin) = knobs::resolve_from(SWEEP_EVERY, &BTreeMap::new(), |_| None);
		assert_eq!(value, serde_json::json!(300));
		assert_eq!(origin, knobs::Origin::Default);
		// The installer's spelling still reaches it.
		let (value, origin) = knobs::resolve_from(SWEEP_EVERY, &BTreeMap::new(), |asked| {
			(asked == "LANLI_SWEEP_SECS").then(|| "900".to_string())
		});
		assert_eq!(value, serde_json::json!(900));
		assert_eq!(origin, knobs::Origin::Env {
			name: "LANLI_SWEEP_SECS".into(),
		});
		assert_eq!(every(900), std::time::Duration::from_secs(900));
	}

	fn facts_row(stem: &str, name: &str, mime: &str, taken: Option<u64>) -> FactsRowIn {
		FactsRowIn {
			b3: b3(stem).to_string(),
			id: format!("id_{stem}"),
			name: name.into(),
			mime: mime.into(),
			size: 9,
			created: 1_600_000_000,
			probe: taken.map(|t| ProbeIn {
				kind: "raw".into(),
				taken: Some(t),
				..Default::default()
			}),
			owners: ["anna".to_string()].into(),
			..Default::default()
		}
	}

	/// A walk holding exactly these spots — `(hash, path, entry, mtime)`
	/// each — and, where a test needs them, the hashes it met only in a
	/// hidden corner. The ancestor chain comes off the path, the way the
	/// real walk's does.
	fn walked(spots: &[(B3, &str, &str, u64)], hidden: &[B3]) -> Walked {
		let mut out = Walked {
			spots: HashMap::new(),
			chains: Vec::new(),
			dirs: BTreeMap::new(),
			files: spots.len() as u64,
			hidden: hidden.iter().copied().collect(),
		};
		for (b3, path, entry, mtime) in spots {
			let mut parts: Vec<String> = path.split('/').map(String::from).collect();
			let name = parts.pop().unwrap();
			out.chains.push(parts);
			out.spots.insert(*b3, Spot {
				path: (*path).into(),
				chain: (out.chains.len() - 1) as u32,
				name,
				mtime: *mtime,
				entry: (*entry).into(),
			});
		}
		out
	}

	/// [`walked`] with nothing hidden — the common case.
	fn seen(spots: &[(B3, &str, &str, u64)]) -> Walked { walked(spots, &[]) }

	const JULY4: u64 = 1_562_198_400;

	/// A kurji that answers the two doors a sweep reads: the facts page,
	/// and a tree with nothing in it (a row with no spot is still a fact —
	/// `derive` falls back to the row's own name).
	async fn fake_kurji(rows: Vec<serde_json::Value>) -> String {
		use axum::{Json, Router, routing::get};
		let rows = std::sync::Arc::new(serde_json::json!({
			"rows": rows, "more": false
		}));
		let app = Router::new()
			.route(
				"/facts",
				get(move || {
					let rows = rows.clone();
					async move { Json((*rows).clone()) }
				}),
			)
			.route(
				"/tree/{id}/list",
				get(|| async { Json(serde_json::json!({ "entries": [], "more": false })) }),
			);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	/// A store that answers the two doors a boot reads — `/librarian/state`
	/// and `/librarian/seq` — over a real loopback listener: the far side of
	/// `db::door`, with the two verbs and nothing else on it.
	async fn fake_store(state: crate::db::DBData) -> String {
		use axum::{Json, Router, routing::get};
		let state = std::sync::Arc::new(serde_json::to_value(&state).unwrap());
		let app = Router::new()
			.route(
				"/librarian/state",
				get(move || {
					let state = state.clone();
					async move { Json((*state).clone()) }
				}),
			)
			.route(
				"/librarian/seq",
				get(|| async { Json(serde_json::json!({ "seq": 7 })) }),
			);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		format!("http://{addr}")
	}

	/// **A librarian whose door was late must find it.**
	///
	/// `db::spine::boot` answers a *spineless* `DB::default()` whenever the
	/// door didn't answer at boot — and in the one binary kurji and lanli wake
	/// in the same pid, so lanli's boot regularly runs before kurji's listener
	/// is bound. Nothing else ever tried again, so such a box stayed spineless
	/// for ever: every commit a no-op, the store never refilled by the loop,
	/// however long the door stood there afterwards. The tick that finds one
	/// takes it whole.
	#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
	async fn a_door_that_was_late_is_found_by_a_later_tick() {
		crate::test_keys();
		// The store, with one fact in it — what a box whose boot found nobody
		// holds none of.
		let mut store = DB::default();
		store.absorb_sweep(
			BTreeMap::from([(b3("aa"), Facts {
				kind: "image".into(),
				name: "IMG_0001.jpg".into(),
				..Default::default()
			})]),
			BTreeMap::new(),
		);
		assert_eq!(store.facts_len(), 1);
		let base = fake_store(crate::db::DBData::from(&store)).await;

		let db: LockedAtomic<DB> = std::sync::Arc::new(std::sync::RwLock::new(DB::default()));
		assert!(db.rlock().spine().is_none(), "the boot found no door");
		let mut reading = Reading::default();
		assert!(matches!(
			refresh(&db, &mut reading, &base),
			Ok(Moved::Adopted)
		));
		assert_eq!(read_db(&db).facts_len(), 1, "the store's state is here now");
		let spine = db.rlock().spine().expect("…and a handle to it");
		assert!(
			spine.remote().is_some(),
			"through the door, not a file of its own"
		);
		assert_eq!(
			reading.seen,
			Some(spine.oplog_end()),
			"the tick knows where the store stands"
		);
		// The next tick asks the seq, and finds it hasn't moved.
		assert!(matches!(
			refresh(&db, &mut reading, &base),
			Ok(Moved::Nothing)
		));
	}

	/// **A missing door is knocked on once a [`RETRY`], not once a tick.** A
	/// tick is a nudge as often as it is the cadence, and a door that is still
	/// not there must not cost a boot per knock — least of all its two error
	/// lines.
	#[test]
	fn a_missing_door_is_knocked_on_once_a_retry() {
		crate::test_keys();
		// Nothing listens on port 1, so the re-boot finds nobody — fast.
		let base = "http://127.0.0.1:1";
		let db: LockedAtomic<DB> = std::sync::Arc::new(std::sync::RwLock::new(DB::default()));
		let mut reading = Reading::default();
		assert!(matches!(
			refresh(&db, &mut reading, base),
			Ok(Moved::Nothing)
		));
		let first = reading.knocked.expect("the first tick knocked");
		assert!(db.rlock().spine().is_none(), "nobody answered");
		// Inside the beat the next tick doesn't knock — but it does still
		// look, so a door that came back is found the moment it is due.
		assert!(matches!(
			refresh(&db, &mut reading, base),
			Ok(Moved::Nothing)
		));
		assert_eq!(reading.knocked, Some(first));
		// Past the beat, it knocks again.
		reading.knocked = std::time::Instant::now().checked_sub(RETRY * 2);
		assert!(matches!(
			refresh(&db, &mut reading, base),
			Ok(Moved::Nothing)
		));
		assert!(
			reading.knocked.is_some_and(|at| at > first),
			"a second knock, once the beat has passed"
		);
	}

	/// **The folds land with the sweep's account, never behind it.**
	///
	/// `dups/` is the near-dup ladder's own shelf, and a cluster folds to
	/// one row everywhere else it shows (`docs/lanli.md`, "Shelves"). Those
	/// shelves are promised idempotent — "a pure function of the datasets"
	/// — and "regenerable and proven so: dropping the savefile and
	/// re-sweeping rebuilds identical shelves". Clusters never ride the
	/// savefile, so a box holds none until something derives them: with the
	/// ladder only at the tail of the budgeted pass, every restart answered
	/// its shelves unfolded until the last lease, look and judgment came
	/// back — and two boxes holding the very same facts disagreed for as
	/// long as that took. Rung 1 and the ladder cost no model, no network
	/// and no budget, so they run with the facts they render over.
	#[tokio::test]
	async fn the_sweeps_account_and_its_folds_land_together() {
		crate::test_keys();
		// A burst: three shots, one owner, one dHash — the free rung, no
		// name, size or model in common to have caught them.
		let rows: Vec<serde_json::Value> = (1..=3)
			.map(|i| {
				serde_json::json!({
					"b3": b3(&format!("{i:02}")),
					"id": format!("id{i}"),
					"name": format!("IMG_000{i}.jpg"),
					"type": "image/jpeg",
					"size": 4_000_000,
					"created": JULY4,
					"owners": ["anna"],
					"phash": 42,
					"probe": { "kind": "photo", "taken": JULY4 },
				})
			})
			.collect();
		let base = fake_kurji(rows).await;
		let dir =
			std::env::temp_dir().join(format!("lanli_sweep_folds_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let env = PassEnv {
			vectors: dir.clone(),
			..Default::default()
		};

		let db: LockedAtomic<DB> = std::sync::Arc::new(std::sync::RwLock::new(DB::default()));
		let client = reqwest::Client::new();
		let (stats, vectored, folded) = sweep_once(&client, &base, &db, &env).await.unwrap();
		assert_eq!(stats.uniques, 3);
		assert_eq!(vectored, 3, "rung 1 embedded inside the sweep");
		assert!(folded, "…and the ladder folded the burst");

		let db = read_db(&db);
		assert!(db.last_sweep.is_some(), "the account stands");
		let dups = db.facet("anna", "dups").unwrap();
		assert_eq!(dups["dirs"].as_array().unwrap().len(), 1, "{dups}");
		assert_eq!(dups["dirs"][0]["count"], 3);
		// …and the timeline already reads it: one row for the burst, and
		// every member marked wherever it does show
		let july = db.facet("anna", "date/2019/07").unwrap();
		let files = july["files"].as_array().unwrap();
		assert_eq!(files.len(), 1, "{july}");
		assert_eq!(files[0]["dup_count"], 3);
		let images = db.facet("anna", "kind/image").unwrap();
		let cluster = &files[0]["dup_cluster"];
		assert!(
			images["files"]
				.as_array()
				.unwrap()
				.iter()
				.all(|f| f["dup_cluster"] == *cluster),
			"{images}"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	/// **A shutdown is not a hostage.**
	///
	/// The sweep's client is patient on purpose — a household model answers
	/// one request at a time, so `pass::REQUEST_SECS` gives it 300s. The
	/// lane gives a service 5s to go before SIGKILL, and in the one binary
	/// `talebox`'s `serve::run` waits for *every* carried service to join
	/// before it writes anything or re-execs. So a round that runs to
	/// completion inside its select arm holds the whole box down: `finish()`
	/// never writes lanli's DB and cache, and a staged self-update never
	/// takes its re-exec.
	#[tokio::test]
	async fn a_shutdown_doesnt_wait_for_a_door_that_never_answers() {
		crate::test_keys();
		// A door that accepts and then says nothing, ever. The sweep's first
		// request stays pending until the client's own timeout, minutes off.
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		let door = tokio::spawn(async move {
			let mut open = Vec::new();
			while let Ok((conn, _)) = listener.accept().await {
				open.push(conn);
			}
		});
		unsafe { std::env::set_var("LANLI_KURJI_URL", format!("http://{addr}")) };

		let db = std::sync::Arc::new(std::sync::RwLock::new(DB::default()));
		let (resource_tx, _resource_rx) = tokio::sync::broadcast::channel(16);
		let (shutdown_tx, shutdown_rx) = watch::channel(());
		let sweeper = tokio::spawn(sweep_service(db, resource_tx, shutdown_rx));

		// Long enough for the boot sweep to be hanging on that door — and
		// checked, because a sweeper that fell over early would make the
		// assertion below pass without ever proving anything.
		tokio::time::sleep(std::time::Duration::from_millis(300)).await;
		assert!(
			!sweeper.is_finished(),
			"the sweep was supposed to be stuck on the silent door"
		);

		shutdown_tx.send(()).ok();
		tokio::time::timeout(std::time::Duration::from_secs(5), sweeper)
			.await
			.expect("the sweep held the shutdown hostage")
			.expect("the sweep panicked on the way down");

		door.abort();
		unsafe { std::env::remove_var("LANLI_KURJI_URL") };
	}

	#[test]
	fn derivation_joins_facts_with_the_tree_and_is_deterministic() {
		let rows = vec![
			facts_row("aa", "shot.tif", "image/tiff", Some(JULY4 + 45_000)),
			facts_row("bb", "", "", None),
		];
		let spots = seen(&[
			(
				b3("aa"),
				"hosts/laptop/photos/shot.tif",
				"e_aa",
				42_000_000_000,
			),
			(
				b3("bb"),
				"hosts/laptop/Screenshots/Screenshot_2021-06-13.png",
				"e_bb",
				42_000_000_000,
			),
		]);
		let facts = derive(&rows, &spots);

		let a = &facts[&b3("aa")];
		assert_eq!(a.kind, "image");
		assert_eq!(
			(a.date, a.source),
			(JULY4 + 45_000, rules::DateSource::Exif),
			"EXIF from the probe-only pass dates it"
		);
		assert_eq!((a.entry.as_str(), a.media.as_str()), ("e_aa", "id_aa"));
		assert_eq!(a.owners, ["anna".to_string()].into());

		let b = &facts[&b3("bb")];
		assert_eq!(b.name, "Screenshot_2021-06-13.png", "the tree names it");
		assert!(b.labels.contains("screenshot"));
		assert_eq!(b.source, rules::DateSource::Name);

		// Pure: the same join again is byte-identical
		assert_eq!(facts, derive(&rows, &spots));
	}

	/// **A drop is not newborn bytes.** Anything with no place in the
	/// tree — a web drop, a phone upload, a tavla attachment — has no
	/// mtime to report, and `created` is when kurji's *record* was made:
	/// "now", every time. Lending that out as an mtime tells
	/// `pass::settled` the bytes are still landing and holds the whole
	/// drop for `SETTLE_SECS` (6 h) before one look, one listen or one
	/// judgment — verbatim the failure `docs/kurji.md`'s churn discipline
	/// says the gate avoids. So: no spot, no mtime, no gate. Dating still
	/// falls back to the day it arrived — that is a *date*, not evidence
	/// of youth.
	#[test]
	fn a_drop_with_no_place_in_the_tree_carries_no_mtime_and_waits_for_nothing() {
		let now = 1_600_000_000; // `facts_row`'s own `created`
		let mut row = facts_row("dd", "sunset.jpg", "image/jpeg", None);
		row.arrival = Some(ArrivalIn {
			how: "drop".into(),
			batch: "drop_1".into(),
			path: String::new(),
		});
		let facts = derive(&[row], &seen(&[]));
		let d = &facts[&b3("dd")];
		assert_eq!(d.mtime, 0, "nothing reported an mtime for it");
		assert!(
			crate::pass::settled(d, now, crate::arrivals::settle_secs()),
			"a drop waits for nothing — it looks, listens and judges at once"
		);
		// …and it is still dated the day it arrived, not the epoch
		assert_eq!((d.date, d.source), (now, rules::DateSource::Mtime));

		// The tree's own report is untouched: a real mtime still gates
		let spots = seen(&[(
			b3("dd"),
			"hosts/laptop/pics/sunset.jpg",
			"e_dd",
			now * 1_000_000_000,
		)]);
		let facts = derive(&[facts_row("dd", "sunset.jpg", "image/jpeg", None)], &spots);
		let d = &facts[&b3("dd")];
		assert_eq!(d.mtime, now * 1_000_000_000);
		assert!(
			!crate::pass::settled(d, now, crate::arrivals::settle_secs()),
			"just written, still landing"
		);
	}

	#[test]
	fn medias_own_taken_and_tier_ride_the_row() {
		// No probe, but media says EXIF dated it — the rules trust that
		let mut row = facts_row("ee", "shot.jpg", "image/jpeg", None);
		row.taken = Some(TakenIn {
			ts: JULY4 as i64,
			confidence: "exif".into(),
		});
		row.tier = "kept".into();
		let facts = derive(&[row], &seen(&[]));
		let e = &facts[&b3("ee")];
		assert_eq!((e.date, e.source), (JULY4, rules::DateSource::Exif));
		assert!(e.kept);
		assert_eq!(e.created, 1_600_000_000);
		// A name-confidence taken isn't a header: the name rule owns that
		let mut row = facts_row("ff", "IMG_0001.jpg", "image/jpeg", None);
		row.taken = Some(TakenIn {
			ts: JULY4 as i64,
			confidence: "name".into(),
		});
		let facts = derive(&[row], &seen(&[]));
		assert_eq!(facts[&b3("ff")].source, rules::DateSource::Mtime);
		assert!(!facts[&b3("ff")].kept, "missing tier is curated");
	}

	/// **A person's word arrives as a person's word.** kurji's `told`
	/// rung and its `exif` rung ride the one `taken` field, and this join
	/// used to hand both to the rules as the header's — so a date
	/// somebody typed came back out stamped `exif`, indistinguishable
	/// from one the box read off the bytes, and nothing downstream could
	/// tell a fact from a correction. It still files under `date/…`,
	/// because a told date is a real date: `DB::keys_of` and
	/// `db::confident` both ask only whether the source beats mtime.
	#[test]
	fn a_told_date_stays_a_persons_word_and_still_files_by_date() {
		let mut row = facts_row("tt", "IMG_0001.jpg", "image/jpeg", None);
		row.taken = Some(TakenIn {
			ts: JULY4 as i64,
			confidence: "told".into(),
		});
		let facts = derive(&[row], &seen(&[]));
		let t = &facts[&b3("tt")];
		assert_eq!((t.date, t.source), (JULY4, rules::DateSource::Told));
		assert_ne!(
			t.source,
			rules::DateSource::Mtime,
			"which is what files it under date/<year>/<month>"
		);
		assert!(
			crate::db::confident(t),
			"a person's word is better than mtime, so the judgment has nothing to add"
		);

		// The probe's own EXIF still outranks it and is still the
		// camera's: a person's word only becomes the header's when
		// nothing read one off the bytes.
		let mut row = facts_row("uu", "IMG_0002.jpg", "image/jpeg", Some(JULY4 + 45_000));
		row.taken = Some(TakenIn {
			ts: JULY4 as i64,
			confidence: "told".into(),
		});
		let facts = derive(&[row], &seen(&[]));
		let u = &facts[&b3("uu")];
		assert_eq!(
			(u.date, u.source),
			(JULY4 + 45_000, rules::DateSource::Exif)
		);
	}

	/// kurji's `arrival.batch` is the ingest run's own stamp
	/// (`ingest_<ts>_<rand>`) exactly as it is the drop's — `crate::
	/// arrivals` (seam 7) needs it to tell one ingest run from another,
	/// which the join dropped silently before this seam (only a drop's
	/// batch rode `Facts::drop`). The phash rides too, untouched, for the
	/// near-dup rung (seam 8).
	#[test]
	fn an_ingest_batch_and_a_phash_ride_the_row() {
		let mut row = facts_row("gg", "shot.jpg", "image/jpeg", None);
		row.arrival = Some(ArrivalIn {
			how: "ingest".into(),
			batch: "ingest_1_abc".into(),
			path: String::new(),
		});
		row.phash = Some(0xDEAD_BEEF);
		let facts = derive(&[row], &seen(&[]));
		let g = &facts[&b3("gg")];
		assert_eq!(g.arrived, "ingest");
		assert_eq!(g.ingest, "ingest_1_abc");
		assert!(g.drop.is_empty(), "an ingest never wears a drop batch");
		assert_eq!(g.phash, Some(0xDEAD_BEEF));

		// A drop never wears an ingest batch either
		let mut row = facts_row("hh", "shot2.jpg", "image/jpeg", None);
		row.arrival = Some(ArrivalIn {
			how: "drop".into(),
			batch: "drop_1".into(),
			path: String::new(),
		});
		let facts = derive(&[row], &seen(&[]));
		assert!(facts[&b3("hh")].ingest.is_empty());
	}

	#[test]
	fn a_record_with_no_tree_spot_still_gets_judged() {
		// A gallery upload: no path, no mtime — record name and created
		let rows = vec![facts_row("cc", "song.mp3", "audio/mpeg", None)];
		let facts = derive(&rows, &seen(&[]));
		let c = &facts[&b3("cc")];
		assert_eq!(c.kind, "audio");
		assert_eq!(c.source, rules::DateSource::Mtime);
		assert_eq!(c.date, 1_600_000_000, "created stands in for mtime");
		assert!(c.entry.is_empty());
	}

	#[test]
	fn hidden_only_content_is_never_filed() {
		// A receipt: media holds the blob, the tree holds it only under
		// `.receipts/` — auditable through the mount, never a view's row
		let rows = vec![facts_row("dd", "receipt.txt", "text/plain", None)];
		let hidden = [b3("dd")];
		assert!(derive(&rows, &walked(&[], &hidden)).is_empty());
		// …but the same hash with a visible spot is organized normally:
		// hidden means "only lives in a hidden corner", not "tainted"
		let spots = walked(
			&[(b3("dd"), "hosts/laptop/notes/receipt.txt", "e_dd", 0)],
			&hidden,
		);
		assert_eq!(derive(&rows, &spots).len(), 1);
	}

	/// **A record the box can't describe is not a member yet**
	/// (`docs/kurji.md`; `slepau/kurji/src/db/mod.rs::Media::still_arriving`).
	/// An ingest sends its content first and its paths last, so between the
	/// blobs leg and the tree leg a record is bytes with no name and no
	/// place. kurji holds it out of every view, count and page — and the
	/// sweep filed it anyway, with the media id under `name`, which is the
	/// quint the loaded `lanli::the_look_remembers_and_answers_in_your_words`
	/// read where `one.png` belonged.
	#[test]
	fn a_record_still_crossing_is_not_filed() {
		let crossing = |name: &str| FactsRowIn {
			arrival: Some(ArrivalIn {
				how: "ingest".into(),
				batch: "ingest_1".into(),
				path: String::new(),
			}),
			..facts_row("dd", name, "image/png", None)
		};
		// The bytes landed and the path hasn't: nothing the box can say
		assert!(
			derive(&[crossing("")], &seen(&[])).is_empty(),
			"a nameless ingest record is crossing, not a fact"
		);
		// kurji's predicate reads the record's own name, not the place — a
		// leg that filed somebody else's path doesn't make it a member
		let theirs = seen(&[(b3("dd"), "hosts/laptop/pics/one.png", "e_dd", 1)]);
		assert!(
			derive(&[crossing("")], &theirs).is_empty(),
			"still no name of its own"
		);
		// …and the moment its tree leg names it, it is a fact with that name
		let named = derive(&[crossing("one.png")], &theirs);
		assert_eq!(named[&b3("dd")].name, "one.png");
		assert_eq!(named[&b3("dd")].entry, "e_dd");
		// **A drop is never crossing** (`Media::still_arriving`): it carries
		// its filename at the door, so a nameless one is still a member
		// kurji's views show — under its id, the box's own title rule for a
		// member with no name (`web/common/utils/search.js::hit`)
		let paste = FactsRowIn {
			arrival: Some(ArrivalIn {
				how: "drop".into(),
				batch: "drop_1".into(),
				path: String::new(),
			}),
			..facts_row("ee", "", "image/png", None)
		};
		assert_eq!(derive(&[paste], &seen(&[]))[&b3("ee")].name, "id_ee");
	}

	/// A facts feed that answers whatever the test tells it to, and
	/// counts what it was asked — the flaky door, the loud one and the
	/// one that never finishes are all this door with a different rule.
	async fn facts_door<F>(answer: F) -> (String, std::sync::Arc<AtomicUsize>)
	where
		F: Fn(usize) -> (axum::http::StatusCode, serde_json::Value)
			+ Clone
			+ Send
			+ Sync
			+ 'static,
	{
		use axum::{Json, Router, routing::get};
		let asked = std::sync::Arc::new(AtomicUsize::new(0));
		let counter = asked.clone();
		let app = Router::new().route(
			"/facts",
			get(move || {
				let (answer, counter) = (answer.clone(), counter.clone());
				async move {
					let (status, body) = answer(counter.fetch_add(1, SeqCst) + 1);
					(status, Json(body))
				}
			}),
		);
		let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
		let addr = listener.local_addr().unwrap();
		tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
		(format!("http://{addr}"), asked)
	}

	/// One page of a feed that says there's more.
	fn one_page(b3: &str, more: bool) -> serde_json::Value {
		serde_json::json!({
			"rows": [{
				"b3": b3, "id": "id1", "name": "a.txt", "type": "text/plain",
				"size": 9, "created": 1_600_000_000, "owners": ["anna"],
			}],
			"more": more,
		})
	}

	/// **A door that never finishes is an error, not a forever.**
	///
	/// Both feeds lanli reads are keyed and resume *past* the cursor, so
	/// a page that ends where the last one ended is the same page again —
	/// and "more" on top of it is an ask with no end. The sweep held a
	/// whole walk in memory while that ran.
	#[tokio::test]
	async fn a_feed_whose_pages_stop_moving_is_an_error_not_a_loop() {
		crate::test_keys();
		let (base, asked) =
			facts_door(|_| (axum::http::StatusCode::OK, one_page("aa", true))).await;
		let Err(err) = fetch_facts(&reqwest::Client::new(), &base).await else {
			panic!("a cursor that never moves must not be walked forever")
		};
		assert!(err.contains("stopped moving"), "{err}");
		assert_eq!(
			asked.load(SeqCst),
			2,
			"one page to set the cursor, one to see it stand still"
		);
	}

	/// **A page that stumbles costs a page.** One bad answer at dir #4000
	/// used to abort the sweep, and the retry re-walked all 4000 from the
	/// top every [`RETRY`] seconds — thousands of GETs a round, a fresh
	/// token on each. The door is asked again where it stumbled.
	#[tokio::test]
	async fn a_page_that_stumbles_is_asked_again_not_the_walk_behind_it() {
		crate::test_keys();
		let (base, asked) = facts_door(|asked| match asked {
			1 => (
				axum::http::StatusCode::SERVICE_UNAVAILABLE,
				serde_json::json!({}),
			),
			_ => (axum::http::StatusCode::OK, one_page("aa", false)),
		})
		.await;
		let rows = fetch_facts(&reqwest::Client::new(), &base)
			.await
			.expect("a door that stumbles once still answers");
		assert_eq!(rows.len(), 1);
		assert_eq!(asked.load(SeqCst), 2, "asked again, once");
	}

	/// **…and a door's "no" is not asked again.** A 4xx is kurji saying
	/// *this ask* is wrong — the token, the path, the query. Repeating it
	/// unchanged is the definition of a stall, so the sweep gives up on
	/// the spot and the cadence brings it back with a fresh token.
	#[tokio::test]
	async fn a_door_that_says_no_is_taken_at_its_word() {
		crate::test_keys();
		let (base, asked) =
			facts_door(|_| (axum::http::StatusCode::BAD_REQUEST, serde_json::json!({}))).await;
		let Err(err) = fetch_facts(&reqwest::Client::new(), &base).await else {
			panic!("400 is not an answer to page over")
		};
		assert!(err.contains("400"), "{err}");
		assert_eq!(asked.load(SeqCst), 1, "no is no; asking again buys nothing");
	}

	/// **The nudge queue forgets, and it forgets the oldest.**
	///
	/// Anyone with a socket can name a path (`socket.rs`'s `nudge`), and
	/// the queue used to grow without a bound and dedup by walking itself.
	/// It is a queue of hints — nothing is lost by dropping one, because
	/// the sweep re-derives everything regardless and the names only say
	/// what to reach for first.
	#[test]
	fn the_nudge_queue_forgets_the_oldest_name_and_takes_the_unserved_back() {
		crate::test_keys();
		take_nudges();
		for i in 0..NUDGE_CAP + 10 {
			nudge_path(&format!("/hosts/laptop/{i:04}/"));
		}
		// The same name twice is one name — and the trim is the door's
		nudge_path("hosts/laptop/0100");
		// The root is every group; no queue can put "everything" first
		nudge_path("/");
		{
			let queue = nudged();
			assert_eq!(queue.paths.order.len(), NUDGE_CAP, "capped");
			assert_eq!(queue.paths.seen.len(), NUDGE_CAP, "and deduped");
			assert!(
				!queue.paths.seen.contains("hosts/laptop/0000"),
				"the oldest went"
			);
			assert!(
				queue.paths.seen.contains("hosts/laptop/0265"),
				"the newest stayed"
			);
		}

		// A pass takes the whole queue…
		let taken = take_nudges();
		assert_eq!(taken.paths.len(), NUDGE_CAP);
		assert!(nudged().paths.order.is_empty());

		// …and what it couldn't afford comes back for the next one. The
		// requeue is silent: it must never wake the loop, or a name
		// nobody can afford would sweep the box every debounce forever.
		requeue_paths(taken.paths.iter().take(3).cloned());
		requeue_b3s([b3("aa")]);
		let again = take_nudges();
		assert_eq!(
			again.paths.len(),
			3,
			"the unserved waited for the next pass"
		);
		assert_eq!(again.b3s.len(), 1);
	}

	/// **A sweep lands in one write, and derives its groups once.**
	///
	/// The landing used to be three calls under one guard: fill the
	/// looks, swap the facts (rebuild + regroup), swap the dirs (regroup
	/// *again*). The middle grouping was derived against the previous
	/// sweep's dirs and thrown away before any door could read it — a
	/// second walk of every group, and a transient window where the facts
	/// were new and the dirs were old. Nobody could see it, and everybody
	/// waited for it.
	#[tokio::test]
	async fn a_sweep_lands_facts_and_dirs_with_one_regrouping() {
		crate::test_keys();
		// One record, so the near-dup ladder has no cut to make and what
		// the counters see is the landing itself.
		let b3 = b3("aa");
		let rows = vec![serde_json::json!({
			"b3": b3, "id": "id1", "name": "a.txt", "type": "text/plain",
			"size": 9, "created": 1_600_000_000, "owners": ["anna"],
		})];
		let listings = serde_json::json!({
			"root": { "entries": [
				{ "name": "hosts", "id": "h", "kind": "dir" }
			], "more": false },
			"h": { "entries": [
				{ "name": "a.txt", "id": "e1", "kind": "file", "size": 9,
					"mtime": 1_600_000_000_000_000_000u64, "blake3": b3 }
			], "more": false },
		});
		let base = {
			use axum::{Json, Router, extract::Path, routing::get};
			let rows = std::sync::Arc::new(serde_json::json!({
				"rows": rows, "more": false
			}));
			let listings = std::sync::Arc::new(listings);
			let app = Router::new()
				.route(
					"/facts",
					get(move || {
						let rows = rows.clone();
						async move { Json((*rows).clone()) }
					}),
				)
				.route(
					"/tree/{id}/list",
					get(move |Path(id): Path<String>| {
						let listings = listings.clone();
						async move { Json(listings[&id].clone()) }
					}),
				);
			let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
			let addr = listener.local_addr().unwrap();
			tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
			format!("http://{addr}")
		};

		let dir =
			std::env::temp_dir().join(format!("lanli_sweep_once_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let env = PassEnv {
			vectors: dir.clone(),
			..Default::default()
		};
		let db: LockedAtomic<DB> = std::sync::Arc::new(std::sync::RwLock::new(DB::default()));
		let (rebuilt, regrouped) = {
			let db = read_db(&db);
			(db.rebuilds(), db.regroups())
		};

		let (stats, _vectored, _folded) =
			sweep_once(&reqwest::Client::new(), &base, &db, &env)
				.await
				.unwrap();

		let db = read_db(&db);
		assert_eq!(db.regroups() - regrouped, 1, "the groups derive once");
		assert_eq!(db.rebuilds() - rebuilt, 1, "off one rebuilt index");
		// Both halves landed, and they landed together
		assert_eq!(db.facts_len(), 1);
		assert_eq!(
			db.dirs().keys().cloned().collect::<Vec<_>>(),
			vec!["".to_string(), "hosts".to_string()],
			"the tree's dirs rode the same write as the facts"
		);
		assert_eq!(stats.uniques, 1);
		assert!(
			stats.lock_ms <= stats.ms,
			"the guard is held for part of a sweep, never longer than one"
		);
		std::fs::remove_dir_all(&dir).ok();
	}
}
