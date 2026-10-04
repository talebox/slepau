//! The first-boot recovery ladder for a spine service (docs/persistence.md):
//! what a boot reads while the spine has no `initialized` marker yet —
//! savefile, pool head, empty default.
//!
//! The one difference from [`crate::init`]'s ladder is the pool half: a
//! spine service seals **checkpoint + ops-since** ([`seal`]), so its head
//! goes through [`seal::fold_pool_head`] — an envelope folds (Data now,
//! the ops handed back for the service to replay through its own apply).
//! Handing an envelope to Data's serde would quietly read it as an empty
//! world — and a head that is there and won't fold, from a newer build or
//! a pre-`family.md` seal, stops the boot rather than walking on to the
//! empty default ([`ladder`]'s `# Panics`).

use std::path::Path;

use log::{error, info};
use pool::{Pool, head::Marks};

use super::{FactKey, OpEntry, Schema, Spine, seal};
use crate::{conf::Conf, federation::Doc, init};

/// First-boot recovery ladder for a spine service: savefile -> pool head
/// -> default. Returns the folded Data plus any ops-since from an envelope
/// head for the service to replay.
///
/// **A restore path must not use this spelling**: it drops the head's
/// [`Marks`], and the box whose first fact follows a restore would have
/// its own next seal refused as a rewind. Every service boot takes
/// [`ladder_with_marks`] and seeds through [`crate::spine::Spine::seed_marks`].
///
/// # Panics
///
/// On a pool head this build cannot fold: one sealed by a newer build
/// ([`pool::PoolError::FromTheFuture`] from the pool layer, or
/// [`seal::HeadError::FromTheFuture`] from the envelope inside it), or one
/// that verified and still doesn't parse. Old code never loads a snapshot
/// from the future, and a head that *exists* must never quietly become an
/// empty DB: it would be sealed back over that head within the hour. The
/// empty default is for a box with no head at all ([`refuse`] is the whole
/// of that rule).
pub fn ladder<S: Schema>(conf: &'static Conf) -> (S::Data, Vec<OpEntry<S::Op>>)
where
	S::Data: Default,
{
	let (data, ops, _) = ladder_with_marks::<S>(conf);
	(data, ops)
}

/// [`ladder`] with the head's [`Marks`]: a box restored off a pool head
/// inherits the coverage that head advertised, so
/// [`crate::spine::Spine::seed_marks`] can hand it to the spine before the
/// box's own next seal — a mark only ever rises, and a restored box that
/// forgot one would be refused as a rewind.
///
/// A savefile or an empty world carries no marks: those rungs never had a
/// head's claim to inherit.
pub fn ladder_with_marks<S: Schema>(
	conf: &'static Conf,
) -> (S::Data, Vec<OpEntry<S::Op>>, Marks)
where
	S::Data: Default,
{
	ladder_at_with_marks::<S>(&conf.db_path, init::pool(), &conf.pool_dataset)
}

/// [`ladder`] with its paths spelled out, so the order is testable
/// without a process-wide environment.
#[cfg(test)]
fn ladder_at<S: Schema>(
	db_path: &str,
	pool: Option<&Pool>,
	dataset: &str,
) -> (S::Data, Vec<OpEntry<S::Op>>)
where
	S::Data: Default,
{
	let (data, ops, _) = ladder_at_with_marks::<S>(db_path, pool, dataset);
	(data, ops)
}

/// [`ladder_at`] plus the head's marks — the shared body of both doors.
fn ladder_at_with_marks<S: Schema>(
	db_path: &str,
	pool: Option<&Pool>,
	dataset: &str,
) -> (S::Data, Vec<OpEntry<S::Op>>, Marks)
where
	S::Data: Default,
{
	if let Some(data) = init::read_db::<S::Data>(db_path) {
		info!("Read {db_path}");
		return (data, Vec::new(), Marks::default());
	}
	if let Some(found) = pool.and_then(|pool| pool_head::<S>(pool, dataset)) {
		return found;
	}
	info!("Reading {db_path} failed, initializing empty DB");
	(S::Data::default(), Vec::new(), Marks::default())
}

/// The dataset's highest verified head: Data folded, the ops-since handed
/// back for the caller to replay, and the marks it carried. `None` is **no
/// head** — a head that is there and can't be folded never comes back as
/// `None`, see [`refuse`].
// The fold's own triple — `(data, ops, marks)` is the vocabulary this
// spine hands its callers; an alias would name it in two places.
#[allow(
	clippy::type_complexity,
	reason = "the fold's own triple (data, ops, marks), spelled where it is handed over"
)]
fn pool_head<S: Schema>(
	pool: &Pool,
	dataset: &str,
) -> Option<(S::Data, Vec<OpEntry<S::Op>>, Marks)> {
	let (seq, plain, marks) = init::pool_head_bytes(pool, dataset)?;
	match seal::fold_pool_head::<S>(&plain) {
		Ok((data, ops, _)) => {
			info!(
				"Recovered '{dataset}' from the pool head at seq {seq} ({} op(s) to \
				 replay).",
				ops.len()
			);
			Some((data, ops, marks))
		},
		Err(err) => refuse(dataset, seq, &err),
	}
}

