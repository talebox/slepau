use std::collections::VecDeque;

use client::union::Held;
use common::proquint::Proquint;
use serde::{Deserialize, Serialize};

use super::{DB, DBMap, chunk::ChunkId};

/// A client-minted op id, naming one queued write
pub type OpId = Proquint<u32>;

/// One user's slice of the ring: the last [`RING_SIZE`] `(op, outcome)`
/// pairs. Also the spine's `op_ring` row shape (`super::spine`).
pub type RingRow = VecDeque<(String, OpOutcome)>;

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
	/// **Provisional, not durable.** This node took the write for an owner
	/// it cannot reach (`common::stage`): it is in the local view, it is in
	/// this node's stage journal, and it has not been seen by the node that
	/// owns the dataset.
	///
	/// It travels beside an *absent* [`OpOutcome::seq`], and that pairing is
	/// the whole promise: a sequence is this node saying "a seal of mine
	/// will cover this", and a stage's seal covers nothing, because a stage
	/// never publishes heads. Letting a staged write claim a sequence would
	/// be a durable ack for a write no owner has heard of — promise 2 broken
	/// at its root, and broken silently, which is the only way it is ever
	/// really broken.
	///
	/// Absent means `false`: every outcome any build ever wrote, and every
	/// write on a node that holds its own pen.
	#[serde(default, skip_serializing_if = "not")]
	pub staged: bool,
}

/// `skip_serializing_if` wants a predicate over a reference; `bool`'s own
/// `Not` takes it by value.
fn not(v: &bool) -> bool { !v }

/// Last [`RING_SIZE`] ops per user with their outcome.
///
/// Lives *inside* `DB` so it serializes and ships with backups like
/// everything else: a restored owner still refuses to double-apply.
#[derive(Serialize, Deserialize, Default, Debug, Clone)]
#[serde(transparent)]
pub struct OpRing(DBMap<String, RingRow>);

impl OpRing {
	pub fn is_empty(&self) -> bool { self.0.is_empty() }
	fn get(&self, user: &str, op: &str) -> Option<&OpOutcome> {
		self
			.0
			.get(user)
			.and_then(|ring| ring.iter().find(|(v, _)| v == op).map(|(_, o)| o))
	}
	/// The append-and-trim itself. `pub(crate)` because replaying an
	/// [`super::spine::Op::RingRecord`] runs the very same mutation
	/// ([`crate::db::def::DBData::apply`]) — one implementation, so a
	/// replayed ring can't drift from a written one.
	pub(crate) fn record(&mut self, user: &str, op: &str, outcome: OpOutcome) {
		let ring = self.0.entry(user.to_owned()).or_default();
		ring.push_back((op.to_owned(), outcome));
		while ring.len() > RING_SIZE {
			ring.pop_front();
		}
	}
	/// One user's row, post-state — what a write-through commit restates.
	pub(crate) fn row(&self, user: &str) -> Option<&RingRow> { self.0.get(user) }
	/// Every row, for the spine's import/export.
	pub(crate) fn rows(&self) -> &DBMap<String, RingRow> { &self.0 }
	/// One row, whole, back out of the spine's `op_ring` table.
	pub(crate) fn set_row(&mut self, user: String, row: RingRow) {
		self.0.insert(user, row);
	}

	/// **Everything this pen applied, newest first, one camper at a time.**
	///
	/// Round-robin across users rather than user by user, because the head
	/// this feeds has room for a window and the front of it must not belong
	/// to whoever happens to sort first. Anna's newest write and John's
	/// newest write are both news; Anna's two-hundredth is not.
	///
	/// **Staged outcomes are left out, and that is the load-bearing line.** A
	/// staged write is one this box took for an owner it could not reach: it
	/// is in the local view and in this box's stage journal, and no pen has
	/// seen it. Naming it in a head would tell a carrier to drop a write
	/// nobody applied — promise 2 broken silently, which is the only way it
	/// is ever really broken. It is the same pairing
	/// [`OpOutcome::staged`] already keeps with [`OpOutcome::seq`].
	///
	/// `pub` because [`crate::canon`] asks the same question of a ring that
	/// came back out of a *snapshot* rather than off the live DB — the same
	/// filter, or a staged write would be canon on one path and not the other.
	pub fn applied(&self) -> Vec<Held> {
		let mut cursors: Vec<_> = self
			.0
			.iter()
			.map(|(user, ring)| (user, ring.iter().rev()))
			.collect();
		let mut out = vec![];
		while !cursors.is_empty() {
			cursors.retain_mut(|(user, ops)| match ops.next() {
				Some((op, outcome)) => {
					if !outcome.staged {
						out.push(Held::new(user.as_str(), op));
					}
					true
				},
				None => false,
			});
		}
		out
	}
}

