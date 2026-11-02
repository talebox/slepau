//! The snapshot doors' data (`docs/room.md` §2): the box ships a person
//! their own facts, so the room's engine can answer every hover and tap
//! locally without a round trip.
//!
//! Two pages, both owner-scoped and cursored **by media id**, ascending —
//! [`DB::facts_mine_page`] is every owned record's local facts,
//! [`DB::facts_places_page`] is where those records sit in the trees and
//! when a machine last wrote them — and one small door beside them,
//! [`DB::runs_page`], the runs the person's records belong to
//! (`docs/ingest_status.md` §6). The librarian's own feed
//! (`super::facts`) stays what it was: whole-box, by hash, behind the
//! librarian's gate — these two answer an ordinary login about nobody but
//! themselves.
//!
//! **A page costs its own size.** Both ride the cursor index
//! ([`DB::owner_ids_after`]) rather than materializing everything the
//! person owns, and the places door asks the tree's blob index
//! ([`super::tree::Tree::entries_of`]) per record rather than walking
//! every entry the box holds. A box with 263k records used to spend the
//! whole corpus on *each* of the fifty-three pages a snapshot pulls, and
//! stopped answering anything at all while it did.

use common::utils::{LockRecover, LockedAtomic, get_secs};
use serde::{Deserialize, Serialize};

use super::{
	Arrival, DB, Media, MediaId, facts::MAX_PAGE, plans, taken::Taken, view::KindFacet,
};

/// One owned record's local facts — everything the room's engine judges
/// a local filter by (`docs/room.md` §2's `facts/mine` row).
#[derive(Serialize, Deserialize, Debug)]
pub struct MineRow {
	pub id: MediaId,
	/// Full blake3 of the original, lowercase hex — what the tolds and
	/// the librarian's answers key by.
	pub b3: String,
	#[serde(default, skip_serializing_if = "String::is_empty")]
	pub name: String,
	/// The record's own kind, in [`KindFacet::word_of`]'s eight words —
	/// the same call the `kind` filter matches by, so the engine and the
	/// server can never disagree about what a file is.
	pub kind: String,
	pub size: u64,
	/// Record creation (seconds since epoch) — the `created` clock.
	pub created: u64,
	/// The shot's date off the ladder, with its rung; absent is
	/// "undated", exactly as on [`super::Media`].
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub taken: Option<Taken>,
	/// How it arrived and with what; absent on records from before the
	/// stamp.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub arrival: Option<Arrival>,
	/// [`super::Media::counted`], the raw fact — the engine derives the
	/// counter the way [`DB::on_the_counter`] does, off this and
	/// `arrival.how`.
	pub counted: bool,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub w: Option<u32>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub h: Option<u32>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub dur: Option<f32>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct MinePage {
	pub rows: Vec<MineRow>,
	/// Another page follows — ask again with `after` = the last `id` here.
	pub more: bool,
	/// Owned records still on their way in ([`Media::still_arriving`]) — **the
	/// first page only**, and absent from every page after it. The room
	/// says one quiet line where it would otherwise draw tens of thousands
	/// of rows that can't answer for themselves; the count is a pass over
	/// everything the person owns, and paying it fifty-three times to
	/// re-state one number the client already folded is exactly the cost
	/// this door was hanging boxes over. The client keeps what page one
	/// said (`web/apps/kurji/snapshot.js`, `fold_arriving`).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub arriving: Option<u64>,
	/// **The box's clock**, unix seconds — **the first page only**, and
	/// absent from every page after it. It is the clock every stamp in
	/// these rows is in (`first`, `last`, `seen`), so a client can age a
	/// run without ever subtracting its own clock: the verdict below is
	/// the box's, and "quiet for 4m" is a subtraction between two of the
	/// box's own readings.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub now: Option<u64>,
}

/// One run as the room reads it (`docs/ingest_status.md` §5): a run's
/// own id (`arrival.batch`, empty means the record is not a run at all),
/// what it has landed, what it announced, and the box's own verdict about
/// whether it is still going.
///
/// Every count is derived from [`DB::runs_page`]'s one pass over the
/// owner's records — never accumulated, never stored — so a request that
/// arrives mid-run, after a socket gap or on a fresh page, reads the same
/// truth as every other. The verdict is derived with them, from the run's
/// state ([`plans::RunState`]) and that same pass.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Eq)]
pub struct RunRow {
	/// `arrival.batch`, the run's own id
	pub run: String,
	/// My records this run landed — named and still crossing
	pub files: u64,
	/// Of those, still without a name ([`Media::still_arriving`])
	pub crossing: u64,
	/// Their sizes, summed
	pub bytes: u64,
	/// `created` of the oldest, unix seconds
	pub first: u64,
	/// `created` of the newest — the client's liveness read
	pub last: u64,
	/// The files the caller said it set out to send — absent when it could
	/// not say, and **never zero** ([`plans::plan_of`]). The room draws
	/// `files / plan_files` when it is here and counts "so far" when it
	/// is not.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub plan_files: Option<u64>,
	/// …and their bytes, likewise
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub plan_bytes: Option<u64>,
	/// The box's verdict for this run (`docs/ingest_status.md` §5):
	/// `done` when a [`ReceiptRow`] landed, `sent` when the caller announced
	/// the end or the plan is met, `stopped` once the box has not heard
	/// from the run for its quiet window, else `live`. Derived on every
	/// read — never stored — from the records above and the run's
	/// [`plans::RunState`].
	pub verdict: plans::Verdict,
	/// The **box's** clock at the run's last door call, unix seconds —
	/// absent on a row from before the stamp. What "quiet for 4m" is
	/// measured from; the client never uses its own clock.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub seen: Option<u64>,
	/// The receipt that landed for the run, when one did — where it sits,
	/// its hash and size. The one artefact that carries what was skipped and
	/// why, so a `done` card has somewhere to send a person.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub receipt: Option<ReceiptRow>,
	/// **This member's** own word that the run's card was shown
	/// (`plans::RunState::shown`), which is what makes an end announce once:
	/// the client's news window is a guess at "not seen yet", and this is the
	/// fact, kept by the box so it outlives the page and follows the member
	/// to their other devices. `false` is an answer too — an old box simply
	/// omits it.
	#[serde(default)]
	pub shown: bool,
}

/// The receipt a run's own card points at, as the wire carries it: a
/// [`plans::Receipt`] minus the clock only the store reads.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ReceiptRow {
	pub host: String,
	pub path: String,
	pub hash: String,
	pub size: u64,
}

impl From<&plans::Receipt> for ReceiptRow {
	fn from(receipt: &plans::Receipt) -> Self {
		Self {
			host: receipt.host.clone(),
			path: receipt.path.clone(),
			hash: receipt.hash.clone(),
			size: receipt.size,
		}
	}
}