/// Refusing to boot is the whole point, so it says why in one breath —
/// the same breath `init::pool_head_bytes` uses for a head the *pool*
/// can't read. A head that verified and won't fold is never "nothing to
/// recover from": falling through to the empty default would hand the
/// seal loop an empty DB to write over it (P1).
fn refuse(dataset: &str, seq: u64, err: &seal::HeadError) -> ! {
	let message = match err {
		seal::HeadError::FromTheFuture { .. } => format!(
			"Pool dataset '{dataset}' (seq {seq}) was sealed by a newer build ({err}). \
			 Refusing to boot: starting empty here would overwrite that snapshot \
			 within the hour. Upgrade this node, or point it at another pool."
		),
		seal::HeadError::Parse(why) => format!(
			"Pool dataset '{dataset}'s head at seq {seq} verified but doesn't fold: \
			 {why}. Refusing to boot: starting empty here would overwrite that \
			 snapshot within the hour. Have a look at that head, or point this node \
			 at another pool."
		),
	};
	error!("{message}");
	panic!("{message}");
}

/// **Installs the box's fact key, when it has one**, at `path`, so every op
/// committed from here on carries a proof (`docs/replication.md`,
/// "Idempotence") — the one loading half every signing spine service's boot
/// runs, spelled here so the services do not each spell it. (auth's boot is
/// the deliberate exception: keyless, it must not panic on a missing key.)
/// Answers the box's name ([`Doc::node_name`] of the key) when a key was
/// installed.
///
/// **No `node.k` in reach is the test shape**, and a keyless spine takes
/// unsigned facts on purpose; production always has the key, minted at
/// pool open. A key file that is there and unreadable is neither shape,
/// and carrying on would silently return to signing nothing — so that one
/// is fatal, like a spine that won't open.
pub fn sign_facts_at<S: Schema>(spine: &Spine<S>, path: &Path) -> Option<String> {
	match FactKey::load(path) {
		Ok(key) => {
			let name = Doc::node_name(&key.public());
			spine.sign_facts_with(key);
			Some(name)
		},
		Err(pool::PoolError::NotFound(_)) => None,
		Err(e) => panic!("Couldn't load the node key at {path:?}: {e}"),
	}
}

/// [`sign_facts_at`] at the box's own `<home>/node.k`, the name discarded.
pub fn sign_facts<S: Schema>(spine: &Spine<S>) {
	let _ = sign_facts_at(spine, &crate::home::file("node.k"));
}

/// Opens the spine at `path` and installs the box's fact key before anything
/// can commit — the head of every signing spine service's boot, before its
/// own `initialized()` branch, spelled here so the services do not each spell
/// it. (auth opens keyless and keeps its own head; see [`sign_facts_at`].)
///
/// A spine that can't open must not serve and quietly rebuild an empty world
/// over its file, so that one refuses out loud. Answers the spine and the
/// box's name when a key was installed ([`sign_facts_at`]).
pub fn open_signed<S: Schema>(path: &Path) -> (Spine<S>, Option<String>) {
	let spine = Spine::open(path)
		.unwrap_or_else(|e| panic!("Couldn't open {}'s spine at {path:?}: {e}", S::SERVICE));
	let name = sign_facts_at(&spine, &crate::home::file("node.k"));
	(spine, name)
}

#[cfg(test)]
mod tests {
	use std::{fs, path::Path, sync::Arc};

	use pool::{Budget, head::Applied};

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
		ladder_at::<Toy>(dir.join("toy.db.json").to_str().unwrap(), pool, "toy")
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

