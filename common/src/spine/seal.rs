//! The checkpoint + delta seal lane (docs/persistence.md, "Checkpoints,
//! deltas, trim").
//!
//! The pool lane seals **checkpoint + ops-since**, never a whole snapshot
//! per seal. The pool's CDC dedup makes the unchanged `data` prefix free
//! across seals, so bytes-in-pool are proportional to change — while each
//! head stays self-contained: fold `data`, replay `ops`, no multi-head
//! reassembly.
//!
//! One heuristic, one trim rule derived from it, no independent timers:
//! checkpoint when [`CHECKPOINT_OPS`] ops accumulated, or a day passed
//! with at least one op — plus one free checkpoint on clean shutdown, so
//! every clean restart is a fresh base. The trim (back to the
//! second-newest checkpoint) lives in [`Spine::checkpoint_at`].

use std::sync::Arc;

use log::info;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use super::{Checkpoint, OpEntry, Schema, Spine};
use crate::utils::SECS_IN_DAY;

/// The envelope's format marker — its presence is also how a reader tells
/// an envelope from a legacy plain-Data head.
pub const SPINE_SEAL_FORMAT: u32 = 1;
/// Checkpoint when this many ops accumulated since the last one.
pub const CHECKPOINT_OPS: u64 = 10_000;
/// …or when this long passed *and* at least one op landed.
pub const CHECKPOINT_SECS: u64 = SECS_IN_DAY;

/// What a seal writes: the checkpoint's Data spliced in verbatim (already
/// serialized — the CDC-stable prefix), the ops since it serialized fresh.
#[derive(Serialize)]
struct EnvelopeOut<'a, O> {
	spine_seal: u32,
	checkpoint_seq: u64,
	data: &'a RawValue,
	ops: &'a [OpEntry<O>],
}

/// What a boot reads back — `checkpoint_seq` rides along for
/// [`from_pool_head_with_end`]'s cursor; the fold itself never needs it.
#[derive(Deserialize)]
struct EnvelopeIn<D, O> {
	checkpoint_seq: u64,
	data: D,
	ops: Vec<OpEntry<O>>,
}

/// A pool head's bytes back into `(Data, ops)` — the boot ladder's half.
/// An envelope folds (Data, then the service replays the ops via its own
/// apply); a legacy head is plain Data JSON with no ops.
pub fn from_pool_head<S: Schema>(
	bytes: &[u8],
) -> Result<(S::Data, Vec<OpEntry<S::Op>>), String> {
	from_pool_head_with_end::<S>(bytes).map(|(data, ops, _)| (data, ops))
}

/// [`from_pool_head`] plus where the writer's op-log ended when it sealed:
/// the last riding op's seq + 1, or the checkpoint's cut when none rode.
/// `None` for a legacy plain-Data head, which carries no cursor at all.
/// The CLI's `verify` compares this against a stopped spine's `oplog_end`.
pub fn from_pool_head_with_end<S: Schema>(
	bytes: &[u8],
) -> Result<(S::Data, Vec<OpEntry<S::Op>>, Option<u64>), String> {
	let err = |e: &dyn std::fmt::Display| e.to_string();
	let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| err(&e))?;
	if value.get("spine_seal").is_some() {
		let env: EnvelopeIn<S::Data, S::Op> =
			serde_json::from_value(value).map_err(|e| err(&e))?;
		let end = env
			.ops
			.last()
			.map(|entry| entry.seq + 1)
			.unwrap_or(env.checkpoint_seq);
		Ok((env.data, env.ops, Some(end)))
	} else {
		Ok((
			serde_json::from_value(value).map_err(|e| err(&e))?,
			Vec::new(),
			None,
		))
	}
}

/// The seal lane's stateful half: the newest checkpoint's Data, serialized
/// once and reused by every seal until the next checkpoint replaces it —
/// a seal between checkpoints serializes only the ops.
pub struct Sealer<S: Schema> {
	spine: Arc<Spine<S>>,
	base: Option<(Checkpoint, Vec<u8>)>,
}

impl<S: Schema> Sealer<S> {
	pub fn new(spine: Arc<Spine<S>>) -> Self { Self { spine, base: None } }

	/// The policy, verbatim from the doc: `ops_since_checkpoint > 10_000`
	/// OR `24 h elapsed && at least 1 op`.
	pub fn checkpoint_due(&self, now: u64) -> bool {
		let (seq, time) = self.newest();
		let ops = self.spine.oplog_end().saturating_sub(seq);
		ops > CHECKPOINT_OPS || (ops >= 1 && now >= time.saturating_add(CHECKPOINT_SECS))
	}