/// The run view alone, as its own door serves it (`docs/ingest_status.md`
/// §6): the card's ask, where first pages of [`DB::facts_mine_page`] used
/// to carry the same rows among the facts.
///
/// One ask, one walk — [`fold_runs`] over the asker's own records, no
/// records page, no cursor, no places walk, no marks. A room watching an
/// ingest asks this on the lane's pings instead of re-pulling the whole
/// snapshot for a card; the rows and the clock are the same ones the
/// facts door's first page used to answer with.
#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct RunsPage {
	/// One row per run the asker's records belong to, newest first, at most
	/// [`MAX_RUNS`] — see [`RunRow`] for what each number means.
	pub runs: Vec<RunRow>,
	/// **The box's clock**, unix seconds — the unit of every stamp in the
	/// rows, so the card's news window and its "quiet for 4m" are
	/// subtractions of two box readings, never the browser's
	/// ([`MinePage::now`]'s own rule).
	pub now: u64,
}

/// How far back the run view reaches, in seconds (`docs/ingest_status.md`
/// §5's window, frozen at the proposal: a day). A run with a record newer
/// than this is news; everything older is history the room has stopped
/// drawing, and keeping it would let an old box's map grow with its
/// history.
pub(super) const RUN_WINDOW_SECS: u64 = 24 * 60 * 60;

/// At most this many runs on the runs door, newest [`RunRow::last`] first.
/// The view is a card stack, not a ledger: a busy box's eighth-newest run
/// is older than the window on any load a person watches.
const MAX_RUNS: usize = 8;

/// When the working map is swept of runs older than two windows — see
/// [`fold_runs`]. The mark doubles after every sweep, so the sweep's cost
/// is amortized one comparison per record.
const SWEEP_AT: usize = 256;

/// Owned records still crossing — the facts door's own first-page
/// question ([`MinePage::arriving`]), and the count the run view rode
/// until it got its own door ([`DB::runs_page`], `docs/ingest_status.md`
/// §6). One walk of everything the asker owns.
fn count_arriving(owned: &[LockedAtomic<Media>]) -> u64 {
	owned
		.iter()
		.filter(|locked| {
			let m = locked.rlock();
			m.still_arriving()
		})
		.count() as u64
}

/// The run view, in one place: one walk of `owner`'s records in, a row per
/// distinct non-empty `arrival.batch` out.
///
/// **One walk, and nothing stored.** Every count is derived on this pass —
/// an `arrival` look-up and two integer adds per record — so a run's
/// numbers can never go stale and a request that arrives mid-run reads the
/// same truth as every other. The first page of the facts door made this
/// same pass for [`Media::still_arriving`] alone before the runs got their own
/// door; the count it still makes is [`count_arriving`]'s, and neither
/// door pays for the other.
///
/// **The working map cannot grow with the box's history.** A run is
/// counted per distinct non-empty `arrival.batch`, and an old box holds
/// one per drop it ever saw — hundreds of thousands of entries if the
/// fold simply kept them all. So when the map passes its mark, entries
/// whose newest record is older than **two** windows are swept; a run
/// that has been silent for two windows is not one the view can draw
/// (`RUN_WINDOW_SECS`'s single-window filter runs at the end), and if
/// one wakes after that its counts restart from what lands next — the
/// card's honest "so far", never a wrong total. The mark doubles after
/// each sweep, so a sweep that keeps everything costs O(1) per record
/// and one that empties the map resets it.
///
/// The sweep's slack is the point of "two": records stream in id order,
/// so a run's older records are met before its newer ones, and a
/// single-window sweep could forget a live run mid-fold and count it
/// from its second half.
///
/// The runs' own state (`states`) attaches at the very end, one look-up
/// per listed row — `(owner, run)`, the asker's own entry and never
/// another account's: the plan, the box's clock (`seen`), the receipt, and
/// the verdict those plus the counts derive ([`plans::verdict`]).
fn fold_runs(
	owned: &[LockedAtomic<Media>],
	now: u64,
	states: &plans::RunStates,
	owner: &str,
) -> Vec<RunRow> {
	let mut runs: Vec<RunRow> = Vec::new();
	// run id → its row in `runs`, the one owner of the id's string
	let mut at: std::collections::HashMap<String, usize> = Default::default();
	// The row the previous record landed in. Records land in id order and
	// a run's parts land together, so this one compare replaces the hash
	// on almost every record — the map is consulted only when the run
	// changes. A sweep rebuilds the vector, so it clears this.
	let mut last: Option<usize> = None;
	let mut sweep_at = SWEEP_AT;
	for locked in owned {
		let m = locked.rlock();
		// The arrival answers two questions: is the record still crossing
		// (the one predicate's), and which run does it belong to
		let arrival = m.arrival.as_deref();
		let crossing = m.still_arriving();
		// An empty batch is the mount's write-through, not a run — and a
		// record with no arrival at all is older than the stamp
		let Some(batch) = arrival.map(|a| a.batch.as_str()).filter(|b| !b.is_empty()) else {
			continue;
		};
		let i = match last {
			Some(i) if runs[i].run.as_str() == batch => i,
			_ => match at.get(batch) {
				Some(i) => *i,
				None => {
					runs.push(RunRow {
						run: batch.to_owned(),
						files: 0,
						crossing: 0,
						bytes: 0,
						first: u64::MAX,
						last: 0,
						plan_files: None,
						plan_bytes: None,
						verdict: plans::Verdict::Live,
						seen: None,
						receipt: None,
						shown: false,
					});
					at.insert(batch.to_owned(), runs.len() - 1);
					if at.len() >= sweep_at {
						runs = sweep(runs, &mut at, now);
						last = None;
						sweep_at = (at.len() * 2).max(SWEEP_AT);
					}
					match at.get(batch) {
						Some(i) => *i,
						// The sweep forgot it: this record is older than two
						// windows, so it belongs to no run the view can draw
						None => continue,
					}
				},
			},
		};
		runs[i].landed(m.created, m.meta.size, crossing);
		last = Some(i);
	}

	let mut runs: Vec<RunRow> = runs
		.into_iter()
		.filter(|row| now.saturating_sub(row.last) < RUN_WINDOW_SECS)
		.collect();
	// Newest first; the id breaks a tie so two records stamped in the same
	// second answer in a stable order on every request
	runs.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.run.cmp(&b.run)));
	runs.truncate(MAX_RUNS);
	// The verdict is derived here, per read, from the records above and the
	// run's own state ([`plans::verdict`]) — never stored, so a box that
	// missed an end or a receipt can't serve a stale word. `crossing` is
	// deliberately not part of it: a `done` run whose naming leg hasn't
	// landed yet is the normal shape, not a broken one.
	let quiet = plans::quiet_secs();
	for row in runs.iter_mut() {
		let state = states.get(owner, &row.run);
		if let Some(state) = state {
			row.plan_files = state.files;
			row.plan_bytes = state.bytes;
			row.seen = (state.seen > 0).then_some(state.seen);
			row.receipt = state.receipt.as_ref().map(ReceiptRow::from);
			row.shown = state.shown.is_some();
		}
		row.verdict = plans::verdict(state, now, row.files, row.last, quiet);
	}
	runs
}

