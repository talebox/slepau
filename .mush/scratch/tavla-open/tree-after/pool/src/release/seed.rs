//! The seed — a node carries its release.
//!
//! A node handed out from a Run page runs on a computer with no pool, no
//! channel and no key, so its own page had nothing to read. A seed is the
//! fix: the release with its `node` rows removed, root-signed, its
//! non-node files appended — all of it riding the binary itself once a
//! build appends it. [`build`] assembles the container, [`append_to`] puts
//! it on a binary, and `build node --seed` / `release publish` call both;
//! `slepau/talebox` parses it back out of the running executable and
//! serves the family's release from its own bytes until a published head
//! arrives.
//!
//! ```text
//! [seed]
//!   magic   "TBS1"
//!   pub     [32]     the release root's public half
//!   sig     [64]     over `payload`
//!   len     u64      payload length, little-endian
//!   payload bytes    {"release": <SignedRelease>, "files": [
//!                      {"kind","target","name","offset","len"} … ]}
//!   files   bytes    concatenated; offsets from the seed's first byte
//! [trailer]           u64 seed_len, then "TBS1SEED" — the last 16 bytes
//! ```
//!
//! The document carries [`super::Provenance::Seed`], so `Channel::read`
//! refuses it as a channel head even though the root signature is genuine:
//! a seed's bytes are public (they ride in the dist binary), and a
//! believable head at the publish's own sequence would wedge the channel.
//!
//! Everything is little-endian. The trailer is what makes a seed findable
//! in any executable that has one ([`from_tail`]); a bare binary has none.
//! Building a seed seals its files into the pool through the same channel
//! [`super::Channel::publish`] uses — same sealing path, same addresses,
//! so a later publish dedups against the blobs — and writes **no head**:
//! the publish is what lands one.

use std::{
	fs,
	io::{Read, Seek, SeekFrom, Write},
	path::Path,
};

use serde::{Deserialize, Serialize};

use super::{
	Artifact, Channel, Kind, NewArtifact, Provenance, PublishOptions, RELEASE_FORMAT,
	Release, RootKey, SignedRelease, verify_bytes,
};
use crate::{Pool, PoolError, PoolResult, now_secs};

/// The seed's first four bytes, as the design of record spells them.
pub const MAGIC: &[u8; 4] = b"TBS1";

/// The trailer's last eight bytes. The eight before them are the seed's
/// length, little-endian.
pub const TRAILER_MAGIC: &[u8; 8] = b"TBS1SEED";

/// `u64 seed_len` + [`TRAILER_MAGIC`]: what every seeded binary ends with.
pub const TRAILER_LEN: usize = 16;

/// `magic` + `pub` + `sig` + the payload length.
const HEADER_LEN: usize = 4 + 32 + 64 + 8;

/// One carried file: the release's row for it and where its bytes lie.
#[derive(Clone, Debug)]
pub struct SeedFile {
	/// What the release says this file is — kind, target, name, address,
	/// digest and mode.
	pub artifact: Artifact,
	/// The file's first byte, counted from the seed's first byte.
	pub offset: u64,
	/// How long it is. Equal to `artifact.bytes`, checked at [`parse`].
	pub len: u64,
}

/// A parsed seed: the root-signed node-less release, the key that signed
/// it, and the files it carries.
#[derive(Debug)]
pub struct Seed {
	container: Vec<u8>,
	signed: SignedRelease,
	root: [u8; 32],
	files: Vec<SeedFile>,
}

/// The JSON the seed's `payload` is: the release document and the file
/// table that says where each of its artifacts lies.
#[derive(Serialize, Deserialize)]
struct Payload {
	release: SignedRelease,
	files: Vec<FileRow>,
}

/// One row of the file table, in the design of record's field order.
#[derive(Serialize, Deserialize)]
struct FileRow {
	kind: Kind,
	target: String,
	name: String,
	offset: u64,
	len: u64,
}

