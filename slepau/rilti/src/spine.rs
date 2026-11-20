//! **rilti's spine** (`docs/persistence.md`, step 2; slices 2 and 4 of
//! `docs/rilti.md`).
//!
//! The listening's own spine, at the path its `SERVICE` const derives
//! (`<home>/rilti.spine.redb`), and nothing else — **no state table and no
//! savefile**. The log *is* the dataset: a play and a playlist change land in
//! the op-log, and every read is a fold over it
//! ([`crate::play::Log::fold`] over the plays, [`crate::playlist::Playlists`]
//! over the lists), scoped to the asker only where the shape is one member's.
//!
//! **No seal lane, deliberately.** A checkpoint's other half is the state
//! table's snapshot, and rilti has none: its whole state is the log, so the
//! lane's spool would be an empty [`crate::play::Log`] standing in front of
//! every play the box still holds. The log's durability is the family's own
//! replication (`facts = "everywhere"`: every member box keeps it whole), and
//! its cut is the record's `history` word — rilti adds no trim of its own
//! (`docs/rilti.md` Q2: do not trim). vreji keeps a spine and runs no lane for
//! its own reason; this is rilti's.
//!
//! **Boot.** A spine that holds a log is the truth. One that doesn't gets the
//! empty world imported once — that is all the recovery ladder there is, and
//! the plays a fresh box is missing arrive from the family over the union
//! verb ([`crate::relay`]).

use std::{
	path::{Path, PathBuf},
	sync::Arc,
};

use common::{
	conf::Conf,
	spine::{Fact, Fold, Schema, Spine as Core, boot::open_signed},
};
use redb::{ReadTransaction, WriteTransaction};

use crate::{
	play::{History, Log, Stamped},
	playlist::Listed,
};

/// rilti's spine: the generic core carrying [`RiltiSchema`].
pub type Spine = Core<RiltiSchema>;

/// Where the spine lives: `<home>/rilti.spine.redb`, flat in the box's home
/// beside every other service's.
pub fn path(conf: &Conf) -> PathBuf { conf.spine_path.clone() }

/// **One commit's row half — always empty.** The log is the whole state, so
/// a batch of rows is never a thing rilti has; the type exists because the
/// core's seam names it.
#[derive(Default)]
pub struct Rows;

/// rilti's [`Schema`]: no state table, [`Log`] as `Data` (the fold the seal
/// seam asks for, and the shape a stopped box's state would have if it had
/// one), and [`Stamped`]'s one-op vocabulary.
pub struct RiltiSchema;

impl Schema for RiltiSchema {
	const SERVICE: &'static str = "rilti";
	type Data = Log;
	type Op = Stamped;
	type Rows = Rows;

	fn rows_empty(_rows: &Rows) -> bool { true }

	fn apply_rows(_txn: &WriteTransaction, _rows: &Rows) -> Result<(), String> { Ok(()) }

	/// Nothing to import: a fresh world is an empty log, and the log itself
	/// is written by the op-log the core owns.
	fn import(_txn: &WriteTransaction, _data: &Log) -> Result<(), String> { Ok(()) }

	/// **Not a row shape, and said so rather than answered empty.** rilti's
	/// state is its log; a scan of state tables would hand the caller a
	/// world with no plays in it, which is a lie a keeper would act on. The
	/// log is read through [`Spine::fold`], and no lane in this build asks
	/// for it (see this module's header).
	fn export(_txn: &ReadTransaction) -> Result<Log, String> {
		Err(
			"rilti keeps no rows — its whole state is its play and playlist log, \
		     folded on read (`slepau/rilti/src/spine.rs`)."
				.into(),
		)
	}

	fn tables() -> &'static [&'static str] { &[] }

	fn table_len(_txn: &ReadTransaction, name: &str) -> Result<u64, String> {
		Err(format!(
			"rilti has no table named '{name}': it keeps its log and no rows."
		))
	}

	fn cat(_txn: &ReadTransaction, _id: &str) -> Result<Option<serde_json::Value>, String> {
		// No row is held, so a well-formed id this spine doesn't hold is
		// every id — `Ok(None)`, never an error.
		Ok(None)
	}
}

impl Fold for RiltiSchema {
	fn fold(facts: &[Fact<Stamped>]) -> Log { Log::fold(facts) }
}