/// [`fold_runs`]'s sweep: forget every run that has been silent for two
/// windows, rebuilding the index beside the vector so the two can't
/// disagree about where a row lives.
fn sweep(
	runs: Vec<RunRow>,
	at: &mut std::collections::HashMap<String, usize>,
	now: u64,
) -> Vec<RunRow> {
	let mut kept = Vec::with_capacity(runs.len());
	at.clear();
	for row in runs {
		if now.saturating_sub(row.last) < 2 * RUN_WINDOW_SECS {
			at.insert(row.run.clone(), kept.len());
			kept.push(row);
		}
	}
	kept
}

impl RunRow {
	/// One more record of this run: a file, its bytes, maybe a crossing,
	/// and its `created` widened into the run's span. `#[inline]` because
	/// debug builds don't, and this is the fold's per-record cost.
	#[inline]
	fn landed(&mut self, created: u64, size: u64, crossing: bool) {
		self.files += 1;
		self.bytes += size;
		self.crossing += u64::from(crossing);
		self.first = self.first.min(created);
		self.last = self.last.max(created);
	}
}

/// Where one record lives (`docs/room.md` §2's `facts/places` row): the
/// tree layout, the machine strip, the mtime clock and the resolve
/// readout all read off this.
#[derive(Serialize, Deserialize, Debug)]
pub struct PlacesRow {
	pub id: MediaId,
	/// The tree's own words — `hosts/<machine>/<dirs…>/<name>`, the
	/// asker's own entries only, capped like [`DB::places_of`] caps.
	pub paths: Vec<String>,
	/// The newest tree-file mtime for the record, **seconds** since epoch
	/// — the same reading the `mtime` clock answers by
	/// ([`DB::mtimes_by_record`]); absent when no machine ever said.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub mtime: Option<u64>,
}

#[derive(Serialize, Deserialize, Default, Debug)]
#[serde(default)]
pub struct PlacesPage {
	/// Only the records some tree of the asker's names — so a page is
	/// **sparse**: it can carry fewer rows than `limit`, or none at all,
	/// and still have pages after it. Resume by [`PlacesPage::next`], never
	/// by the last row's id.
	pub rows: Vec<PlacesRow>,
	/// Ids remain past `next`.
	pub more: bool,
	/// The last id this page **examined** — the cursor, which runs ahead of
	/// the last row whenever the ids in between named nothing. Absent when
	/// the page examined nothing at all (the end of the range).
	#[serde(skip_serializing_if = "Option::is_none")]
	pub next: Option<MediaId>,
}

impl DB {
	/// One page of `owner`'s own records' facts, ascending by id, resumed
	/// strictly past `after`. Records that don't know their full hash yet
	/// sit out until the boot migration fills them in, like the
	/// librarian's feed — and so do the ones still on their way in
	/// ([`Media::still_arriving`]), counted into `arriving` instead.
	///
	/// One walk of the cursor index's range, `limit` rows deep and then
	/// one id further to know whether to say `more` — the ids are already
	/// ascending, so there is nothing to materialize and nothing to sort.
	/// `arriving` is the whole-corpus question here and it is asked on the
	/// first page only ([`count_arriving`]) — with the box's clock
	/// ([`MinePage::now`]), so every stamp in that answer speaks in one
	/// time. **The runs are not on this page**: they have their own small
	/// door ([`DB::runs_page`], `docs/ingest_status.md` §6).
	pub fn facts_mine_page(
		&self,
		owner: &str,
		after: Option<MediaId>,
		limit: usize,
	) -> MinePage {
		let limit = limit.clamp(1, MAX_PAGE);
		let first = after.is_none();
		// One clock for the page: `now` and every stamp in the runs door's
		// answer are readings of this same box clock, never a client's.
		let now = get_secs();
		// The first page's whole-corpus question: how many of the asker's
		// records are still crossing. One walk; every page after pays none
		// of it, and the runs are not asked for here at all (they have their
		// own door, `docs/ingest_status.md` §6).
		let arriving = first.then(|| count_arriving(&self.owned(owner)));
		let mut rows: Vec<MineRow> = Vec::new();
		let mut more = false;
		for id in self.owner_ids_after(owner, after) {
			let Some(locked) = self.get(id) else { continue };
			let m = locked.rlock();
			if m.still_arriving() {
				continue;
			}
			let Some(b3) = m.meta.b3().map(|b3| b3.hex()) else {
				continue;
			};
			if rows.len() == limit {
				// One qualifying id past the page: that, and only that, is
				// what `more` promises
				more = true;
				break;
			}
			let probe = m.meta.probe.as_ref();
			rows.push(MineRow {
				id: m.id,
				b3,
				name: m.name.clone(),
				kind: KindFacet::word_of(&m).into(),
				size: m.meta.size,
				created: m.created,
				taken: m.taken,
				arrival: m.arrival.as_deref().cloned(),
				counted: m.counted,
				w: probe.and_then(|p| p.width),
				h: probe.and_then(|p| p.height),
				dur: probe.and_then(|p| p.duration),
			});
		}
		MinePage {
			rows,
			more,
			arriving,
			now: first.then_some(now),
		}
	}

	/// The asker's runs, and nothing else: one walk of `owner`'s records
	/// ([`fold_runs`]) answers the run view — no records page, no cursor,
	/// no places walk, no marks. The card's own door, where a snapshot
	/// re-pull used to pay every facts page and the whole places walk for
	/// the same numbers (`docs/ingest_status.md` §6).
	///
	/// Owner-scoped like [`DB::facts_mine_page`]: every row is derived from
	/// `owner`'s own records, and the run's stored state ([`plans`]) is
	/// looked up per row — a run id only ever appears under the owner whose
	/// records carry it, and the lookup hands over that owner's own plan,
	/// clock and receipt.
	pub fn runs_page(&self, owner: &str) -> RunsPage {
		let now = get_secs();
		RunsPage {
			runs: fold_runs(&self.owned(owner), now, &self.run_states, owner),
			now,
		}
	}

