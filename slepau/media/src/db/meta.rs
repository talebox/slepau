use std::{io, path::PathBuf};

use base64::Engine as _;
use common::proquint::Proquint;
use serde::{Deserialize, Serialize};

use super::probe::Probe;
// type my_engine = base64::engine::general_purpose;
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
	pub fn from_reader<R: io::BufRead + io::Seek>(value: &mut R) -> Option<Self> {
		let reader = exif::Reader::new();
		reader
			.read_from_container(value)
			.map(|v| Self(base64::engine::general_purpose::STANDARD_NO_PAD.encode(v.buf())))
			.ok()
	}
	pub fn from_img(value: &Vec<u8>) -> Option<Self> {
		let mut b = std::io::BufReader::new(std::io::Cursor::new(value));
		Self::from_reader(&mut b)
	}
	pub fn from_path(value: &PathBuf) -> Option<Self> {
		let mut b = std::io::BufReader::new(std::fs::File::open(value).ok()?);
		Self::from_reader(&mut b)
	}
}

/// Stable content hash (first 8 bytes of blake3), used for dedup and cache filenames.
/// Unlike `std`'s DefaultHasher this is guaranteed stable across compiler versions.
pub fn digest_to_quint(digest: &blake3::Hash) -> Proquint<u64> {
	let mut bytes = [0u8; 8];
	bytes.copy_from_slice(&digest.as_bytes()[..8]);
	u64::from_le_bytes(bytes).into()
}
pub fn hash_stable(data: &[u8]) -> Proquint<u64> { digest_to_quint(&blake3::hash(data)) }
/// Streams the file through the hasher, no full-file buffering
fn hash_path(path: &PathBuf) -> Option<Proquint<u64>> {
	let mut file = std::fs::File::open(path).ok()?;
	let mut hasher = blake3::Hasher::new();
	std::io::copy(&mut file, &mut hasher).ok()?;
	Some(digest_to_quint(&hasher.finalize()))
}

#[derive(Default, Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct FileMeta {
	hash: Proquint<u64>,
	pub size: u64,
	/// Mime type
	#[serde(rename = "type")]
	pub _type: String,

	/// Probed facts (dimensions, codecs, duration, ...), see `db::probe`.
	/// None on legacy media until the sweep or a conversion fills it in.
	pub probe: Option<Probe>,

	#[serde(skip)]
	pub exif: Option<Exif>,
}

impl From<&Vec<u8>> for FileMeta {
	fn from(value: &Vec<u8>) -> Self {
		let _type = infer::get(value);
		let mime_type = _type.map(|v| v.mime_type()).unwrap_or_default();
		let extra = Exif::from_img(value);

		Self {
			hash: hash_stable(value),
			size: value.len().try_into().unwrap(),
			_type: mime_type.into(),
			probe: None,
			exif: extra,
		}
	}
}

impl FileMeta {
	pub fn hash(&self) -> Proquint<u64> { self.hash }

	pub fn from_path(path: &PathBuf) -> Self { Self::from_path_parts(path, None, None) }

	/// `hash`/`size` can be given when already known (e.g. computed while streaming an upload),
	/// otherwise the file is (streamingly) hashed and statted.
	pub fn from_path_parts(
		path: &PathBuf,
		hash: Option<Proquint<u64>>,
		size: Option<u64>,
	) -> Self {
		let _type = infer::get_from_path(path).ok().flatten();
		let mime_type = _type.map(|v| v.mime_type()).unwrap_or_default();
		let extra = Exif::from_path(path);

		Self {
			hash: hash.or_else(|| hash_path(path)).unwrap_or_default(),
			size: size
				.or_else(|| std::fs::metadata(path).map(|v| v.len()).ok())
				.unwrap_or_default(),
			_type: mime_type.into(),
			probe: None,
			exif: extra,
		}
	}
}