/// rilti's boot: the spine when it holds a log, the empty world imported once
/// when it doesn't.
pub fn boot(conf: &'static Conf) -> Arc<Spine> {
	let (spine, _) = open_signed::<RiltiSchema>(&path(conf));
	fresh(&spine);
	Arc::new(spine)
}

/// [`boot`] with its path spelled out — the door's own fixture builds a box
/// without the environment (`crate::serve`'s tests, `tests/door.rs`), the
/// shape `common::spine::boot`'s own `ladder_at` uses for the same reason.
pub fn boot_at(path: &Path) -> Arc<Spine> {
	let spine = Spine::open(path)
		.unwrap_or_else(|e| panic!("Couldn't open rilti's spine at {path:?}: {e}"));
	fresh(&spine);
	Arc::new(spine)
}

/// The first boot's whole ladder: an empty world, imported once. The op-log
/// table's existence is what [`Spine::has_world`] reads, so this is the mark
/// that a later boot reads the spine instead.
fn fresh(spine: &Spine) {
	if spine.has_world() {
		return;
	}
	spine
		.import(&Log::default())
		.unwrap_or_else(|e| panic!("Couldn't start rilti's spine: {e}"));
}

/// **The union receiver's one call**: adopt the facts and fold them in one
/// transaction. Answers how many were new — a replay is `Ok(0)`.
pub fn adopt_facts(spine: &Spine, facts: &[Fact<Stamped>]) -> Result<usize, String> {
	let (landed, _folded) = spine.union_facts(facts)?;
	Ok(landed)
}

/// **One member's history, folded on read** — no stored view: the fold is the
/// pure function `docs/replication.md` requires, and at ~22k facts a member a
/// year (slice 2's own estimate) a range scan per ask is the whole cost.
/// Memoizing by `(author, minute)` is slice 3's to buy if a screen ever shows
/// it is needed.
pub fn history(spine: &Spine, author: &str) -> History { spine.fold().of(author) }

/// **The family's playlists, folded on read** (slice 4): one list per id, the
/// winning change whole, newest first. Unlike a play history this is not
/// scoped to the asker — a playlist is a shared list, and the author on each
/// row says whose hand wrote the version that won.
pub fn playlists(spine: &Spine) -> Vec<Listed> { spine.fold().playlists.lists }

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;
	use crate::play::{Ended, Op};

	fn tmp(test: &str) -> TmpDir { TmpDir::new("rilti_spine", test) }

	fn played(author: &str, counter: u64, id: &str, ended: Ended) -> Fact<Stamped> {
		Fact::new(
			author,
			Stamped::new(counter, Op::Played {
				id: id.into(),
				at: 1_700_000_000,
				heard_ms: 20_000,
				ended,
			}),
		)
	}

	/// A fresh box boots into a world and keeps what it is handed; a second
	/// boot reads the spine, never an empty world over it.
	#[test]
	fn a_fresh_world_is_imported_once_then_the_spine_is_the_truth() {
		let dir = tmp("boot");
		let path = dir.join("rilti.spine.redb");
		{
			let a = boot_at(&path);
			assert!(a.has_world());
			assert_eq!(
				adopt_facts(&a, &[played("anna", 1, "one", Ended::Done)]),
				Ok(1)
			);
			assert_eq!(history(&a, "anna").len(), 1);
		}
		let b = boot_at(&path);
		assert_eq!(
			history(&b, "anna").plays[0].id,
			"one",
			"the second boot reads the play the first one wrote"
		);
	}

	/// A replay lands nothing; a refused cargo leaves the log where it was.
	#[test]
	fn a_redelivery_is_a_no_op() {
		let dir = tmp("replay");
		let box_ = boot_at(&dir.join("rilti.spine.redb"));
		let facts = vec![played("anna", 1, "one", Ended::Done)];
		assert_eq!(adopt_facts(&box_, &facts), Ok(1));
		assert_eq!(adopt_facts(&box_, &facts), Ok(0));
		assert_eq!(history(&box_, "anna").len(), 1);
	}

	/// `export` refuses rather than answering an empty world — the log is
	/// the state, and there is no row shape to hand a keeper.
	#[test]
	fn there_is_no_row_shape_to_export() {
		let dir = tmp("export");
		let box_ = boot_at(&dir.join("rilti.spine.redb"));
		assert!(box_.export().is_err(), "no rows, no savefile");
		assert!(RiltiSchema::tables().is_empty());
	}
}
