//! **vreji's spine schema** — one observation is one fact.
//!
//! The vocabulary and the fold of `docs/family_services.md`'s vreji section,
//! and nothing else: the records stay sonnerie's ([`super`] has why), what
//! this file adds is the shape a restore of the box's own log stands on.
//! One [`LogRecord`] is the columns [`RecordValues::parse`] already reads,
//! carried by the [`Stamped`] counter envelope; the author is the box, whose
//! run's ordinals are dense from 1 — the fake the spine's `marks` counts and
//! `next_counter` mints against.
//!
//! [`VrejiSchema`]'s fold is union by construction: nothing merges and
//! nothing drops, the series is every fact, ordered authors by name and each
//! author's run by their own counter (wall time is payload, never a merge
//! key across authors). That is `docs/replication.md`'s append-only series
//! row made pure, which is the whole property a two-box test can read.

use common::{
	spine::{Fact, Fold, Schema},
	vreji::RecordValues,
};
use redb::{ReadTransaction, WriteTransaction};
use serde::{Deserialize, Serialize};

/// vreji's spine: the generic core carrying [`VrejiSchema`].
pub type Spine = common::spine::Spine<VrejiSchema>;

/// One record — the box's observation of its own traffic, in the fact
/// lane's words: exactly the columns [`RecordValues::parse`] already reads
/// (`docs/family_services.md`, "vreji — the box's own record"). Absent
/// columns stay absent, so a fact's JSON is the row the reader saw, not a
/// filler zero standing in for nothing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LogRecord {
	pub key: String,
	/// Seconds since UNIX_EPOCH.
	pub at: u64,
	pub ip: String,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub user: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub id: Option<String>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub bytes: Option<u64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub subject: Option<String>,
}

impl From<RecordValues> for LogRecord {
	fn from(v: RecordValues) -> Self {
		Self {
			key: v.key,
			at: v.time,
			ip: v.ip,
			user: v.user,
			id: v.id,
			bytes: v.bytes,
			subject: v.subject,
		}
	}
}

/// One record and its author's ordinal for it — auth's `Stamped` pattern,
/// because the merge order needs the same thing auth's did: a run of facts
/// whose ordinals are dense from 1, so any replica can sort them the way
/// their author minted them and no wall clock decides.
///
/// The author is **the box** (its record name): a record is the box's
/// observation of its own traffic, never the observed person's word, so a
/// box never mints into another author's run. `#[serde(flatten)]` keeps
/// the record's own columns at the top level of the op's JSON, which is
/// what makes the canonical bytes a reader can rebuild exactly.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Stamped {
	pub counter: u64,
	#[serde(flatten)]
	pub record: LogRecord,
}

impl Stamped {
	pub fn new(counter: u64, record: LogRecord) -> Self { Self { counter, record } }
}

/// One row of the merged series: whose observation it was, the author's
/// ordinal, and the record. `op_id` rides along so `(author, op_id)` — the
/// fact's whole identity — is readable off the fold without recomputing a
/// hash, which is what a repair pass or a client wants to name a row by.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SeriesRow {
	pub author: String,
	pub counter: u64,
	pub record: LogRecord,
	pub op_id: String,
}

/// The series a log folds to, in the merge order. `Vec` and not a wrapper:
/// the spine's `Data` is the same shape at every layer, and a test can
/// compare two boxes' answers with `==`.
pub type Series = Vec<SeriesRow>;

pub struct VrejiSchema;

impl Fold for VrejiSchema {
	/// The fact's stable name under its author: the canonical bytes hashed,
	/// auth's counter-carrying spelling. `(author, op_id)` is the whole
	/// identity, so a re-delivery appends nothing whether it is the same
	/// box or a carrier's copy of it.
	fn op_id(op: &Stamped) -> String {
		blake3::hash(&serde_json::to_vec(op).expect("an op is JSON"))
			.to_hex()
			.to_string()
	}

	/// **The series**: every fact a row, no fact twice, in the published
	/// merge order. Authors sort by name; inside one author's run the
	/// counter decides, because it is the ordinal their box minted; `(at,
	/// op_id)` breaks a counter collision (two histories of one box merged,
	/// which only a restore can make). Wall time never orders across
	/// authors — two boxes' clocks are two clocks.
	///
	/// A function of the *set*: the spine hands facts in `(author, op_id)`
	/// order and this re-sorts its own copy, so both delivery orders fold
	/// to equal `Series`.
	fn fold(facts: &[Fact<Stamped>]) -> Series {
		let mut series: Series = facts
			.iter()
			.map(|fact| SeriesRow {
				author: fact.author.clone(),
				counter: fact.op.counter,
				record: fact.op.record.clone(),
				op_id: Self::op_id(&fact.op),
			})
			.collect();
		series.sort_by(|a, b| {
			a.author
				.cmp(&b.author)
				.then(a.counter.cmp(&b.counter))
				.then(a.record.at.cmp(&b.record.at))
				.then(a.op_id.cmp(&b.op_id))
		});
		series
	}
}

/// vreji's [`Schema`]: no state tables at all.
///
/// **That is not an omission.** Every other service's schema writes the
/// fold's rows back so boot can trust them; vreji's rows are sonnerie's and
/// another database holds them, so the redb half has nothing to write and
/// `spine.fold()` — not `spine.export()` — is where a reader asks. The
/// applied set is the fact log itself (`docs/family_services.md`: "the
/// applied set lives in the spine of facts"), which is exactly what makes a
/// re-delivery free rather than a rewrite sonnerie cannot do.
impl Schema for VrejiSchema {
	const SERVICE: &'static str = "vreji";
	type Data = Series;
	type Op = Stamped;
	/// Nothing to write into redb — [`super::materialize`] owns the rows.
	type Rows = ();