/// A seed cannot carry a node: the binary that would carry it cannot
/// contain its own final digest, and the build that is running answers for
/// itself. One sentence, read by [`build`] and by the command line so a
/// maintainer hears the same thing either way.
pub fn check_no_node(artifacts: &[NewArtifact]) -> PoolResult<()> {
	if let Some(new) = artifacts.iter().find(|new| new.kind == Kind::Node) {
		return Err(PoolError::Refused(format!(
			"A seed can't carry a node artifact ({}): a node binary can't contain its \
			 own final digest, and the build that is running answers for itself. The \
			 publish that follows is what names the node rows.",
			new.target
		)));
	}
	Ok(())
}

/// Signs the node-less release and assembles the seed, trailer and all.
///
/// The files are sealed into the real pool through their channel, exactly
/// as [`Channel::publish`] seals them ([`Pool::put_artifact`], so addresses
/// are deterministic and the publish that follows dedups against them), and
/// the document is the publish's own shape at [`Channel::next_seq`] — the
/// sequence the publish will take — minus the node rows. No head is
/// written.
pub fn build(
	pool: &Pool,
	key: &RootKey,
	channel: &str,
	version: &str,
	artifacts: &[NewArtifact],
	notes: &str,
) -> PoolResult<Vec<u8>> {
	check_no_node(artifacts)?;
	if version.trim().is_empty() {
		return Err(PoolError::Format("A release needs a --version".into()));
	}
	let channel = Channel::open(pool, key.public(), channel)?;
	let sealed = channel.seal_artifacts(artifacts)?;
	let signed = key.sign(Release {
		format: RELEASE_FORMAT,
		channel: channel.name().to_owned(),
		seq: channel.next_seq()?,
		version: version.to_owned(),
		pool_format: PublishOptions::default().pool_format,
		built_secs: now_secs(),
		artifacts: sealed.clone(),
		rollback: false,
		gate: None,
		notes: notes.to_owned(),
		// The one field that says this document is a build-carried seed and
		// not a channel head: signed, so it cannot be relabelled, and
		// [`super::SignedRelease::verify`] refuses it as a head.
		provenance: Provenance::Seed,
	});

	// Offsets ride the payload and the payload's length fixes them: write,
	// measure, rewrite until the two agree. In practice the digit count
	// settles on the first pass; the loop is what makes that not a bet.
	let mut offsets = vec![0u64; sealed.len()];
	let payload = loop {
		let bytes = serde_json::to_vec(&Payload {
			release: signed.clone(),
			files: rows(&sealed, &offsets),
		})
		.map_err(|e| PoolError::Format(format!("seed payload: {e}")))?;
		let mut at = (HEADER_LEN + bytes.len()) as u64;
		let next: Vec<u64> = sealed
			.iter()
			.map(|artifact| {
				let here = at;
				at += artifact.bytes;
				here
			})
			.collect();
		if next == offsets {
			break bytes;
		}
		offsets = next;
	};
	let sig = key.sign_bytes(&payload);

	let mut seed = Vec::with_capacity(
		HEADER_LEN
			+ payload.len()
			+ sealed.iter().map(|a| a.bytes as usize).sum::<usize>()
			+ TRAILER_LEN,
	);
	seed.extend_from_slice(MAGIC);
	seed.extend_from_slice(&key.public());
	seed.extend_from_slice(&sig);
	seed.extend_from_slice(&(payload.len() as u64).to_le_bytes());
	seed.extend_from_slice(&payload);
	for (new, artifact) in artifacts.iter().zip(&sealed) {
		let plain =
			fs::read(&new.path).map_err(|e| PoolError::Io(format!("{:?}: {e}", new.path)))?;
		if plain.len() as u64 != artifact.bytes
			|| blake3::hash(&plain).as_bytes() != &artifact.digest
		{
			return Err(PoolError::Refused(format!(
				"{:?} changed while the seed was being built \u{2014} build it again",
				new.path
			)));
		}
		seed.extend_from_slice(&plain);
	}
	let seed_len = seed.len() as u64;
	seed.extend_from_slice(&seed_len.to_le_bytes());
	seed.extend_from_slice(TRAILER_MAGIC);
	Ok(seed)
}

/// The file table for a set of offsets.
fn rows(artifacts: &[Artifact], offsets: &[u64]) -> Vec<FileRow> {
	artifacts
		.iter()
		.zip(offsets)
		.map(|(artifact, offset)| FileRow {
			kind: artifact.kind.clone(),
			target: artifact.target.clone(),
			name: artifact.name.clone(),
			offset: *offset,
			len: artifact.bytes,
		})
		.collect()
}

