//! The first-boot recovery ladder for a spine service (docs/persistence.md):
//! what a boot reads while the spine has no `initialized` marker yet, in
//! the same order [`crate::init`] always has — savefile, pool head, legacy
//! plaintext backups, empty default.
//!
//! The one difference from [`crate::init`]'s ladder is the pool half: a
//! spine service seals **checkpoint + ops-since** ([`seal`]), so its head
//! goes through [`seal::fold_pool_head`] — an envelope folds (Data now,
//! the ops handed back for the service to replay through its own apply),
//! a legacy plain-Data head parses as it always did. Handing an envelope
//! to Data's serde would quietly read it as an empty world — and a head
//! that is there and won't fold, from a newer build or torn, stops the
//! boot rather than walking on to the backups and the empty default
//! ([`ladder`]'s `# Panics`).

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
/// On a pool head this build cannot fold: one sealed by a newer build
/// ([`pool::PoolError::FromTheFuture`] from the pool layer, or
/// [`seal::HeadError::FromTheFuture`] from the envelope inside it), or one
/// that verified and still doesn't parse. Old code never loads a snapshot
/// from the future, and a head that *exists* must never quietly become an
/// empty DB: it would be sealed back over that head within the hour. The
/// legacy backups and the empty default are for a box with no head at all
/// ([`refuse`] is the whole of that rule).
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
/// back for the caller to replay. `None` is **no head** — a head that is
/// there and can't be folded never comes back as `None`, see [`refuse`].
fn pool_head<S: Schema>(
	pool: &Pool,
	dataset: &str,
) -> Option<(S::Data, Vec<OpEntry<S::Op>>)> {
	let (seq, plain) = init::pool_head_bytes(pool, dataset)?;
	match seal::fold_pool_head::<S>(&plain) {
		Ok((data, ops, _)) => {
			info!(
				"Recovered '{dataset}' from the pool head at seq {seq} ({} op(s) to \
				 replay).",
				ops.len()
			);
			Some((data, ops))
		},
		Err(err) => refuse(dataset, seq, &err),
	}
}

/// Refusing to boot is the whole point, so it says why in one breath —
/// the same breath `init::pool_head_bytes` uses for a head the *pool*
/// can't read. A head that verified and won't fold is never "nothing to
/// recover from": falling through to the backups or the empty default
/// would hand the seal loop an empty DB to write over it (P1).
fn refuse(dataset: &str, seq: u64, err: &seal::HeadError) -> ! {
	let message = match err {
		seal::HeadError::FromTheFuture { .. } => format!(
			"Pool dataset '{dataset}' (seq {seq}) was sealed by a newer build ({err}). \
			 Refusing to boot: starting empty here would overwrite that snapshot \
			 within the hour. Upgrade this node, or point it at another pool."
		),
		seal::HeadError::Parse(why) => format!(
			"Pool dataset '{dataset}''s head at seq {seq} verified but doesn't fold: \
			 {why}. Refusing to boot: starting empty here would overwrite that \
			 snapshot within the hour. Have a look at that head, or point this node \
			 at another pool."
		),
	};
	error!("{message}");
	panic!("{message}");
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

	/// A real envelope with its inner format bumped — what a newer build
	/// would seal, byte for byte, apart from the one number.
	fn envelope_from_the_future(dir: &TmpDir) -> Vec<u8> {
		let spine = Arc::new(Spine::<Toy>::open(&dir.join("spine.redb")).unwrap());
		spine.import(&data(&[(1, "tomorrow's")])).unwrap();
		let mut sealer = Sealer::new(spine.clone());
		let bytes = sealer.envelope(get_secs()).unwrap();
		let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
		value["spine_seal"] = serde_json::json!(seal::SPINE_SEAL_FORMAT + 1);
		serde_json::to_vec(&value).unwrap()
	}

	/// **Old code never reads data from the future** — promise 10, one
	/// layer inside the pool head. An envelope sealed by a newer build
	/// stops the service, the same way a newer *pool* head does: booting
	/// empty over it would seal an empty DB back over that head within the
	/// hour (FED-8).
	#[test]
	#[should_panic(expected = "newer build")]
	fn a_head_sealed_by_a_newer_build_refuses_to_boot_rather_than_starting_empty() {
		let dir = tmp_dir("future");
		let bytes = envelope_from_the_future(&dir);
		let pool = tmp_pool(&dir);
		pool.snapshot("toy", &bytes, &Budget::default()).unwrap();
		run(&dir, Some(&pool));
	}

	/// A head that verified and still doesn't fold is not "no head": the
	/// ladder must stop there, never fall through to an empty default the
	/// seal loop would then write over the real one (FED-8, P1).
	#[test]
	#[should_panic(expected = "Refusing to boot")]
	fn a_head_that_doesnt_parse_refuses_to_boot_rather_than_starting_empty() {
		let dir = tmp_dir("corrupt_head");
		let pool = tmp_pool(&dir);
		let torn = br#"{"spine_seal":1,"checkpoint_seq":1,"data":{"notes":"no"},"ops":[]}"#;
		pool.snapshot("toy", torn, &Budget::default()).unwrap();
		run(&dir, Some(&pool));
	}

	/// …and the two refusals above are about a head that *exists*. With no
	/// head at all the ladder still walks on to the legacy plaintext
	/// backups, which is what keeps the pool an addition and never a
	/// one-way door.
	#[test]
	fn a_legacy_backup_still_boots_a_box_with_no_head() {
		let dir = tmp_dir("legacy_backup");
		let pool = tmp_pool(&dir);
		let backups = dir.join("back");
		fs::create_dir_all(&backups).unwrap();
		fs::write(
			backups.join("19000.json"),
			serde_json::to_string(&data(&[(3, "from the shelf")])).unwrap(),
		)
		.unwrap();
		let (got, ops) = run(&dir, Some(&pool));
		assert_eq!(got, data(&[(3, "from the shelf")]));
		assert!(ops.is_empty(), "a plaintext backup carries no ops");
	}
}
