use std::{
	fs,
	io::{self, Write},
	path::{Path, PathBuf},
	sync::OnceLock,
};

/// Common data management functionality for the Slepau, initialization, backups etc...
use log::{error, info};
use pool::{Pool, PoolError, head::SignedHead};
use serde::{Serialize, de::DeserializeOwned};

use crate::{
	conf::Conf,
	utils::{LockRecover, LockedAtomic, POOL_FOLDER},
};

pub mod backup;

/// This node's pool, opened once per process.
///
/// `None` — loudly — when it can't be opened: a node that can't seal
/// still has to serve. Both [`init`] (recovery) and
/// [`backup::backup_service`] (sealing) come through here, so the family
/// and node keys are minted exactly once and both see the same folder.
///
/// One per *process*, which under the `talebox` bin means one for every
/// service it carries — the collapse M3 asks for. Datasets keep them
/// apart ([`Conf::pool_dataset`]); blobs are content-addressed, so two
/// services sealing at once share work instead of colliding.
pub fn pool() -> Option<&'static Pool> {
	static POOL: OnceLock<Option<Pool>> = OnceLock::new();
	POOL
		.get_or_init(|| {
			let root = POOL_FOLDER.as_str();
			match Pool::open_at(
				root,
				Path::new(pool::K_FAMILY.as_str()),
				Path::new(pool::K_NODE.as_str()),
			) {
				Ok(v) => {
					info!("Pool '{root}' open.");
					Some(v)
				},
				Err(err) => {
					error!(
						"Couldn't open the pool at '{root}': {err}. \
						This node will serve, but it will not seal."
					);
					None
				},
			}
		})
		.as_ref()
}

/// This service's DB, off the [`init_at`] ladder and nothing else.
///
/// There used to be a short-circuit here: `DB_INIT`, an unprefixed URL
/// that skipped the ladder entirely. It is gone, and its absence is the
/// point, so it is written down rather than quietly dropped:
///
/// - It was the last **one-binary hazard**. Every other per-service name
///   moved onto [`Conf`] (`{SERVICE}_{NAME}`, then `{NAME}`) precisely so
///   one env can carry five services; `DB_INIT` had no prefix, so one URL
///   in one env would have answered for auth's, chunk's and kurji's DBs
///   at once.
/// - Its body had been commented out for a long time, so what it actually
///   did was `T::default()` — boot **empty**, past the DB file, past the
///   pool head, past the backups. Under M1's pool that is not a no-op: the
///   empty DB is sealed over that head within the hour. It is the exact
///   failure [`refuse_the_future`] exists to refuse.
/// - The mechanism it fronted — `GET /api/mirror/{MAGIC_BEAN}`, in a
///   `magic_bean` module — was mounted by no service, so uncommenting
///   could never have worked either. That module is deleted too
///   (docs/ram.md, D5): dead code that a reader has to re-derive is dead
///   twice.
///
/// Cloning a node from another node is the pool's job now: `export` /
/// `import`, or recovery from a head (`docs/talebox_family.md`,
/// workstreams B and C). If a URL-seeded boot is ever wanted again it is
/// `Conf::var(service, "DB_INIT")` and a real endpoint, decided then.
pub async fn init<T: DeserializeOwned + Default>(conf: &Conf) -> T {
	init_at(
		&conf.db_path,
		pool(),
		&conf.pool_dataset,
		&conf.db_backup_folder,
	)
}

/// [`init`]'s recovery ladder with its paths spelled out, so the order is
/// testable without a process-wide environment.
///
/// 1. **The DB file.** Normally authoritative: it is what the last save
///    wrote, and it is never older than the newest snapshot.
/// 1. **The pool head.** The recovery path — taken when the file is
///    missing or unreadable — at the highest sequence the node key
///    verifies. M1's acceptance is this line: delete the DB and the
///    legacy backups, and the node comes back from its own pool.
/// 1. **The legacy plaintext backups.** Kept readable, so the pool is an
///    addition and never a one-way door.
///
/// # Panics
///
/// On a pool head this build cannot read: one sealed by a newer build
/// ([`PoolError::FromTheFuture`]), or one that verified and still doesn't
/// parse. Old code never loads a snapshot from the future, and a head that
/// *exists* must never quietly become an empty DB: it would be saved back
/// over that head within the hour. The legacy backups and the empty
/// default are for a box with no head at all.
fn init_at<T: DeserializeOwned + Default>(
	db_path: &str,
	pool: Option<&Pool>,
	dataset: &str,
	backups: &str,
) -> T {
	if let Some(db) = read_db(db_path) {
		info!("Read {db_path}");
		return db;
	}
	if let Some(db) = pool.and_then(|pool| pool_head(pool, dataset)) {
		return db;
	}
	if let Some(db) = newest_backup(backups) {
		return db;
	}
	info!("Reading {db_path} failed, initializing empty DB");
	T::default()
}

