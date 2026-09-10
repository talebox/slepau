//! Content hashes: whole files, and the mtimes that decide which files
//! need one.
//!
//! Full blake3 per file, streamed, parallel across files, disk-bound — and
//! the one thing that makes a re-run cheap: a file whose `(size, mtime)`
//! matches the previous manifest at the same relative path keeps that
//! manifest's hash and is never opened. That reuse *is* the resume story,
//! because content addressing makes the wire idempotent (`docs/anchor.md`
//! §ingest).
//!
//! One hasher in this crate, not two (D11): the takeout lane borrowed
//! `ingest`'s by building a fake walk result around it, and two more
//! whole-file one-liners had grown elsewhere.

use std::{
	collections::HashMap,
	fs,
	io::Read,
	path::{Path, PathBuf},
	sync::{
		atomic::{AtomicUsize, Ordering},
		mpsc,
	},
	time::UNIX_EPOCH,
};

/// One file the walk kept, on its way to a manifest row.
pub struct FileMeta {
	/// Relative to the walk's root, `/`-separated
	pub rel: String,
	pub abs: PathBuf,
	pub size: u64,
	/// Nanoseconds since the epoch — the re-run key, with `size`
	pub mtime: u64,
	pub hash: Option<String>,
}

/// What the last manifest can vouch for: rel path → `(size, mtime, hash)`.
pub type Prev = HashMap<String, (u64, u64, Option<String>)>;

/// The previous run's rows as the reuse key. Keyed by path, which is why a
/// *renamed* big file re-hashes (C4): local CPU only — the wire dedupes by
/// content either way.
pub fn prev_of(rows: &[crate::manifest::Row]) -> Prev {
	rows
		.iter()
		.map(|r| (r.path.clone(), (r.size, r.mtime, r.blake3.clone())))
		.collect()
}

/// A file that had to be given up on between the walk and the hash — the
/// caller receipts it, because a file that quietly vanished from a
/// manifest is the one thing this pipeline must never do.
pub struct Lost {
	pub rel: String,
	pub bytes: u64,
	pub why: String,
}

/// What one hashing pass amounted to.
pub struct Tally {
	/// Files that were read and hashed this pass
	pub hashed: usize,
	/// Files whose recorded hash the previous manifest vouched for
	pub reused: usize,
	/// Files that dropped out, each with a reason to receipt
	pub lost: Vec<Lost>,
}

/// Hashes every file `prev` can't vouch for, in place. Files that fail to
/// read (or whose hash never comes back) are removed from `files` and
/// named in [`Tally::lost`].
///
/// A worker that dies used to drop its file from the manifest with nothing
/// said at all; now the silence itself is a receipt line.
pub fn hash_all(files: &mut Vec<FileMeta>, prev: &Prev) -> Tally {
	let mut all = std::mem::take(files);
	let mut todo = Vec::new();
	let mut reused = 0;
	for (i, f) in all.iter_mut().enumerate() {
		match prev.get(&f.rel) {
			Some((size, mtime, Some(hash))) if *size == f.size && *mtime == f.mtime => {
				f.hash = Some(hash.clone());
				reused += 1;
			},
			_ => todo.push(i),
		}
	}
	let mut results: Vec<Option<Result<String, String>>> =
		all.iter().map(|_| None).collect();
	if !todo.is_empty() {
		let threads = std::thread::available_parallelism()
			.map(|n| n.get())
			.unwrap_or(4)
			.min(16)
			.min(todo.len());
		let cursor = AtomicUsize::new(0);
		let (tx, rx) = mpsc::channel();
		let (all_ref, todo, cursor) = (&all, &todo, &cursor);
		std::thread::scope(|s| {
			for _ in 0..threads {
				let tx = tx.clone();
				s.spawn(move || {
					loop {
						let k = cursor.fetch_add(1, Ordering::Relaxed);
						let Some(&i) = todo.get(k) else { break };
						tx.send((i, hash_file(&all_ref[i].abs))).ok();
					}
				});
			}
			drop(tx);
			for (i, res) in rx {
				results[i] = Some(res);
			}
		});
	}
	let mut tally = Tally {
		hashed: 0,
		reused,
		lost: Vec::new(),
	};
	for (i, mut f) in all.into_iter().enumerate() {
		if f.hash.is_none() {
			let why = match results[i].take() {
				Some(Ok(h)) => {
					f.hash = Some(h);
					tally.hashed += 1;
					None
				},
				Some(Err(why)) => Some(why),
				// A worker that died mid-file. Rare, and it used to cost the
				// file its row with nothing written down anywhere.
				None => Some("the hash never came back".to_string()),
			};
			if let Some(why) = why {
				tally.lost.push(Lost {
					rel: f.rel,
					bytes: f.size,
					why,
				});
				continue;
			}
		}
		files.push(f);
	}
	tally
}

/// How much of a file is held in memory at a time. blake3 is fast enough
/// that the read syscall is the cost, and `io::copy`'s 8 KiB default turns
/// a gigabyte into 128k of them.
const CHUNK: usize = 256 * 1024;