	fn rows_empty(_rows: &()) -> bool { true }

	fn apply_rows(_txn: &WriteTransaction, _rows: &()) -> Result<(), String> { Ok(()) }

	/// No savefile ever becomes a vreji spine: the first import is the
	/// empty series, and its only real effect is the initialized marker.
	fn import(_txn: &WriteTransaction, _data: &Series) -> Result<(), String> { Ok(()) }

	/// The empty series, deliberately: the log is the state, and the way to
	/// ask for it is `spine.fold()`. Nothing calls this for a vreji spine.
	fn export(_txn: &ReadTransaction) -> Result<Series, String> { Ok(Series::default()) }

	fn tables() -> &'static [&'static str] { &[] }

	fn table_len(_txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		Err(format!("vreji's spine has no table named '{name}'"))
	}

	/// Nothing to look up: a record is named by its fact's hash, and the
	/// log is walked with `spine.fold()`/`spine.facts()`.
	fn cat(_txn: &ReadTransaction, _id: &str) -> Result<Option<serde_json::Value>, String> {
		Ok(None)
	}
}

#[cfg(test)]
mod tests {
	use common::{spine::Fact, test_env::TmpDir};

	use super::*;

	fn spine_at(test: &str) -> (TmpDir, Spine) {
		let dir = TmpDir::new("vreji_spine", test);
		let spine = Spine::open(&dir.join("vreji.spine.redb")).unwrap();
		(dir, spine)
	}

	fn record(key: &str, at: u64) -> LogRecord {
		LogRecord {
			key: key.into(),
			at,
			ip: "10.0.0.1".into(),
			user: Some("john12".into()),
			id: None,
			bytes: None,
			subject: None,
		}
	}

	fn fact(author: &str, counter: u64, key: &str, at: u64) -> Fact<Stamped> {
		Fact::new(author, Stamped::new(counter, record(key, at)))
	}

	/// **The fold is a function of the set, not the delivery.** The same
	/// three facts reach two spines in opposite orders; both series are
	/// equal, row for row, including the merge order.
	#[test]
	fn the_fold_is_a_set_the_delivery_order_never_moves() {
		let facts = vec![
			fact("north", 1, "auth_login", 100),
			fact("north", 2, "chunk_write", 90),
			fact("south", 1, "auth_login", 95),
		];
		let (_da, a) = spine_at("order_a");
		let (_db, b) = spine_at("order_b");
		a.apply_facts(&facts).unwrap();
		let mut reversed = facts.clone();
		reversed.reverse();
		b.apply_facts(&reversed).unwrap();

		assert_eq!(a.fold(), b.fold(), "one set, one series");
		assert_eq!(a.fold().len(), 3, "union, not a merge: every fact is a row");
		assert_eq!(
			a.fold()
				.iter()
				.map(|row| (row.author.as_str(), row.counter))
				.collect::<Vec<_>>(),
			vec![("north", 1), ("north", 2), ("south", 1)],
			"authors by name, runs by their own counter"
		);
	}

	/// **A re-delivery appends nothing.** `(author, op_id)` is the whole
	/// identity, so the second application is a no-op and the log does not
	/// grow — which is the receiver's idempotence, pinned at the spine.
	#[test]
	fn a_replayed_fact_appends_nothing() {
		let (_dir, spine) = spine_at("replay");
		let fact = fact("north", 1, "auth_login", 100);
		assert_eq!(spine.apply_facts(std::slice::from_ref(&fact)).unwrap(), 1);
		assert_eq!(spine.apply_facts(&[fact]).unwrap(), 0, "nothing was new");
		assert_eq!(spine.facts().len(), 1, "the log did not move");
		assert_eq!(spine.fold().len(), 1);
	}

	/// The vocabulary is the reader's own columns: a parsed ip-log row
	/// converts without inventing or dropping a thing, `time` becoming the
	/// fact lane's `at`.
	#[test]
	fn the_vocabulary_is_the_readers_columns() {
		let values = RecordValues {
			key: "auth_login".into(),
			time: 100,
			ip: "127.0.0.1".into(),
			user: Some("john12".into()),
			id: Some("babab_dabab".into()),
			bytes: Some(42),
			subject: Some("sara".into()),
		};
		let record = LogRecord::from(values);
		assert_eq!(record.key, "auth_login");
		assert_eq!(record.at, 100);
		assert_eq!(record.ip, "127.0.0.1");
		assert_eq!(record.user.as_deref(), Some("john12"));
		assert_eq!(record.id.as_deref(), Some("babab_dabab"));
		assert_eq!(record.bytes, Some(42));
		assert_eq!(record.subject.as_deref(), Some("sara"));
	}

	/// **A box's own run is dense ordinals from 1**, which is what lets the
	/// spine mint the next counter off the marks and what the fold sorts
	/// by. The first commit is 1 and the next is 2, no gaps.
	#[test]
	fn the_counter_is_the_authors_ordinal() {
		let (_dir, spine) = spine_at("counter");
		let next = spine.next_counter("north");
		assert_eq!(next, 1, "an empty run starts at one");
		spine
			.try_commit(
				(),
				vec![Stamped::new(next, record("auth_login", 100))],
				"north",
				true,
			)
			.unwrap();
		assert_eq!(spine.next_counter("north"), 2);
		assert_eq!(spine.marks().get("north"), 1);
	}
}
