//! **The deterministic sweep, in process** (`docs/lanli_plan.md` §5.3):
//! one pass derives every record's facts against the tree kurji already
//! holds. It used to read both off kurji's librarian doors over loopback —
//! the facts feed (`/facts`, hash-keyed record meta incl. probe + EXIF
//! date) and the hosts tree (`/tree/…`, names, ancestors, mtimes) — under
//! lanli's own service token; the loop lives here now, so the feed is
//! `DB::facts_page` and the walk is `Tree::readdir`.
//!
//! What it still never reads: a byte of content — the `blob_bytes` column
//! in the stats is the promise made countable. The bytes the model is
//! shown belong to the semantic pass ([`super::bytes`]), not the sweep.
//!
//! The cadence and the debounce are [`super::service`]'s now; what is left
//! here is the queue a nudge lands in ([`nudge`]) and one round's worth of
//! work ([`sweep_once`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use common::{
	knobs,
	utils::{LockRecover, LockedAtomic, get_secs},
};
use lazy_static::lazy_static;
use log::warn;
use serde::Deserialize;
use smuni::rules;
use tokio::sync::Notify;

use crate::derive::pass::{self, Nudges, PassEnv};
use crate::db::tree::Tree;
use lanli::db::{B3, DB, DirInfo, Facts, SweepStats, read_db, write_db};

/// Rows per page of the facts feed — one read guard's worth.
const PAGE: usize = 5_000;
/// The most pages one facts feed gets to answer with — 5M records at
/// [`PAGE`], orders past a household, and the memory a walk commits to
/// before it lands anything. A door that still says "more" here is a
/// door that never says it's done.
const FACTS_PAGES: usize = 1_000;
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
/// ([`lanli::db::read_db`]): one panic near a nudge must not make every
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

/// **Wait for the next nudge** — the service's own arm
/// ([`crate::derive::service`]). Before stage 3 this was a client socket
/// on kurji's own `/stream`, which is what a process that had to hear
/// about pings from the outside needed; the service is the process now,
/// so the socket's `nudge` door rings this directly.
pub async fn wait_nudge() { NUDGE.notified().await; }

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
/// couldn't afford it ends, and the box would sweep every [`super::DEBOUNCE`]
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
pub fn take_nudges() -> Nudges {
	let taken = std::mem::take(&mut *nudged());
	Nudges {
		paths: taken.paths.order.into_iter().collect(),
		b3s: taken.b3s.order.into_iter().collect(),
	}
}

/// The knob the cadence sits on.
const SWEEP_EVERY: &str = "kurji.derive_every";

/// The periodic derivation's cadence — the honest half of the loop (pings
/// make it prompt), asked **every round**, so a keeper who slows the
/// loop down is heard on the next one rather than at the next restart.
pub fn period() -> std::time::Duration { every(knobs::secs(SWEEP_EVERY)) }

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

/// Every record's facts, paged by hash — **in process** since stage 3
/// (`docs/lanli_plan.md` §5.3). It used to be kurji's `GET /facts` over
/// loopback; the loop runs here now, so the feed is
/// [`DB::facts_page`](lanli::db::DB::facts_page) and the rows are the
/// store's own.
///
/// The feed is keyed by hash and resumes *past* the cursor, so each page
/// ends on a strictly larger one. A page that says "more" and hands back
/// the cursor it was given is asking for the same page forever — a loop
/// with a walk of every dir behind it. So the cursor must move, and a
/// cursor that doesn't is an error somebody can read.
fn facts_pages(
	media: &crate::db::DB,
	mut page_landed: impl FnMut(Vec<FactsRowIn>),
) -> Result<(), String> {
	let mut after = String::new();
	for _ in 0..FACTS_PAGES {
		let page: FactsPageIn = feed_of(media.facts_page(&after, PAGE));
		let next = page.rows.last().map(|r| r.b3.clone()).unwrap_or_default();
		let more = page.more && !page.rows.is_empty();
		page_landed(page.rows);
		if !more {
			return Ok(());
		}
		if next <= after {
			return Err(format!("the facts feed stopped moving at '{after}'"));
		}
		after = next;
	}
	Err(format!(
		"the facts feed is over {FACTS_PAGES} pages and still more to come"
	))
}