/// Full blake3, streamed — no full-file buffering, whatever its size.
pub fn hash_file(path: &Path) -> Result<String, String> {
	let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
	let mut hasher = blake3::Hasher::new();
	let mut buf = vec![0u8; CHUNK];
	loop {
		match file.read(&mut buf) {
			Ok(0) => break,
			Ok(n) => hasher.update(&buf[..n]),
			Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
			Err(err) => return Err(err.to_string()),
		};
	}
	Ok(hasher.finalize().to_hex().to_string())
}

/// An mtime the way a manifest and the wire spell it: nanoseconds since
/// the epoch, `0` when the filesystem won't say.
pub fn mtime_ns(md: &fs::Metadata) -> u64 {
	md.modified()
		.ok()
		.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
		.map(|d| d.as_nanos() as u64)
		.unwrap_or(0)
}

#[cfg(test)]
mod tests {
	use common::test_env::TmpDir;

	use super::*;

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("dacru_hashing", test) }

	fn meta(root: &Path, rel: &str) -> FileMeta {
		let abs = root.join(rel);
		let md = fs::metadata(&abs).unwrap();
		FileMeta {
			rel: rel.into(),
			abs,
			size: md.len(),
			mtime: mtime_ns(&md),
			hash: None,
		}
	}

	/// The buffered read must answer exactly what a one-shot hash does —
	/// at zero bytes, at a chunk boundary, and past it.
	#[test]
	fn a_streamed_hash_matches_the_whole_file_hash_at_every_size() {
		let t = tmp_dir("sizes");
		for size in [0usize, 1, CHUNK - 1, CHUNK, CHUNK + 1, CHUNK * 2 + 7] {
			let bytes: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
			let at = t.path().join(format!("f{size}"));
			fs::write(&at, &bytes).unwrap();
			assert_eq!(
				hash_file(&at).unwrap(),
				blake3::hash(&bytes).to_hex().to_string(),
				"{size} bytes"
			);
		}
		assert!(hash_file(&t.path().join("nope")).is_err());
	}

	#[test]
	fn unchanged_files_reuse_their_hash_and_changed_ones_dont() {
		let t = tmp_dir("reuse");
		let root = t.path();
		fs::write(root.join("a.txt"), b"hello").unwrap();
		fs::write(root.join("b.txt"), b"more bytes").unwrap();

		let mut files = vec![meta(root, "a.txt"), meta(root, "b.txt")];
		let tally = hash_all(&mut files, &Prev::new());
		assert_eq!((tally.hashed, tally.reused, tally.lost.len()), (2, 0, 0));
		let want = blake3::hash(b"hello").to_hex().to_string();
		assert_eq!(files[0].hash.as_deref(), Some(want.as_str()));

		// The rows those files would write, fed back as the reuse key
		let rows: Vec<crate::manifest::Row> = files
			.iter()
			.map(|f| crate::manifest::Row {
				path: f.rel.clone(),
				kind: "file".into(),
				size: f.size,
				mtime: f.mtime,
				blake3: f.hash.clone(),
			})
			.collect();
		let prev = prev_of(&rows);

		let mut again = vec![meta(root, "a.txt"), meta(root, "b.txt")];
		let tally = hash_all(&mut again, &prev);
		assert_eq!((tally.hashed, tally.reused), (0, 2), "nothing changed");

		// A different size at the same path is not the same file
		fs::write(root.join("a.txt"), b"hello there").unwrap();
		let mut third = vec![meta(root, "a.txt"), meta(root, "b.txt")];
		let tally = hash_all(&mut third, &prev);
		assert_eq!((tally.hashed, tally.reused), (1, 1));
	}

	/// A file the walk saw and the hash pass can't read leaves the manifest
	/// — but it leaves *named*, so the receipt can account for it.
	#[test]
	fn a_file_that_cant_be_read_is_named_not_dropped() {
		let t = tmp_dir("lost");
		let root = t.path();
		fs::write(root.join("here.txt"), b"here").unwrap();
		let mut files = vec![meta(root, "here.txt"), {
			// A row for a file that vanished between the walk and the hash
			FileMeta {
				rel: "gone.txt".into(),
				abs: root.join("gone.txt"),
				size: 12,
				mtime: 7,
				hash: None,
			}
		}];

		let tally = hash_all(&mut files, &Prev::new());

		assert_eq!(tally.hashed, 1);
		assert_eq!(files.len(), 1, "only the readable one rides");
		assert_eq!(files[0].rel, "here.txt");
		assert_eq!(tally.lost.len(), 1);
		assert_eq!(tally.lost[0].rel, "gone.txt");
		assert_eq!(tally.lost[0].bytes, 12);
		assert!(!tally.lost[0].why.is_empty(), "and it says why");
	}

	#[test]
	fn an_mtime_reads_in_nanoseconds() {
		let t = tmp_dir("mtime");
		let at = t.path().join("f");
		fs::write(&at, b"x").unwrap();
		let ns = mtime_ns(&fs::metadata(&at).unwrap());
		assert!(ns > 1_600_000_000_000_000_000, "{ns} isn't nanoseconds");
	}
}
