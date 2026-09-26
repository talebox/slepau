//! `GET /arrivals` — what came in, settled, in the person's own words
//! (`docs/lanli.md`, seam 7): the home strip's one quiet sentence, and
//! nothing else — no push, no badge, no count anyone could act on. Nothing
//! polls this door; it is read when a person looks.
//!
//! An arrival is one of three things, named directly in `docs/lanli.md`'s
//! "Settling": **a drop**, **an ingest run**, or — for records from
//! before either stamp existed — **a chain's day**. Each is keyed off
//! `Facts::drop`/`Facts::ingest` (kurji's `X-Batch`) or, for the
//! unstamped, one owner's own arrivals.
//!
//! **Shared and unstamped** (Ruling 4): a file two people own has no
//! batch to name it, so the only thing left to key it by is whose it is
//! — and it arrives in each of their own chains. Anna reads one row of
//! hers, bob one of his, and neither reads a row named after the other.
//! Keyed the other way round (a row per owner of the file, scoped
//! afterwards) it said the same files twice to whoever shared them, in
//! an id carrying the housemate's username (S3).
//!
//! **The ruling on arrivals that never end** (`docs/lanli.md`'s parked
//! question, answered 2026-09-08): a directory that keeps gaining one
//! file a day (a `Downloads/`, a watched folder reusing one ingest
//! stamp for its whole life) would, keyed by batch alone, hold one
//! arrival open forever — and a purely time-based settle flag on it
//! would flip in and out of "settled" every quiet hour, firing the home
//! strip's line again and again. The fix: every arrival is bucketed a
//! second time, by the **calendar day** its members were recorded
//! (`Facts::created`, UTC, via `crate::groups::day_line`) — a bounded
//! drop or ingest run still lands as one row (everything shares a day),
//! and a drip gets exactly one row per day it actually carried
//! something, never a row for a quiet day and never one row open
//! forever. `SETTLE_SECS`'s **default** sits at or above the chain gaps
//! (`crate::groups::gaps`), so a settled row can never regain a member
//! under the same id — a later file starts a fresh chain, and a day
//! that ended stays ended. (An explicit `LANLI_SETTLE_SECS` is the
//! household's word and is taken as said, below the gap included: the
//! integration lanes zero it to keep settling out of their subject.)
//! That is what makes "an ingest ends in exactly one line, and silence
//! after" (the gate) true by construction, not by care.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};
use smuni::rules::DateSource;

use crate::{db::DB, groups, judge};

/// The quiet window: no new member of an arrival this long means it has
/// settled. At least [`groups::SINGLE_GAP_SECS`] on purpose — once a
/// chain has been quiet this long, the chain gap has long since closed
/// it, so a later file can never join the same id and reopen an already
/// settled row.
pub const DEFAULT_SETTLE_SECS: u64 = groups::SINGLE_GAP_SECS;

/// `SETTLE_SECS` as configured: the household's own `LANLI_SETTLE_SECS`
/// when they said one, and otherwise a **default that sits at or above
/// the configured chain gap** ([`groups::gaps`]'s `SINGLE_GAP_SECS`).
/// The default follows the gap on purpose ([`DEFAULT_SETTLE_SECS`]'s own
/// doc): once a chain has been quiet that long the gap has closed it, so
/// a settled row can never regain a member under the same id, and a box
/// that widened the chains and left the window alone no longer says the
/// settle line twice. An explicit value, though, is the household's word
/// and is taken as said — below the gap included. The integration lanes
/// set `LANLI_SETTLE_SECS=0` to keep settling out of their subject, and
/// that zero is exactly why this door must not "correct" it.
pub fn settle_secs() -> u64 {
	let fallback = DEFAULT_SETTLE_SECS.max(groups::gaps().1);
	crate::var("SETTLE_SECS")
		.and_then(|v| v.parse().ok())
		.unwrap_or(fallback)
}