/// kurji's own feed row, seen through the *wire's* shape.
///
/// [`FactsRowIn`] and its siblings are the JSON the door used to answer
/// with, and every rule below was written against exactly those fields —
/// including the ones the shape says and the struct doesn't (a row that
/// never names a `tier` is a `curated` one). The door is gone; the shape
/// stays, built from the row in hand rather than parsed out of a body, so
/// the sweep reads the same fields it always did.
fn feed_of(page: crate::db::facts::FactsPage) -> FactsPageIn {
	let rows = page
		.rows
		.iter()
		.filter_map(|row| serde_json::to_value(row).ok())
		.filter_map(|v| serde_json::from_value(v).ok())
		.collect();
	FactsPageIn {
		rows,
		more: page.more,
	}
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
/// **In process since stage 3** (`docs/lanli_plan.md` §5.3). It used to be
/// kurji's `/tree/{id}/list` over loopback, one HTTP page at a time; the
/// loop runs here now, so it is one range scan per directory over the
/// tree kurji already holds ([`Tree::readdir_after`]) — and with no door
/// there is no cycle to bound: the tree is a search tree, not a wire.
fn walk_tree(media: &crate::db::DB) -> Result<Walked, String> {
	let mut spots: HashMap<B3, Spot> = HashMap::new();
	let mut chains: Vec<Vec<String>> = Vec::new();
	let mut dirs: BTreeMap<String, DirInfo> = BTreeMap::new();
	let mut files = 0u64;
	let mut hidden: HashSet<B3> = HashSet::new();
	let tree = media.tree();
	let mut stack: Vec<(crate::db::tree::EntryId, Vec<String>, bool)> =
		vec![(Tree::root(), Vec::new(), false)];
	while let Some((id, chain, dark)) = stack.pop() {
		let dir_path = chain.join("/");
		// One entry per walked directory, shared by every file in it
		let chain_idx = chains.len() as u32;
		chains.push(chain.clone());
		let mut info = DirInfo::default();
		for (name, entry) in tree.readdir(id) {
			let dark = dark || (name == ".receipts" && chain.len() == 2 && chain[0] == "hosts");
			match entry.kind {
				crate::db::tree::EntryKind::Dir => {
					let mut chain = chain.clone();
					chain.push(name.to_string());
					stack.push((entry.id, chain, dark));
					if dark {
						continue;
					}
					info.subdirs += 1;
				},
				crate::db::tree::EntryKind::File => {
					// The address is the tree's own blob pointer; an entry
					// that names bytes this box doesn't hold is still a spot
					// for the *name* and the mtime, which is all the floor
					// rules read — a file with no address is simply not a
					// member of the near-dup ladder.
					let b3 = entry
						.blob
						.as_ref()
						.and_then(|blob| B3::parse(&blob.hex()).ok());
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
					let path = format!("{dir_path}/{name}");
					let better = spots.get(&b3).is_none_or(|spot| path < spot.path);
					if better {
						spots.insert(b3, Spot {
							path,
							chain: chain_idx,
							name: name.to_string(),
							mtime: entry.mtime,
							entry: entry.id.to_string(),
						});
					}
				},
				// A symlink is provenance, never a place content sits.
				crate::db::tree::EntryKind::Symlink => {},
			}
		}
		if dark {
			continue;
		}
		dirs.insert(dir_path, info);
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
fn derive_pages(
	db: &LockedAtomic<DB>,
	media: &crate::db::DB,
	walked: &Walked,
) -> Result<(BTreeMap<B3, Facts>, BTreeSet<B3>), String> {
	let mut changed: BTreeMap<B3, Facts> = BTreeMap::new();
	let mut seen: BTreeSet<B3> = BTreeSet::new();
	facts_pages(media, |rows| {
		let db = read_db(db);
		for row in &rows {
			// The facts feed's own edge — same rule as the tree walk's
			let Ok(b3) = row.b3.parse::<B3>() else {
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
	})?;
	Ok((changed, seen))
}

/// One full pass: walk the tree, derive the feed against it page by
/// page, land what moved, reindex.
pub async fn sweep_once(
	db: &LockedAtomic<DB>,
	media: &LockedAtomic<crate::db::DB>,
	env: &PassEnv,
) -> Result<(SweepStats, u64, bool), String> {
	let start = std::time::Instant::now();
	// The tree first, then the feed: the feed's rows are derived against
	// the walk as each page lands, so nothing here ever holds the whole
	// feed or a whole replacement `facts` map (docs/ram.md, L2).
	let walked = {
		let media = media.rlock();
		walk_tree(&media)?
	};
	let files = walked.files;
	let (new, seen) = {
		let media = media.rlock();
		derive_pages(db, &media, &walked)?
	};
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

#[cfg(test)]
mod tests {
	use super::*;
	use crate::test_env::b3;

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
			(asked == "KURJI_DERIVE_SECS").then(|| "900".to_string())
		});
		assert_eq!(value, serde_json::json!(900));
		assert_eq!(origin, knobs::Origin::Env {
			name: "KURJI_DERIVE_SECS".into(),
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

	/// One record in a test's media store — the fields the derivation reads
	/// off the feed, spelled as the record they are.
	///
	/// Stage 3 made the feed the store's own rows (`DB::facts_page`), so a
	/// test builds a record rather than a JSON body: what the two
	/// `sweep_once` cells below assert is the join over what kurji really
	/// holds.
	struct Record {
		b3: B3,
		name: String,
		mime: &'static str,
		size: u64,
		created: u64,
		taken: Option<u64>,
		phash: Option<u64>,
	}

	/// A media store holding one record per [`Record`], in process.
	fn media_of(records: &[Record]) -> LockedAtomic<crate::db::DB> {
		let mut db = crate::db::DB::default();
		for r in records {
			let bytes = r.b3.to_string().into_bytes();
			let mut meta = crate::db::meta::FileMeta::from(&bytes);
			// The hash is pinned to the fixture stem, so a test can name the
			// record it means instead of hashing whatever bytes it made up.
			meta.set_b3(r.b3.to_string().parse().expect("a fixture hash"));
			meta.size = r.size;
			meta._type = r.mime.into();
			meta.probe = Some(Box::new(crate::db::probe::Probe {
				kind: crate::db::probe::SourceKind::from_mime(r.mime),
				taken: r.taken,
				phash: r.phash,
				..Default::default()
			}));
			let id = db.new_id().expect("a fresh store mints ids");
			db.add(
				crate::db::Media {
					id,
					name: r.name.clone(),
					counted: true,
					meta,
					created: r.created,
					..Default::default()
				},
				"anna".into(),
			);
		}
		std::sync::Arc::new(std::sync::RwLock::new(db))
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
		lanli::test_keys();
		// A burst: three shots, one owner, one dHash — the free rung, no
		// name, size or model in common to have caught them.
		let media = media_of(
			&(1..=3)
				.map(|i| Record {
					b3: b3(&format!("{i:02}")),
					name: format!("IMG_000{i}.jpg"),
					mime: "image/jpeg",
					size: 4_000_000,
					created: JULY4,
					taken: Some(JULY4),
					phash: Some(42),
				})
				.collect::<Vec<_>>(),
		);
		let dir =
			std::env::temp_dir().join(format!("lanli_sweep_folds_{}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		let env = PassEnv {
			vectors: dir.clone(),
			..Default::default()
		};

		let db: LockedAtomic<DB> = std::sync::Arc::new(std::sync::RwLock::new(DB::default()));
		let (stats, vectored, folded) = sweep_once(&db, &media, &env).await.unwrap();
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
			crate::derive::pass::settled(d, now, lanli::arrivals::settle_secs()),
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
			!crate::derive::pass::settled(d, now, lanli::arrivals::settle_secs()),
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
			lanli::db::confident(t),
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

	/// **The nudge queue forgets, and it forgets the oldest.**
	///
	/// Anyone with a socket can name a path (`socket.rs`'s `nudge`), and
	/// the queue used to grow without a bound and dedup by walking itself.
	/// It is a queue of hints — nothing is lost by dropping one, because
	/// the sweep re-derives everything regardless and the names only say
	/// what to reach for first.
	#[test]
	fn the_nudge_queue_forgets_the_oldest_name_and_takes_the_unserved_back() {
		lanli::test_keys();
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
		lanli::test_keys();
		// One record, so the near-dup ladder has no cut to make and what
		// the counters see is the landing itself — in `hosts/a.txt`, the
		// dirs the landing must carry with the facts.
		let b3 = b3("aa");
		let media = media_of(&[Record {
			b3,
			name: "a.txt".into(),
			mime: "text/plain",
			size: 9,
			created: 1_600_000_000,
			taken: None,
			phash: None,
		}]);
		{
			use crate::db::tree::{EntryKind, Stat};
			let mut media = media.wlock();
			let hosts = media
				.tree_mut()
				.ensure_dir(Tree::root(), "hosts", "anna")
				.unwrap();
			media
				.tree_mut()
				.upsert(
					hosts,
					"a.txt",
					Stat {
						kind: EntryKind::File,
						blob: Some(b3.to_string().parse().unwrap()),
						size: 9,
						mtime: 1_600_000_000_000_000_000,
						pool: None,
					},
					"anna",
				)
				.unwrap();
		}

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

		let (stats, _vectored, _folded) = sweep_once(&db, &media, &env).await.unwrap();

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
