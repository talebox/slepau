//! Tier 3's vector sidecar (`docs/lanli.md`, "Tier 3"): per model, a flat
//! f16 file, append-only, mmap'd for the cluster scan. **Never in the
//! savefile** — the offset map (`db::VecIndex`) rides the savefile, the
//! floats stay beside it on disk. Losing either is a rebuild at inference
//! cost, exactly lanli's pool profile.
//!
//! The f16 codec is hand-rolled (25 lines beats a dependency): embeddings
//! live in [-1, 1] where half precision loses nothing a cosine cares
//! about.

use std::{io::Write, path::PathBuf};

use memmap2::Mmap;

/// Tier 3's cache-key version — skip judgments (a lease refused as too
/// big) key under blake3(version ‖ max ‖ content hash), so raising the
/// byte cap or bumping this re-asks, and nothing else does.
pub const EMBED_VERSION: &str = "lanli-embed-v1";

/// One vector's worth of bytes.
pub fn row_bytes(dim: u32) -> usize { dim as usize * 2 }

/// IEEE 754 binary32 → binary16, round half up. Saturates to ±inf, keeps
/// NaN NaN.
pub fn f32_to_f16(x: f32) -> u16 {
	let bits = x.to_bits();
	let sign = ((bits >> 16) & 0x8000) as u16;
	let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
	let man = bits & 0x007f_ffff;
	if exp >= 31 {
		// Overflow, inf — or NaN, which must stay NaN
		return if (bits & 0x7fff_ffff) > 0x7f80_0000 {
			sign | 0x7e00
		} else {
			sign | 0x7c00
		};
	}
	if exp <= 0 {
		// Subnormal (or a clean zero)
		if exp < -10 {
			return sign;
		}
		let man = man | 0x0080_0000;
		let shift = (14 - exp) as u32;
		let half = (man >> shift) as u16;
		let round = ((man >> (shift - 1)) & 1) as u16;
		return sign | (half + round);
	}
	let half = ((exp as u32) << 10 | man >> 13) as u16;
	let round = ((man >> 12) & 1) as u16;
	// The carry from rounding walks into the exponent correctly — an IEEE
	// layout property, not luck
	sign | (half + round)
}

/// binary16 → binary32, exact.
pub fn f16_to_f32(h: u16) -> f32 {
	let sign = ((h & 0x8000) as u32) << 16;
	let exp = ((h >> 10) & 0x1f) as u32;
	let man = (h & 0x3ff) as u32;
	let bits = match (exp, man) {
		(0, 0) => sign,
		(0, mut m) => {
			// Subnormal: renormalize
			let mut e: u32 = 127 - 15 + 1;
			while m & 0x400 == 0 {
				m <<= 1;
				e -= 1;
			}
			sign | (e << 23) | ((m & 0x3ff) << 13)
		},
		(31, 0) => sign | 0x7f80_0000,
		(31, m) => sign | 0x7f80_0000 | (m << 13),
		(e, m) => sign | ((e + 127 - 15) << 23) | (m << 13),
	};
	f32::from_bits(bits)
}

/// A vector as sidecar bytes: f16, little-endian.
pub fn encode(vec: &[f32]) -> Vec<u8> {
	vec
		.iter()
		.flat_map(|x| f32_to_f16(*x).to_le_bytes())
		.collect()
}

pub fn decode(bytes: &[u8]) -> Vec<f32> {
	bytes
		.chunks_exact(2)
		.map(|b| f16_to_f32(u16::from_le_bytes([b[0], b[1]])))
		.collect()
}

/// The flat file, named beside the savefile: `<db_path>.vec.<model>`.
pub struct VectorFile {
	pub path: PathBuf,
}

impl VectorFile {
	pub fn beside(db_path: &str, model: &str) -> Self {
		let slug: String = model
			.chars()
			.map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
			.collect();
		Self {
			path: PathBuf::from(format!("{db_path}.vec.{slug}")),
		}
	}

	/// Appends one vector; answers the byte offset it landed at — the
	/// number that rides the savefile.
	pub fn append(&self, vec: &[f32]) -> std::io::Result<u64> {
		let mut f = std::fs::OpenOptions::new()
			.create(true)
			.append(true)
			.open(&self.path)?;
		let offset = f.metadata()?.len();
		f.write_all(&encode(vec))?;
		Ok(offset)
	}

	/// The whole file, mapped. `None` when it doesn't exist yet (or is
	/// empty — an empty mmap is an error on some platforms, and there is
	/// nothing to scan anyway).
	pub fn map(&self) -> Option<Mmap> {
		let f = std::fs::File::open(&self.path).ok()?;
		if f.metadata().ok()?.len() == 0 {
			return None;
		}
		unsafe { Mmap::map(&f) }.ok()
	}

