//! The exit hatch — export, import, verify, drill.
//!
//! Everything durable is heads plus content-addressed blobs, so this is
//! mark-and-pack, not a subsystem. An **archive is a pool folder with an
//! index**: the same `blobs/<aa>/<bb>/<address>` fan-out, the same
//! `heads/<dataset>/<seq>.json`, plus an `index.json` that says what is
//! supposed to be in there and which node key signed it. Import is
//! literally the copy run backwards.
//!
//! ```text
//! family.tale/
//!   index.json                     format version first, like a head
//!   escrow.json                    object #0, armoured by its passphrase
//!   blobs/<aa>/<bb>/<address>      sealed, self-verifying
//!   heads/<dataset>/<seq>.json     signed
//! ```
//!
//! A directory rather than a tarball on purpose: `verify` can walk it on a
//! read-only disc, re-export appends only the blobs that are missing, and a
//! human with `ls` can see what they have. `tar czf family.tale.tgz
//! family.tale` if a single file has to travel.
//!
//! ## What a keyless verify proves
//!
//! Every blob re-hashes to its address (the address is over the
//! *ciphertext*, which is the whole reason a keyless holder can check
//! anything), the index matches what is on disk, and one key signed every
//! head. It does **not** prove that key is yours — the archive carries the
//! public key it was written with, and a forger writes their own. Compare
//! it against the node key you know. [`VerifyReport`] says so in its own
//! output rather than leaving it to a doc nobody reads at 2am.
//!
//! ## The honesty line
//!
//! A cut across datasets is per-dataset consistent, never transactional. A
//! chunk→media reference can dangle by one head cadence. Accepted, stated,
//! and printed by every report here.
//!
//! One more traveller: a kit can carry a **release channel** to a box that
//! isn't the publisher. Those heads are carrier-signed, not owner-signed —
//! the node key merely carries them — so offline `verify` checks the carrier
//! signature and the document's own root signature, and `import` is where the
//! box's `release.pub` names the root that actually counts. See
//! [`check_channel_document`].

use std::{
	collections::HashSet,
	fmt, fs,
	io::{self, Read, Write},
	path::{Path, PathBuf},
};

use chrono::{DateTime, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

use crate::{
	Pool, PoolError, PoolResult,
	escrow::{ESCROW_FILE, Escrow},
	head::{Heads, SignedHead},
	now_secs,
	seal::Address,
	store::{Store, mkdir, read_dir, write_atomic},
	tree,
};

/// Archive layout version. `verify` refuses an archive from the future the
/// same way heads already do.
pub const ARCHIVE_FORMAT: u32 = 1;

pub const INDEX_FILE: &str = "index.json";
pub const README_FILE: &str = "README";

/// Said in every report, because it is the one thing about an export that
/// can surprise somebody a year later.
pub const CONSISTENCY_NOTE: &str = "A cut across datasets is per-dataset consistent, never transactional \u{2014} a\n\
	 chunk\u{2192}media reference can dangle by one head cadence.";

/// Filenames a drill prints so a human can recognize their own life.
pub const DRILL_SAMPLE: usize = 8;

// ── the index ──────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
	/// Ciphertext blobs, signed heads, an index. The default.
	#[default]
	Sealed,
	/// Not an archive: ordinary files. Has no index — that is the point.
	Materialized,
}

impl fmt::Display for Kind {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		f.write_str(match self {
			Self::Sealed => "sealed",
			Self::Materialized => "materialized",
		})
	}
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IndexBlob {
	pub address: Address,
	pub bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IndexHead {
	pub dataset: String,
	pub seq: u64,
	pub secs: u64,
	/// The same instant, for the human reading the file.
	pub date: String,
	pub manifest: Address,
}

impl From<&SignedHead> for IndexHead {
	fn from(signed: &SignedHead) -> Self {
		Self {
			dataset: signed.head.dataset.clone(),
			seq: signed.head.seq,
			secs: signed.head.secs,
			date: stamp(signed.head.secs),
			manifest: signed.head.manifest,
		}
	}
}

/// What the archive claims to hold. Built by walking the archive *after*
/// writing it, so it can never describe something that isn't there.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Index {
	/// First field on purpose: the version is the first thing a reader from
	/// the future needs.
	pub format: u32,
	pub kind: Kind,
	pub created_secs: u64,
	pub created: String,
	/// The node key of the pool that wrote this archive. An owner-dataset head
	/// is checked against it; a `release_*` channel head carries its own
	/// carrier key and is judged by the document inside. Carried so a keyless
	/// machine can check owner signatures; not a trust root — see
	/// [`VerifyReport`].
	#[serde(with = "hex::serde")]
	pub node: [u8; 32],
	/// Set when the export was a point-in-time cut.
	pub as_of_secs: Option<u64>,
	pub note: String,
	pub heads: Vec<IndexHead>,
	pub blobs: Vec<IndexBlob>,
}

impl Index {
	/// Describes what is on disk at `root`, right now.
	pub fn build(root: &Path, node: [u8; 32], as_of_secs: Option<u64>) -> PoolResult<Self> {
		let blobs = Store::read_only(root);
		let mut listed: Vec<IndexBlob> = blobs
			.addresses()?
			.into_iter()
			.map(|address| IndexBlob {
				bytes: blobs.size_of(&address).unwrap_or(0),
				address,
			})
			.collect();
		listed.sort_by_key(|a| a.address);

		let secs = now_secs();
		Ok(Self {
			format: ARCHIVE_FORMAT,
			kind: Kind::Sealed,
			created_secs: secs,
			created: stamp(secs),
			node,
			as_of_secs,
			note: "A talebox export. Blobs are sealed and addressed by \
			       blake3 of their ciphertext, so `talebox verify` checks \
			       every byte of this folder without any keys. See \
			       docs/talebox_recovery.md."
				.into(),
			heads: read_heads(root)?.0.iter().map(IndexHead::from).collect(),
			blobs: listed,
		})
	}

	pub fn read(path: &Path) -> PoolResult<Self> {
		let bytes =
			fs::read(path).map_err(|_| PoolError::NotFound(format!("{path:?}, no index")))?;
		// A refusal has to say the one-line fix, or the archive is bricked
		// until an expert shows up: the index is derived, the blobs beside it
		// are not.
		let index: Self = serde_json::from_slice(&bytes).map_err(|e| {
			PoolError::Format(format!(
				"{path:?} can't be read as an index ({e}). Move it away or delete it, \
				 then run export again \u{2014} the index is rebuilt from what's on disk."
			))
		})?;
		if index.format > ARCHIVE_FORMAT {
			return Err(PoolError::FromTheFuture {
				what: "archive",
				found: index.format,
				understood: ARCHIVE_FORMAT,
			});
		}
		Ok(index)
	}

