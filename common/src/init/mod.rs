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
/// still has to serve. Both [`crate::spine::boot::ladder`] (recovery) and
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

/// The dataset's highest verified head, unsealed to its plain bytes plus
/// the seq it was sealed at — the half [`crate::spine::boot::ladder`]
/// restores from.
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
	use serde_json::{Value, json};

	use super::*;
	use crate::test_env::TmpDir;

	/// A directory of our own, emptied first so a panicking run doesn't
	/// poison the next one, and taken away again when the test passes.
	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("common_init", test) }

	fn db(name: &str) -> Value { json!({ "notes": [name] }) }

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