	/// One page of where `owner`'s records live — only records at least one
	/// of their own tree entries names, so a loose upload is honestly
	/// absent rather than a row of nothing.
	///
	/// That absence is **this view's** rule, not [`DB::place_facts_of`]'s:
	/// the function answers the box's own clock for a record no entry of
	/// the asker's names, and a row that is only a clock is not a place.
	///
	/// **A page is a range of ids, not a count of rows.** It examines the
	/// `limit` ids that follow `after` and answers whatever of them the
	/// tree names, which on a corpus where most records were dropped
	/// rather than ingested is far fewer than `limit` — sometimes none.
	/// That is what keeps the work per request bounded by the page
	/// instead of by the box: [`DB::place_facts_of`] is one blob-index
	/// lookup per id, and the id range is one scan on the cursor index.
	/// The cursor to resume from is [`PlacesPage::next`] — the last id
	/// *examined*, which runs ahead of the last row — and `more` says
	/// whether ids remain past it, so a client keeps asking through the
	/// empty stretches (`docs/room.md` §2).
	pub fn facts_places_page(
		&self,
		owner: &str,
		after: Option<MediaId>,
		limit: usize,
	) -> PlacesPage {
		let limit = limit.clamp(1, MAX_PAGE);
		let ids: Vec<MediaId> = self.owner_ids_after(owner, after).take(limit).collect();
		let next = ids.last().copied();
		let more =
			next.is_some_and(|next| self.owner_ids_after(owner, Some(next)).next().is_some());
		let mut facts = self.place_facts_of(owner, &ids);
		let rows: Vec<PlacesRow> = ids
			.iter()
			.filter_map(|id| {
				let (paths, mtime) = facts.remove(id)?;
				// The place view's own drop: a record no entry of the asker's
				// names has no place to list. Its clock is still answered
				// ([`DB::place_facts_of`]) — the row is what goes, not the
				// reading.
				(!paths.is_empty()).then_some(PlacesRow {
					id: *id,
					paths,
					mtime,
				})
			})
			.collect();
		PlacesPage { rows, more, next }
	}
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::db::{
		Arrival,
		meta::FileMeta,
		tree::{EntryKind, Stat, Tree},
	};

	/// One record with bytes of its own, so nothing dedups into anything
	/// else. An empty `name` plus an ingest arrival is the "still crossing"
	/// shape ([`Media::still_arriving`]).
	fn seed(db: &mut DB, id: u64, name: &str, owner: &str) -> MediaId {
		let media = Media {
			id: id.into(),
			name: name.into(),
			meta: FileMeta::from(&id.to_le_bytes().to_vec()),
			arrival: Some(Box::new(Arrival::ingested("run"))),
			..Default::default()
		};
		db.add(media, owner.into());
		id.into()
	}

	/// [`seed`] with the record's own clock set — the run view's window and
	/// ordering need a hand-held time, and `DB::add` stamps `now`.
	fn seed_at(db: &mut DB, id: u64, batch: &str, created: u64, name: &str) -> MediaId {
		let media = Media {
			id: id.into(),
			name: name.into(),
			meta: FileMeta::from(&id.to_le_bytes().to_vec()),
			arrival: Some(Box::new(Arrival::ingested(batch))),
			..Default::default()
		};
		db.add(media, "anna".into()).wlock().created = created;
		id.into()
	}

	/// A tree entry naming a record's bytes, at `hosts/<dirs…>/<name>`,
	/// journaled by `who` with `mtime` in **nanoseconds**.
	fn file_at(db: &mut DB, id: MediaId, dirs: &[&str], name: &str, who: &str, mtime: u64) {
		let b3 = db.get(id).unwrap().rlock().meta.b3().unwrap();
		let parent = db
			.tree_mut()
			.ensure_path(Tree::root(), dirs.iter().copied(), who)
			.unwrap();
		db.tree_mut()
			.upsert(
				parent,
				name,
				Stat {
					kind: EntryKind::File,
					blob: Some(b3),
					size: 1,
					mtime,
					pool: None,
				},
				who,
			)
			.unwrap();
	}

	/// The door pages a **range of ids**, not the box: what page two
	/// answers can't depend on how much sits outside it. Fifty records,
	/// paged ten at a time, must reassemble into exactly the one answer the
	/// whole-corpus door gave — same rows, same order, nobody else's
	/// records anywhere near it — and the `arriving` count, the one
	/// whole-corpus question left, rides the first page only.
	#[test]
	fn facts_pages_are_cursored_without_touching_the_rest_of_the_box() {
		let mut db = DB::default();
		for id in 1..=50u64 {
			// Two sit out as still crossing (no name yet), one because it
			// doesn't know its own hash
			match id {
				7 | 19 => seed(&mut db, id, "", "anna"),
				23 => {
					db.add(
						Media {
							id: id.into(),
							name: "hashless.bin".into(),
							meta: FileMeta::default(),
							..Default::default()
						},
						"anna".into(),
					);
					id.into()
				},
				_ => seed(&mut db, id, &format!("{id}.bin"), "anna"),
			};
		}
		// Somebody else's fifty, on the same box
		for id in 100..=150u64 {
			seed(&mut db, id, &format!("{id}.bin"), "bob");
		}

		let expected: Vec<MediaId> = (1..=50u64)
			.filter(|id| ![7, 19, 23].contains(id))
			.map(MediaId::from)
			.collect();

		// The whole answer, in one page — the golden the pages must equal
		let whole = db.facts_mine_page("anna", None, MAX_PAGE);
		let whole_ids: Vec<MediaId> = whole.rows.iter().map(|r| r.id).collect();
		assert_eq!(whole_ids, expected, "ascending by id, nobody else's");
		assert!(!whole.more);
		assert_eq!(whole.arriving, Some(2), "the two still crossing, counted");

		// …and the same answer, ten at a time
		let mut paged: Vec<MediaId> = Vec::new();
		let mut after = None;
		let mut pages = 0;
		loop {
			let page = db.facts_mine_page("anna", after, 10);
			pages += 1;
			// …and the runs are not this door's at all: they have their own
			// (`runs_page`), so no page of the facts carries them.
			if pages == 1 {
				assert_eq!(page.arriving, Some(2), "page one counts");
			} else {
				assert_eq!(page.arriving, None, "and nobody after it does");
			}
			assert!(page.rows.len() <= 10);
			paged.extend(page.rows.iter().map(|r| r.id));
			after = page.rows.last().map(|r| r.id);
			if !page.more {
				break;
			}
			assert_eq!(page.rows.len(), 10, "`more` means the page was full");
		}
		assert_eq!(paged, expected, "the pages reassemble the whole answer");
		assert_eq!(pages, 5, "47 rows, ten a page");

		// A row is the record's own facts, unchanged by where in the paging
		// it landed
		let mid = db.facts_mine_page("anna", Some(30u64.into()), 1);
		assert_eq!(mid.rows[0].id, MediaId::from(31u64));
		assert_eq!(mid.rows[0].name, "31.bin");
		assert_eq!(mid.rows[0].b3.len(), 64, "lowercase hex");
		assert!(mid.more);

		// The end of the range is honest about being the end
		let end = db.facts_mine_page("anna", Some(50u64.into()), 10);
		assert!(end.rows.is_empty() && !end.more && end.arriving.is_none());

		// And somebody who owns nothing gets nothing, not everybody's
		let nobody = db.facts_mine_page("nina", None, 10);
		assert!(nobody.rows.is_empty() && !nobody.more);
		assert_eq!(nobody.arriving, Some(0));
	}

