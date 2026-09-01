//! The first-boot recovery ladder for a spine service (docs/persistence.md):
//! what a boot reads while the spine has no `initialized` marker yet, in
//! the same order [`crate::init`] always has — savefile, pool head, legacy
//! plaintext backups, empty default.
//!
//! The one difference from [`crate::init`]'s ladder is the pool half: a
//! spine service seals **checkpoint + ops-since** ([`seal`]), so its head
//! goes through [`seal::from_pool_head`] — an envelope folds (Data now,
//! the ops handed back for the service to replay through its own apply),
//! a legacy plain-Data head parses as it always did. Handing an envelope
//! to Data's serde would quietly read it as an empty world.

use log::{error, info};
use pool::Pool;

use super::{OpEntry, Schema, seal};
use crate::{conf::Conf, init};

/// First-boot recovery ladder for a spine service: savefile -> pool head
/// (envelope-aware) -> legacy backups -> default. Returns the folded Data
/// plus any ops-since from an envelope head for the service to replay.
///
/// # Panics
///
/// On [`pool::PoolError::FromTheFuture`] — old code never loads a
/// snapshot from the future, and it must not quietly boot empty over one
/// either: an empty DB here would be sealed back over that head within
/// the hour.
pub fn ladder<S: Schema>(conf: &'static Conf) -> (S::Data, Vec<OpEntry<S::Op>>)
where
	S::Data: Default,
{
	ladder_at::<S>(
		&conf.db_path,
		init::pool(),
		&conf.pool_dataset,
		&conf.db_backup_folder,
	)
}

/// [`ladder`] with its paths spelled out, so the order is testable
/// without a process-wide environment.
fn ladder_at<S: Schema>(
	db_path: &str,
	pool: Option<&Pool>,
	dataset: &str,
	backups: &str,
) -> (S::Data, Vec<OpEntry<S::Op>>)
where
	S::Data: Default,
{
	if let Some(data) = init::read_db::<S::Data>(db_path) {
		info!("Read {db_path}");
		return (data, Vec::new());
	}
	if let Some(found) = pool.and_then(|pool| pool_head::<S>(pool, dataset)) {
		return found;
	}
	if let Some(data) = init::newest_backup::<S::Data>(backups) {
		return (data, Vec::new());
	}
	info!("Reading {db_path} failed, initializing empty DB");
	(S::Data::default(), Vec::new())
}

/// The dataset's highest verified head: Data folded, the ops-since handed
/// back for the caller to replay.
fn pool_head<S: Schema>(
	pool: &Pool,
	dataset: &str,
) -> Option<(S::Data, Vec<OpEntry<S::Op>>)> {
	let (seq, plain) = init::pool_head_bytes(pool, dataset)?;
	match seal::from_pool_head::<S>(&plain) {
		Ok((data, ops)) => {
			info!(
				"Recovered '{dataset}' from the pool head at seq {seq} ({} op(s) to \
				 replay).",
				ops.len()
			);
			Some((data, ops))
		},
		Err(err) => {
			error!("The pool head for '{dataset}' doesn't parse: {err}");
			None
		},
	}
}

#[cfg(test)]
mod tests {
	use std::{fs, path::Path, sync::Arc};

	use pool::Budget;

	use super::{super::toy::*, *};
	use crate::{
		spine::{Spine, seal::Sealer},
		test_env::TmpDir,
		utils::get_secs,
	};

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("common_spine_boot", test) }

	/// A pool with its own keys, so tests never touch `keys/`.
	fn tmp_pool(dir: &Path) -> Pool {
		Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k")).unwrap()
	}

	fn data(notes: &[(u64, &str)]) -> ToyData {
		ToyData {
			notes: notes.iter().map(|(id, t)| (*id, (*t).into())).collect(),
		}
	}

	fn run(dir: &TmpDir, pool: Option<&Pool>) -> (ToyData, Vec<OpEntry<ToyOp>>) {
		ladder_at::<Toy>(
			dir.join("toy.db.json").to_str().unwrap(),
			pool,
			"toy",
			dir.join("back").to_str().unwrap(),
		)
	}

	fn put(spine: &Spine<Toy>, id: u64, text: &str) {
		let mut rows = ToyRows::default();
		rows.put.push((id, text.into()));
		spine.commit(
			rows,
			vec![ToyOp::Put {
				id,
				text: text.into(),
			}],
			"",
			true,
		);
	}

	#[test]
	fn the_savefile_wins_when_present() {
		let dir = tmp_dir("savefile");
		fs::write(
			dir.join("toy.db.json"),
			serde_json::to_string(&data(&[(1, "file")])).unwrap(),
		)
		.unwrap();
		let pool = tmp_pool(&dir);
		pool
			.snapshot(
				"toy",
				&serde_json::to_vec(&data(&[(1, "head")])).unwrap(),
				&Budget::default(),
			)
			.unwrap();

		let (got, ops) = run(&dir, Some(&pool));
		assert_eq!(got, data(&[(1, "file")]), "the file is the newest truth");
		assert!(ops.is_empty(), "a savefile carries no ops to replay");
	}

	#[test]
	fn an_envelope_head_folds_data_plus_ops() {
		let dir = tmp_dir("envelope");
		let spine = Arc::new(Spine::<Toy>::open(&dir.join("spine.redb")).unwrap());
		spine.import(&ToyData::default()).unwrap();
		put(&spine, 1, "a");
		let mut sealer = Sealer::new(spine.clone());
		sealer.checkpoint(get_secs()).unwrap(); // the base holds note 1
		put(&spine, 2, "b");
		put(&spine, 1, "a2"); // the change rides as ops-since
		let pool = tmp_pool(&dir);
		pool
			.snapshot(
				"toy",
				&sealer.envelope(get_secs()).unwrap(),
				&Budget::default(),
			)
			.unwrap();

		let (mut got, ops) = run(&dir, Some(&pool));
		assert_eq!(got, data(&[(1, "a")]), "the checkpoint's Data, folded");
		assert_eq!(ops.len(), 2, "the ops-since come back to replay");
		for entry in &ops {
			got.apply(&entry.op);
		}
		assert_eq!(
			got,
			spine.export().unwrap(),
			"base + ops = the writer's state"
		);
	}

	#[test]
	fn a_legacy_plain_head_still_parses() {
		let dir = tmp_dir("legacy_head");
		let pool = tmp_pool(&dir);
		pool
			.snapshot(
				"toy",
				&serde_json::to_vec(&data(&[(7, "plain")])).unwrap(),
				&Budget::default(),
			)
			.unwrap();

		let (got, ops) = run(&dir, Some(&pool));
		assert_eq!(got, data(&[(7, "plain")]));
		assert!(ops.is_empty(), "a plain head has no delta");
	}

	#[test]
	fn a_corrupt_savefile_falls_through_to_the_pool() {
		let dir = tmp_dir("corrupt");
		fs::write(dir.join("toy.db.json"), "{ this isn't json").unwrap();
		let pool = tmp_pool(&dir);
		pool
			.snapshot(
				"toy",
				&serde_json::to_vec(&data(&[(1, "head")])).unwrap(),
				&Budget::default(),
			)
			.unwrap();

		let (got, _) = run(&dir, Some(&pool));
		assert_eq!(got, data(&[(1, "head")]));
	}

	#[test]
	fn nothing_anywhere_is_the_default() {
		let dir = tmp_dir("empty");
		let pool = tmp_pool(&dir);
		let (got, ops) = run(&dir, Some(&pool));
		assert_eq!(got, ToyData::default());
		assert!(ops.is_empty());
	}
}
