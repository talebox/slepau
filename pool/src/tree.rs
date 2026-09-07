//! A folder of files, packed into one blob.
//!
//! The pool snapshots byte strings, which is all a serialized DB graph is.
//! A `MEDIA_FOLDER` is not one byte string, and the exit hatch promises
//! *"photos in folders"* — so a dataset may instead be a tree: a header
//! naming the files and their lengths, then their bytes end to end.
//!
//! ```text
//! "talebox-tree-v1\n" [u64 header_len] {"format":1,"files":[…]} <payload>
//! ```
//!
//! Deliberately concatenation rather than a container format: the chunker
//! cuts on content, so adding one photo to a tree of ten thousand re-seals
//! the header and the new photo's chunks, not the world. And a human with a
//! hex editor can find their JPEG — the header is plain JSON near the front.

use std::{
	fs,
	io::{self, Read},
	path::{Path, PathBuf},
};

use log::warn;
use serde::{Deserialize, Serialize};

use crate::{PoolError, PoolResult, store::mkdir};

/// The first bytes of a packed tree. [`is_tree`] is how `--decrypt` decides
/// whether a dataset is a folder or a file.
pub const TREE_MAGIC: &[u8; 16] = b"talebox-tree-v1\n";

/// Tree layout version. A tree from a newer pool is refused, like a head.
pub const TREE_FORMAT: u32 = 1;