impl DB {
	/// The outcome recorded for `op`, if we've already applied it
	pub fn op_seen(&self, user: &str, op: &str) -> Option<OpOutcome> {
		self.ops.get(user, op).cloned()
	}
	pub fn op_record(&mut self, user: &str, op: &str, outcome: OpOutcome) {
		self.ops.record(user, op, outcome.clone());
		// Write-through: the row restated (checkpoint truth), the delta
		// journaled (envelope replay) — one durable commit.
		if self.spine.is_some() {
			let row = self.ops.row(user).cloned().unwrap_or_default();
			self.commit(
				super::spine::Rows {
					ring_put: vec![(user.to_owned(), row)],
					..Default::default()
				},
				vec![super::spine::Op::RingRecord {
					user: user.to_owned(),
					op_id: op.to_owned(),
					outcome,
				}],
				user,
			);
		}
	}

	/// What this pen has applied lately, newest first — what the next head
	/// carries so a journal somewhere else can clear itself (D3).
	pub fn applied(&self) -> Vec<Held> { self.ops.applied() }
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
			staged: false,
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

	/// **What the next head will say**, and the order it says it in: newest
	/// first, one camper at a time, so a head's window is never one person's.
	#[test]
	fn the_applied_window_is_newest_first_and_fair() {
		let mut db = DB::default();
		for op in ["a1", "a2", "a3"] {
			db.op_record("anna", op, outcome("lusab_babad"));
		}
		for op in ["j1", "j2"] {
			db.op_record("john", op, outcome("lusab_babad"));
		}
		assert_eq!(
			db.applied()
				.iter()
				.map(|held| held.op.as_str())
				.collect::<Vec<_>>(),
			vec!["a3", "j2", "a2", "j1", "a1"]
		);
		assert_eq!(db.applied()[0], Held::new("anna", "a3"));
	}

	/// **A staged write is nobody's canon**, so it is never news. Naming one
	/// in a head would tell a carrier to drop a write no pen has seen — the
	/// same pairing [`OpOutcome::staged`] already keeps with the sequence.
	#[test]
	fn a_staged_write_never_rides_a_head() {
		let mut db = DB::default();
		db.op_record("anna", "landed", outcome("lusab_babad"));
		db.op_record("anna", "held", OpOutcome {
			seq: None,
			staged: true,
			..outcome("lusab_babad")
		});
		assert_eq!(db.applied(), vec![Held::new("anna", "landed")]);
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

	#[test]
	fn a_staged_outcome_never_carries_a_sequence() {
		// The pairing is the promise: provisional and un-sealed, or durable
		// and sealed — never a staged write claiming a seal no owner will make
		let id = "lusab_babad".parse::<ChunkId>().unwrap();
		let staged = OpOutcome {
			outcome: Outcome::Applied,
			id,
			conflict_id: None,
			seq: None,
			staged: true,
		};
		let json = serde_json::to_string(&staged).unwrap();
		assert!(json.contains(r#""staged":true"#), "{json}");
		assert!(!json.contains("seq"), "{json}");
		assert_eq!(serde_json::from_str::<OpOutcome>(&json).unwrap(), staged);

		// And an ordinary durable ack is unchanged, byte for byte
		let durable = OpOutcome {
			staged: false,
			seq: Some(7),
			..staged
		};
		let json = serde_json::to_string(&durable).unwrap();
		assert!(!json.contains("staged"), "{json}");
		assert!(json.contains(r#""seq":7"#), "{json}");
	}
}