/// Parses a seed — the container and its trailer, as [`build`] hands it
/// over and [`from_tail`] cuts it out.
///
/// Structural and cheap, in that order: magic, trailer, lengths and bounds,
/// then the payload's root signature and the document's own — the files'
/// digests are [`Seed::verify_files`], which hashes. A seed from the future
/// says so before serde complains about a field it doesn't have.
pub fn parse(container: &[u8]) -> PoolResult<Seed> {
	let bad = |what: String| PoolError::Format(format!("seed: {what}"));
	if container.len() < HEADER_LEN + TRAILER_LEN {
		return Err(bad(format!(
			"{} bytes is too short to be a seed",
			container.len()
		)));
	}
	let body_len = container.len() - TRAILER_LEN;
	let (len_bytes, trailer) = container[body_len..].split_at(8);
	if trailer != TRAILER_MAGIC {
		return Err(bad("no TBS1SEED trailer".into()));
	}
	let claimed = u64::from_le_bytes(len_bytes.try_into().expect("split at 8"));
	if claimed != body_len as u64 {
		return Err(bad(format!(
			"the trailer says {claimed} bytes, but the seed before it is {body_len}"
		)));
	}
	let body = &container[..body_len];
	if &body[..4] != MAGIC.as_slice() {
		return Err(bad("not a TBS1 seed".into()));
	}
	let root: [u8; 32] = body[4..36].try_into().expect("HEADER_LEN");
	let sig: [u8; 64] = body[36..100].try_into().expect("HEADER_LEN");
	let payload_len = u64::from_le_bytes(body[100..108].try_into().expect("HEADER_LEN"));
	let payload_len = usize::try_from(payload_len)
		.map_err(|_| bad("the payload length doesn't fit this machine".into()))?;
	let payload_end = HEADER_LEN
		.checked_add(payload_len)
		.ok_or_else(|| bad("the payload length overflows".into()))?;
	if payload_end > body_len {
		return Err(bad(format!(
			"the payload says {payload_len} bytes, but only {} are left",
			body_len - HEADER_LEN
		)));
	}
	let payload = &body[HEADER_LEN..payload_end];

	// Say "from the future" before serde says "missing field": the same
	// peek `SignedRelease::from_json` does, one layer in.
	if let Ok(peek) = serde_json::from_slice::<super::FormatPeek>(payload)
		&& peek.release.format > RELEASE_FORMAT
	{
		return Err(PoolError::FromTheFuture {
			what: "release",
			found: peek.release.format,
			understood: RELEASE_FORMAT,
		});
	}
	let Payload {
		release: signed,
		files: rows,
	} = serde_json::from_slice(payload).map_err(|e| bad(format!("payload: {e}")))?;
	if !verify_bytes(&root, payload, &sig) {
		return Err(PoolError::Signature(
			"The seed's payload signature does not verify against the root it carries",
		));
	}
	signed.verify(&root)?;
	let release = &signed.release;

	// A node row is the one thing a seed exists to not carry. Two artifacts
	// on one (kind, target, name) would make [`Seed::find`] a coin toss —
	// but the same (kind, target) with different names is legitimate, and
	// the pacman repo is the case: `talebox.db` and `talebox.files` are
	// both `arch/x86_64`.
	for (i, artifact) in release.artifacts.iter().enumerate() {
		if artifact.kind == Kind::Node {
			return Err(bad(
				"the release carries a node row \u{2014} a seed is the release minus its \
				 nodes"
					.into(),
			));
		}
		if release.artifacts[..i].iter().any(|prev| {
			prev.kind == artifact.kind
				&& prev.target == artifact.target
				&& prev.name == artifact.name
		}) {
			return Err(bad(format!(
				"two artifacts both claim {}/{} named {}",
				artifact.kind, artifact.target, artifact.name
			)));
		}
	}

	let mut files = Vec::with_capacity(rows.len());
	for row in rows {
		// By name as well as kind and target: the repo's two files share the
		// latter, so `Release::pick` would hand the second row the first
		// file's bytes.
		let artifact = release
			.artifacts
			.iter()
			.find(|a| a.kind == row.kind && a.target == row.target && a.name == row.name)
			.ok_or_else(|| {
				bad(format!(
					"the file table carries {} ({}/{}), which the release doesn't",
					row.name, row.kind, row.target
				))
			})?;
		if row.len != artifact.bytes {
			return Err(bad(format!(
				"{} says {} bytes, but the release says {}",
				row.name, row.len, artifact.bytes
			)));
		}
		if files.iter().any(|f: &SeedFile| {
			f.artifact.kind == row.kind
				&& f.artifact.target == row.target
				&& f.artifact.name == row.name
		}) {
			return Err(bad(format!(
				"two rows both claim {}/{} named {}",
				row.kind, row.target, row.name
			)));
		}
		let end = row.offset.checked_add(row.len);
		if row.offset < payload_end as u64 || end.is_none_or(|end| end > body_len as u64) {
			return Err(bad(format!(
				"{} lies at {}..{}, outside the seed's {payload_end}..{body_len} files",
				row.name,
				row.offset,
				row.offset.saturating_add(row.len)
			)));
		}
		files.push(SeedFile {
			artifact: artifact.clone(),
			offset: row.offset,
			len: row.len,
		});
	}
	if files.len() != release.artifacts.len() {
		return Err(bad(format!(
			"the file table carries {} of the release's {} artifacts",
			files.len(),
			release.artifacts.len()
		)));
	}

	Ok(Seed {
		container: body.to_vec(),
		signed,
		root,
		files,
	})
}

