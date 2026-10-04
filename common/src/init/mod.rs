use std::{
	fs,
	io::{self, Write},
	path::{Path, PathBuf},
	sync::OnceLock,
};

/// Common data management functionality for the Slepau, initialization, backups etc...
use log::{error, info};
use pool::{
	Pool, PoolError,
	head::{Marks, SignedHead},
};
use serde::de::DeserializeOwned;

use crate::{conf::Conf, home};

pub mod backup;

/// This node's pool, opened once per process.
///
/// `None` — loudly — when it can't be opened: a node that can't seal
/// still has to serve. Both [`init`] (recovery) and
/// [`backup::spine_backup_service`] (sealing) come through here, so the family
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
			let root = home::pool();
			match Pool::open_at(&root, &home::file("family.k"), &home::file("node.k")) {
				Ok(v) => {
					info!("Pool '{}' open.", root.display());
					Some(v)
				},
				Err(err) => {
					error!(
						"Couldn't open the pool at '{}': {err}. \
						This node will serve, but it will not seal.",
						root.display()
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
/// `import`, or recovery from a head (`docs/talebox_recovery.md`). If a
/// URL-seeded boot is ever wanted again it is
/// `Conf::var(service, "DB_INIT")` and a real endpoint, decided then.
pub async fn init<T: DeserializeOwned + Default>(conf: &Conf) -> T {
	init_at(&conf.db_path, pool(), &conf.pool_dataset)
}

/// [`init`]'s recovery ladder with its paths spelled out, so the order is
/// testable without a process-wide environment.
///
/// 1. **The DB file.** A box that has one: the savefile a first-boot
///    ceremony wrote (`slepau/talebox/src/first_boot.rs::save_auth_db`), or
///    the one a savefile-era build left — and never older than the newest
///    snapshot.
/// 1. **The pool head.** The recovery path — taken when the file is
///    missing or unreadable — at the highest sequence the node key
///    verifies. M1's acceptance is this line: delete the DB, and the node
///    comes back from its own pool.
/// 1. **Empty.** A box with neither has nothing to recover from.
///
/// # Panics
///
/// On a pool head this build cannot read: one sealed by a newer build
/// ([`PoolError::FromTheFuture`]), or one that verified and still doesn't
/// parse. Old code never loads a snapshot from the future, and a head that
/// *exists* must never quietly become an empty DB: starting empty here is
/// how a box overwrites what it could not read. The empty default is for a
/// box with no head at all.
fn init_at<T: DeserializeOwned + Default>(
	db_path: &str,
	pool: Option<&Pool>,
	dataset: &str,
) -> T {
	if let Some(db) = read_db(db_path) {
		info!("Read {db_path}");
		return db;
	}
	if let Some(db) = pool.and_then(|pool| pool_head(pool, dataset)) {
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
/// as `None`: that used to walk the ladder on to the empty default, which
/// the save loop then wrote over the real snapshot (P1;
/// `spine::boot::pool_head` refuses the same way).
///
/// # Panics
///
/// On a head that verified and still doesn't parse — [`refuse_torn`].
fn pool_head<T: DeserializeOwned>(pool: &Pool, dataset: &str) -> Option<T> {
	let (seq, plain, _) = pool_head_bytes(pool, dataset)?;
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
/// The head's marks ride along: a boot off this head inherits its coverage
/// claim ([`crate::spine::Spine::seed_marks`]), so a restored box's next
/// seal cannot be refused as a rewind against what the head already
/// advertised.
///
/// # Panics
///
/// On [`PoolError::FromTheFuture`] — see [`refuse_the_future`].
pub(crate) fn pool_head_bytes(
	pool: &Pool,
	dataset: &str,
) -> Option<(u64, Vec<u8>, Marks)> {
	let head: SignedHead = match pool.latest_head(dataset) {
		Ok(Some(v)) => v,
		Ok(None) => {
			info!("No pool head for '{dataset}' to recover from.");
			return None;
		},
		Err(err) => {
			error!("Couldn't read '{dataset}'s heads: {err}");
			return None;
		},
	};
	match pool.restore_head(&head) {
		Ok(v) => Some((head.head.seq, v, head.head.applied.marks().clone())),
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
		"Pool dataset '{dataset}'s head at seq {seq} verified but doesn't parse: {err}. \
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
 * **The one atomic write in the crate.** `bytes` go to `<path>.tmp`, are
 * fsynced, renamed onto `path`, and the directory is fsynced — the rename
 * is never durable before the bytes are, so a power cut can't leave a file
 * that looks complete, or forget the file ever had its final name (the
 * shape `pool::store::persist` has). A write or rename that fails takes its
 * `.tmp` with it, and leaves whatever was at `path` alone.
 *
 * Tavla's transcripts materialize through this
 * (`slepau/tavla/src/conversation`), and so do the box's small files, every
 * one of them: the record and its epoch (`common::federation`), the
 * revocation register and the carry beside it (`common::gossip`), the knobs,
 * auth's device and push projections, the directory's records and reach
 * cards, samn's schedule — it is what to reach for before copying a
 * tmp-then-rename of your own, and a module that spells one again is the
 * drift this replaced. The pool's `store::persist` is the one other
 * implementation, and it says why (a part name per writer, and a mode).
 * [`write_atomic_with`] is the same dance for bytes nobody should hold all
 * at once.
 **/
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
	write_atomic_with(path, |file| file.write_all(bytes))
}

/// [`write_atomic`] for bytes nobody should hold all at once
/// (docs/ram.md, L3/S2): the closure writes straight into the temp file,
/// through a [`BufWriter`], and the same fsync-then-rename-then-fsync
/// dance lands it — which is how the seal lane's checkpoint spool
/// (`common::spine::seal`), `reset_pass` and the first-boot ceremony land,
/// and why a corpus-sized file is a stream, never a `String`.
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

#[cfg(test)]
mod tests {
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

		let got: Value = init_at(db_path.to_str().unwrap(), Some(&pool), "chunk");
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

		// The DB file is gone; nothing is left but the pool
		let got: Value = init_at(
			dir.join("chunk.db.json").to_str().unwrap(),
			Some(&pool),
			"chunk",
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

		let got: Value = init_at(db_path.to_str().unwrap(), Some(&pool), "chunk");
		assert_eq!(got, db("head"));
	}

	#[test]
	fn nothing_anywhere_is_an_empty_db() {
		let dir = tmp_dir("empty");
		let got: Value = init_at(
			dir.join("chunk.db.json").to_str().unwrap(),
			Some(&tmp_pool(&dir)),
			"chunk",
		);
		assert_eq!(got, Value::Null, "serde_json's Default");
	}

	/// A head that verified and still doesn't parse is not "no head": the
	/// plain ladder stops there — as `spine::boot::pool_head` does — and
	/// never walks on to the empty default the save loop would then write
	/// over the real snapshot (FED-8's sibling, P1).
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

		// A head this build cannot read must not tempt it into booting: a
		// snapshot it can't read is a reason to stop, not to quietly pick
		// something older and start overwriting.
		let _: Value = init_at(
			dir.join("chunk.db.json").to_str().unwrap(),
			Some(&pool),
			"chunk",
		);
	}

	// Writing: a whole file or nothing, and nothing left beside it

	/// What's in `dir`, by name, sorted.
	fn names(dir: &Path) -> Vec<String> {
		let mut names: Vec<String> = fs::read_dir(dir)
			.unwrap()
			.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
			.collect();
		names.sort();
		names
	}

	/// **A write is a whole file or nothing.** The bytes go to a `.tmp`
	/// beside the file and are renamed onto it, so every write is a *new*
	/// file — never a rewrite in place a crash could truncate — and a
	/// finished write leaves no `.tmp` behind. The fsyncs before and after
	/// the rename are the part a test can't see.
	#[test]
	fn a_write_is_a_new_file_and_leaves_no_tmp_behind() {
		let dir = tmp_dir("save");
		let path = dir.join("chunk.db.json");
		write_atomic_with(&path, |out| out.write_all(db("one").to_string().as_bytes()))
			.unwrap();
		assert_eq!(read_db::<Value>(path.to_str().unwrap()), Some(db("one")));
		let first = fs::metadata(&path).unwrap();

		write_atomic_with(&path, |out| out.write_all(db("two").to_string().as_bytes()))
			.unwrap();
		assert_eq!(read_db::<Value>(path.to_str().unwrap()), Some(db("two")));
		#[cfg(unix)]
		{
			use std::os::unix::fs::MetadataExt;
			assert_ne!(
				fs::metadata(&path).unwrap().ino(),
				first.ino(),
				"replaced by a new file, not rewritten in place"
			);
		}
		assert_eq!(names(&dir), vec!["chunk.db.json"], "no .tmp beside it");
	}

	/// **A write that fails takes its `.tmp` with it.** Here the rename
	/// can't land — something is sitting where the file goes — and what's
	/// left is what was there before, not a stray `.tmp` beside it for the
	/// next boot to wonder about.
	#[test]
	fn a_failed_write_takes_its_tmp_with_it() {
		let dir = tmp_dir("save_fails");
		let path = dir.join("chunk.db.json");
		// A directory where the file goes: `rename` won't put a file over it
		fs::create_dir(&path).unwrap();
		write_atomic_with(&path, |out| {
			out.write_all(db("lost").to_string().as_bytes())
		})
		.unwrap_err();
		assert_eq!(names(&dir), vec!["chunk.db.json"], "no .tmp left behind");
	}

	/// **One atomic write on the box, and this is it.** The copies this
	/// replaced each spelled the dance themselves, and three of them promised
	/// durability in a comment while renaming without the fsync — a power cut
	/// losing `fed/doc.json` or `revoked.json` is a record, or a revocation,
	/// gone. A module that spells the rename again is the drift coming back;
	/// the pool's `pool/src/store.rs::persist` is the one other
	/// implementation, and it says why (a part name per writer, and a mode).
	///
	/// The write is what a test can see, and the two above see it. The fsync
	/// is not: nothing here can tell a `sync_all` from its absence, so this
	/// pins the shape — one writer, no second dance — and not the durability
	/// itself.
	#[test]
	fn the_box_writes_its_small_files_through_this_one() {
		let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
		let mut checked = 0;
		for rel in [
			"common/src/federation.rs",
			"common/src/gossip.rs",
			"common/src/knobs.rs",
			"slepau/auth/src/push.rs",
			"slepau/auth/src/device.rs",
			"slepau/talebox/src/directory.rs",
			"slepau/talebox/src/fed/node.rs",
			"slepau/samn/src/db/schedule.rs",
		] {
			// A crate built without its neighbours beside it has nothing to
			// check; a file that is there and spells its own rename is the bug.
			let Ok(text) = fs::read_to_string(root.join(rel)) else {
				continue;
			};
			checked += 1;
			for (n, line) in text.lines().enumerate() {
				assert!(
					!line.contains("fs::rename("),
					"{rel}:{} renames a file of its own — land it through \
					 `init::write_atomic` instead: {line}",
					n + 1
				);
			}
		}
		assert!(checked > 0, "no writer file was there to check");
	}
}