	/// The runs have their own door (`docs/ingest_status.md` §6): one ask
	/// answers the run view off one walk — no records, no cursor, no places
	/// walk — and it is owner-scoped like the facts pages. The rows are the
	/// asker's own records' runs, and a run id another owner's records also
	/// carry is answered from **his** records, never theirs.
	#[test]
	fn the_runs_door_answers_one_owners_run_view_without_a_page() {
		let mut db = DB::default();
		for id in 1..=50u64 {
			match id {
				7 | 19 => seed(&mut db, id, "", "anna"),
				23 => {
					db.add(
						Media {
							id: id.into(),
							name: "hashless.bin".into(),
							meta: FileMeta::default(),
							..Default::default()
						},
						"anna".into(),
					);
					id.into()
				},
				_ => seed(&mut db, id, &format!("{id}.bin"), "anna"),
			};
		}
		// bob's own run, under his own id: the same door, his counts
		let now = get_secs();
		for id in 100..=150u64 {
			db.add(
				Media {
					id: id.into(),
					name: format!("{id}.bin"),
					meta: FileMeta::from(&id.to_le_bytes().to_vec()),
					arrival: Some(Box::new(Arrival::ingested("bob_run"))),
					..Default::default()
				},
				"bob".into(),
			)
			.wlock()
			.created = now - 10;
		}
		db.run_states.insert("anna", "run", plans::RunState {
			files: Some(60),
			bytes: Some(600),
			at: now - 30,
			seen: now - 5,
			..Default::default()
		});

		// anna's: one row — id 23 carries no arrival stamp at all — two of
		// its records still crossing, sizes summed, the span from `created`,
		// her plan attached and the box's clock beside it
		let page = db.runs_page("anna");
		assert!(page.now.abs_diff(now) <= 1, "a box clock, not a guess");
		assert_eq!(page.runs.len(), 1, "one run id, one row");
		let row = &page.runs[0];
		assert_eq!(row.run, "run");
		assert_eq!(row.files, 49, "every record that rode the run");
		assert_eq!(row.crossing, 2, "of those, the nameless two");
		assert_eq!(row.bytes, 49 * 8, "8 synthetic bytes each");
		assert!(row.first <= row.last, "a span, oldest to newest");
		assert_eq!((row.plan_files, row.plan_bytes), (Some(60), Some(600)));
		assert_eq!(row.verdict, plans::Verdict::Live, "heard from, plan unmet");
		assert_eq!(row.seen, Some(now - 5));

		// bob's row is his own records under his own id — his counts, and no
		// plan he never announced (the state attaches by id, per owner)
		let bobs = db.runs_page("bob");
		assert_eq!(bobs.runs.len(), 1, "his id, his row");
		assert_eq!(bobs.runs[0].run, "bob_run");
		assert_eq!((bobs.runs[0].files, bobs.runs[0].crossing), (51, 0));
		assert!(bobs.runs[0].plan_files.is_none(), "nobody announced one");

		// and a person with no records gets an empty view, honestly, with
		// the clock the card ages its rows by
		let nobody = db.runs_page("nina");
		assert!(nobody.runs.is_empty());
		assert!(nobody.now > 0);
	}

	/// A run row carries **this member's** own word that the card was shown
	/// (`docs/ingest_status.md` §4) — the box keeps it, so the same run is
	/// quiet on the member's phone after their laptop has seen it. Unsaid is
	/// `false`, an answer of its own; the same run id under another owner is
	/// another person's card and shares none of it.
	#[test]
	fn the_run_view_carries_each_members_own_shown_word() {
		let mut db = DB::default();
		let now = get_secs();
		for (id, owner) in [(1u64, "anna"), (2u64, "bob")] {
			db.add(
				Media {
					id: id.into(),
					name: format!("{id}.bin"),
					meta: FileMeta::from(&id.to_le_bytes().to_vec()),
					arrival: Some(Box::new(Arrival::ingested("run"))),
					..Default::default()
				},
				owner.into(),
			)
			.wlock()
			.created = now - 10;
		}

		// Nobody has said anything yet: the row says so
		assert!(!db.runs_page("anna").runs[0].shown);

		// anna's own screen saw it: her row is marked…
		db.note_run_shown("anna", "run");
		assert!(db.runs_page("anna").runs[0].shown);
		// …and bob, walking the very same id, has shown nothing
		assert!(!db.runs_page("bob").runs[0].shown);
	}

	/// The run view is the records folded, never a counter: the arithmetic
	/// (`files`, `crossing`, `bytes`, `first`, `last`), the window, the
	/// order (newest first) and the cap (8) all fall out of the runs door's
	/// one pass ([`DB::runs_page`]) — and an empty `arrival.batch` is not a
	/// run at all (`docs/ingest_status.md` §5).
	#[test]
	fn the_run_view_folds_the_records_with_a_window_and_a_cap() {
		let mut db = DB::default();
		let now = 1_758_096_000u64;

		// One run of three records, two of them still crossing: sizes sum,
		// the span is the oldest and newest `created`
		seed_at(&mut db, 1, "run_span", now - 300, "a.bin");
		seed_at(&mut db, 2, "run_span", now - 200, "");
		seed_at(&mut db, 3, "run_span", now - 100, "");

		// A run whose newest record is older than the window is history
		seed_at(&mut db, 4, "run_stale", now - RUN_WINDOW_SECS, "old.bin");

		// The mount's write-through: bytes landed with an empty batch. It
		// is not a run — and a nameless one still counts as arriving
		seed_at(&mut db, 5, "", now - 50, "");
		// A record from before the stamp at all: neither
		seed_at(&mut db, 6, "", now - 50, "old-world.bin");
		db.get(MediaId::from(6u64)).unwrap().wlock().arrival = None;

		// A drop's own batch is a run too — the view keys on the id, not
		// on the verb — and ten one-record runs to fill the cap
		seed_at(&mut db, 7, "drop_t1_ab12", now - 10, "photo.jpg");
		for i in 0..10u64 {
			seed_at(
				&mut db,
				100 + i,
				&format!("run_{i:02}"),
				now - 60 * (i + 1),
				"x.bin",
			);
		}

		// Where a run was heard from its plan and clock attach, whole or half;
		// nowhere else does a row grow one. `seen` sits inside the quiet
		// window here, so both rows read live.
		db.run_states.insert("anna", "run_span", plans::RunState {
			files: Some(9),
			bytes: Some(900),
			at: now - 100,
			seen: now - 50,
			..Default::default()
		});
		db.run_states.insert("anna", "run_00", plans::RunState {
			bytes: Some(4096),
			at: now - 60,
			seen: now - 60,
			..Default::default()
		});

		let owned = db.owned("anna");
		let runs = fold_runs(&owned, now, &db.run_states, "anna");

		assert_eq!(
			count_arriving(&owned),
			3,
			"two crossing in run_span, one write-through"
		);
		assert_eq!(
			runs.iter().map(|r| r.run.as_str()).collect::<Vec<_>>(),
			vec![
				"drop_t1_ab12",
				"run_00",
				"run_span",
				"run_01",
				"run_02",
				"run_03",
				"run_04",
				"run_05"
			],
			"newest first, capped at eight, the stale and the batchless out"
		);

		// The span's own arithmetic: files, the nameless of them, bytes
		// summed, and the oldest-to-newest `created` span
		let span = &runs[2];
		assert_eq!((span.files, span.crossing, span.bytes), (3, 2, 24));
		assert_eq!((span.first, span.last), (now - 300, now - 100));
		assert_eq!(
			(span.plan_files, span.plan_bytes),
			(Some(9), Some(900)),
			"the plan attached where it was announced"
		);

		// The browser's own drop is its batch's run; a plan rides it only
		// when a file announced one, and this seeded one never did
		assert_eq!(runs[0].run, "drop_t1_ab12");
		assert_eq!((runs[0].files, runs[0].crossing), (1, 0));
		assert!(runs[0].plan_files.is_none() && runs[0].plan_bytes.is_none());
		// Half a plan stays half, and no plan grows no fields
		assert_eq!((runs[1].plan_files, runs[1].plan_bytes), (None, Some(4096)));
		assert_eq!((runs[3].plan_files, runs[3].plan_bytes), (None, None));
		// …and the verdict rides the same look-up: heard from inside the
		// window, no end, plan unmet — live, and `seen` is the box's clock
		assert_eq!(span.verdict, plans::Verdict::Live);
		assert_eq!(span.seen, Some(now - 50));
		assert_eq!(runs[3].verdict, plans::Verdict::Live, "no entry at all");
		assert_eq!(runs[3].seen, None, "and no clock to age it by");

		// The window's edge, on its own: a record one second inside
		// survives, one at the boundary does not
		let mut edge = DB::default();
		seed_at(&mut edge, 1, "run_in", now - RUN_WINDOW_SECS + 1, "in.bin");
		seed_at(&mut edge, 2, "run_out", now - RUN_WINDOW_SECS, "out.bin");
		let runs = fold_runs(&edge.owned("anna"), now, &edge.run_states, "anna");
		assert_eq!(runs.len(), 1);
		assert_eq!(runs[0].run, "run_in");
	}

