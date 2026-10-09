use std::{io, path::PathBuf};

use base64::Engine as _;
use common::proquint::Proquint;
use pool::seal::Address;
use serde::{Deserialize, Serialize};

use super::probe::Probe;

/// The most EXIF a record may retain (1 MiB). A JPEG's APP1 segment is
/// ≤64 KiB, so anything bigger is a whole-file container — TIFF, and every
/// camera raw wearing its magic (NEF/CR2/ARW/DNG) — which the exif reader
/// hands back whole. Retaining those pinned every ingested raw in RAM for
/// the life of the process; past the cap the record keeps `None` and the
/// probe/convert paths take a transient look ([`Exif::transient_from_path`]).
pub const EXIF_RETAIN_MAX: usize = 1 << 20;

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
pub struct Exif(String);
impl Exif {
	pub fn to_exif(&self) -> Option<exif::Exif> {
		let r = exif::Reader::new();
		r.read_raw(
			base64::engine::general_purpose::STANDARD_NO_PAD
				.decode(self.0.clone())
				.ok()?,
		)
		.ok()
	}
	/// The retained form — capped ([`EXIF_RETAIN_MAX`]): a whole-file
	/// container yields `None` here, so no record ever pins one in RAM.
	pub fn from_reader<R: io::BufRead + io::Seek>(value: &mut R) -> Option<Self> {
		let reader = exif::Reader::new();
		reader
			.read_from_container(value)
			.ok()
			.filter(|v| v.buf().len() <= EXIF_RETAIN_MAX)
			.map(|v| Self(base64::engine::general_purpose::STANDARD_NO_PAD.encode(v.buf())))
	}
	pub fn from_img(value: &Vec<u8>) -> Option<Self> {
		let mut b = std::io::BufReader::new(std::io::Cursor::new(value));
		Self::from_reader(&mut b)
	}
	pub fn from_path(value: &PathBuf) -> Option<Self> {
		let mut b = std::io::BufReader::new(std::fs::File::open(value).ok()?);
		Self::from_reader(&mut b)
	}
	/// The uncapped read, for a transient look at bytes whose record
	/// (rightly) retains no blob: parsed for its fields (taken date,
	/// orientation) and dropped with the task — never stored on a record.
	pub fn transient_from_path(value: &PathBuf) -> Option<Self> {
		let mut b = std::io::BufReader::new(std::fs::File::open(value).ok()?);
		let reader = exif::Reader::new();
		reader
			.read_from_container(&mut b)
			.map(|v| Self(base64::engine::general_purpose::STANDARD_NO_PAD.encode(v.buf())))
			.ok()
	}
}

/// Stable short hash (first 8 bytes of blake3) — the cache-filename
/// alphabet ([`super::version::VersionReference::filename_out`]) and the
/// legacy `FileMeta::hash` field, **not** the dedup key.
/// Unlike `std`'s DefaultHasher this is guaranteed stable across compiler versions.
pub fn digest_to_quint(digest: &blake3::Hash) -> Proquint<u64> {
	let mut bytes = [0u8; 8];
	bytes.copy_from_slice(&digest.as_bytes()[..8]);
	u64::from_le_bytes(bytes).into()
}
pub fn hash_stable(data: &[u8]) -> Proquint<u64> { digest_to_quint(&blake3::hash(data)) }

/// A full blake3 content hash — the blob store's address
/// ([`super::blobs::path`], `blobs/ab/cd/<hex>`), lowercase hex on the wire.
///
/// **This is the dedup key.** `DB::by_hash` is keyed by the whole 32 bytes
/// (widened from the 64-bit quint at M0b, `super::DB::by_hash`), which is
/// what `id_by_hash`/`get_by_hash` look up and what the ingest doors decide
/// possession against. It is also the one records carry, so the bytes can
/// be found, verified and (later) synced by content.
///
/// The short quint hash ([`digest_to_quint`]) kept only the *filename*
/// half of its old job: cache artifacts are named from it
/// ([`super::version::VersionReference::filename_out`]), and
/// `FileMeta::hash` still carries it per record, in lockstep via
/// [`BlobHash::quint`], so the legacy migration can tell a record that
/// disagrees with its own file.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct BlobHash([u8; 32]);

