//! Media uploads in the journal: the bytes on disk, the entry pointing at
//! them.
//!
//! The journal is a record log — one JSON line per record, fsync'd on
//! every append — so a multi-megabyte photo has no business inside it.
//! Instead the file is **spooled** into a directory of its own and the
//! journal carries an [`Upload`]: a filename, a mime type and a size.
//! Everything the queue already does (FIFO, crash recovery, the grey
//! check, the pending count) then applies to a photo for free.
//!
//! This is the journal's first non-chunk consumer, and it was chosen
//! because it is stage-proof by construction: immutable content can't
//! conflict, and kurji's `by_hash` dedup already makes a re-POST a no-op.
//! An ambiguous failure — request sent, answer lost — is therefore
//! *supposed* to be retried; the second attempt lands as a duplicate and
//! the family ends up with one photo.
//!
//! # Lifecycle
//!
//! ```text
//! spool  ->  journal  ->  drain (HTTP POST)  ->  ack  ->  sweep
//! ```
//!
//! The spooled file outlives the POST on purpose: it is deleted only by
//! [`Spool::sweep`], which keeps exactly the files the journal still
//! refers to — the queue **and** the awaiting-durable tail. A file with
//! no entry (a kill between the write and the append) is an orphan and
//! goes; an entry whose file vanished is a refusal we can name.

use std::{
	collections::HashSet,
	fs::{self, File},
	io::{self, Write},
	path::{Path, PathBuf},
};

use log::{debug, warn};
use serde::{Deserialize, Serialize};

use crate::{journal::Entry, proto::mint_op};

/// Every upload entry's resource starts with this. One resource per
/// spooled file, so two photos never coalesce into one queue entry the
/// way two edits to a note do.
pub const PREFIX: &str = "media/uploads/";

/// A queued upload, as it appears in a journal entry's `value`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Upload {
	/// The spooled file's name inside the spool directory. A minted
	/// proquint: readable, and never a path (see [`Spool::path`]).
	pub file: String,
	/// What the webview said the bytes are, so the POST carries the same
	/// `content-type` a browser's own upload would
	#[serde(default)]
	pub mime: String,
	/// Bytes, for the log line and for a sanity check before posting
	#[serde(default)]
	pub size: u64,
}

impl Upload {
	/// `media/uploads/<file>` — unique per spooled file.
	pub fn resource(&self) -> String { format!("{PREFIX}{}", self.file) }

	/// The upload a journal entry describes, if it describes one.
	pub fn of(entry: &Entry) -> Option<Self> {
		if !is_upload(&entry.resource) {
			return None;
		}
		match serde_json::from_str::<Self>(&entry.value) {
			Ok(v) => Some(v),
			Err(err) => {
				warn!("Journal entry {} isn't a readable upload: {err}", entry.op);
				None
			},
		}
	}
}

/// Is this resource an upload rather than a socket write?
pub fn is_upload(resource: &str) -> bool { resource.starts_with(PREFIX) }

/// The directory queued uploads live in, beside the journal.
pub struct Spool {
	dir: PathBuf,
}

impl Spool {
	/// Opens (or creates) the spool at `dir`.
	pub fn open(dir: impl Into<PathBuf>) -> io::Result<Self> {
		let dir = dir.into();
		fs::create_dir_all(&dir)?;
		Ok(Self { dir })
	}

	pub fn dir(&self) -> &Path { &self.dir }

	/// Writes `bytes` into the spool and describes them.
	///
	/// fsync'd like a journal append, and for the same reason: the entry
	/// that is about to point at this file is a promise, and a promise
	/// whose payload didn't reach the disk isn't one.
	pub fn add(&self, bytes: &[u8], mime: &str) -> io::Result<Upload> {
		let upload = Upload {
			file: mint_op(),
			mime: mime.to_owned(),
			size: bytes.len() as u64,
		};
		let path = self.path(&upload);
		{
			let mut file = File::create(&path)?;
			file.write_all(bytes)?;
			file.sync_all()?;
		}
		if let Ok(dir) = File::open(&self.dir) {
			dir.sync_all().ok();
		}
		debug!("Spooled {} bytes as {}.", upload.size, path.display());
		Ok(upload)
	}