	/// One row off the map. `None` past the end — a truncated sidecar
	/// reads as "no vector", never a panic.
	pub fn read(map: &Mmap, offset: u64, dim: u32) -> Option<Vec<f32>> {
		let start = offset as usize;
		map.get(start..start + row_bytes(dim)).map(decode)
	}
}

/// Cosine similarity; 0 for mismatched or degenerate inputs (a zero
/// vector is similar to nothing, including itself).
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
	if a.len() != b.len() || a.is_empty() {
		return 0.0;
	}
	let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
	for (x, y) in a.iter().zip(b) {
		dot += x * y;
		na += x * x;
		nb += y * y;
	}
	if na == 0.0 || nb == 0.0 {
		return 0.0;
	}
	dot / (na.sqrt() * nb.sqrt())
}

/// The skip-judgment's key: blake3(version ‖ max ‖ content hash). Content
/// never changes under its hash, so a "too big" skip has no TTL — only a
/// raised cap (or a version bump) makes it a new question.
pub fn skip_hash(b3: &str, max: u64) -> String {
	blake3::Hasher::new()
		.update(EMBED_VERSION.as_bytes())
		.update(b"\x00")
		.update(&max.to_le_bytes())
		.update(b"\x00")
		.update(b3.as_bytes())
		.finalize()
		.to_hex()
		.to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn f16_holds_what_a_cosine_needs() {
		for x in [0.0f32, 1.0, -1.0, 0.5, -0.25] {
			assert_eq!(f16_to_f32(f32_to_f16(x)), x, "{x} is exact in half");
		}
		// Embedding-range values roundtrip within half's precision
		for i in -100..=100i32 {
			let x = i as f32 / 100.0;
			let back = f16_to_f32(f32_to_f16(x));
			assert!((x - back).abs() < 1e-3, "{x} came back {back}");
		}
		assert_eq!(f16_to_f32(f32_to_f16(1e9)), f32::INFINITY, "saturates");
		assert!(f16_to_f32(f32_to_f16(f32::NAN)).is_nan(), "NaN stays NaN");
		// Tiny values land subnormal and come back close
		let tiny = 3.0e-5f32;
		assert!((f16_to_f32(f32_to_f16(tiny)) - tiny).abs() < 1e-6);
	}

	#[test]
	fn the_sidecar_roundtrips_through_append_and_mmap() {
		let dir = std::env::temp_dir().join(format!("lanli_vec_{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let db_path = dir.join("db.json").to_string_lossy().into_owned();
		let vf = VectorFile::beside(&db_path, "household-embed");
		std::fs::remove_file(&vf.path).ok();

		assert!(vf.map().is_none(), "no file, no map, no error");
		let a = vec![1.0f32, 0.0, 0.5];
		let b = vec![0.0f32, 1.0, -0.5];
		let off_a = vf.append(&a).unwrap();
		let off_b = vf.append(&b).unwrap();
		assert_eq!((off_a, off_b), (0, 6), "f16 rows are dim × 2 bytes");

		let map = vf.map().unwrap();
		assert_eq!(VectorFile::read(&map, off_a, 3).unwrap(), a);
		assert_eq!(VectorFile::read(&map, off_b, 3).unwrap(), b);
		assert_eq!(
			VectorFile::read(&map, off_b, 4),
			None,
			"past the end is no vector, not a panic"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn cosine_behaves() {
		let a = [1.0f32, 0.0];
		assert!((cosine(&a, &[1.0, 0.0]) - 1.0).abs() < 1e-6);
		assert!(cosine(&a, &[0.0, 1.0]).abs() < 1e-6);
		assert!((cosine(&a, &[-1.0, 0.0]) + 1.0).abs() < 1e-6);
		assert_eq!(cosine(&a, &[1.0]), 0.0, "mismatched dims are no match");
		assert_eq!(
			cosine(&[0.0, 0.0], &[0.0, 0.0]),
			0.0,
			"zero is like nothing"
		);
	}

	#[test]
	fn the_skip_key_moves_with_the_cap_and_the_content() {
		let b3 = "aa".repeat(32);
		assert_eq!(skip_hash(&b3, 1024), skip_hash(&b3, 1024));
		assert_ne!(
			skip_hash(&b3, 1024),
			skip_hash(&b3, 2048),
			"a raised cap is a new question"
		);
		assert_ne!(skip_hash(&b3, 1024), skip_hash(&"bb".repeat(32), 1024));
	}
}