impl BlobHash {
	pub fn hex(&self) -> String { blake3::Hash::from(self.0).to_hex().to_string() }
	/// The first 8 bytes as a quint — the legacy short hash, derived from
	/// this one so the two can never disagree (see the type's own note).
	pub fn quint(&self) -> Proquint<u64> { digest_to_quint(&blake3::Hash::from(self.0)) }
}
impl From<blake3::Hash> for BlobHash {
	fn from(h: blake3::Hash) -> Self { Self(*h.as_bytes()) }
}
impl std::str::FromStr for BlobHash {
	type Err = blake3::HexError;
	fn from_str(s: &str) -> Result<Self, Self::Err> {
		blake3::Hash::from_hex(s).map(Into::into)
	}
}
impl Serialize for BlobHash {
	fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
		serializer.serialize_str(&self.hex())
	}
}
impl<'de> Deserialize<'de> for BlobHash {
	fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		let s = String::deserialize(deserializer)?;
		s.parse().map_err(serde::de::Error::custom)
	}
}

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct FileMeta {
	hash: Proquint<u64>,
	/// Full blake3 of the content — where the original lives in the blob
	/// store. `None` only on records from before the store existed; this
	/// build mints every record with it, and the one producer of the older
	/// shape left — a savefile imported on first boot — is healed as the
	/// import lands it (`db::spine`'s landing rehashes a flat original into
	/// the store and teaches the record its hash). A record the heal
	/// couldn't land still names its flat original (`Media::original_path`).
	#[serde(skip_serializing_if = "Option::is_none")]
	b3: Option<BlobHash>,
	/// The sealed original in the pool: the manifest address
	/// [`pool::Pool::seal_file`] answered when the bytes were ingested.
	/// Additive — records born before the bytes half load as `None`, and an
	/// ingest that couldn't reach the pool still lands its record.
	///
	/// b3 stays the identity and the dedup key; this is *where* the bytes
	/// are (`pool::Pool::restore_file_reader` reads them), and the address
	/// a [`pool::MarkSource`] answers with so GC and export keep them.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pool: Option<Box<Address>>,
	pub size: u64,
	/// Mime type.
	///
	/// **`Box<str>` and not `String`** (docs/ram.md, K4): the type is set
	/// once, at birth, and never grown — so the capacity word is dead
	/// weight, and dropping it pays for `pool`'s pointer. Same one
	/// allocation, 8 B less per record, same JSON on the wire.
	#[serde(rename = "type")]
	pub _type: Box<str>,

	/// Probed facts (dimensions, codecs, duration, ...), see `db::probe`.
	/// None on legacy media until the sweep or a conversion fills it in.
	///
	/// **Boxed** (docs/ram.md, K4): [`Probe`] is ~180 B of mostly-`None`
	/// options, and it used to sit inline in every record whether or not
	/// there was anything to say — an unprobed corpus paid for it too.
	/// `Option<Box<T>>` is 8 B when absent and serializes exactly as
	/// `Option<T>`, so no byte on disk moves.
	pub probe: Option<Box<Probe>>,

	#[serde(skip)]
	pub exif: Option<Box<Exif>>,
}

impl From<&Vec<u8>> for FileMeta {
	fn from(value: &Vec<u8>) -> Self {
		let _type = infer::get(value);
		let mime_type = _type.map(|v| v.mime_type()).unwrap_or_default();
		let extra = Exif::from_img(value).map(Box::new);
		let b3 = BlobHash::from(blake3::hash(value));

		Self {
			hash: b3.quint(),
			b3: Some(b3),
			size: value.len().try_into().unwrap(),
			_type: mime_type.into(),
			probe: None,
			exif: extra,
			pool: None,
		}
	}
}

impl FileMeta {
	pub fn hash(&self) -> Proquint<u64> { self.hash }
	pub fn b3(&self) -> Option<BlobHash> { self.b3 }
	/// The sealed original's manifest address in the pool, once an ingest
	/// sealed it. See the field.
	pub fn pool(&self) -> Option<Address> { self.pool.as_deref().copied() }
	/// Learns the pool address (the ingest's write, and the fold's replay).
	/// The newest statement wins, like every other per-field register here.
	pub fn set_pool(&mut self, address: Address) { self.pool = Some(Box::new(address)); }
	/// Learns the full hash (the migration's write); the legacy short hash
	/// follows from it, so the two can't disagree.
	pub fn set_b3(&mut self, b3: BlobHash) {
		self.hash = b3.quint();
		self.b3 = Some(b3);
	}

	pub fn from_path(path: &PathBuf) -> Self { Self::from_path_parts(path, None, None) }

	/// `b3`/`size` can be given when already known (e.g. computed while streaming an upload),
	/// otherwise the file is (streamingly) hashed and statted.
	pub fn from_path_parts(
		path: &PathBuf,
		b3: Option<BlobHash>,
		size: Option<u64>,
	) -> Self {
		let _type = infer::get_from_path(path).ok().flatten();
		let mime_type = _type.map(|v| v.mime_type()).unwrap_or_default();
		let extra = Exif::from_path(path).map(Box::new);
		let b3 = b3.or_else(|| super::blobs::hash_file(path).ok());

		Self {
			hash: b3.map(|b3| b3.quint()).unwrap_or_default(),
			b3,
			size: size
				.or_else(|| std::fs::metadata(path).map(|v| v.len()).ok())
				.unwrap_or_default(),
			_type: mime_type.into(),
			probe: None,
			exif: extra,
			pool: None,
		}
	}
}