/// Where the payload starts, minus the header itself.
const PREFIX_LEN: usize = TREE_MAGIC.len() + 8;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TreeHeader {
	pub format: u32,
	pub files: Vec<TreeFile>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TreeFile {
	/// Relative, `/`-separated, no `..` — checked on the way in *and* out.
	pub path: String,
	pub len: u64,
}

pub fn is_tree(bytes: &[u8]) -> bool { bytes.starts_with(TREE_MAGIC) }

/// Relative paths only, and nothing that could climb out of the output
/// folder. An archive is a thing you receive; it does not get to choose
/// where a byte lands.
pub fn check_path(path: &str) -> PoolResult<()> {
	let bad = path.is_empty()
		|| path.starts_with('/')
		|| path.contains('\\')
		|| path.contains('\0')
		|| path
			.split('/')
			.any(|part| part.is_empty() || part == "." || part == "..");
	if bad {
		return Err(PoolError::Format(format!(
			"Tree path '{path}' is not a plain relative path"
		)));
	}
	Ok(())
}

/// Packs named byte strings. Sorted by path, so the same folder always
/// packs to the same bytes and therefore to the same addresses.
pub fn pack(files: &[(String, Vec<u8>)]) -> PoolResult<Vec<u8>> {
	let mut files: Vec<&(String, Vec<u8>)> = files.iter().collect();
	files.sort_by(|a, b| a.0.cmp(&b.0));

	let header = TreeHeader {
		format: TREE_FORMAT,
		files: files
			.iter()
			.map(|(path, bytes)| {
				check_path(path)?;
				Ok(TreeFile {
					path: path.clone(),
					len: bytes.len() as u64,
				})
			})
			.collect::<PoolResult<_>>()?,
	};
	let header = serde_json::to_vec(&header)
		.map_err(|e| PoolError::Format(format!("tree header: {e}")))?;

	let payload: usize = files.iter().map(|(_, b)| b.len()).sum();
	let mut out = Vec::with_capacity(PREFIX_LEN + header.len() + payload);
	out.extend_from_slice(TREE_MAGIC);
	out.extend_from_slice(&(header.len() as u64).to_le_bytes());
	out.extend_from_slice(&header);
	for (_, bytes) in files {
		out.extend_from_slice(bytes);
	}
	Ok(out)
}

/// Packs a folder, recursively — [`pack_dir_reader`] drained into a `Vec`,
/// so there is exactly one folder packer. For folder-sized data prefer the
/// reader with [`crate::Pool::snapshot_reader`]; this materializes the lot.
pub fn pack_dir(dir: &Path) -> PoolResult<Vec<u8>> {
	let mut out = vec![];
	pack_dir_reader(dir)?
		.read_to_end(&mut out)
		.map_err(PoolError::from_io)?;
	Ok(out)
}

/// [`pack_dir`] as a stream: the walk records paths and lengths (metadata
/// only, sorted exactly as [`pack`] sorts), the header goes out first, then
/// each file is opened and drained one at a time — the folder never sits in
/// memory. What a `MEDIA_FOLDER` snapshot feeds
/// [`crate::Pool::snapshot_reader`].
pub fn pack_dir_reader(dir: &Path) -> PoolResult<TreeReader> {
	let mut files = vec![];
	walk(dir, dir, &mut files)?;
	files.sort_by(|a, b| a.path.cmp(&b.path));
	for file in &files {
		check_path(&file.path)?;
	}
	let header = TreeHeader {
		format: TREE_FORMAT,
		files: files.clone(),
	};
	let header = serde_json::to_vec(&header)
		.map_err(|e| PoolError::Format(format!("tree header: {e}")))?;
	let mut prefix = Vec::with_capacity(PREFIX_LEN + header.len());
	prefix.extend_from_slice(TREE_MAGIC);
	prefix.extend_from_slice(&(header.len() as u64).to_le_bytes());
	prefix.extend_from_slice(&header);
	Ok(TreeReader {
		prefix,
		at: 0,
		root: dir.to_path_buf(),
		files: files.into_iter(),
		open: None,
	})
}

/// Plain files and folders, and nothing else. A link is skipped, never
/// followed: a `MEDIA_FOLDER` is user content, and following one meant
/// `loop -> ..` walked until the walk died and a link out of the folder
/// sealed foreign files into the family's pool and every export (POOL-6). A
/// tree has no entry for a link, so skipping is also all a restore could
/// honour. Anything that is neither — a fifo, a socket, a device — is
/// skipped too; opening one would hold the packer for good.
fn walk(root: &Path, at: &Path, out: &mut Vec<TreeFile>) -> PoolResult<()> {
	for path in crate::store::read_dir(at)? {
		let kind =
			fs::symlink_metadata(&path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
		if kind.file_type().is_symlink() {
			warn!("Skipping {path:?}: a link, and a tree holds files");
			continue;
		}
		if kind.is_dir() {
			walk(root, &path, out)?;
			continue;
		}
		if !kind.is_file() {
			warn!("Skipping {path:?}: not a plain file");
			continue;
		}
		let rel = path
			.strip_prefix(root)
			.ok()
			.and_then(|p| p.to_str())
			.ok_or_else(|| PoolError::Format(format!("{path:?} is not a usable path")))?
			.replace('\\', "/");
		out.push(TreeFile {
			path: rel,
			len: kind.len(),
		});
	}
	Ok(())
}

/// The stream [`pack_dir_reader`] hands back.
///
/// The header's lengths are promises made at walk time: a file that shrinks
/// before its turn is an error (the header already went out and a short
/// tree is a corrupt tree), and one that grows is cut at its promised
/// length — either way the bytes served are a consistent tree.
pub struct TreeReader {
	/// Magic, header length, header — served first, then drained.
	prefix: Vec<u8>,
	at: usize,
	root: PathBuf,
	files: std::vec::IntoIter<TreeFile>,
	/// The file currently being served, how many bytes it still owes, and
	/// its tree path for the error that names a shrunk one.
	open: Option<(fs::File, u64, String)>,
}

impl Read for TreeReader {
	fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
		if out.is_empty() {
			return Ok(0);
		}
		if self.at < self.prefix.len() {
			let n = (self.prefix.len() - self.at).min(out.len());
			out[..n].copy_from_slice(&self.prefix[self.at..self.at + n]);
			self.at += n;
			return Ok(n);
		}
		loop {
			if let Some((file, owed, path)) = &mut self.open {
				if *owed == 0 {
					self.open = None;
					continue;
				}
				let cap = out.len().min(usize::try_from(*owed).unwrap_or(usize::MAX));
				let n = file.read(&mut out[..cap])?;
				if n == 0 {
					return Err(
						PoolError::Io(format!(
							"'{path}' shrank while packing: the tree header already \
							 promised {owed} more byte(s)"
						))
						.into_io(),
					);
				}
				*owed -= n as u64;
				return Ok(n);
			}
			let Some(file) = self.files.next() else {
				return Ok(0);
			};
			let path = self.root.join(&file.path);
			let opened =
				fs::File::open(&path).map_err(|e| io::Error::other(format!("{path:?}: {e}")))?;
			self.open = Some((opened, file.len, file.path));
		}
	}
}

/// The header and where its payload begins.
pub fn header_of(bytes: &[u8]) -> PoolResult<(TreeHeader, usize)> {
	if !is_tree(bytes) || bytes.len() < PREFIX_LEN {
		return Err(PoolError::Format("Not a packed tree".into()));
	}
	let mut len = [0u8; 8];
	len.copy_from_slice(&bytes[TREE_MAGIC.len()..PREFIX_LEN]);
	let len = u64::from_le_bytes(len) as usize;
	let end = PREFIX_LEN
		.checked_add(len)
		.filter(|end| *end <= bytes.len())
		.ok_or_else(|| PoolError::Format("Tree header runs past the blob".into()))?;

	let header: TreeHeader = serde_json::from_slice(&bytes[PREFIX_LEN..end])
		.map_err(|e| PoolError::Format(format!("tree header: {e}")))?;
	if header.format > TREE_FORMAT {
		return Err(PoolError::FromTheFuture {
			what: "tree",
			found: header.format,
			understood: TREE_FORMAT,
		});
	}
	Ok((header, end))
}

/// Writes the tree out as ordinary files under `out`, returning what it
/// wrote in the order the header lists it.
pub fn unpack_into(bytes: &[u8], out: &Path) -> PoolResult<Vec<PathBuf>> {
	unpack_reader(bytes, out)
}

/// [`unpack_into`], from a stream: files land on disk as they arrive, and
/// at most one copy buffer sits in memory. What a restore of a folder
/// dataset calls, fed by [`crate::Pool::restore_head_reader`].
pub fn unpack_reader(mut reader: impl Read, out: &Path) -> PoolResult<Vec<PathBuf>> {
	let mut prefix = [0u8; PREFIX_LEN];
	reader
		.read_exact(&mut prefix)
		.map_err(|_| PoolError::Format("Not a packed tree".into()))?;
	if &prefix[..TREE_MAGIC.len()] != TREE_MAGIC {
		return Err(PoolError::Format("Not a packed tree".into()));
	}
	let len = u64::from_le_bytes(prefix[TREE_MAGIC.len()..].try_into().expect("8 bytes"));
	// `take` bounds the allocation by what actually arrives, so a forged
	// length can't ask for the moon; a short stream is caught right here.
	let mut header = Vec::new();
	reader
		.by_ref()
		.take(len)
		.read_to_end(&mut header)
		.map_err(PoolError::from_io)?;
	if header.len() as u64 != len {
		return Err(PoolError::Format("Tree header runs past the blob".into()));
	}
	let header: TreeHeader = serde_json::from_slice(&header)
		.map_err(|e| PoolError::Format(format!("tree header: {e}")))?;
	if header.format > TREE_FORMAT {
		return Err(PoolError::FromTheFuture {
			what: "tree",
			found: header.format,
			understood: TREE_FORMAT,
		});
	}

	let mut written = vec![];
	for file in &header.files {
		check_path(&file.path)?;
		let path = out.join(&file.path);
		if let Some(parent) = path.parent() {
			mkdir(parent)?;
		}
		let mut dest =
			fs::File::create(&path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
		let copied = io::copy(&mut reader.by_ref().take(file.len), &mut dest)
			.map_err(PoolError::from_io)?;
		if copied != file.len {
			return Err(PoolError::Corrupt(format!(
				"tree entry '{}' runs past the blob",
				file.path
			)));
		}
		written.push(path);
	}
	Ok(written)
}
