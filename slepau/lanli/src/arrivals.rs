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
//! forever. `SETTLE_SECS` is chosen to sit at or above the chain gaps
//! (`crate::groups::gaps`), so a settled row can never regain a member
//! under the same id — a later file starts a fresh chain, and a day
//! that ended stays ended. That is what makes "an ingest ends in
//! exactly one line, and silence after" (the gate) true by construction,
//! not by care.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};
use smuni::rules::DateSource;

use crate::{
	db::{B3, DB},
	groups, judge,
};

/// The quiet window: no new member of an arrival this long means it has
/// settled. At least [`groups::SINGLE_GAP_SECS`] on purpose — once a
/// chain has been quiet this long, the chain gap has long since closed
/// it, so a later file can never join the same id and reopen an already
/// settled row.
pub const DEFAULT_SETTLE_SECS: u64 = groups::SINGLE_GAP_SECS;

/// `SETTLE_SECS` as configured — the constant unless the household said
/// otherwise (`LANLI_SETTLE_SECS`).
pub fn settle_secs() -> u64 {
	crate::var("SETTLE_SECS")
		.and_then(|v| v.parse().ok())
		.unwrap_or(DEFAULT_SETTLE_SECS)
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

/// One cohort key: a drop's batch, an ingest's batch, or one owner's
/// unstamped chain — each further split by the calendar day (UTC) its
/// members were recorded, so a batch that spans days never holds one
/// arrival open forever (the ruling above).
#[derive(PartialEq, Eq, PartialOrd, Ord, Clone)]
enum Kind {
	Drop(String),
	Ingest(String),
	Chain(String),
}

/// Every arrival's raw members, household-wide — scoping happens once,
/// after grouping, same as every other door here.
fn cohorts(db: &DB) -> BTreeMap<(Kind, u64), Vec<B3>> {
	let mut out: BTreeMap<(Kind, u64), Vec<B3>> = BTreeMap::new();
	for (b3, f) in db.facts_iter() {
		if f.created == 0 {
			continue; // nothing to bucket a day from — no arrival to speak of
		}
		let day = f.created / 86_400;
		if f.arrived == "drop" && !f.drop.is_empty() {
			out
				.entry((Kind::Drop(f.drop.clone()), day))
				.or_default()
				.push(b3.clone());
		} else if f.arrived == "ingest" && !f.ingest.is_empty() {
			out
				.entry((Kind::Ingest(f.ingest.clone()), day))
				.or_default()
				.push(b3.clone());
		} else {
			// Unstamped: one row per owner sharing it — a shared machine's
			// arrival is everyone's arrival, the same rule the chain groups
			// (`crate::groups`) already follow.
			for owner in &f.owners {
				out
					.entry((Kind::Chain(owner.clone()), day))
					.or_default()
					.push(b3.clone());
			}
		}
	}
	out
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
	pub fn arrivals(&self, user: &str, now: u64) -> Vec<Arrival> {
		let mut out = Vec::new();
		for ((kind, day), members) in cohorts(self) {
			let scoped: Vec<B3> = members
				.into_iter()
				.filter(|b3| self.get(b3).is_some_and(|f| f.owners.contains(user)))
				.collect();
			if scoped.is_empty() {
				continue;
			}
			let mut newest = 0u64;
			let mut dated = 0u64;
			for b3 in &scoped {
				let Some(f) = self.get(b3) else { continue };
				newest = newest.max(f.created);
				if f.source != DateSource::Mtime {
					dated += 1;
				}
			}
			let read = judge::evidence_count(self, &scoped);
			out.push(Arrival {
				id: id_of(&kind, day),
				when: day * 86_400,
				source: source_line(&kind, day),
				files: scoped.len() as u64,
				dated,
				reading: (read, scoped.len() as u64),
				settled: now.saturating_sub(newest) >= settle_secs(),
			});
		}
		out.sort_by(|a, b| b.when.cmp(&a.when).then(a.id.cmp(&b.id)));
		out
	}
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap as Map;

	use super::*;
	use crate::db::Facts;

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
		db.replace_facts(
			rows
				.into_iter()
				.map(|(b3, f)| (b3.to_string(), f))
				.collect(),
		);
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
		let settle = settle_secs();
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
			("o1", Facts {
				kind: "image".into(),
				name: "old.jpg".into(),
				media: "id_o1".into(),
				owners: ["anna".to_string()].into(),
				created: T0,
				..Default::default()
			}),
			("o2", Facts {
				kind: "image".into(),
				name: "old2.jpg".into(),
				media: "id_o2".into(),
				owners: ["anna".to_string()].into(),
				created: T0 + 100,
				..Default::default()
			}),
		]);
		let rows = db.arrivals("anna", T0 + settle_secs());
		assert_eq!(rows.len(), 1, "same owner, same day: one row");
		assert_eq!(rows[0].files, 2);
		assert_eq!(rows[0].source, "one by one, Aug 28 2025");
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