	/// Where a spooled file lives. The name is minted, never supplied by
	/// anybody outside this module, but it is still checked: a `file` read
	/// back from a tampered journal must not become a path.
	pub fn path(&self, upload: &Upload) -> PathBuf { self.dir.join(safe(&upload.file)) }

	pub fn read(&self, upload: &Upload) -> io::Result<Vec<u8>> {
		fs::read(self.path(upload))
	}

	/// Records that this upload has been handed to the node once.
	///
	/// The marker is what makes an ambiguous failure honest: the request
	/// went out, the answer was lost, and the retry that follows — in this
	/// process or in the one after a kill -9 — knows it is a retry. media
	/// answers a re-POST of identical content exactly as it answers the
	/// first one, so without this the client could only guess.
	pub fn attempt(&self, upload: &Upload) -> io::Result<()> {
		let path = self.marker(upload);
		let file = File::create(&path)?;
		file.sync_all()?;
		Ok(())
	}

	/// Has this upload been posted before? (See [`Spool::attempt`].)
	pub fn attempted(&self, upload: &Upload) -> bool { self.marker(upload).exists() }

	/// Deletes every spooled file `live` doesn't name.
	///
	/// `live` is the journal's queue **plus** its awaiting-durable tail:
	/// an entry that only moved along the tail hasn't finished leaving, so
	/// its bytes stay. Returns how many files went.
	pub fn sweep<'a>(&self, live: impl Iterator<Item = &'a Entry>) -> usize {
		let keep: HashSet<String> = live
			.filter_map(Upload::of)
			.map(|u| safe(&u.file).to_owned())
			.collect();
		let Ok(entries) = fs::read_dir(&self.dir) else {
			return 0;
		};
		let mut gone = 0;
		for entry in entries.flatten() {
			let name = entry.file_name().to_string_lossy().into_owned();
			// `<file>.try` belongs to `<file>`, and leaves with it
			let owner = name.strip_suffix(MARKER).unwrap_or(&name);
			if keep.contains(owner) {
				continue;
			}
			match fs::remove_file(entry.path()) {
				Ok(()) => gone += 1,
				Err(err) => warn!("Couldn't remove spooled '{name}': {err}"),
			}
		}
		if gone > 0 {
			debug!(
				"Spool '{}': removed {gone} finished file(s).",
				self.dir.display()
			);
		}
		gone
	}

	fn marker(&self, upload: &Upload) -> PathBuf {
		self.dir.join(format!("{}{MARKER}", safe(&upload.file)))
	}
}

/// The suffix of the "we posted this once" marker
const MARKER: &str = ".try";