	/// The study's run A, whole and by name: 1078 records, 702 of them
	/// still crossing names, a 111 B receipt — and the row reads **done**.
	/// `crossing` is a number here, never a gate: dacru files the naming
	/// leg last by design, so a finished run with hundreds of unnamed
	/// records is the normal shape, not a broken one.
	#[test]
	fn a_receipt_is_done_however_many_records_are_still_crossing() {
		let mut db = DB::default();
		let now = 1_790_120_000u64;
		for id in 1..=1078u64 {
			let name = if id <= 702 { "" } else { "photo.jpg" };
			seed_at(&mut db, id, "ingest_run_a", now - 86, name);
		}
		db.run_states
			.insert("anna", "ingest_run_a", plans::RunState {
				files: Some(1078),
				bytes: Some(111_000_000),
				at: now - 86,
				seen: now - 41,
				receipt: Some(plans::Receipt {
					host: "anna-laptop".into(),
					path: "hosts/anna-laptop/.receipts/run_a.txt".into(),
					hash: "ab".repeat(32),
					size: 111,
					at: now - 41,
				}),
				..Default::default()
			});
		let runs = fold_runs(&db.owned("anna"), now, &db.run_states, "anna");
		assert_eq!(
			count_arriving(&db.owned("anna")),
			702,
			"the nameless are still counted by the page that asks"
		);
		let row = &runs[0];
		assert_eq!((row.files, row.crossing), (1078, 702));
		assert_eq!(row.verdict, plans::Verdict::Done, "…and the row is done");
		assert_eq!(row.seen, Some(now - 41));
		let receipt = row.receipt.as_ref().expect("the receipt rides the row");
		assert_eq!((receipt.host.as_str(), receipt.size), ("anna-laptop", 111));
		// The wire says it whole — the client draws the word, not a guess
		let json = serde_json::to_value(row).unwrap();
		assert_eq!(json["verdict"], "done");
		assert_eq!(
			json["receipt"]["path"],
			"hosts/anna-laptop/.receipts/run_a.txt"
		);
		assert_eq!(json["receipt"]["size"], 111);
	}

	/// The runs door's clock and its verdicts: one `now` serves every row,
	/// and the three rows read as the box's own words — live, sent, stopped —
	/// never as a client's arithmetic on its own clock.
	#[test]
	fn the_runs_door_carries_the_boxes_clock_and_its_verdicts() {
		let mut db = DB::default();
		let now = get_secs();
		seed_at(&mut db, 1, "run_live", now - 20, "a.bin");
		seed_at(&mut db, 2, "run_sent", now - 20, "b.bin");
		seed_at(&mut db, 3, "run_stopped", now - 20, "c.bin");
		db.run_states.insert("anna", "run_live", plans::RunState {
			at: now - 20,
			seen: now - 4,
			..Default::default()
		});
		db.run_states.insert("anna", "run_sent", plans::RunState {
			files: Some(1),
			bytes: Some(8),
			at: now - 20,
			seen: now - 4,
			..Default::default()
		});
		db.run_states
			.insert("anna", "run_stopped", plans::RunState {
				at: now - 20,
				seen: now - plans::DEFAULT_RUN_QUIET_SECS - 1,
				..Default::default()
			});

		let page = db.runs_page("anna");
		assert!(page.now.abs_diff(now) <= 1, "a clock, not a made-up number");
		let by_run = |run: &str| page.runs.iter().find(|r| r.run == run).unwrap();
		assert_eq!(by_run("run_live").verdict, plans::Verdict::Live);
		assert_eq!(by_run("run_live").seen, Some(now - 4));
		assert_eq!(
			by_run("run_sent").verdict,
			plans::Verdict::Sent,
			"a met plan is sent"
		);
		assert_eq!(by_run("run_stopped").verdict, plans::Verdict::Stopped);
	}

	/// The facts page keeps its own clock and its own count, and **none of
	/// the runs**: they have their own door (`DB::runs_page`,
	/// `docs/ingest_status.md` §6), so page one carries no `runs` key at all
	/// and page two carries neither the clock nor the count.
	#[test]
	fn the_facts_page_carries_its_clock_and_none_of_the_runs() {
		let mut db = DB::default();
		let now = get_secs();
		seed_at(&mut db, 1, "run_live", now - 20, "a.bin");

		let page = db.facts_mine_page("anna", None, 10);
		let at = page.now.expect("page one carries the box's clock");
		assert!(at.abs_diff(now) <= 1, "a clock, not a made-up number");
		assert_eq!(page.arriving, Some(0), "the record is named; none cross");
		let json = serde_json::to_value(&page).unwrap();
		assert!(
			json.get("runs").is_none(),
			"the runs have one door: {json:#}"
		);

		// Page two says none of it: one clock, one count, one first page
		let two = db.facts_mine_page("anna", Some(1u64.into()), 10);
		assert_eq!(two.now, None);
		assert_eq!(two.arriving, None);
	}