/// The DB file, or `None` when it isn't there or doesn't parse.
pub(crate) fn read_db<T: DeserializeOwned>(db_path: &str) -> Option<T> {
	let text = fs::read_to_string(db_path).ok()?;
	match serde_json::from_str(&text) {
		Ok(v) => Some(v),
		Err(err) => {
			error!("Failed parsing {db_path}: {err}. Trying the pool head.");
			None
		},
	}
}

/// The dataset's highest verified head, unsealed and parsed. `None` is
/// **no head** — a head that is there and doesn't parse never comes back
/// as `None`: that used to walk the ladder on to the backups and the empty
/// default, which the save loop then wrote over the real snapshot (P1;
/// `spine::boot::pool_head` refuses the same way).
///
/// # Panics
///
/// On a head that verified and still doesn't parse — [`refuse_torn`].
fn pool_head<T: DeserializeOwned>(pool: &Pool, dataset: &str) -> Option<T> {
	let (seq, plain) = pool_head_bytes(pool, dataset)?;
	match serde_json::from_slice(&plain) {
		Ok(v) => {
			info!("Recovered '{dataset}' from the pool head at seq {seq}.");
			Some(v)
		},
		Err(err) => refuse_torn(dataset, seq, &err),
	}
}

/// The dataset's highest verified head, unsealed to its plain bytes plus
/// the seq it was sealed at — the shared half of every recovery ladder
/// ([`init`]'s plain one and [`crate::spine::boot::ladder`]'s
/// envelope-aware one).
///
/// # Panics
///
/// On [`PoolError::FromTheFuture`] — see [`refuse_the_future`].
pub(crate) fn pool_head_bytes(pool: &Pool, dataset: &str) -> Option<(u64, Vec<u8>)> {
	let head: SignedHead = match pool.latest_head(dataset) {
		Ok(Some(v)) => v,
		Ok(None) => {
			info!("No pool head for '{dataset}' to recover from.");
			return None;
		},
		Err(err) => {
			error!("Couldn't read '{dataset}''s heads: {err}");
			return None;
		},
	};
	match pool.restore_head(&head) {
		Ok(v) => Some((head.head.seq, v)),
		Err(err @ PoolError::FromTheFuture { .. }) => refuse_the_future(dataset, &err),
		Err(err) => {
			error!("Couldn't restore '{dataset}' seq {}: {err}", head.head.seq);
			None
		},
	}
}

/// [`refuse_the_future`]'s twin for a head that verified and won't parse:
/// not "nothing to recover from", and never an empty default.
fn refuse_torn(dataset: &str, seq: u64, err: &dyn std::fmt::Display) -> ! {
	let message = format!(
		"Pool dataset '{dataset}''s head at seq {seq} verified but doesn't parse: {err}. \
		 Refusing to boot: starting empty here would overwrite that snapshot within \
		 the hour. Have a look at that head, or point this node at another pool."
	);
	error!("{message}");
	panic!("{message}");
}

/// Refusing to boot is the whole point, so it says why in one breath.
fn refuse_the_future(dataset: &str, err: &PoolError) -> ! {
	let message = format!(
		"Pool dataset '{dataset}' was sealed by a newer build ({err}). \
		Refusing to boot: starting empty here would overwrite that snapshot \
		within the hour. Upgrade this node, or point it at another pool."
	);
	error!("{message}");
	panic!("{message}");
}

/**
 * Instead of taking a &T, we take the locked atomic and handle errors accordingly right here.
 *
 * Only allow clearing poison if we're shutting down, otherwise leave it false.
 **/
pub fn save_db<T: Serialize>(conf: &Conf, db: &LockedAtomic<T>, clear_poison: bool) {
	save_db_quiet(conf, db, clear_poison);
	conf.notify_saved();
}