	/// Cuts a checkpoint now: re-export Data, serialize once, record the
	/// bookkeeping (which trims the op-log back to the second-newest
	/// checkpoint), cache the bytes for the seals between here and the
	/// next one.
	pub fn checkpoint(&mut self, now: u64) -> Result<Checkpoint, String> {
		let (data, seq) = self.spine.export_with_seq()?;
		let bytes = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
		let (cp, trimmed) = self.spine.checkpoint_at(seq, now)?;
		if trimmed > 0 {
			info!("Checkpoint at seq {seq} trimmed {trimmed} op-log entrie(s) behind it.");
		}
		self.base = Some((cp, bytes));
		Ok(cp)
	}

	/// The clean-shutdown checkpoint: only when something happened since
	/// the newest one — a restart cycle with nothing to say records
	/// nothing.
	pub fn checkpoint_if_dirty(&mut self, now: u64) -> Result<Option<Checkpoint>, String> {
		if self.spine.oplog_end() > self.newest().0 {
			return self.checkpoint(now).map(Some);
		}
		Ok(None)
	}

	/// One seal's bytes: the cached checkpoint plus the ops since it.
	/// Takes the checkpoint first when the policy says one is due.
	pub fn envelope(&mut self, now: u64) -> Result<Vec<u8>, String> {
		self.ensure_base(now)?;
		if self.checkpoint_due(now) {
			self.checkpoint(now)?;
		}
		let (cp, bytes) = self.base.as_ref().expect("ensure_base filled it");
		let ops = self.spine.oplog_since(cp.seq.saturating_sub(1), usize::MAX);
		let data: &RawValue = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
		serde_json::to_vec(&EnvelopeOut {
			spine_seal: SPINE_SEAL_FORMAT,
			checkpoint_seq: cp.seq,
			data,
			ops: &ops,
		})
		.map_err(|e| e.to_string())
	}

	/// The first seal after a boot has no cached bytes. A clean shutdown
	/// checkpointed last, so the tables *are* the state at that seq and a
	/// re-export re-creates it — no new checkpoint recorded. Ops after
	/// the newest checkpoint (a crash, or no checkpoint at all) mean its
	/// Data went down with the process: cut a fresh one.
	fn ensure_base(&mut self, now: u64) -> Result<(), String> {
		if self.base.is_some() {
			return Ok(());
		}
		if let Some(cp) = self.spine.checkpoints().last().copied() {
			let (data, seq) = self.spine.export_with_seq()?;
			if seq == cp.seq {
				let bytes = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
				self.base = Some((cp, bytes));
				return Ok(());
			}
		}
		self.checkpoint(now).map(|_| ())
	}

	/// The newest checkpoint's `(seq, time)` — the cached one while the
	/// process runs, the stored list's tail right after a boot, and the
	/// "nothing yet" floor (seq 1, the dawn of time) on a fresh spine.
	fn newest(&self) -> (u64, u64) {
		self
			.base
			.as_ref()
			.map(|(cp, _)| (cp.seq, cp.time))
			.or_else(|| self.spine.checkpoints().last().map(|cp| (cp.seq, cp.time)))
			.unwrap_or((1, 0))
	}
}

#[cfg(test)]
mod tests {
	use super::{super::toy::*, *};
	use crate::{test_env::TmpDir, utils::get_secs};

	fn setup(test: &str) -> (TmpDir, Arc<Spine<Toy>>) {
		let dir = TmpDir::new("common_spine_seal", test);
		let spine = Arc::new(Spine::open(&dir.join("spine.redb")).unwrap());
		spine.import(&ToyData::default()).unwrap();
		(dir, spine)
	}

	fn put(spine: &Spine<Toy>, id: u64, text: &str) {
		let mut rows = ToyRows::default();
		rows.put.push((id, text.into()));
		let seqs = spine.commit(
			rows,
			vec![ToyOp::Put {
				id,
				text: text.into(),
			}],
			"",
			true,
		);
		assert_eq!(seqs.len(), 1);
	}

	fn seqs(spine: &Spine<Toy>) -> Vec<u64> {
		spine
			.oplog_since(0, usize::MAX)
			.iter()
			.map(|e| e.seq)
			.collect()
	}

	/// The envelope is checkpoint + ops-since; folding it reproduces the
	/// writer's state; a legacy plain-Data head still parses.
	#[test]
	fn the_envelope_folds_back_to_the_writers_state() {
		let (_dir, spine) = setup("envelope");
		let now = get_secs();
		put(&spine, 1, "a");
		let mut sealer = Sealer::new(spine.clone());

		// First seal: a fresh base — the checkpoint covers the op, no delta
		let bytes = sealer.envelope(now).unwrap();
		let (data, ops) = from_pool_head::<Toy>(&bytes).unwrap();
		assert_eq!(data.notes, vec![(1, "a".into())]);
		assert!(ops.is_empty(), "the checkpoint just covered everything");

		// Later ops ride the same base as deltas
		put(&spine, 2, "b");
		put(&spine, 1, "a2");
		let bytes = sealer.envelope(now).unwrap();
		let (mut data, ops) = from_pool_head::<Toy>(&bytes).unwrap();
		assert_eq!(data.notes, vec![(1, "a".into())], "the base didn't move");
		assert_eq!(ops.len(), 2, "the change rides as ops");
		for entry in &ops {
			data.apply(&entry.op);
		}
		assert_eq!(
			data,
			spine.export().unwrap(),
			"base + ops = the writer's state"
		);

		// A legacy head is plain Data — the reader tells them apart
		let legacy = serde_json::to_vec(&spine.export().unwrap()).unwrap();
		let (data, ops) = from_pool_head::<Toy>(&legacy).unwrap();
		assert_eq!(data, spine.export().unwrap());
		assert!(ops.is_empty());
	}