	/// The wire shape, pinned: the plan's fields are **omitted** when absent
	/// — never a zero, which the room would draw as a finished run — while
	/// `shown` is always there, because `false` is an answer (nobody has said
	/// the card was shown) and not a missing field.
	#[test]
	fn a_run_row_omits_the_plan_it_does_not_have() {
		let bare = RunRow {
			run: "ingest_t1_x9y8".into(),
			files: 3,
			crossing: 1,
			bytes: 30,
			first: 10,
			last: 20,
			plan_files: None,
			plan_bytes: None,
			verdict: plans::Verdict::Live,
			seen: None,
			receipt: None,
			shown: false,
		};
		assert_eq!(
			serde_json::to_value(&bare).unwrap(),
			serde_json::json!({
				"run": "ingest_t1_x9y8",
				"files": 3,
				"crossing": 1,
				"bytes": 30,
				"first": 10,
				"last": 20,
				"verdict": "live",
				"shown": false,
			})
		);

		let planned = RunRow {
			plan_files: Some(3412),
			plan_bytes: Some(138412032000u64),
			seen: Some(1_758_096_000),
			shown: true,
			..bare
		};
		assert_eq!(
			serde_json::to_value(&planned).unwrap(),
			serde_json::json!({
				"run": "ingest_t1_x9y8",
				"files": 3,
				"crossing": 1,
				"bytes": 30,
				"first": 10,
				"last": 20,
				"plan_files": 3412,
				"plan_bytes": 138412032000u64,
				"verdict": "live",
				"seen": 1_758_096_000,
				"shown": true,
			})
		);

		// A default page says nothing the old clients did not already hear,
		// and the runs door's own default says nothing about anybody
		assert_eq!(
			serde_json::to_value(MinePage::default()).unwrap(),
			serde_json::json!({ "rows": [], "more": false })
		);
		assert_eq!(
			serde_json::to_value(RunsPage::default()).unwrap(),
			serde_json::json!({ "runs": [], "now": 0 })
		);
	}

	/// The runs door's fold must not cost more than the count beside it
	/// (`docs/ingest_status.md` §6's measure: one `owned()` walk, the same
	/// one `arriving` pays — never a second corpus pass). A second, not a
	/// benchmark — the assert is there to fail loudly if a whole-box pass
	/// ever creeps back into the door, not to measure it. `#[ignore]`d like
	/// the places cliff — run it with
	/// `cargo test -p kurji facts_mine:: -- --ignored --nocapture`.
	#[test]
	#[ignore]
	fn the_runs_doors_fold_stays_within_the_count_beside_it() {
		use std::time::{Duration, Instant};

		let records = 200_000u64;
		let mut db = DB::default();
		let built = Instant::now();
		for id in 1..=records {
			// One run per forty records — a busy box's shape, and every run
			// long out of the window, so the working map must sweep instead
			// of growing with the corpus
			seed_at(
				&mut db,
				id,
				&format!("run_{:05}", id / 40),
				1_600_000_000 + id,
				"x.bin",
			);
		}
		println!("built in {:?}", built.elapsed());

		let owned = db.owned("anna");
		let now = 1_600_000_000 + records * 10;

		// The count the facts page still pays, on the same owned vec
		let asked = Instant::now();
		let counted = count_arriving(&owned);
		let count_took = asked.elapsed();

		let asked = Instant::now();
		let runs = fold_runs(&owned, now, &db.run_states, "anna");
		let fold_took = asked.elapsed();
		println!(
			"count: {count_took:?} ({counted}), fold: {fold_took:?} ({} run(s))",
			runs.len()
		);
		assert!(
			fold_took < count_took * 4 + Duration::from_millis(50),
			"the runs door's fold took {fold_took:?} against the count's {count_took:?} — \
			 something beyond the pass is paying for itself on every ask"
		);
	}

	/// Rows exist only for records a tree of the asker's names, so a page
	/// over an id range is **sparse** — it can answer fewer rows than
	/// `limit`, or none at all, and still have pages behind it. That is
	/// what `next` is for: the last id *examined*, which runs ahead of the
	/// last row. Walking it must land on exactly the named records, with
	/// the two scopings [`DB::places_of`] has always held — another
	/// person's journal of the same bytes is theirs, and an ingest's
	/// `.receipts` is machine matter rather than a place.
	#[test]
	fn a_places_page_is_sparse_and_carries_next() {
		let mut db = DB::default();
		for id in 1..=30u64 {
			seed(&mut db, id, &format!("{id}.bin"), "anna");
		}
		// Five of the thirty sit somewhere, spread so most pages are thin
		let named = [3u64, 4, 17, 22, 30];
		for id in named {
			file_at(
				&mut db,
				id.into(),
				&["hosts", "laptop", "Downloads"],
				&format!("{id}.bin"),
				"anna",
				id * 1_000_000_000,
			);
		}
		// The same bytes, twice more: nina's own journal of one of them, and
		// an ingest receipt of another. Neither is a place anna may see.
		file_at(
			&mut db,
			4u64.into(),
			&["hosts", "pc", "Secrets"],
			"hers.bin",
			"nina",
			9_000_000_000,
		);
		file_at(
			&mut db,
			17u64.into(),
			&["hosts", "laptop", ".receipts"],
			"run.json",
			"anna",
			18_000_000_000,
		);

		let mut seen: Vec<(MediaId, Vec<String>, Option<u64>)> = Vec::new();
		let mut after = None;
		let mut pages = 0;
		let mut thin = 0;
		loop {
			let page = db.facts_places_page("anna", after, 10);
			pages += 1;
			assert!(page.rows.len() <= 10);
			if page.rows.len() < 10 && page.more {
				thin += 1;
			}
			for row in &page.rows {
				seen.push((row.id, row.paths.clone(), row.mtime));
			}
			assert_eq!(
				page.next,
				Some(MediaId::from((pages * 10).min(30) as u64)),
				"the cursor is the last id examined, not the last row"
			);
			after = page.next;
			if !page.more {
				break;
			}
		}
		assert_eq!(pages, 3, "thirty ids, ten a page");
		assert!(thin > 0, "a page carried fewer rows than its limit");

		// The union over the pages is exactly the named five
		assert_eq!(
			seen.iter().map(|(id, ..)| *id).collect::<Vec<_>>(),
			named
				.iter()
				.map(|id| MediaId::from(*id))
				.collect::<Vec<_>>()
		);
		for (id, paths, mtime) in &seen {
			let n = id.inner();
			assert_eq!(
				paths,
				&[format!("hosts/laptop/Downloads/{n}.bin")],
				"{id:?}"
			);
			// Every machine's clock, newest wins, seconds on the wire — the
			// same reading the `mtime` filter answers by, so it reads the
			// entries a *place* never would: nina's journal of the same bytes
			// (9 s) and the ingest's own receipt (18 s) both count as a
			// machine having written them.
			let newest = match n {
				4 => 9,
				17 => 18,
				_ => n,
			};
			assert_eq!(*mtime, Some(newest), "{id:?}");
		}

		// Past the end: nothing examined, nothing to resume from
		let end = db.facts_places_page("anna", Some(30u64.into()), 10);
		assert!(end.rows.is_empty() && !end.more && end.next.is_none());

		// nina's own entry is hers alone — she owns none of these records,
		// so the door tells her nothing about them
		let hers = db.facts_places_page("nina", None, 10);
		assert!(hers.rows.is_empty() && !hers.more && hers.next.is_none());
	}