/// [`save_db`] without waking the seal loop — what the seal loop itself
/// uses, so its own save can't schedule another seal forever.
pub(crate) fn save_db_quiet<T: Serialize>(
	conf: &Conf,
	db: &LockedAtomic<T>,
	clear_poison: bool,
) {
	if db.is_poisoned() {
		if clear_poison {
			error!(
				"DB was poisoned, we'll clear it for now. \
				This probaly happened because of an error. \
				Logging service will soon be implemented to notify of these."
			);
			db.clear_poison();
		} else {
			error!("DB was poisoned and we're not allowed to unpoison it, so we can't save.");
			return;
		}
	}

	// **The savefile streams, and it is compact in every build**
	// (docs/ram.md, L3). It used to be one `String` — 191 MB on lanli's
	// dev box, and `to_string_pretty` in debug made it worse than the
	// release it was meant to help debug. serde writes into the temp file
	// through `write_atomic_with`'s `BufWriter` now, so the peak is the
	// buffer and not the corpus, and `talebox doc`/`jq` are the
	// pretty-printers they always should have been. The bytes a release
	// wrote are unchanged; a dev savefile just gets smaller.
	let db_path = conf.db_path.clone();
	let saved = write_atomic_with(Path::new(&db_path), |out| {
		serde_json::to_writer(out, &*db.rlock()).map_err(io::Error::other)
	});
	match saved {
		Ok(()) => info!("DB saved on {db_path}"),
		Err(e) => {
			error!("Saving DB to path {db_path}: {e}");
		},
	};
	// A whole-DB serialization just came and went (docs/ram.md, A2).
	crate::alloc::trim();
}

/// **The one atomic write in the crate.** `bytes` go to `<path>.tmp`, are
/// fsynced, renamed onto `path`, and the directory is fsynced — the rename
/// is never durable before the bytes are, so a power cut can't leave a
/// file that looks complete, or forget the file ever had its final name
/// (the shape `pool::store::persist` has). A write or rename that fails
/// takes its `.tmp` with it, and leaves whatever was at `path` alone.
///
/// What [`save_db`] and [`crate::Cache::save`] write through, and what to
/// reach for before copying a tmp-then-rename of your own.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
	write_atomic_with(path, |file| file.write_all(bytes))
}

/// [`write_atomic`] for bytes nobody should hold all of at once
/// (docs/ram.md, L3/S2): the closure writes straight into the temp file,
/// through a [`BufWriter`], and the same fsync-then-rename-then-fsync
/// dance lands it. `save_db` and the seal lanes' spool go through here —
/// a corpus-sized savefile is a stream, never a `String`.
///
/// The closure's error takes the temp file with it, exactly as a failed
/// `write_all` does, so a refused serialization can't leave a half file
/// under `path`.
pub fn write_atomic_with<F>(path: &Path, write: F) -> io::Result<()>
where
	F: FnOnce(&mut dyn Write) -> io::Result<()>,
{
	let mut tmp = path.as_os_str().to_owned();
	tmp.push(".tmp");
	let tmp = PathBuf::from(tmp);
	let landed = fs::File::create(&tmp)
		.and_then(|file| {
			let mut buf = io::BufWriter::new(file);
			write(&mut buf)?;
			buf.flush()?;
			buf.into_inner().map_err(io::Error::other)?.sync_all()
		})
		.and_then(|()| fs::rename(&tmp, path));
	if let Err(err) = landed {
		fs::remove_file(&tmp).ok();
		return Err(err);
	}
	// A bare file name has an empty parent; the directory is still here
	#[cfg(unix)]
	{
		let dir = path
			.parent()
			.filter(|dir| !dir.as_os_str().is_empty())
			.unwrap_or(Path::new("."));
		fs::File::open(dir)?.sync_all()?;
	}
	Ok(())
}