impl Seed {
	/// The document this seed carries — the release minus its nodes.
	pub fn release(&self) -> &Release { &self.signed.release }

	pub fn signed(&self) -> &SignedRelease { &self.signed }

	/// The release root's public half, the key both signatures verify
	/// against.
	pub fn root(&self) -> [u8; 32] { self.root }

	pub fn files(&self) -> &[SeedFile] { &self.files }

	/// The carried file for one kind and target, if it is here. The *first*
	/// one — so a caller with the release's own [`Artifact`] in hand should
	/// use [`Seed::find`], which two `arch/x86_64` repo files need.
	pub fn file(&self, kind: &Kind, target: &str) -> Option<&SeedFile> {
		self
			.files
			.iter()
			.find(|f| &f.artifact.kind == kind && f.artifact.target == target)
	}

	/// The carried file for one artifact of the release this seed carries,
	/// matched by name as well: the household's repo has two `arch/x86_64`
	/// files, and only the name tells `talebox.db` from `talebox.files`.
	pub fn find(&self, artifact: &Artifact) -> Option<&SeedFile> {
		self.files.iter().find(|f| {
			f.artifact.kind == artifact.kind
				&& f.artifact.target == artifact.target
				&& f.artifact.name == artifact.name
		})
	}

	/// The household's pacman repo file for `/release/arch/{file}`, which
	/// is addressed by name and not by target.
	pub fn arch(&self, name: &str) -> Option<&SeedFile> {
		self
			.files
			.iter()
			.find(|f| f.artifact.kind == Kind::Arch && f.artifact.name == name)
	}

	/// A carried file's bytes. `offset` and `len` were bounds-checked at
	/// [`parse`].
	pub fn bytes_of(&self, file: &SeedFile) -> &[u8] {
		let start = file.offset as usize;
		let end = start + file.len as usize;
		&self.container[start..end]
	}

	/// `blake3`s every carried file against the digest the release names,
	/// which is the check [`parse`] deliberately does not pay for. A
	/// refusal names the file.
	pub fn verify_files(&self) -> PoolResult<()> {
		for file in &self.files {
			if blake3::hash(self.bytes_of(file)).as_bytes() != &file.artifact.digest {
				return Err(PoolError::Corrupt(format!(
					"{} ({}/{}) in the seed",
					file.artifact.name, file.artifact.kind, file.artifact.target
				)));
			}
		}
		Ok(())
	}
}