/// A spool name as a filename: minted ones already are one, and anything
/// else becomes one rather than escaping the directory.
fn safe(file: &str) -> &str {
	if file.is_empty()
		|| file.contains(['/', '\\'])
		|| file.contains("..")
		|| file.ends_with(MARKER)
	{
		return "unnamed";
	}
	file
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{journal::Journal, test_env::TmpDir};

	fn tmp_dir(test: &str) -> TmpDir { TmpDir::new("client_upload", test) }

	#[test]
	fn the_journal_carries_a_reference_not_the_photo() {
		let dir = tmp_dir("reference");
		let spool = Spool::open(dir.join("spool")).unwrap();
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();

		// A photo's worth of bytes, none of which may reach the journal
		let bytes = vec![0xABu8; 64 * 1024];
		let upload = spool.add(&bytes, "image/jpeg").unwrap();
		assert_eq!(upload.size, bytes.len() as u64);
		assert_eq!(spool.read(&upload).unwrap(), bytes);

		let value = serde_json::to_string(&upload).unwrap();
		let op = j.push(&upload.resource(), &value, None).unwrap();
		let size = fs::metadata(dir.join("j.jsonl")).unwrap().len();
		assert!(
			size < 512,
			"the photo stayed out of the journal, got {size}"
		);

		// And it reads back as the same upload, across a restart
		drop(j);
		let j = Journal::open(dir.join("j.jsonl")).unwrap();
		let entry = j.iter().next().unwrap();
		assert_eq!(entry.op, op);
		assert_eq!(Upload::of(entry), Some(upload));
	}

	#[test]
	fn only_an_upload_resource_is_an_upload() {
		assert!(is_upload("media/uploads/babab_dabab"));
		assert!(!is_upload("chunks/babab_dabab/value"));
		assert!(!is_upload("media/babab_dabab"));
		// A resource that looks right but carries nonsense isn't one either
		let entry = Entry {
			op: "lusab_babad".into(),
			resource: "media/uploads/babab_dabab".into(),
			value: "not json".into(),
			base: None,
			queued_at: 0,
			..Default::default()
		};
		assert_eq!(Upload::of(&entry), None);
	}

	#[test]
	fn a_sweep_keeps_exactly_what_the_journal_still_refers_to() {
		let dir = tmp_dir("sweep");
		let spool = Spool::open(dir.join("spool")).unwrap();
		let mut j = Journal::open(dir.join("j.jsonl")).unwrap();

		let queued = spool.add(b"one", "image/png").unwrap();
		let tailed = spool.add(b"two", "image/png").unwrap();
		let orphan = spool.add(b"three", "image/png").unwrap();
		for u in [&queued, &tailed] {
			let value = serde_json::to_string(u).unwrap();
			j.push(&u.resource(), &value, None).unwrap();
		}
		// The tailed one was acked under a sequence: it left the queue but
		// not the journal, so its bytes are still ours to keep
		let op = j
			.iter()
			.find(|e| e.resource == tailed.resource())
			.unwrap()
			.op
			.clone();
		j.ack(&op, crate::journal::Outcome::Created, Some(4))
			.unwrap();
		spool.attempt(&tailed).unwrap();

		let live: Vec<Entry> = j.iter().chain(j.awaiting()).cloned().collect();
		assert_eq!(spool.sweep(live.iter()), 1, "only the orphan goes");
		assert!(spool.path(&queued).exists());
		assert!(spool.path(&tailed).exists());
		assert!(spool.attempted(&tailed), "and its marker stayed with it");
		assert!(!spool.path(&orphan).exists());

		// The seal that covers the tail is what finally frees the bytes
		j.sealed(4).unwrap();
		let live: Vec<Entry> = j.iter().chain(j.awaiting()).cloned().collect();
		assert_eq!(spool.sweep(live.iter()), 2, "the file and its marker");
		assert!(!spool.path(&tailed).exists());
		assert!(!spool.attempted(&tailed));
		assert!(spool.path(&queued).exists(), "the queued one is untouched");
	}

	#[test]
	fn an_attempt_marker_survives_a_kill() {
		let dir = tmp_dir("attempt");
		let spool = Spool::open(dir.join("spool")).unwrap();
		let upload = spool.add(b"bytes", "image/png").unwrap();
		assert!(!spool.attempted(&upload), "nobody has posted it yet");
		spool.attempt(&upload).unwrap();
		assert!(spool.attempted(&upload));
		// kill -9 is just a drop; the marker is a real file
		drop(spool);
		let spool = Spool::open(dir.join("spool")).unwrap();
		assert!(spool.attempted(&upload), "so the retry knows it is one");
	}

	#[test]
	fn a_spool_name_is_never_a_path() {
		let dir = tmp_dir("safe");
		let spool = Spool::open(dir.join("spool")).unwrap();
		let evil = Upload {
			file: "../../etc/passwd".into(),
			mime: "image/png".into(),
			size: 0,
		};
		assert_eq!(spool.path(&evil), dir.join("spool/unnamed"));
		let minted = spool.add(b"x", "image/png").unwrap();
		assert_eq!(spool.path(&minted), dir.join("spool").join(&minted.file));
	}
}