/// Try loading the DB from the newest valid backup in `folder`
pub(crate) fn newest_backup<T: DeserializeOwned>(folder: &str) -> Option<T> {
	let mut backups = fs::read_dir(folder)
		.ok()?
		.filter_map(|e| e.ok())
		.filter_map(|e| {
			let name = e.file_name().into_string().ok()?;
			let days: u64 = name.strip_suffix(".json")?.parse().ok()?;
			Some((days, e.path()))
		})
		.collect::<Vec<(u64, PathBuf)>>();
	backups.sort_unstable_by_key(|(days, _)| *days);

	// Try from newest to oldest
	for (_, path) in backups.into_iter().rev() {
		if let Ok(db_json) = fs::read_to_string(&path) {
			if let Ok(db) = serde_json::from_str::<T>(db_json.as_str()) {
				info!("Recovered DB from backup {path:?}.");
				return Some(db);
			}
		}
	}
	None
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, RwLock};

	use pool::{
		Budget,
		head::{HEAD_FORMAT, Head, MANIFEST_FORMAT, Manifest, NodeKey},
	};
	use serde_json::{Value, json};

	use super::*;
	use crate::test_env::TmpDir;

	/// A directory of our own, emptied first so a panicking run doesn't
	/// poison the next one, and taken away again when the test passes.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("common_init", test) }

	/// The one directory a guard can't take away: the test below is
	/// `#[should_panic]`, so its thread is *always* panicking by the time a
	/// [`TmpDir`] would drop, and keeping every run's folder is the one
	/// thing that rule must not do here.
	///
	/// So it sits at a *fixed* path in the repo's `.tmp/` (the documented
	/// scratch area, gitignored) instead: one folder reused by every run, on
	/// disk rather than in tmpfs, emptied at the start of the run that uses
	/// it — so the last run's files are still there to be looked at.
	fn fixed_dir(name: &str) -> PathBuf {
		let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.tmp")).join(name);
		fs::remove_dir_all(&dir).ok();
		fs::create_dir_all(&dir).unwrap();
		dir
	}

	/// A pool with its own keys, so tests never touch `keys/`.
	fn tmp_pool(dir: &Path) -> Pool {
		Pool::open_at(dir.join("pool"), &dir.join("family.k"), &dir.join("node.k")).unwrap()
	}

	fn db(name: &str) -> Value { json!({ "notes": [name] }) }

	#[test]
	fn the_db_file_stays_authoritative() {
		let dir = tmp_dir("authoritative");
		let db_path = dir.join("chunk.db.json");
		fs::write(&db_path, db("file").to_string()).unwrap();
		let pool = tmp_pool(&dir);
		pool
			.snapshot(
				"chunk",
				db("head").to_string().as_bytes(),
				&Budget::default(),
			)
			.unwrap();

		let got: Value = init_at(
			db_path.to_str().unwrap(),
			Some(&pool),
			"chunk",
			dir.join("back").to_str().unwrap(),
		);
		assert_eq!(got, db("file"), "the file is newer than any snapshot");
	}

	#[test]
	fn the_pool_head_recovers_a_deleted_db() {
		let dir = tmp_dir("recover");
		let pool = tmp_pool(&dir);
		// Three snapshots: recovery takes the highest verified sequence,
		// not the first head it happens to read
		for i in 1..=3 {
			pool
				.snapshot(
					"chunk",
					db(&format!("seq {i}")).to_string().as_bytes(),
					&Budget::default(),
				)
				.unwrap();
		}
		assert_eq!(pool.high_water("chunk").unwrap().seq, 3);

		// The DB and the legacy backups are gone; nothing is left but the pool
		let got: Value = init_at(
			dir.join("chunk.db.json").to_str().unwrap(),
			Some(&pool),
			"chunk",
			dir.join("back").to_str().unwrap(),
		);
		assert_eq!(got, db("seq 3"));
	}

	#[test]
	fn a_corrupt_db_file_falls_through_to_the_pool() {
		let dir = tmp_dir("corrupt");
		let db_path = dir.join("chunk.db.json");
		fs::write(&db_path, "{ this isn't json").unwrap();
		let pool = tmp_pool(&dir);
		pool
			.snapshot(
				"chunk",
				db("head").to_string().as_bytes(),
				&Budget::default(),
			)
			.unwrap();

		let got: Value = init_at(
			db_path.to_str().unwrap(),
			Some(&pool),
			"chunk",
			dir.join("back").to_str().unwrap(),
		);
		assert_eq!(got, db("head"));
	}

	#[test]
	fn legacy_backups_stay_readable() {
		let dir = tmp_dir("legacy");
		let backups = dir.join("back");
		fs::create_dir_all(&backups).unwrap();
		fs::write(backups.join("10.json"), db("old").to_string()).unwrap();
		fs::write(backups.join("11.json"), db("new").to_string()).unwrap();
		// A pool that has never sealed this dataset: migration is additive
		let pool = tmp_pool(&dir);

		let got: Value = init_at(
			dir.join("chunk.db.json").to_str().unwrap(),
			Some(&pool),
			"chunk",
			backups.to_str().unwrap(),
		);
		assert_eq!(got, db("new"), "the newest backup wins");
	}

	#[test]
	fn nothing_anywhere_is_an_empty_db() {
		let dir = tmp_dir("empty");
		let got: Value = init_at(
			dir.join("chunk.db.json").to_str().unwrap(),
			Some(&tmp_pool(&dir)),
			"chunk",
			dir.join("back").to_str().unwrap(),
		);
		assert_eq!(got, Value::Null, "serde_json's Default");
	}

	/// A head that verified and still doesn't parse is not "no head": the
	/// plain ladder stops there — as `spine::boot::pool_head` does — and
	/// never walks on to the backups or the empty default the save loop
	/// would then write over the real snapshot (FED-8's sibling, P1).
	#[test]
	#[should_panic(expected = "Refusing to boot")]
	fn a_verified_head_that_doesnt_parse_refuses_to_boot_rather_than_starting_empty() {
		let dir = fixed_dir("test_common_torn_head");
		let pool = tmp_pool(&dir);
		pool
			.snapshot("chunk", b"{\"notes\": [", &Budget::default())
			.unwrap();
		let _: Value = init_at(
			dir.join("chunk.db.json").to_str().unwrap(),
			Some(&pool),
			"chunk",
			dir.join("back").to_str().unwrap(),
		);
	}

	#[test]
	#[should_panic(expected = "sealed by a newer build")]
	fn a_snapshot_from_the_future_refuses_to_boot() {
		let dir = fixed_dir("test_common_future");
		let pool = tmp_pool(&dir);
		// A head this build's node key signs happily, pointing at a
		// manifest from a format it has never heard of
		let node = NodeKey::load_or_mint(&dir.join("node.k")).unwrap();
		let manifest = pool
			.put_sealed(
				&serde_json::to_vec(&Manifest {
					format: MANIFEST_FORMAT + 1,
					chunker: 1,
					len: 0,
					chunks: vec![],
				})
				.unwrap(),
			)
			.unwrap();
		pool
			.heads()
			.accept(&node.sign(Head {
				format: HEAD_FORMAT,
				dataset: "chunk".into(),
				manifest,
				seq: 1,
				secs: pool::now_secs(),
				key_epoch: 0,
				applied: Default::default(),
			}))
			.unwrap();

		// A legacy backup sitting right there must not tempt it into
		// booting: a snapshot it can't read is a reason to stop, not to
		// quietly pick something older and start overwriting.
		let backups = dir.join("back");
		fs::create_dir_all(&backups).unwrap();
		fs::write(backups.join("10.json"), db("old").to_string()).unwrap();

		let _: Value = init_at(
			dir.join("chunk.db.json").to_str().unwrap(),
			Some(&pool),
			"chunk",
			backups.to_str().unwrap(),
		);
	}

	// Saving: a whole file or nothing, and nothing left beside it

	/// A [`Conf`] whose DB lives in `dir`, resolved from nothing else.
	fn conf_in(dir: &Path) -> Conf {
		let db_path = dir.join("chunk.db.json").to_string_lossy().into_owned();
		Conf::resolve_from("chunk", |name| (name == "DB_PATH").then(|| db_path.clone()))
	}

	/// What's in `dir`, by name, sorted.
	fn names(dir: &Path) -> Vec<String> {
		let mut names: Vec<String> = fs::read_dir(dir)
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		names.sort();
		names
	}

	/// **A save is a whole file or nothing.** The bytes go to a `.tmp`
	/// beside the DB and are renamed onto it, so every save is a *new*
	/// file — never a rewrite in place a crash could truncate — and a
	/// finished save leaves no `.tmp` behind. The fsyncs before and after
	/// the rename are the part a test can't see.
	#[test]
	fn a_save_is_a_new_file_and_leaves_no_tmp_behind() {
		let dir = tmp_dir("save");
		let conf = conf_in(&dir);
		let held: LockedAtomic<Value> = Arc::new(RwLock::new(db("one")));
		save_db_quiet(&conf, &held, false);
		assert_eq!(read_db::<Value>(&conf.db_path), Some(db("one")));
		let first = fs::metadata(&conf.db_path).unwrap();

		*held.write().unwrap() = db("two");
		save_db_quiet(&conf, &held, false);
		assert_eq!(read_db::<Value>(&conf.db_path), Some(db("two")));
		#[cfg(unix)]
		{
			use std::os::unix::fs::MetadataExt;
			assert_ne!(
				fs::metadata(&conf.db_path).unwrap().ino(),
				first.ino(),
				"replaced by a new file, not rewritten in place"
			);
		}
		assert_eq!(names(&dir), vec!["chunk.db.json"], "no .tmp beside it");
	}

	/// **A save that fails takes its `.tmp` with it.** Here the rename
	/// can't land — something is sitting where the DB goes — and what's
	/// left is what was there before, not a stray `.tmp` beside it for the
	/// next boot to wonder about.
	#[test]
	fn a_failed_save_takes_its_tmp_with_it() {
		let dir = tmp_dir("save_fails");
		let conf = conf_in(&dir);
		// A directory where the file goes: `rename` won't put a file over it
		fs::create_dir(&conf.db_path).unwrap();
		let held: LockedAtomic<Value> = Arc::new(RwLock::new(db("lost")));
		save_db_quiet(&conf, &held, false);
		assert_eq!(names(&dir), vec!["chunk.db.json"], "no .tmp left behind");
	}
}
