use std::collections::VecDeque;

use common::proquint::Proquint;
use serde::{Deserialize, Serialize};

use super::{chunk::ChunkId, DBMap, DB};

/// A client-minted op id, naming one queued write
pub type OpId = Proquint<u32>;

/// Ops remembered per user. Enough to cover a phone's reunion after a
/// long stretch offline, small enough to ride along in every backup.
const RING_SIZE: usize = 256;

/// What the owner did with a journaled write.
///
/// `Duplicate` is what a replay gets back; the other three are what the
/// first attempt got. In chapter 2 this is where K-durability slots in,
/// so clients key their journal clearing on the field, not the variant.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
	Applied,
	Created,
	Conflict,
	Duplicate,
}

/// The recorded result of an op, replayed verbatim (bar `outcome`) when
/// the same op comes back around after an ambiguous failure.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct OpOutcome {
	pub outcome: Outcome,
	/// The chunk the write landed on
	pub id: ChunkId,
	/// The copy it landed in, when it conflicted
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub conflict_id: Option<ChunkId>,
	/// The snapshot sequence this write will seal under
	/// (`common::init::backup::pending_seq`). The client's journal keeps
	/// the entry in its awaiting-durable tail until the node's sealed
	/// sequence reaches it.
	///
	/// Absent from a node that doesn't pool, and from every `db.json`
	/// written before this field existed — both mean "clears at ack",
	/// which is exactly what those clients already did.
	///
	/// Recorded, never recomputed: a replay reports the sequence the write
	/// was *originally* under, or a client would sit waiting on a seal
	/// that has already happened.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub seq: Option<u64>,
}

/// Last [`RING_SIZE`] ops per user with their outcome.
///
/// Lives *inside* `DB` so it serializes and ships with backups like
/// everything else: a restored owner still refuses to double-apply.
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(transparent)]
pub struct OpRing(DBMap<String, VecDeque<(String, OpOutcome)>>);

impl OpRing {
	pub fn is_empty(&self) -> bool { self.0.is_empty() }
	fn get(&self, user: &str, op: &str) -> Option<&OpOutcome> {
		self
			.0
			.get(user)
			.and_then(|ring| ring.iter().find(|(v, _)| v == op).map(|(_, o)| o))
	}
	fn record(&mut self, user: &str, op: &str, outcome: OpOutcome) {
		let ring = self.0.entry(user.to_owned()).or_default();
		ring.push_back((op.to_owned(), outcome));
		while ring.len() > RING_SIZE {
			ring.pop_front();
		}
	}
}

impl DB {
	/// The outcome recorded for `op`, if we've already applied it
	pub fn op_seen(&self, user: &str, op: &str) -> Option<OpOutcome> {
		self.ops.get(user, op).cloned()
	}
	pub fn op_record(&mut self, user: &str, op: &str, outcome: OpOutcome) {
		self.ops.record(user, op, outcome);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn outcome(id: &str) -> OpOutcome {
		OpOutcome {
			outcome: Outcome::Applied,
			id: id.parse().unwrap(),
			conflict_id: None,
			seq: Some(7),
		}
	}

	#[test]
	fn ops_are_remembered_per_user() {
		let mut db = DB::default();
		db.op_record("john", "babab_dabab", outcome("lusab_babad"));
		assert_eq!(
			db.op_seen("john", "babab_dabab"),
			Some(outcome("lusab_babad"))
		);
		// Another user replaying the same op id is a different write
		assert_eq!(db.op_seen("nina", "babab_dabab"), None);
		assert_eq!(db.op_seen("john", "lusab_babad"), None);
	}

	#[test]
	fn ring_forgets_the_oldest_first() {
		let mut db = DB::default();
		let ops: Vec<String> = (0..RING_SIZE + 2)
			.map(|_| common::socket::mint_op())
			.collect();
		for op in &ops {
			db.op_record("john", op, outcome("lusab_babad"));
		}
		assert_eq!(db.op_seen("john", &ops[0]), None, "oldest dropped");
		assert_eq!(db.op_seen("john", &ops[1]), None);
		assert!(db.op_seen("john", &ops[2]).is_some());
		assert!(db.op_seen("john", ops.last().unwrap()).is_some());
	}

	#[test]
	fn ring_survives_a_backup_roundtrip() {
		let mut db = DB::default();
		db.op_record("john", "babab_dabab", outcome("lusab_babad"));
		let data = serde_json::to_string(&db).unwrap();
		let db: DB = serde_json::from_str(&data).unwrap();
		assert_eq!(
			db.op_seen("john", "babab_dabab"),
			Some(outcome("lusab_babad"))
		);
	}

	#[test]
	fn a_db_without_ops_still_loads() {
		// Every db.json written before op ids existed looks like this
		let db: DB = serde_json::from_str(r#"{"chunks":[]}"#).unwrap();
		assert_eq!(db.op_seen("john", "babab_dabab"), None);
	}

	#[test]
	fn an_outcome_recorded_before_the_pool_has_no_sequence() {
		// A ring entry written by a build that had never heard of sequences,
		// or by a node that doesn't seal: both mean "nothing to wait for",
		// and both still load
		let id = "lusab_babad".parse::<ChunkId>().unwrap();
		let legacy = format!(r#"{{"outcome":"applied","id":"{}"}}"#, id.to_quint());
		let recorded: OpOutcome = serde_json::from_str(&legacy).unwrap();
		assert_eq!(recorded.seq, None);
		assert_eq!(
			serde_json::to_string(&recorded).unwrap(),
			legacy,
			"an absent sequence stays absent on the wire"
		);
	}
}
