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
	path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{store::mkdir, PoolError, PoolResult};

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

/// Packs a folder, recursively. What a `MEDIA_FOLDER` snapshot would call.
pub fn pack_dir(dir: &Path) -> PoolResult<Vec<u8>> {
	let mut files = vec![];
	walk(dir, dir, &mut files)?;
	pack(&files)
}

fn walk(root: &Path, at: &Path, out: &mut Vec<(String, Vec<u8>)>) -> PoolResult<()> {
	for path in crate::store::read_dir(at)? {
		if path.is_dir() {
			walk(root, &path, out)?;
			continue;
		}
		let rel = path
			.strip_prefix(root)
			.ok()
			.and_then(|p| p.to_str())
			.ok_or_else(|| PoolError::Format(format!("{path:?} is not a usable path")))?
			.replace('\\', "/");
		let bytes = fs::read(&path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
		out.push((rel, bytes));
	}
	Ok(())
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
	let (header, mut at) = header_of(bytes)?;
	let mut written = vec![];
	for file in &header.files {
		check_path(&file.path)?;
		let end = at
			.checked_add(file.len as usize)
			.filter(|end| *end <= bytes.len())
			.ok_or_else(|| {
				PoolError::Corrupt(format!("tree entry '{}' runs past the blob", file.path))
			})?;
		let path = out.join(&file.path);
		if let Some(parent) = path.parent() {
			mkdir(parent)?;
		}
		fs::write(&path, &bytes[at..end])
			.map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
		written.push(path);
		at = end;
	}
	Ok(written)
}