/// One arrival, scoped to the asker — `GET /arrivals`'s one row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Arrival {
	/// Stable across calls — the batch (or owner) plus the calendar day,
	/// never persisted (derived fresh from `facts` every time, like every
	/// other view here).
	pub id: String,
	/// The day this arrival's members were recorded, UTC midnight.
	pub when: u64,
	/// "dropped by hand, Sep 4 2026" — the person's own words, reusing
	/// `crate::groups::Group::from_line`'s phrasing.
	pub source: String,
	/// How many of the asker's own contents this arrival carries.
	pub files: u64,
	/// How many of those already carry a real date (EXIF, told, a name) —
	/// never an mtime.
	pub dated: u64,
	/// How many of those the look/read/listen pass has already reached —
	/// the honesty counter behind "still reading — 34,102 of 48,213."
	pub reading: (u64, u64),
	/// No new member for `SETTLE_SECS` — the run ended, or the day did.
	pub settled: bool,
}

impl Arrival {
	pub fn view(&self) -> Value {
		json!({
			"id": self.id,
			"when": self.when,
			"source": self.source,
			"files": self.files,
			"dated": self.dated,
			"reading": [self.reading.0, self.reading.1],
			"settled": self.settled,
		})
	}
}

/// One cohort key: a drop's batch, an ingest's batch, or the asker's own
/// unstamped chain — each further split by the calendar day (UTC) its
/// members were recorded, so a batch that spans days never holds one
/// arrival open forever (the ruling above).
///
/// Borrowed from the facts it keys: the map lives and dies inside one
/// read, and a household's batch ids are not worth cloning per record to
/// answer one strip's line (P14).
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
enum Kind<'a> {
	Drop(&'a str),
	Ingest(&'a str),
	/// Always the asker's own name — a chain is one person's own
	/// arrivals (Ruling 4), so there is no other name it could carry.
	Chain(&'a str),
}

/// One cohort's running tally — everything a row counts, gathered as the
/// single pass over facts goes by. This door used to clone a hash per
/// record per owner into member lists and then walk each list three
/// times over (scope, dates, evidence); nothing here outlives the pass
/// (P14).
#[derive(Default)]
struct Tally {
	files: u64,
	dated: u64,
	read: u64,
	/// The youngest member's `created` — the settling clock's input.
	newest: u64,
}

fn source_line(kind: &Kind, day: u64) -> String {
	let day = groups::day_line(day * 86_400);
	match kind {
		Kind::Drop(_) => format!("dropped by hand, {day}"),
		Kind::Ingest(_) => format!("an ingest, {day}"),
		Kind::Chain(_) => format!("one by one, {day}"),
	}
}

fn id_of(kind: &Kind, day: u64) -> String {
	match kind {
		Kind::Drop(batch) => format!("drop/{batch}@{day}"),
		Kind::Ingest(batch) => format!("ingest/{batch}@{day}"),
		Kind::Chain(owner) => format!("chain/{owner}@{day}"),
	}
}

impl DB {
	/// `GET /arrivals` — every arrival the asker owns any of, most recent
	/// day first. `now` is the settling clock's only input: an arrival
	/// settles the moment its youngest member is `SETTLE_SECS` old, and
	/// never earlier.
	///
	/// Scoped as it groups rather than after: a drop or an ingest counts
	/// the asker's own contents either way — the batch names the cohort,
	/// not the people in it — and a chain is the asker's own by
	/// construction (Ruling 4).
	pub fn arrivals<'a>(&'a self, user: &'a str, now: u64) -> Vec<Arrival> {
		// Once for the whole answer, never once per row: this reads the
		// environment, and that takes a process-wide lock (P14).
		let settle = settle_secs();
		let mut cohorts: BTreeMap<(Kind<'a>, u64), Tally> = BTreeMap::new();
		for (b3, f) in self.facts_iter() {
			if f.created == 0 {
				continue; // nothing to bucket a day from — no arrival to speak of
			}
			if !f.owners.contains(user) {
				continue; // someone else's, and this door only ever says yours
			}
			let kind = if f.arrived == "drop" && !f.drop.is_empty() {
				Kind::Drop(f.drop.as_str())
			} else if f.arrived == "ingest" && !f.ingest.is_empty() {
				Kind::Ingest(f.ingest.as_str())
			} else {
				// Unstamped: the asker's own chain, theirs alone even when the
				// file is shared — the whole of Ruling 4.
				Kind::Chain(user)
			};
			let tally = cohorts.entry((kind, f.created / 86_400)).or_default();
			tally.files += 1;
			tally.newest = tally.newest.max(f.created);
			if f.source != DateSource::Mtime {
				tally.dated += 1;
			}
			// One row at a time, so the count rides this pass and `judge`
			// keeps owning what counts as evidence.
			tally.read += judge::evidence_count(self, std::slice::from_ref(b3));
		}
		let mut out: Vec<Arrival> = cohorts
			.into_iter()
			.map(|((kind, day), tally)| Arrival {
				id: id_of(&kind, day),
				when: day * 86_400,
				source: source_line(&kind, day),
				files: tally.files,
				dated: tally.dated,
				reading: (tally.read, tally.files),
				settled: now.saturating_sub(tally.newest) >= settle,
			})
			.collect();
		out.sort_by(|a, b| b.when.cmp(&a.when).then(a.id.cmp(&b.id)));
		out
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::db::{Facts, b3};

	const DAY: u64 = 86_400;
	// Midnight UTC, Aug 28 2025 — a clean multiple of a day so the day
	// math in these tests reads plainly (`groups.rs`'s own `T` minus its
	// half-day offset).
	const T0: u64 = 1_756_339_200;

	fn dropped(name: &str, drop: &str, owner: &str, created: u64) -> Facts {
		Facts {
			kind: "image".into(),
			name: name.into(),
			media: format!("id_{name}"),
			owners: [owner.to_string()].into(),
			created,
			arrived: "drop".into(),
			drop: drop.into(),
			..Default::default()
		}
	}

	fn ingested(name: &str, batch: &str, owner: &str, created: u64) -> Facts {
		Facts {
			kind: "image".into(),
			name: name.into(),
			media: format!("id_{name}"),
			owners: [owner.to_string()].into(),
			created,
			arrived: "ingest".into(),
			ingest: batch.into(),
			..Default::default()
		}
	}

	fn db_of(rows: Vec<(&str, Facts)>) -> DB {
		let mut db = DB::default();
		db.replace_facts(rows.into_iter().map(|(stem, f)| (b3(stem), f)).collect());
		db
	}

	#[test]
	fn a_drop_is_one_arrival_scoped_to_its_owner() {
		let db = db_of(vec![
			("a1", dropped("a.jpg", "drop_1", "anna", T0)),
			("a2", dropped("b.jpg", "drop_1", "anna", T0 + 30)),
		]);
		let rows = db.arrivals("anna", T0 + 30);
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0].files, 2);
		assert_eq!(rows[0].source, "dropped by hand, Aug 28 2025");
		assert!(rows[0].id.starts_with("drop/drop_1@"));

		assert!(db.arrivals("bob", T0 + 30).is_empty(), "not bob's");
	}

	#[test]
	fn an_arrival_settles_only_once_the_quiet_window_has_passed() {
		let db = db_of(vec![("a1", dropped("a.jpg", "drop_1", "anna", T0))]);
		let settle = settle_secs();
		assert!(!db.arrivals("anna", T0 + settle - 1)[0].settled, "too soon");
		assert!(
			db.arrivals("anna", T0 + settle)[0].settled,
			"quiet long enough"
		);
	}

	/// **The default window never sits below the gap it is chosen above.**
	/// A household that widens `LANLI_SINGLE_GAP_SECS` and leaves
	/// `LANLI_SETTLE_SECS` alone must not be able to un-settle a row that
	/// is still gaining members — a settled day would be said twice, the
	/// one thing the ruling says cannot happen. An explicit window, though,
	/// is the household's word and is returned as said — zero included,
	/// which is exactly what the integration lanes set to keep settling out
	/// of their subject.
	#[test]
	fn the_settle_window_never_sits_below_the_configured_chain_gap() {
		let gap_key = "LANLI_SINGLE_GAP_SECS";
		let settle_key = "LANLI_SETTLE_SECS";
		let old_gap = std::env::var(gap_key).ok();
		let old_settle = std::env::var(settle_key).ok();
		// SAFETY: nextest gives this test its own process, and both vars
		// are put back before the test returns.
		unsafe {
			std::env::set_var(gap_key, "86400");
			std::env::remove_var(settle_key);
		}
		assert_eq!(groups::gaps().1, 86400, "the gap reads what was set");
		assert_eq!(
			settle_secs(),
			86400,
			"the window rises with the chain gap, never under it"
		);

		// …and an explicit `0` stays `0`: a door that "corrects" it holds
		// every judgment behind a watch window nobody asked for.
		unsafe { std::env::set_var(settle_key, "0") };
		assert_eq!(
			settle_secs(),
			0,
			"an explicit window is the household's word, as said"
		);

		match old_gap {
			Some(v) => unsafe { std::env::set_var(gap_key, v) },
			None => unsafe { std::env::remove_var(gap_key) },
		}
		match old_settle {
			Some(v) => unsafe { std::env::set_var(settle_key, v) },
			None => unsafe { std::env::remove_var(settle_key) },
		}
	}

	/// **Seam 7's gate.** A watched directory reusing one ingest stamp for
	/// its whole life — the "arrival that never ends" the doc's open
	/// question named — gets exactly one row per day it actually carried
	/// something, never a flood and never one row open forever; a day
	/// that settled stays settled no matter how much later `now` runs.
	#[test]
	fn a_never_ending_ingest_gets_one_row_per_day_it_actually_carried_something() {
		let db = db_of(vec![
			// Day 0: three files land, all the same ingest run
			("d0a", ingested("a.jpg", "ingest_1", "anna", T0)),
			("d0b", ingested("b.jpg", "ingest_1", "anna", T0 + 10)),
			("d0c", ingested("c.jpg", "ingest_1", "anna", T0 + 20)),
			// Day 2 (a quiet day 1 in between never gets a row): one more
			// file, same ingest stamp — a live `dacru watch` never rotating
			// its batch id
			("d2a", ingested("d.jpg", "ingest_1", "anna", T0 + 2 * DAY)),
		]);
		// Right as day 2's file lands: day 0 has been quiet long enough to
		// settle, day 2 hasn't
		let rows = db.arrivals("anna", T0 + 2 * DAY);
		assert_eq!(rows.len(), 2, "one row a day carried something, {rows:?}");
		let (day0, day2) = (
			rows.iter().find(|r| r.when == T0).unwrap(),
			rows.iter().find(|r| r.when == T0 + 2 * DAY).unwrap(),
		);
		assert_eq!(day0.files, 3);
		assert_eq!(day2.files, 1);
		assert_ne!(day0.id, day2.id, "two rows, never one held open");
		assert!(day0.settled, "long past quiet");
		assert!(!day2.settled, "day 2 only just landed");

		// Silence after: asking again much later never changes day 0's
		// row — the exact single line it already said, forever — and day
		// 2 has since settled too, its own single line, never repeated
		let again = db.arrivals("anna", T0 + 30 * DAY);
		let day0_again = again.iter().find(|r| r.when == T0).unwrap();
		assert_eq!(day0_again, day0, "settled, and never re-said");
		let day2_again = again.iter().find(|r| r.when == T0 + 2 * DAY).unwrap();
		assert!(day2_again.settled, "quiet long enough, now");
	}

	#[test]
	fn unstamped_records_chain_by_owner_and_day() {
		let db = db_of(vec![
			("o1", unstamped("old.jpg", &["anna"], T0)),
			("o2", unstamped("old2.jpg", &["anna"], T0 + 100)),
		]);
		let rows = db.arrivals("anna", T0 + settle_secs());
		assert_eq!(rows.len(), 1, "same owner, same day: one row");
		assert_eq!(rows[0].files, 2);
		assert_eq!(rows[0].source, "one by one, Aug 28 2025");
	}

	/// A record nobody stamped, owned by whoever the test says.
	fn unstamped(name: &str, owners: &[&str], created: u64) -> Facts {
		Facts {
			kind: "image".into(),
			name: name.into(),
			media: format!("id_{name}"),
			owners: owners.iter().map(|o| o.to_string()).collect(),
			created,
			..Default::default()
		}
	}

	/// **A file two people share arrives once in each of their own
	/// chains (S3, Ruling 4).** It has no batch to name it, so the only
	/// thing left to key it by is whose it is. Asked by anna it is one
	/// row, hers; asked by bob one row, his. It used to be one row per
	/// owner *of the file*, scoped afterwards — so whoever shared it read
	/// the same file twice, the second time in an id spelling out the
	/// housemate they shared it with.
	#[test]
	fn a_shared_unstamped_file_arrives_once_in_each_persons_own_chain() {
		let db = db_of(vec![("s1", unstamped("shared.jpg", &["anna", "bob"], T0))]);
		let anna = db.arrivals("anna", T0 + settle_secs());
		assert_eq!(anna.len(), 1, "one row, not one per owner: {anna:?}");
		assert_eq!(anna[0].files, 1);
		let id = &anna[0].id;
		assert!(id.starts_with("chain/anna@"), "hers: {id}");
		assert!(!id.contains("bob"), "no housemate's name in it");
		let bob = db.arrivals("bob", T0 + settle_secs());
		assert_eq!(bob.len(), 1, "and one of his: {bob:?}");
		assert!(bob[0].id.starts_with("chain/bob@"));
	}

	/// **A second member reads their own arrivals, and only those.** Anna
	/// drops, bob ingests, one old file is both of theirs: bob's answer
	/// carries his run and his own chain — never a row for anna's drop,
	/// and never her files counted inside one of his.
	#[test]
	fn a_second_members_arrivals_stay_theirs() {
		let db = db_of(vec![
			("a1", dropped("a.jpg", "drop_1", "anna", T0)),
			("a2", dropped("b.jpg", "drop_1", "anna", T0 + 10)),
			("b1", ingested("c.jpg", "ingest_1", "bob", T0)),
			("s1", unstamped("shared.jpg", &["anna", "bob"], T0)),
		]);
		let bob = db.arrivals("bob", T0 + settle_secs());
		assert_eq!(bob.len(), 2, "his run and his chain: {bob:?}");
		assert!(
			bob.iter().all(|r| !r.id.contains("drop_1")),
			"anna's drop is not an arrival of his"
		);
		assert_eq!(bob.iter().map(|r| r.files).sum::<u64>(), 2, "his two");
		let anna = db.arrivals("anna", T0 + settle_secs());
		assert_eq!(anna.len(), 2, "her drop and her chain: {anna:?}");
		assert_eq!(anna.iter().map(|r| r.files).sum::<u64>(), 3, "her three");
	}

	#[test]
	fn reading_counts_evidence_already_gathered() {
		let mut anna = dropped("a.jpg", "drop_1", "anna", T0);
		anna.caption = "a lake".into();
		let db = db_of(vec![
			("a1", anna),
			("a2", dropped("b.jpg", "drop_1", "anna", T0 + 5)),
		]);
		let rows = db.arrivals("anna", T0 + 5);
		assert_eq!(rows[0].reading, (1, 2), "one of two already looked at");
	}

	#[test]
	fn most_recent_arrival_sorts_first() {
		let db = db_of(vec![
			("a1", dropped("a.jpg", "drop_old", "anna", T0)),
			("a2", dropped("b.jpg", "drop_new", "anna", T0 + DAY)),
		]);
		let rows = db.arrivals("anna", T0 + DAY);
		assert_eq!(rows.len(), 2);
		assert!(rows[0].when > rows[1].when, "newest first");
	}
}