	/// One heuristic: over the op budget, or a day with at least one op.
	/// And the shutdown checkpoint is free only when something happened.
	#[test]
	fn the_checkpoint_policy_counts_ops_and_days() {
		let (_dir, spine) = setup("policy");
		let day_one = 1_700_000_000u64;
		let mut sealer = Sealer::new(spine.clone());
		put(&spine, 1, "a");
		sealer.envelope(day_one).unwrap(); // the base, cut at day one

		// Nothing new: never due, not even a day later
		assert!(!sealer.checkpoint_due(day_one + CHECKPOINT_SECS + 1));

		// One op: due only once the day has passed
		put(&spine, 2, "b");
		assert!(!sealer.checkpoint_due(day_one + CHECKPOINT_SECS - 1));
		assert!(sealer.checkpoint_due(day_one + CHECKPOINT_SECS));

		// A burst: due immediately once past the op budget
		let ops: Vec<ToyOp> = (0..CHECKPOINT_OPS)
			.map(|id| ToyOp::Put {
				id,
				text: String::new(),
			})
			.collect();
		spine.commit(ToyRows::default(), ops, "", true);
		assert!(
			sealer.checkpoint_due(day_one),
			"over the op budget, no day needed"
		);

		// The clean-shutdown checkpoint
		assert!(sealer.checkpoint_if_dirty(day_one).unwrap().is_some());
		assert_eq!(
			sealer.checkpoint_if_dirty(day_one).unwrap(),
			None,
			"nothing new, nothing recorded"
		);
	}

	/// Trim keeps a window back to the second-newest checkpoint — the
	/// extra generation is federation headroom — and the seq counter
	/// never rewinds.
	#[test]
	fn trim_keeps_a_window_back_to_the_second_newest_checkpoint() {
		let (_dir, spine) = setup("trim");
		let now = get_secs();
		let mut sealer = Sealer::new(spine.clone());
		put(&spine, 1, "a");
		put(&spine, 2, "b");
		put(&spine, 3, "c");
		sealer.checkpoint(now).unwrap(); // cut at seq 4
		assert_eq!(seqs(&spine), vec![1, 2, 3], "one checkpoint trims nothing");

		put(&spine, 4, "d");
		put(&spine, 5, "e");
		sealer.checkpoint(now).unwrap(); // [4, 6] — trim behind seq 4
		assert_eq!(
			seqs(&spine),
			vec![4, 5],
			"ops behind the second-newest checkpoint went"
		);

		put(&spine, 6, "f");
		sealer.checkpoint(now).unwrap(); // [4, 6, 7] — trim behind seq 6
		assert_eq!(seqs(&spine), vec![6]);
		assert_eq!(spine.checkpoints().len(), 3);
		assert_eq!(spine.oplog_end(), 7, "the seq counter never rewinds");
	}

	/// A clean shutdown's checkpoint is the next boot's base — no new
	/// checkpoint recorded when nothing moved since; a crash's stray ops
	/// force a fresh one (the old base's bytes died with the process).
	#[test]
	fn a_restart_reuses_the_clean_shutdown_checkpoint() {
		let (_dir, spine) = setup("restart");
		let now = get_secs();
		put(&spine, 1, "a");
		let mut sealer = Sealer::new(spine.clone());
		sealer.checkpoint(now).unwrap();
		let before = spine.checkpoints();

		// A new process: a fresh Sealer with no cached bytes
		let mut sealer = Sealer::new(spine.clone());
		let bytes = sealer.envelope(now).unwrap();
		let (data, ops) = from_pool_head::<Toy>(&bytes).unwrap();
		assert_eq!(spine.checkpoints(), before, "no checkpoint was added");
		assert_eq!(data, spine.export().unwrap());
		assert!(ops.is_empty());

		// But ops that landed before a *crash* force a fresh base
		put(&spine, 2, "b");
		let mut sealer = Sealer::new(spine.clone());
		sealer.envelope(now).unwrap();
		assert_eq!(
			spine.checkpoints().len(),
			before.len() + 1,
			"a fresh base was cut"
		);
	}
}