	/// A real envelope over `data`, as the seal lane writes one — the
	/// checkpoint covers the import, so the head carries Data and no ops.
	fn sealed(dir: &TmpDir, data: &ToyData) -> Vec<u8> {
		let spine = Arc::new(Spine::<Toy>::open(&dir.join("spine.redb")).unwrap());
		spine.import(data).unwrap();
		let mut sealer = Sealer::new(spine);
		sealer.envelope(get_secs()).unwrap()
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
				&sealed(&dir, &data(&[(1, "head")])),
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

	/// **A head with no `spine_seal` is not a head this build reads.** The
	/// legacy plain-`Data` head is a pre-`family.md` spelling; the clean cut
	/// refuses it by name (`HeadError::Parse`) instead of quietly folding it
	/// as today's shape — and a head that is there never becomes an empty
	/// world.
	#[test]
	#[should_panic(expected = "Refusing to boot")]
	fn a_head_with_no_spine_seal_refuses_to_boot() {
		let dir = tmp_dir("plain_head");
		let pool = tmp_pool(&dir);
		pool
			.snapshot(
				"toy",
				&serde_json::to_vec(&data(&[(7, "plain")])).unwrap(),
				&Budget::default(),
			)
			.unwrap();

		run(&dir, Some(&pool));
	}

	#[test]
	fn a_corrupt_savefile_falls_through_to_the_pool() {
		let dir = tmp_dir("corrupt");
		fs::write(dir.join("toy.db.json"), "{ this isn't json").unwrap();
		let pool = tmp_pool(&dir);
		pool
			.snapshot(
				"toy",
				&sealed(&dir, &data(&[(1, "head")])),
				&Budget::default(),
			)
			.unwrap();

		let (got, _) = run(&dir, Some(&pool));
		assert_eq!(got, data(&[(1, "head")]));
	}

	/// **Neither savefile nor head** — the ladder's last rung is the empty
	/// world, and it is a world, not an error.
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
		let bytes = sealed(dir, &data(&[(1, "tomorrow's")]));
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

	/// **A restored spine reports the head's marks.** A head carries how far
	/// its writer had covered each author; a box that boots off it inherits
	/// that claim ([`Spine::seed_marks`]), so its own next seal cannot be
	/// refused as a rewind — even though the facts the head covered were
	/// never in its log.
	#[test]
	fn a_restored_spine_reports_the_heads_marks() {
		let dir = tmp_dir("marks_restore");
		let spine = Arc::new(Spine::<Toy>::open(&dir.join("spine.redb")).unwrap());
		spine.import(&ToyData::default()).unwrap();
		put(&spine, 1, "a");
		put(&spine, 2, "b");
		let mut sealer = Sealer::new(spine.clone());
		sealer.checkpoint(get_secs()).unwrap();
		let marks = spine.marks();
		assert_eq!(marks.get(""), 2);

		// The head a seal lane mints: the checkpoint's envelope, its marks.
		let pool = tmp_pool(&dir);
		pool
			.snapshot_reader_with(
				"toy",
				&sealer.envelope(get_secs()).unwrap()[..],
				&Budget::default(),
				Applied::default().with_marks(marks.clone()),
			)
			.unwrap();

		// A fresh box boots off it: the ladder hands the head's marks
		// through, the import mints its own facts, and the seed keeps the
		// head's claim at the top.
		let (data, ops, head_marks) = ladder_at_with_marks::<Toy>(
			dir.join("fresh.db.json").to_str().unwrap(),
			Some(&pool),
			"toy",
		);
		assert_eq!(head_marks, marks, "the ladder carried the head's marks");
		assert!(ops.is_empty(), "the checkpoint covered every op");
		let fresh = Spine::<Toy>::open(&dir.join("fresh.redb")).unwrap();
		fresh.import(&data).unwrap();
		assert_eq!(fresh.marks(), Marks::default(), "a fresh import is bare");
		fresh.seed_marks(&head_marks).unwrap();
		assert_eq!(
			fresh.marks().get(""),
			2,
			"the restored spine names the head's coverage"
		);

		// A silent head never rewinds it.
		fresh.seed_marks(&Marks::default()).unwrap();
		assert_eq!(fresh.marks().get(""), 2);
	}

	/// **A restored box can seal over the head it came from** — the shared
	/// half of Q2 (`the 2026-09-11 review`). The full settling shape
	/// at the engine level: a head with marks, a fresh spine importing its
	/// fold, the head's marks seeded ([`Spine::seed_marks`]), one new fact,
	/// and a seal under the same pool's `high.json` — accepted, not refused
	/// as a rewind. The service boots' mark plumbing is pinned beside their
	/// own restore paths.
	#[test]
	fn a_restored_box_seals_over_the_head_it_came_from() {
		let dir = tmp_dir("restore_seal");
		let spine = Arc::new(Spine::<Toy>::open(&dir.join("writer.redb")).unwrap());
		spine.import(&ToyData::default()).unwrap();
		put(&spine, 1, "a");
		put(&spine, 2, "b");
		let pool = tmp_pool(&dir);

		// The writer's seal: a checkpoint envelope plus the marks it covers.
		let mut sealer = Sealer::new(spine.clone());
		let marks = sealer.marks();
		assert_eq!(marks.get(""), 2, "two facts, one author");
		pool
			.snapshot_reader_with(
				"toy",
				&sealer.envelope(get_secs()).unwrap()[..],
				&Budget::default(),
				Applied::default().with_marks(marks.clone()),
			)
			.unwrap();

		// The restore: ladder, import, seed, then one fact of its own.
		let (data, ops, head_marks) = ladder_at_with_marks::<Toy>(
			dir.join("fresh.db.json").to_str().unwrap(),
			Some(&pool),
			"toy",
		);
		assert_eq!(head_marks, marks, "the ladder carried the head's marks");
		assert!(ops.is_empty(), "the checkpoint covered every op");
		let fresh = Arc::new(Spine::<Toy>::open(&dir.join("fresh.redb")).unwrap());
		fresh.import(&data).unwrap();
		fresh.seed_marks(&head_marks).unwrap();
		put(&fresh, 3, "c");

		// Its own seal, under the high-water the head already moved: accepted.
		let mut sealer = Sealer::new(fresh.clone());
		let marks = sealer.marks();
		assert_eq!(marks.get(""), 3, "the head's two, then this box's one");
		pool
			.snapshot_reader_with(
				"toy",
				&sealer.envelope(get_secs()).unwrap()[..],
				&Budget::default(),
				Applied::default().with_marks(marks),
			)
			.expect("the restored box's own seal must not be refused as a rewind");
	}
}