	pub fn write(&self, path: &Path) -> PoolResult<()> {
		let text = serde_json::to_vec_pretty(self)
			.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
		// Atomic like every other small file: a torn index makes the whole
		// archive refuse until a human deletes it.
		write_atomic(path, &text)
	}
}

// ── archive IO ─────────────────────────────────────────────────────────
//
// The archive's blob folder *is* a [`Store`] — same layout, same re-hash on
// read. [`Store::read_only`] creates nothing, so it works off the
// write-protected disc a recovery kit lives on. The one thing the store
// doesn't do is *name* the files in `blobs/` that aren't blobs (it only
// logs); `verify` reports them, so it keeps this walk:

/// Names in `blobs/` that aren't addresses. In-flight `.part` files are the
/// store's own and don't count.
fn stray_names(root: &Path) -> PoolResult<Vec<String>> {
	let mut strays = vec![];
	for a in read_dir(&root.join("blobs"))? {
		for b in read_dir(&a)? {
			for blob in read_dir(&b)? {
				let Some(name) = blob.file_name().and_then(|n| n.to_str()) else {
					continue;
				};
				if !name.ends_with(".part") && name.parse::<Address>().is_err() {
					strays.push(name.to_string());
				}
			}
		}
	}
	Ok(strays)
}

fn head_path(root: &Path, dataset: &str, seq: u64) -> PathBuf {
	root
		.join("heads")
		.join(dataset)
		.join(format!("{seq:020}.json"))
}

fn write_head(root: &Path, signed: &SignedHead) -> PoolResult<()> {
	let path = head_path(root, &signed.head.dataset, signed.head.seq);
	mkdir(path.parent().expect("head path has a parent"))?;
	let text = serde_json::to_vec_pretty(signed)
		.map_err(|e| PoolError::Format(format!("{path:?}: {e}")))?;
	write_atomic(&path, &text)
}

/// Every head file in the archive, ascending by dataset then sequence —
/// plus one line per `.json` in `heads/` that isn't a head.
///
/// Unlike [`Heads::all`] this does *not* quietly drop what it can't parse:
/// a head file that isn't a head is something a human has to hear about.
/// But it is a finding, never an abort — a copied `high.json` must not stop
/// `verify` from checking the rest of the folder.
fn read_heads(root: &Path) -> PoolResult<(Vec<SignedHead>, Vec<String>)> {
	let (mut out, mut problems) = (vec![], vec![]);
	for dir in read_dir(&root.join("heads"))? {
		if !dir.is_dir() {
			continue;
		}
		for path in read_dir(&dir)? {
			if path.extension().is_none_or(|e| e != "json") {
				continue;
			}
			let bytes = match fs::read(&path) {
				Ok(bytes) => bytes,
				Err(e) => {
					problems.push(format!("{}: {e}", relative(root, &path)));
					continue;
				},
			};
			// An older-format head is refused by version *before* the full
			// parse: serde would call it "missing field `ops`", which reads as
			// corruption. See [`crate::head::format_verdict`].
			if let Some(refusal) = crate::head::format_verdict(&bytes) {
				problems.push(format!("{}: {refusal}", relative(root, &path)));
				continue;
			}
			match serde_json::from_slice::<SignedHead>(&bytes) {
				Ok(signed) => out.push(signed),
				Err(e) => problems.push(format!("{} is not a head: {e}", relative(root, &path))),
			}
		}
	}
	out.sort_by(|a, b| (&a.head.dataset, a.head.seq).cmp(&(&b.head.dataset, b.head.seq)));
	Ok((out, problems))
}

/// **The offline half of `Channel::read`.** A `release_*` head's authority is
/// the root-signed document inside, not the node that carried it, so `verify`
/// reads that document with no pool at all: release blobs are sealed under a
/// key derived from the dataset name (`release::release_sealer`), publicly,
/// because a release has no confidentiality.
///
/// The one thing a keyless machine can't do is *name* a root to trust — there
/// is no `release.pub` here — so it checks the document against the root the
/// document itself carries, exactly as it takes the index's word for an owner
/// head ([`Index::node`]). `import` is where the box's own `release.pub` is
/// the judge, and every caller of this one is told that in the report.
fn check_channel_document(blobs: &Store, signed: &SignedHead) -> PoolResult<()> {
	let dataset = &signed.head.dataset;
	let sealer = crate::release::release_sealer(dataset);
	let manifest =
		crate::head::Manifest::parse(&sealer.unseal(&blobs.get(&signed.head.manifest)?)?)?;
	// Not pre-sized from the manifest's claim: a kit is not trusted yet, and
	// a made-up length must not become a made-up allocation.
	let mut plain = Vec::new();
	for address in &manifest.chunks {
		plain.extend_from_slice(&sealer.unseal(&blobs.get(address)?)?);
	}
	if plain.len() as u64 != manifest.len {
		return Err(PoolError::Format(format!(
			"the release document in '{dataset}' reassembled to {} bytes, not the {} its \
			 manifest names",
			plain.len(),
			manifest.len
		)));
	}
	let channel = dataset
		.strip_prefix(crate::release::CHANNEL_PREFIX)
		.unwrap_or(dataset);
	let document = crate::release::SignedRelease::from_json(&plain)?;
	document.check(&document.root, channel, signed)
}

// ── export ─────────────────────────────────────────────────────────────