	/// **The clock half is not asker-scoped.** A record whose every tree
	/// entry belongs to somebody else (or sits in an ingest's `.receipts`)
	/// has no **place** the asker may see — and still has a machine behind
	/// it. [`DB::place_facts_of`] answers the box's own clock for it
	/// ([`DB::mtimes_by_record`]'s reading, the one the `mtime` filter
	/// answers by) rather than nothing; the place *views* drop the row, the
	/// function never drops the reading.
	#[test]
	fn a_records_clock_stands_when_every_place_of_it_is_someone_elses() {
		let mut db = DB::default();
		let id = seed(&mut db, 1, "1.bin", "anna");
		// Nina's journal of anna's bytes, and an ingest receipt under anna's
		// own name: neither is a place anna may see.
		file_at(
			&mut db,
			id,
			&["hosts", "pc", "Secrets"],
			"hers.bin",
			"nina",
			9_000_000_000,
		);
		file_at(
			&mut db,
			id,
			&["hosts", "pc", ".receipts"],
			"run.json",
			"anna",
			18_000_000_000,
		);

		let facts = db.place_facts_of("anna", &[id]);
		let (paths, mtime) = facts
			.get(&id)
			.expect("the record's own clock is still an answer");
		assert!(paths.is_empty(), "no entry of anna's names a place");
		// One reading, two prices: the page-priced half and the whole-box
		// walk must say the same thing of every record, placed or not.
		assert_eq!(*mtime, db.mtimes_by_record().get(&id).copied());
		assert_eq!(
			*mtime,
			Some(18),
			"the box's own reading — newest entry, receipts included"
		);
	}

	/// **The place view's own rule, not the function's.** A record whose
	/// every tree entry belongs to somebody else (or sits in an ingest's
	/// `.receipts`) has no place the asker may see, so `facts/places` lists
	/// no row for it — even though [`DB::place_facts_of`] answers the box's
	/// own clock for it all the same (the cell above). The drop is the
	/// view's, and what it drops is the row.
	#[test]
	fn a_places_page_lists_no_row_for_a_record_no_entry_of_the_askers_names() {
		let mut db = DB::default();
		let named = seed(&mut db, 1, "1.bin", "anna");
		let theirs = seed(&mut db, 2, "2.bin", "anna");
		file_at(
			&mut db,
			named,
			&["hosts", "laptop", "Downloads"],
			"1.bin",
			"anna",
			1_000_000_000,
		);
		file_at(
			&mut db,
			theirs,
			&["hosts", "pc", "Secrets"],
			"hers.bin",
			"nina",
			9_000_000_000,
		);
		file_at(
			&mut db,
			theirs,
			&["hosts", "pc", ".receipts"],
			"run.json",
			"anna",
			18_000_000_000,
		);

		let page = db.facts_places_page("anna", None, 10);
		assert_eq!(
			page.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
			vec![named],
			"the page lists the place, never a row that is only a clock"
		);
	}

	/// The cliff, guarded. This is the shape that hung a real box: 263k
	/// records, and every page of `facts/places` paying for all of them —
	/// two whole-tree walks and a path string built for every entry, per
	/// page, fifty-three pages deep. At the honesty benchmark's scale
	/// (200k records, 500k entries) the old door took tens of seconds for
	/// one page and the request 408'd before it finished.
	///
	/// A second, not a benchmark: the assert is there to fail loudly if a
	/// whole-box pass ever creeps back into this door, not to measure it.
	/// `#[ignore]`d like the honesty benchmark — run it with
	/// `cargo test -p kurji facts_mine:: -- --ignored --nocapture`.
	#[test]
	#[ignore]
	fn one_places_page_stays_under_a_second_at_200k_records() {
		use std::time::Instant;

		let records = 200_000u64;
		let mut db = DB::default();
		let built = Instant::now();
		let mut blobs: Vec<crate::db::meta::BlobHash> = Vec::with_capacity(records as usize);
		for id in 1..=records {
			let meta = FileMeta::from(&id.to_le_bytes().to_vec());
			blobs.push(meta.b3().unwrap());
			db.add(
				Media {
					id: id.into(),
					name: format!("{id}.bin"),
					meta,
					..Default::default()
				},
				"anna".into(),
			);
		}

		// 500k entries over those 200k blobs — the same bytes named on
		// several machines, which is the whole point of a places list
		let dirs = 500usize;
		let files = 1000usize;
		let base = db
			.tree_mut()
			.ensure_path(Tree::root(), ["hosts", "bench"], "anna")
			.unwrap();
		for d in 0..dirs {
			let parent = db
				.tree_mut()
				.ensure_dir(base, &format!("dir_{d:03}"), "anna")
				.unwrap();
			for f in 0..files {
				let blob = blobs[(d * files + f) % blobs.len()];
				db.tree_mut()
					.upsert(
						parent,
						&format!("file_{f:04}"),
						Stat {
							kind: EntryKind::File,
							blob: Some(blob),
							size: 1,
							mtime: (f as u64 + 1) * 1_000_000_000,
							pool: None,
						},
						"anna",
					)
					.unwrap();
			}
			// The journal's outbox is the write-through's, not this test's
			db.tree_mut().take_dirt();
		}
		println!("built in {:?}", built.elapsed());

		// One page, the client's own size (`snapshot.js`, PAGE = 5000)
		let asked = Instant::now();
		let page = db.facts_places_page("anna", None, 5_000);
		let took = asked.elapsed();
		println!("one places page: {took:?}, {} row(s)", page.rows.len());
		assert!(page.more, "200k records, 5k a page");
		assert!(
			took < std::time::Duration::from_secs(1),
			"a places page took {took:?} — something walks the whole box again"
		);

		// …and so does a page from deep in the range, where the old door
		// paid exactly the same price
		let asked = Instant::now();
		let deep = db.facts_places_page("anna", Some(150_000u64.into()), 5_000);
		let took = asked.elapsed();
		println!("a deep places page: {took:?}, {} row(s)", deep.rows.len());
		assert!(
			took < std::time::Duration::from_secs(1),
			"a deep places page took {took:?}"
		);
	}
}