/// Reads the seed an executable carries, if it carries one.
///
/// The trailer is the last 16 bytes, so a bare binary simply answers
/// `Ok(None)` — that is what "no seed" looks like, not an error. A trailer
/// claiming more bytes than the file holds is a truncation and is refused.
pub fn from_tail(path: &Path) -> PoolResult<Option<Seed>> {
	let mut file =
		fs::File::open(path).map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
	let len = file
		.metadata()
		.map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?
		.len();
	if len < TRAILER_LEN as u64 {
		return Ok(None);
	}
	let mut tail = [0u8; TRAILER_LEN];
	file
		.seek(SeekFrom::End(-(TRAILER_LEN as i64)))
		.and_then(|_| file.read_exact(&mut tail))
		.map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
	if &tail[8..] != TRAILER_MAGIC.as_slice() {
		return Ok(None);
	}
	let seed_len = u64::from_le_bytes(tail[..8].try_into().expect("TRAILER_LEN"));
	let start = len
		.checked_sub(TRAILER_LEN as u64)
		.and_then(|before| before.checked_sub(seed_len))
		.ok_or_else(|| {
			PoolError::Format(format!(
				"{path:?} ends with a seed trailer claiming {seed_len} bytes, but the file \
				 is only {len} \u{2014} truncated"
			))
		})?;
	let mut seed = vec![
		0u8;
		usize::try_from(seed_len).map_err(|_| {
			PoolError::Format(format!(
				"{path:?} ends with a seed trailer claiming {seed_len} bytes, which this \
			 machine can't address"
			))
		})?
	];
	file
		.seek(SeekFrom::Start(start))
		.and_then(|_| file.read_exact(&mut seed))
		.map_err(|e| PoolError::Io(format!("{path:?}: {e}")))?;
	seed.extend_from_slice(&tail);
	Ok(Some(parse(&seed)?))
}

/// Appends a built seed — trailer and all — to the file it names. The
/// build step's half: plain file IO, so an ELF that had one appended is
/// still an ELF with bytes at the end.
///
/// **The lane hands this a copy, never the build.** `build node --seed`
/// (`scripts/build.nu`) and `release publish` (`scripts/release.nu`) copy
/// the bare binary to `<binary>.seeded` and append *there*, so the built
/// file is an input — byte-identical from one publish to the next, and a
/// second publish overwrites the sibling from it instead of growing
/// anything (`docs/talebox_release.md`, "The seed").
///
/// One seed per file, by construction: a file that already carries one is
/// truncated back to its bare self first, so even a hand that appends twice
/// leaves one seed and not two — the trailer is a claim about the bytes
/// behind it, and two claims in a row would read as one long seed.
pub fn append_to(binary: &Path, seed: &[u8]) -> PoolResult<()> {
	let mut file = fs::OpenOptions::new()
		.read(true)
		.write(true)
		.open(binary)
		.map_err(|e| PoolError::Io(format!("{binary:?}: {e}")))?;
	let len = file
		.metadata()
		.map_err(|e| PoolError::Io(format!("{binary:?}: {e}")))?
		.len();
	if len >= TRAILER_LEN as u64 {
		let mut tail = [0u8; TRAILER_LEN];
		file
			.seek(SeekFrom::End(-(TRAILER_LEN as i64)))
			.and_then(|_| file.read_exact(&mut tail))
			.map_err(|e| PoolError::Io(format!("{binary:?}: {e}")))?;
		if &tail[8..] == TRAILER_MAGIC.as_slice() {
			let old = u64::from_le_bytes(tail[..8].try_into().expect("TRAILER_LEN"));
			let bare = len
				.checked_sub(TRAILER_LEN as u64)
				.and_then(|before| before.checked_sub(old))
				.ok_or_else(|| {
					PoolError::Format(format!(
						"{binary:?} ends with a seed trailer claiming {old} bytes, more \
						 than the file holds \u{2014} truncated"
					))
				})?;
			file
				.set_len(bare)
				.map_err(|e| PoolError::Io(format!("{binary:?}: {e}")))?;
		}
	}
	file
		.seek(SeekFrom::End(0))
		.and_then(|_| file.write_all(seed))
		.and_then(|_| file.flush())
		.and_then(|_| file.sync_all())
		.map_err(|e| PoolError::Io(format!("{binary:?}: {e}")))?;
	Ok(())
}