/// `talebox export` in struct form.
#[derive(Clone, Debug, Default)]
pub struct ExportOptions {
	/// The archive directory (sealed) or the output folder (`decrypt`).
	pub out: PathBuf,
	/// Empty means every dataset the pool has.
	pub datasets: Vec<String>,
	/// Point-in-time: the newest head per dataset at or before this
	/// instant. See [`parse_as_of`].
	pub as_of_secs: Option<u64>,
	/// Materialize instead: ordinary files, readable with no talebox
	/// binary left in the world.
	pub decrypt: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportDataset {
	pub dataset: String,
	pub seq: u64,
	pub secs: u64,
	pub date: String,
	/// Sealed: blobs packed. Materialized: files written.
	pub blobs: usize,
	pub bytes: u64,
	/// Materialized only — paths relative to the output folder.
	pub files: Vec<String>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ExportReport {
	pub kind: Kind,
	pub out: PathBuf,
	pub as_of_secs: Option<u64>,
	pub datasets: Vec<ExportDataset>,
	/// Datasets with no head at the `--as-of` instant, left out and named —
	/// a cut that quietly drops a dataset is how somebody restores half an
	/// estate.
	pub skipped: Vec<String>,
	/// Blobs this run actually wrote — the incremental cost.
	pub blobs_written: usize,
	/// Blobs the archive already held. Re-export appends only what's
	/// missing; this is how much that saved.
	pub blobs_present: usize,
	pub bytes_written: u64,
	/// Whether escrow object #0 rode along.
	pub escrow: bool,
	/// Live blobs the registered [`crate::MarkSource`] names that no head
	/// reaches (kurji's originals), packed in this run. A kit that left
	/// without them would restore records whose bytes are nowhere.
	pub marks: usize,
	/// Set when the pool *holds* an escrow object that couldn't be read.
	/// Distinct from "none" on purpose: telling that human to run
	/// `escrow seal` would invalidate the card in their safe.
	pub escrow_problem: Option<String>,
}

/// Packs the pool's heads and their blobs into `opts.out`.
///
/// Incremental by construction: the archive's blob folder is a
/// content-addressed store, so re-exporting into an existing archive
/// appends the blobs it is missing and nothing else.
pub fn export(pool: &Pool, opts: &ExportOptions) -> PoolResult<ExportReport> {
	if opts.decrypt {
		return materialize(pool, opts);
	}
	let out = &opts.out;
	mkdir(out)?;

	// Re-export into somebody else's archive would produce a folder whose
	// index can only describe half of it. Refuse before writing a byte.
	let index_path = out.join(INDEX_FILE);
	if index_path.is_file() {
		let existing = Index::read(&index_path)?;
		if existing.node != pool.node_public() {
			return Err(PoolError::Format(format!(
				"{out:?} was written by node {}, and this pool's node is {}. \
				 Export somewhere fresh instead",
				short_key(&existing.node),
				short_key(&pool.node_public())
			)));
		}
	}

	let store = Store::new(out)?;
	let (selected, skipped) = select_heads(pool, &opts.datasets, opts.as_of_secs)?;
	let mut report = ExportReport {
		kind: Kind::Sealed,
		out: out.clone(),
		as_of_secs: opts.as_of_secs,
		skipped,
		..Default::default()
	};

	for signed in selected {
		let mut entry = ExportDataset {
			dataset: signed.head.dataset.clone(),
			seq: signed.head.seq,
			secs: signed.head.secs,
			date: stamp(signed.head.secs),
			..Default::default()
		};
		for address in pool.blobs_of(&signed)? {
			// `get` re-hashes, so nothing corrupt is ever packed
			let bytes = pool.store().get(&address)?;
			entry.blobs += 1;
			entry.bytes += bytes.len() as u64;
			if store.has(&address) {
				report.blobs_present += 1;
			} else {
				store.put(&bytes)?;
				report.blobs_written += 1;
				report.bytes_written += bytes.len() as u64;
			}
		}
		write_head(out, &signed)?;
		report.datasets.push(entry);
	}

	// The live originals no head reaches: a registered [`crate::MarkSource`]
	// names them ([`Pool::marked_blobs`]), and they ride every kit — a
	// recovery that restored the records without these would miss the
	// photos the records are about. Their manifests and every chunk are
	// packed, because a manifest with nothing behind it restores nothing.
	if let Some(marks) = pool.marked_blobs()? {
		for address in marks {
			// `get` re-hashes, so nothing corrupt is ever packed
			let bytes = pool.store().get(&address)?;
			report.marks += 1;
			if store.has(&address) {
				report.blobs_present += 1;
			} else {
				store.put(&bytes)?;
				report.blobs_written += 1;
				report.bytes_written += bytes.len() as u64;
			}
		}
	}

	// Object #0 rides along in the clear: it is armoured by its own
	// passphrase, and a kit you can't open without the keys it carries is
	// not a kit.
	match pool.escrow_get() {
		Ok(Some(escrow)) => {
			escrow.write(&out.join(ESCROW_FILE))?;
			report.escrow = true;
		},
		Ok(None) => {},
		// In the report, not a log line: a kit that left without its escrow
		// object is something the human packing it has to hear about.
		Err(e) => report.escrow_problem = Some(e.to_string()),
	}

	Index::build(out, pool.node_public(), opts.as_of_secs)?.write(&index_path)?;
	Ok(report)
}

/// `--decrypt`: ordinary files, no archive, no index.
///
/// Bytes are written **verbatim** — a JSON DB lands as the exact bytes the
/// node had, not a re-serialization of them. Pretty-printing would be a
/// nicety that costs the one guarantee this mode exists for.
pub fn materialize(pool: &Pool, opts: &ExportOptions) -> PoolResult<ExportReport> {
	let out = &opts.out;
	mkdir(out)?;
	let (selected, skipped) = select_heads(pool, &opts.datasets, opts.as_of_secs)?;
	let mut report = ExportReport {
		kind: Kind::Materialized,
		out: out.clone(),
		as_of_secs: opts.as_of_secs,
		skipped,
		..Default::default()
	};

	for signed in selected {
		let dataset = &signed.head.dataset;
		let mut entry = ExportDataset {
			dataset: dataset.clone(),
			seq: signed.head.seq,
			secs: signed.head.secs,
			date: stamp(signed.head.secs),
			..Default::default()
		};

		// Streamed: a multi-GB folder dataset lands file by file and is never
		// whole in memory. The first [`tree::TREE_MAGIC`] bytes decide which
		// shape it is, then ride back in front of the rest via `chain`.
		let mut reader = pool.restore_head_reader(&signed)?;
		let mut magic = [0u8; tree::TREE_MAGIC.len()];
		let got = read_up_to(&mut reader, &mut magic).map_err(PoolError::from_io)?;
		let start = &magic[..got];

		if start == TREE_MAGIC_BYTES {
			// A folder dataset — photos in folders, which is the promise
			for path in tree::unpack_reader(start.chain(reader), &out.join(dataset))? {
				entry.bytes += fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
				entry.files.push(relative(out, &path));
			}
		} else {
			// Written first, named after: the JSON sniff (only the file's
			// extension hangs on it) re-reads what just landed on disk rather
			// than holding the dataset in memory to sniff it.
			let part = out.join(format!("{dataset}.part"));
			let mut dest =
				fs::File::create(&part).map_err(|e| PoolError::Io(format!("{part:?}: {e}")))?;
			dest
				.write_all(start)
				.map_err(|e| PoolError::Io(format!("{part:?}: {e}")))?;
			let copied = io::copy(&mut reader, &mut dest).map_err(PoolError::from_io)?;
			drop(dest);
			let json = fs::File::open(&part).is_ok_and(|f| {
				serde_json::from_reader::<_, serde::de::IgnoredAny>(io::BufReader::new(f)).is_ok()
			});
			let path = out.join(format!("{dataset}.{}", if json { "json" } else { "bin" }));
			fs::rename(&part, &path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
			entry.bytes += got as u64 + copied;
			entry.files.push(relative(out, &path));
		}

		entry.blobs = entry.files.len();
		report.blobs_written += entry.files.len();
		report.bytes_written += entry.bytes;
		report.datasets.push(entry);
	}

	let readme = out.join(README_FILE);
	fs::write(&readme, readme_text(&report))
		.map_err(|e| PoolError::Io(format!("{readme:?}: {e}")))?;
	Ok(report)
}

/// [`tree::TREE_MAGIC`] as a slice, so the peeked prefix compares cleanly.
const TREE_MAGIC_BYTES: &[u8] = tree::TREE_MAGIC;

/// Reads until `buf` is full or the stream ends; how many bytes landed.
fn read_up_to(reader: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
	let mut at = 0;
	while at < buf.len() {
		match reader.read(&mut buf[at..]) {
			Ok(0) => break,
			Ok(n) => at += n,
			Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
			Err(e) => return Err(e),
		}
	}
	Ok(at)
}

fn relative(root: &Path, path: &Path) -> String {
	path
		.strip_prefix(root)
		.unwrap_or(path)
		.to_string_lossy()
		.replace('\\', "/")
}

/// The plain-text note that goes in a materialized folder. Addressed to
/// somebody who has these files and nothing else.
fn readme_text(report: &ExportReport) -> String {
	let mut out = String::new();
	out.push_str(
		"\
What this folder is
===================

This is a talebox export, decrypted. There is no archive here and no
index: these are ordinary files, and they are readable with no talebox
binary left in the world. Open them with anything.

  *.json   a database, exactly as the node held it. Plain UTF-8 JSON.
  *.bin    a dataset that was not JSON. Its bytes, unchanged.
  <name>/  a folder dataset - photos, uploads - as real files in real
           folders, with the names they had.

Nothing here is encrypted and nothing here is compressed. The bytes are
byte-for-byte what the node had, so a checksum you took before will
still match.

",
	);
	out.push_str("What is in it\n=============\n\n");
	for entry in &report.datasets {
		out.push_str(&format!(
			"  {:<12} head {} of {}, {} file(s), {}\n",
			entry.dataset,
			entry.seq,
			entry.date,
			entry.files.len(),
			human_bytes(entry.bytes)
		));
	}
	if let Some(secs) = report.as_of_secs {
		out.push_str(&format!(
			"\nThis is a point-in-time cut: the newest state of each dataset at\nor before {}.\n",
			stamp(secs)
		));
	}
	if !report.skipped.is_empty() {
		out.push_str(&format!(
			"\nNot here: {} \u{2014} no head at that instant.\n",
			report.skipped.join(", ")
		));
	}
	out.push_str("\nOne honest caveat\n=================\n\n");
	out.push_str(CONSISTENCY_NOTE);
	out.push_str(
		"\n\nEach dataset here is internally consistent - it is one snapshot, not a\n\
		 smear. Across datasets, the snapshots were taken minutes apart, so a\n\
		 note that points at a photo uploaded in that window may point at\n\
		 nothing. Everything else is intact.\n",
	);
	out
}

// ── verify ─────────────────────────────────────────────────────────────

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct VerifiedHead {
	pub dataset: String,
	pub seq: u64,
	pub secs: u64,
	pub date: String,
	pub manifest: Address,
	/// `None` when the signature verifies against the key the archive
	/// carries; `Some` says why not.
	pub problem: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct EscrowSummary {
	pub kdf: String,
	pub created: String,
	pub names: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct VerifyReport {
	pub path: PathBuf,
	pub format: u32,
	pub kind: Kind,
	pub created: String,
	pub as_of_secs: Option<u64>,
	/// Hex of the key the archive says signed its heads.
	pub node: String,
	pub blobs: usize,
	pub bytes: u64,
	/// Blobs whose bytes no longer hash to their address, named.
	pub corrupt: Vec<Address>,
	/// In the index, not on disk.
	pub missing: Vec<Address>,
	/// On disk, not in the index. A warning, not a failure.
	pub extra: Vec<Address>,
	/// Files in `blobs/` whose names aren't addresses at all.
	pub strays: Vec<String>,
	pub heads: Vec<VerifiedHead>,
	/// Head files present but unlisted, or listed but absent.
	pub index_mismatch: Vec<String>,
	/// Head files in `heads/` that aren't heads this build could read: an
	/// older format, junk, a copied `high.json`. Kept apart from
	/// [`Self::problems`] so the report can say the blobs are intact and the
	/// heads were not read, which are two different facts.
	pub heads_unreadable: Vec<String>,
	/// Everything else wrong with the folder, named: an envelope that doesn't
	/// parse, a blob that can't be read. Findings, not aborts — the walk
	/// finishes either way.
	pub problems: Vec<String>,
	pub escrow: Option<EscrowSummary>,
	pub ok: bool,
}

impl VerifyReport {
	/// Every blob re-hashed, every head signature checked, no keys.
	fn problems(&self) -> usize {
		self.corrupt.len()
			+ self.missing.len()
			+ self.index_mismatch.len()
			+ self.heads_unreadable.len()
			+ self.problems.len()
			+ self.heads.iter().filter(|h| h.problem.is_some()).count()
	}
}

/// Checks an archive offline. **Takes a path and nothing else** — no
/// [`Pool`], no keys, no `keys/` folder on the machine at all.
pub fn verify(path: &Path) -> PoolResult<VerifyReport> {
	let index = Index::read(&path.join(INDEX_FILE))?;
	let blobs = Store::read_only(path);

	let mut report = VerifyReport {
		path: path.to_path_buf(),
		format: index.format,
		kind: index.kind,
		created: index.created.clone(),
		as_of_secs: index.as_of_secs,
		node: hex::encode(index.node),
		blobs: 0,
		bytes: 0,
		corrupt: vec![],
		missing: vec![],
		extra: vec![],
		strays: vec![],
		heads: vec![],
		index_mismatch: vec![],
		problems: vec![],
		heads_unreadable: vec![],
		escrow: None,
		ok: false,
	};

	let listed: HashSet<Address> = index.blobs.iter().map(|b| b.address).collect();
	for entry in &index.blobs {
		report.blobs += 1;
		match blobs.get(&entry.address) {
			Ok(bytes) => {
				report.bytes += bytes.len() as u64;
				if bytes.len() as u64 != entry.bytes {
					report.corrupt.push(entry.address);
				}
			},
			Err(PoolError::Corrupt(_)) => report.corrupt.push(entry.address),
			Err(PoolError::NotFound(_)) => report.missing.push(entry.address),
			// A permissions error or a dying disk is neither absent nor
			// corrupt — name it and keep walking.
			Err(e) => report.problems.push(format!("{}: {e}", entry.address)),
		}
	}

	report.strays = stray_names(path)?;
	report.extra = blobs
		.addresses()?
		.into_iter()
		.filter(|a| !listed.contains(a))
		.collect();
	report.extra.sort();

	let (found, head_problems) = read_heads(path)?;
	report.heads_unreadable = head_problems;
	let mut seen: HashSet<(String, u64)> = HashSet::new();
	for signed in &found {
		seen.insert((signed.head.dataset.clone(), signed.head.seq));
		// A `release_*` head is carrier-signed, not owner-signed: the index's
		// node is this pool's, and the publisher's is a stranger. The read
		// path already knows the difference ([`SignedHead::verify_carrier`],
		// `Channel::read`); this is the offline half of it
		// ([`check_channel_document`]). An owner head is checked against the
		// index's key exactly as before.
		let carries = crate::release::is_channel_dataset(&signed.head.dataset);
		let signature = if carries {
			signed.verify_carrier()
		} else {
			signed.verify(&index.node)
		};
		let problem = match signature {
			Err(e) => Some(e.to_string()),
			Ok(()) if !listed.contains(&signed.head.manifest) => Some(format!(
				"manifest {} is not in this archive",
				signed.head.manifest
			)),
			Ok(()) if carries => check_channel_document(&blobs, signed)
				.err()
				.map(|e| e.to_string()),
			Ok(()) => None,
		};
		report.heads.push(VerifiedHead {
			dataset: signed.head.dataset.clone(),
			seq: signed.head.seq,
			secs: signed.head.secs,
			date: stamp(signed.head.secs),
			manifest: signed.head.manifest,
			problem,
		});
	}
	for head in &index.heads {
		if !seen.remove(&(head.dataset.clone(), head.seq)) {
			report.index_mismatch.push(format!(
				"the index lists {}#{} but no head file is there",
				head.dataset, head.seq
			));
		}
	}
	for (dataset, seq) in seen {
		report
			.index_mismatch
			.push(format!("{dataset}#{seq} is on disk but not in the index"));
	}

	let escrow_path = path.join(ESCROW_FILE);
	if escrow_path.is_file() {
		match Escrow::read(&escrow_path) {
			Ok(escrow) => {
				report.escrow = Some(EscrowSummary {
					kdf: escrow.kdf.to_string(),
					created: escrow.created.clone(),
					names: escrow.names.clone(),
				})
			},
			Err(e) => report.problems.push(format!("{ESCROW_FILE}: {e}")),
		}
	}

	report.ok = report.problems() == 0;
	Ok(report)
}

// ── import ─────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct ImportOptions {
	pub kit: PathBuf,
	/// Empty means every head in the kit. Blobs always come across whole:
	/// they are content-addressed, and anything unreferenced is swept by
	/// the next GC.
	pub datasets: Vec<String>,
	/// Where this box keeps the release root's public half (default:
	/// $K_RELEASE_PUB, else keys/release.pub).
	pub release_pub: Option<PathBuf>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct RefusedHead {
	pub dataset: String,
	pub seq: u64,
	pub reason: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
	pub kit: PathBuf,
	pub blobs_added: usize,
	pub blobs_present: usize,
	pub bytes_added: u64,
	pub heads_accepted: Vec<IndexHead>,
	/// Heads this pool already had, byte for byte. A re-import is a no-op.
	pub heads_present: usize,
	/// Refused, and why. A lower or equal sequence is the high-water rule
	/// doing its job, not a failure of the import.
	pub heads_refused: Vec<RefusedHead>,
}

/// The same code backwards — the sneakernet mechanism.
///
/// Verifies the whole kit first and refuses to import a byte of a kit that
/// doesn't check out; then every blob is re-hashed again on its way in.
/// Heads go through the pool's ordinary [`Heads::accept`], so the
/// high-water rule holds: a kit can carry a dataset forward, never rewind
/// it.
pub fn import(pool: &Pool, opts: &ImportOptions) -> PoolResult<ImportReport> {
	let verified = verify(&opts.kit)?;
	if !verified.ok {
		return Err(PoolError::Refused(format!(
			"{:?} does not verify ({} problem(s)); refusing to import a byte of it",
			opts.kit,
			verified.problems()
		)));
	}
	let index = Index::read(&opts.kit.join(INDEX_FILE))?;
	let blobs = Store::read_only(&opts.kit);
	let mut report = ImportReport {
		kit: opts.kit.clone(),
		..Default::default()
	};

	for entry in &index.blobs {
		if pool.store().has(&entry.address) {
			report.blobs_present += 1;
			continue;
		}
		let bytes = blobs.get(&entry.address)?;
		pool.store().put(&bytes)?;
		report.blobs_added += 1;
		report.bytes_added += bytes.len() as u64;
	}

	let mine = pool.node_public();
	let release_pub = opts
		.release_pub
		.clone()
		.unwrap_or_else(|| crate::K_RELEASE_PUB.as_str().into());
	for signed in read_heads(&opts.kit)?.0 {
		let dataset = signed.head.dataset.clone();
		if !opts.datasets.is_empty() && !opts.datasets.contains(&dataset) {
			continue;
		}
		let refuse = |reason: String| RefusedHead {
			dataset: dataset.clone(),
			seq: signed.head.seq,
			reason,
		};
		let is_release = crate::release::is_channel_dataset(&dataset);
		// A release head isn't ours and doesn't have to be: its authority is
		// the root-signed document inside, checked below against this box's
		// own release.pub. Every other head must be this node's.
		if !is_release && signed.node != mine {
			report.heads_refused.push(refuse(format!(
				"signed by node {}, not this pool's {}. Restore the node key \
				 from the recovery kit first",
				short_key(&signed.node),
				short_key(&mine)
			)));
			continue;
		}
		// Already here, byte for byte? One read at the sequence this head
		// names — not a re-verify of the whole dataset per head, which made
		// a big import quadratic. `accept` would turn the replay away anyway
		// (a no-op for channels, `StaleSeq` for the rest); the check only
		// keeps the report's counts honest.
		if pool_head(pool, &dataset, signed.head.seq).as_ref() == Some(&signed) {
			report.heads_present += 1;
			continue;
		}
		if is_release {
			// The blobs are already in, so the document is readable. `read`
			// checks the root signature, the seq and the channel; a NotFound
			// release.pub already says where to get one.
			let checked = crate::release::root_public(&release_pub).and_then(|root| {
				let name = dataset
					.strip_prefix(crate::release::CHANNEL_PREFIX)
					.unwrap_or(&dataset);
				crate::release::Channel::open(pool, root, name)?.read(&signed)
			});
			if let Err(e) = checked {
				report.heads_refused.push(refuse(e.to_string()));
				continue;
			}
		}
		match pool.heads().accept(&signed) {
			Ok(()) => report.heads_accepted.push(IndexHead::from(&signed)),
			Err(e) => report.heads_refused.push(refuse(e.to_string())),
		}
	}
	Ok(report)
}

// ── drill ──────────────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct DrillOptions {
	pub kit: PathBuf,
	/// Where to rehearse. Beside the kit if `None` (see [`drill_into`]);
	/// must not already exist.
	pub into: Option<PathBuf>,
	/// The family key. A drill that mints a fresh one is rehearsing
	/// nothing, so this file has to be there.
	pub family: PathBuf,
	pub node: PathBuf,
	/// Filenames to print per dataset. 0 uses [`DRILL_SAMPLE`].
	pub sample: usize,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct DrillReport {
	pub kit: PathBuf,
	pub into: PathBuf,
	pub files_at: PathBuf,
	pub verify: VerifyReport,
	pub import: ImportReport,
	pub datasets: Vec<ExportDataset>,
	pub files: usize,
	pub bytes: u64,
	pub sample: usize,
	/// When the drill finished, UNIX seconds — the first column of the
	/// `node_drill` row (see [`DrillReport::vreji`]).
	pub secs: u64,
}

impl DrillReport {
	/// The five `u64` columns of the `node_drill` record: when it finished,
	/// files restored, bytes, datasets, —.
	///
	/// The `talebox` bin writes these the moment a drill returns
	/// (`src/main.rs`), the way the `release_update` row is written — the
	/// *one* writer (the `pool` shim has no vreji and says so instead), and
	/// `vreji::pulse` reads the first column back: it is what answers "is
	/// the yearly restore drill due?". A record is evidence, not a notice —
	/// that is why it belongs in the log.
	pub fn vreji(&self) -> [u64; 5] {
		[
			self.secs,
			self.files as u64,
			self.bytes,
			self.datasets.len() as u64,
			0,
		]
	}
}

/// Where a drill rehearses when nobody says: beside the kit, named for the
/// day.
///
/// Deliberately *not* `std::env::temp_dir()`. A drill materializes the whole
/// estate — every photo, in the clear — so on a box where `/tmp` is tmpfs
/// that is the family's archive copied into RAM, and nothing ever frees it.
/// Beside the kit is the one place already known to hold an estate's worth
/// of bytes, and it leaves the rehearsal somewhere a human can go look at it
/// (which is the whole point) and delete it when they're done.
pub fn drill_into(kit: &Path) -> PathBuf {
	let stem = kit
		.file_stem()
		.map(|s| s.to_string_lossy().into_owned())
		.unwrap_or_else(|| "family".into());
	let day = stamp(now_secs());
	let day = day.split('T').next().unwrap_or(&day).to_owned();
	kit
		.parent()
		.unwrap_or_else(|| Path::new("."))
		.join(format!("{stem}.drill-{day}"))
}

/// The yearly rehearsal: verify the kit, restore it into a throwaway pool
/// for real, materialize it, and print what came back.
///
/// It runs the actual restore path — import, head verification, unseal,
/// reassemble, write files — rather than summarizing the index, because
/// the only drill worth doing is the one that would have caught the thing
/// you didn't think of.
pub fn drill(opts: &DrillOptions) -> PoolResult<DrillReport> {
	for key in [&opts.family, &opts.node] {
		if !key.is_file() {
			return Err(PoolError::NotFound(format!(
				"{key:?} \u{2014} a drill needs the family's keys; having them is \
				 half of what it is rehearsing"
			)));
		}
	}
	let into = opts.into.clone().unwrap_or_else(|| drill_into(&opts.kit));
	let pool_at = into.join("pool");
	if pool_at.exists() {
		return Err(PoolError::Format(format!(
			"{pool_at:?} already exists; a drill starts from nothing"
		)));
	}

	let verified = verify(&opts.kit)?;
	if !verified.ok {
		return Err(PoolError::Refused(format!(
			"{:?} does not verify ({} problem(s)); the drill stops here, and this \
			 is exactly what a drill is for",
			opts.kit,
			verified.problems()
		)));
	}

	let pool = Pool::open_at(&pool_at, &opts.family, &opts.node)?;
	let imported = import(&pool, &ImportOptions {
		kit: opts.kit.clone(),
		..Default::default()
	})?;

	let files_at = into.join("files");
	let materialized = materialize(&pool, &ExportOptions {
		out: files_at.clone(),
		decrypt: true,
		..Default::default()
	})?;

	Ok(DrillReport {
		kit: opts.kit.clone(),
		into,
		files_at,
		files: materialized.datasets.iter().map(|d| d.files.len()).sum(),
		bytes: materialized.datasets.iter().map(|d| d.bytes).sum(),
		datasets: materialized.datasets,
		verify: verified,
		import: imported,
		sample: if opts.sample == 0 {
			DRILL_SAMPLE
		} else {
			opts.sample
		},
		secs: now_secs(),
	})
}

// ── shared helpers ─────────────────────────────────────────────────────

/// The head each dataset is exported at: the newest, or with `as_of` the
/// newest at or before that instant.
///
/// Returns the picks plus the datasets that had nothing at that instant —
/// they go in the report, because a cut that quietly leaves a dataset out
/// is how somebody restores half an estate. A dataset the caller *named*
/// having nothing is an error instead: they asked for it by name.
pub fn select_heads(
	pool: &Pool,
	datasets: &[String],
	as_of: Option<u64>,
) -> PoolResult<(Vec<SignedHead>, Vec<String>)> {
	let available = pool.datasets()?;
	let explicit = !datasets.is_empty();
	let wanted: Vec<String> = if datasets.is_empty() {
		available
	} else {
		for dataset in datasets {
			Heads::check_name(dataset)?;
			if !available.contains(dataset) {
				return Err(PoolError::NotFound(format!("dataset '{dataset}'")));
			}
		}
		datasets.to_vec()
	};

	let (mut out, mut skipped) = (vec![], vec![]);
	for dataset in wanted {
		let heads = pool.heads().all(&dataset)?;
		let pick = match as_of {
			None => heads.into_iter().max_by_key(|s| s.head.seq),
			Some(at) => heads
				.into_iter()
				.filter(|s| s.head.secs <= at)
				.max_by_key(|s| s.head.seq),
		};
		match pick {
			Some(signed) => out.push(signed),
			None if explicit => {
				return Err(PoolError::NotFound(match as_of {
					Some(at) => format!(
						"'{dataset}' has nothing at {} \u{2014} its first snapshot came \
						 later. Pick a later --as-of, or leave it out.",
						stamp(at)
					),
					None => format!("'{dataset}' has no head to export"),
				}));
			},
			None => skipped.push(dataset),
		}
	}
	out.sort_by(|a, b| a.head.dataset.cmp(&b.head.dataset));
	Ok((out, skipped))
}

/// The head the pool holds at exactly this `(dataset, seq)`, if any. The
/// pool keeps the same `heads/<dataset>/<seq>.json` layout an archive does
/// — an archive *is* a pool folder with an index.
fn pool_head(pool: &Pool, dataset: &str, seq: u64) -> Option<SignedHead> {
	let bytes = fs::read(head_path(pool.root(), dataset, seq)).ok()?;
	serde_json::from_slice(&bytes).ok()
}

/// The first 8 hex characters — enough for a human to tell two keys apart
/// in one line, without 128 characters of noise.
fn short_key(key: &[u8; 32]) -> String { hex::encode(&key[..4]) }

/// `2026-01-01`, `2026-01-01T13:45:00`, RFC 3339, or bare UNIX seconds.
///
/// A bare date means **midnight UTC at the start of that day** — "as of the
/// first" is the state going into the first, not coming out of it.
pub fn parse_as_of(value: &str) -> PoolResult<u64> {
	let value = value.trim();
	if value.len() >= 9 && value.bytes().all(|b| b.is_ascii_digit()) {
		return value
			.parse()
			.map_err(|_| PoolError::Format(format!("Not a timestamp: '{value}'")));
	}
	if let Ok(t) = DateTime::parse_from_rfc3339(value) {
		return Ok(t.timestamp().max(0) as u64);
	}
	for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%d %H:%M:%S"] {
		if let Ok(t) = NaiveDateTime::parse_from_str(value, format) {
			return Ok(t.and_utc().timestamp().max(0) as u64);
		}
	}
	if let Ok(d) = NaiveDate::parse_from_str(value, "%Y-%m-%d") {
		return Ok(
			d.and_hms_opt(0, 0, 0)
				.unwrap_or_default()
				.and_utc()
				.timestamp()
				.max(0) as u64,
		);
	}
	Err(PoolError::Format(format!(
		"Can't read '{value}' as a date. Try 2026-01-01, 2026-01-01T13:45:00 or \
		 a full RFC 3339 timestamp."
	)))
}

/// UTC, seconds, `Z`. Every date a human sees from the pool looks like this.
pub fn stamp(secs: u64) -> String {
	DateTime::from_timestamp(secs as i64, 0)
		.map(|t| t.format("%Y-%m-%dT%H:%M:%SZ").to_string())
		.unwrap_or_else(|| format!("{secs}s since the epoch"))
}

pub fn human_bytes(bytes: u64) -> String {
	const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
	let mut value = bytes as f64;
	let mut unit = 0;
	while value >= 1024.0 && unit + 1 < UNITS.len() {
		value /= 1024.0;
		unit += 1;
	}
	if unit == 0 {
		format!("{bytes} B")
	} else {
		format!("{value:.1} {}", UNITS[unit])
	}
}

// ── what a human sees ──────────────────────────────────────────────────

impl fmt::Display for ExportReport {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(f, "{} export \u{2192} {:?}", self.kind, self.out)?;
		if let Some(secs) = self.as_of_secs {
			writeln!(f, "  as of  {}", stamp(secs))?;
		}
		for entry in &self.datasets {
			writeln!(
				f,
				"  {:<12} head {}, sealed {}, {} {}, {}",
				entry.dataset,
				entry.seq,
				entry.date,
				entry.blobs,
				match self.kind {
					Kind::Sealed => "blob(s)",
					Kind::Materialized => "file(s)",
				},
				human_bytes(entry.bytes)
			)?;
		}
		for dataset in &self.skipped {
			writeln!(
				f,
				"  {dataset:<12} skipped \u{2014} no head at that instant"
			)?;
		}
		if self.marks > 0 {
			writeln!(
				f,
				"  {:<12} {} blob(s) no head reaches",
				"marks", self.marks
			)?;
		}
		if self.datasets.is_empty() && self.skipped.is_empty() && self.marks == 0 {
			writeln!(f, "  (nothing to export)")?;
		}
		match self.kind {
			Kind::Sealed => {
				writeln!(
					f,
					"  wrote {} new blob(s), {}; {} were already there",
					self.blobs_written,
					human_bytes(self.bytes_written),
					self.blobs_present
				)?;
				writeln!(
					f,
					"  escrow object #0: {}",
					if self.escrow {
						"packed".to_string()
					} else if let Some(problem) = &self.escrow_problem {
						// Never "none — run `escrow seal`" here: that advice mints
						// a new kit and invalidates the card in the safe.
						format!(
							"one exists and can't be read ({problem}) \u{2014} this kit \
							 left without it. Fix that before trusting the kit."
						)
					} else {
						"none in this pool \u{2014} run `escrow seal` (see docs/talebox_recovery.md)"
							.to_string()
					}
				)?;
			},
			Kind::Materialized => {
				writeln!(
					f,
					"  wrote {} file(s), {}, plus {README_FILE}",
					self.blobs_written,
					human_bytes(self.bytes_written)
				)?;
			},
		}
		write!(f, "\n{CONSISTENCY_NOTE}")
	}
}

impl fmt::Display for VerifyReport {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(f, "{:?}", self.path)?;
		writeln!(
			f,
			"  format {}, {}, written {}",
			self.format, self.kind, self.created
		)?;
		if let Some(secs) = self.as_of_secs {
			writeln!(f, "  as of  {}", stamp(secs))?;
		}
		writeln!(f, "  node   {}", self.node)?;
		writeln!(
			f,
			"  blobs  {} checked, {}, {} corrupt, {} missing",
			self.blobs,
			human_bytes(self.bytes),
			self.corrupt.len(),
			self.missing.len()
		)?;
		for address in &self.corrupt {
			writeln!(f, "    corrupt {address}")?;
		}
		for address in &self.missing {
			writeln!(f, "    missing {address}")?;
		}
		if !self.extra.is_empty() {
			writeln!(
				f,
				"  extra  {} blob(s) on disk the index doesn't list",
				self.extra.len()
			)?;
		}
		for stray in &self.strays {
			writeln!(f, "  stray  '{stray}' in blobs/ is not an address")?;
		}
		writeln!(
			f,
			"  heads  {} read, {} not read",
			self.heads.len(),
			self.heads_unreadable.len()
		)?;
		for head in &self.heads {
			writeln!(
				f,
				"    {:<12} seq {:<4} {}  {}",
				head.dataset,
				head.seq,
				head.date,
				match &head.problem {
					None => "signature ok".to_string(),
					Some(problem) => format!("PROBLEM: {problem}"),
				}
			)?;
		}
		for problem in &self.heads_unreadable {
			writeln!(f, "    PROBLEM: {problem}")?;
		}
		for problem in &self.index_mismatch {
			writeln!(f, "    PROBLEM: {problem}")?;
		}
		for problem in &self.problems {
			writeln!(f, "    PROBLEM: {problem}")?;
		}
		match &self.escrow {
			Some(escrow) => {
				writeln!(
					f,
					"  escrow object #0, sealed {}, {}",
					escrow.created, escrow.kdf
				)?;
				writeln!(f, "         holds {}", escrow.names.join(", "))?;
			},
			None => writeln!(f, "  escrow no {ESCROW_FILE} here")?,
		}
		writeln!(
			f,
			"\n{}",
			if self.ok {
				"VERIFIED \u{2014} no keys were needed to say so."
			} else {
				"FAILED \u{2014} see the problems named above."
			}
		)?;
		writeln!(
			f,
			"\nWhat that proves: every blob re-hashes to its address, the index\n\
			 matches what is on disk, and every head in here that could be read\n\
			 verified \u{2014} an owner dataset against the node key above, a `release_*`\n\
			 channel against the node that carried it and the root-signed document\n\
			 inside.\n\
			 What it does not prove: that those keys are yours. The archive carries\n\
			 the public keys it was written with \u{2014} that is what makes this check\n\
			 work with no keys, and it is not a trust root. Compare them against\n\
			 the ones in your recovery kit."
		)?;
		write!(f, "\n{CONSISTENCY_NOTE}")
	}
}

impl fmt::Display for ImportReport {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(f, "imported {:?}", self.kit)?;
		writeln!(
			f,
			"  blobs  {} landed ({}), {} already held",
			self.blobs_added,
			human_bytes(self.bytes_added),
			self.blobs_present
		)?;
		writeln!(
			f,
			"  heads  {} accepted, {} already held, {} refused",
			self.heads_accepted.len(),
			self.heads_present,
			self.heads_refused.len()
		)?;
		for head in &self.heads_accepted {
			writeln!(
				f,
				"    + {:<12} seq {:<4} {}",
				head.dataset, head.seq, head.date
			)?;
		}
		for head in &self.heads_refused {
			writeln!(
				f,
				"    - {:<12} seq {:<4} {}",
				head.dataset, head.seq, head.reason
			)?;
		}
		write!(f, "\n{CONSISTENCY_NOTE}")
	}
}

impl fmt::Display for DrillReport {
	fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
		writeln!(f, "drill of {:?}", self.kit)?;
		writeln!(
			f,
			"  verify   ok \u{2014} {} blob(s), {}, {} head(s), node {}",
			self.verify.blobs,
			human_bytes(self.verify.bytes),
			self.verify.heads.len(),
			self.verify.node
		)?;
		writeln!(
			f,
			"  import   {} blob(s) landed, {} head(s) accepted",
			self.import.blobs_added,
			self.import.heads_accepted.len()
		)?;
		writeln!(f, "  restored into {:?}\n", self.files_at)?;
		writeln!(f, "This is what you would get back:\n")?;
		for entry in &self.datasets {
			writeln!(
				f,
				"  {:<12} head {}, sealed {}",
				entry.dataset, entry.seq, entry.date
			)?;
			writeln!(
				f,
				"  {:<12} {} file(s), {}",
				"",
				entry.files.len(),
				human_bytes(entry.bytes)
			)?;
			for name in entry.files.iter().take(self.sample) {
				writeln!(f, "  {:<12}   {name}", "")?;
			}
			if entry.files.len() > self.sample {
				writeln!(
					f,
					"  {:<12}   \u{2026} and {} more",
					"",
					entry.files.len() - self.sample
				)?;
			}
		}
		writeln!(
			f,
			"\n  total    {} file(s), {}",
			self.files,
			human_bytes(self.bytes)
		)?;
		writeln!(
			f,
			"\n  The rehearsal is a full plaintext copy of the estate. When you\n  \
			 are done recognizing it, delete {:?}.",
			self.into
		)?;
		writeln!(
			f,
			"\nA passing drill is this list looking like your life. Open two or\n\
			 three of those files. If you recognize them, the kit works; if the\n\
			 list is short or the names are strange, it does not, and today is a\n\
			 much better day to find that out."
		)?;
		writeln!(
			f,
			"\nNothing was deleted \u{2014} the rehearsal is still at {:?}.\nRemove it when you're done looking.",
			self.into
		)?;
		write!(f, "\n{CONSISTENCY_NOTE}")
	}
}
