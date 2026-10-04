//! The vector sidecar (`docs/smuni.md`; lanli's tier 3): per model, one
//! flat f16 file, append-only, mapped for a scan. The floats live here
//! and nowhere else — the caller keeps only the offset each vector landed
//! at, so a store that would choke on a million floats carries a million
//! `u64`s instead. Losing either half is a rebuild at inference cost,
//! never a loss — and that has to hold for *both* halves. An offset that
//! reaches past the end of the file it names is not a vector, so a
//! caller's queue asks the file and not just the map: a store restored
//! without its sidecar, or a row cut short mid-append, rebuilds on the
//! next sweep instead of standing forever as a vector nobody can read.
//!
//! The *folder* comes from the caller: the mmap is this crate's one
//! impurity, and it reads a file somebody else named. One model, one flat
//! file per model slug, inside that folder — so what a deletion costs is
//! a folder's name (a box fixes it as `<home>/cache/lanli`) and never
//! arithmetic over somebody's savefile path.
//!
//! Two doors onto that file, and the split is deliberate.
//! [`Sidecar`] is the writer: one open fd, one running offset, and a
//! `&mut` append that makes the single-writer rule the type's business
//! instead of a convention two files away. Everything that writes goes
//! through it. [`VectorFile`] is what is left once that is true — the
//! name rule ([`VectorFile::in_dir`]) and a read-only map
//! ([`VectorFile::map`]), because [`Sidecar::open`] **creates** the file
//! and a reader must never bring one into being: lanli opens this on
//! every read door it has.
//!
//! The f16 codec is hand-rolled (25 lines beats a dependency): embeddings
//! live in [-1, 1] where half precision loses nothing a cosine cares
//! about.
//!
//! The embedder's weight rows do not live there. They span [-52.46,
//! 50.28] — fifty times wider, and four fifths of the 7.5 million values
//! are outside [-1, 1] — and the claim survives it, because half
//! precision's error is relative, not absolute: f16 tops out at 65504, so
//! nothing overflows, and every row still comes back within half an ulp
//! of itself. The number under that is in
//! `smuni/model/potion-base-8M/MODEL.toml`: worst row cosine
//! 0.999999963, worst absolute error 1.6e-2 on a value near 50.

use std::{
	io::Write,
	path::{Path, PathBuf},
};

use memmap2::Mmap;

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

/// Sidecar bytes back as a vector. A trailing odd byte is dropped: a
/// half-written row is no float.
pub fn decode(bytes: &[u8]) -> Vec<f32> {
	bytes
		.as_chunks::<2>()
		.0
		.iter()
		.map(|b| f16_to_f32(u16::from_le_bytes([b[0], b[1]])))
		.collect()
}

/// [`decode`] into a buffer the caller already has; answers how many
/// floats it filled — as many as both sides hold, and a trailing odd
/// byte is still no float.
///
/// The allocation [`decode`] makes is nothing once, and everything in a
/// scan: a door scoring a corpus reads one row per record, and a
/// `Vec<f32>` per row is a kilobyte of malloc per candidate for a number
/// it throws away. One buffer, reused, costs none of that.
pub fn decode_into(bytes: &[u8], out: &mut [f32]) -> usize {
	let mut n = 0;
	for (slot, b) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
		*slot = f16_to_f32(u16::from_le_bytes([b[0], b[1]]));
		n += 1;
	}
	n
}

/// The flat file the floats live in, one per model — as a name and a
/// read-only map, which is the whole of it now that [`Sidecar`] owns
/// every write.
///
/// It stays for the one thing the handle cannot do: **open nothing**.
/// [`Sidecar::open`] creates the file, and lanli reads vectors on doors
/// a person merely visits — a search, a resolve, a folder's colours — so
/// a read that left a sidecar behind in whatever directory it was called
/// from would be a file the box never asked for.
pub struct VectorFile {
	/// Where it sits. The caller named it; nothing here invents a path.
	pub path: PathBuf,
}

impl VectorFile {
	/// The sidecar for one model inside the folder a caller named:
	/// `<dir>/<model>.vec`, the model slugged so any identity string is a
	/// legal filename. Two models never share a file, so swapping one
	/// leaves the old vectors on disk, simply unread.
	///
	/// A **folder** and not a savefile the name is glued to. The floats are
	/// derived bytes — a rebuild at inference cost — so where they sit is a
	/// cache's business (the caller picks it), and a name built out of
	/// another file's path was a second place for a box's layout to be
	/// written down.
	pub fn in_dir(dir: &Path, model: &str) -> Self {
		let slug: String = model
			.chars()
			.map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
			.collect();
		Self {
			path: dir.join(format!("{slug}.vec")),
		}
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
}

/// The sidecar as a handle: one open file, one running offset, one
/// writer.
///
/// **`&mut self` on [`append`](Sidecar::append) is the single-writer
/// rule**, and it is a rule with teeth because the alternative fails
/// silently. The free-function appender this replaced took its offset
/// from `metadata().len()`, which is only the row's address while
/// exactly one appender exists — and nothing in that signature said so.
/// Let two of them run: both read length X, `O_APPEND` lands their rows at X and
/// X + row, and both answer X. One record now addresses the other's
/// vector — *in bounds*, so a caller's reach check sees a row that is
/// there and never re-embeds it, and the wrong floats simply stand,
/// forever, scoring against everything. A `&mut` borrow makes that
/// unrepresentable inside a process, which is where the borrow checker
/// can help and a comment two files away cannot.
///
/// Two *processes* over one box's cache folder are still two appenders,
/// and nothing here locks the file (a lock is a dependency this crate
/// refuses — `docs/smuni.md`). One lanli per savefile is the assumption
/// every consumer already makes; this is where it is written down.
///
/// It also stops re-opening the file. The old appender opened and
/// stat'd per call — four syscalls a vector, over a million of them on a
/// first pass across a corpus. This one stats once, at
/// [`Sidecar::open`], and adds the row it just wrote.
pub struct Sidecar {
	/// Where it sits. The caller named it; nothing here invents a path.
	path: PathBuf,
	/// Open for append and read from [`Sidecar::open`] until the drop.
	file: std::fs::File,
	/// What was there at open, plus every byte written through this
	/// handle since — the running offset that replaces the stat.
	reach: u64,
	/// The file as it stood when the map was taken. A mapping never
	/// grows with its file, so this covers a prefix and the rest is read
	/// through a fresh one ([`Sidecar::get_into`]). `None` for an empty
	/// file: an empty mmap is an error on some platforms, and there is
	/// nothing to read anyway.
	map: Option<Mmap>,
	/// Set when a write failed *and* the file's real end could not be
	/// re-read. The handle no longer knows where the next row would land,
	/// and guessing is how a record comes to address somebody else's
	/// vector — so it stops appending instead. A caller reopens.
	lost: bool,
}

impl Sidecar {
	/// Opens the sidecar for one model in a caller's folder, **making the
	/// folder and the file if they aren't there**. The name is
	/// [`VectorFile::in_dir`]'s — one rule, one file, whichever door you
	/// came through — and the creating is why a read-only caller uses
	/// [`VectorFile::map`] instead.
	///
	/// An absent sidecar and an empty one say the same thing — no
	/// vectors, reach 0, every offset past the end — and neither is an
	/// error. Losing the floats is a rebuild at inference cost, never a
	/// loss, and that starts with opening cleanly on nothing.
	///
	/// Single writer, single process: see the type's own note.
	pub fn open(dir: &Path, model: &str) -> std::io::Result<Self> {
		// The writer makes the folder: `home::cache` only ever answers.
		std::fs::create_dir_all(dir)?;
		let path = VectorFile::in_dir(dir, model).path;
		let file = std::fs::OpenOptions::new()
			.create(true)
			.read(true)
			.append(true)
			.open(&path)?;
		let reach = file.metadata()?.len();
		let map = Self::map_now(&file, reach);
		Ok(Self {
			path,
			file,
			reach,
			map,
			lost: false,
		})
	}

	/// The file as it stands right now, mapped. `None` when it is empty,
	/// or when the map is refused — a caller that can't map still reads
	/// nothing rather than a wrong row.
	fn map_now(file: &std::fs::File, len: u64) -> Option<Mmap> {
		if len == 0 {
			return None;
		}
		unsafe { Mmap::map(file) }.ok()
	}

	/// Where it sits.
	pub fn path(&self) -> &Path { &self.path }

	/// How far the floats reach: every byte this handle knows is in the
	/// file. An offset whose row ends past it is not a vector — the
	/// question a caller's queue asks before it believes an offset map,
	/// which is the other half of the pair and the half that gets backed
	/// up. A savefile restored beside a sidecar nobody copied, or a row
	/// cut short by a crash, re-embeds on the next pass.
	///
	/// Written, not necessarily durable — that is [`Sidecar::sync`]'s
	/// business.
	pub fn reach(&self) -> u64 { self.reach }

	/// Appends one vector; answers the byte offset it landed at — the one
	/// number the caller keeps.
	///
	/// `&mut self` is the single-writer rule; the type's own note says
	/// what it buys and what silently breaks without it.
	///
	/// The offset is real the moment this answers and *durable* only
	/// after [`Sidecar::sync`]. A caller writing it into a store writes
	/// the store second — always.
	pub fn append(&mut self, vec: &[f32]) -> std::io::Result<u64> {
		if self.lost {
			return Err(std::io::Error::other(
				"the sidecar's end is unknown after a failed write — reopen it",
			));
		}
		let bytes = encode(vec);
		if let Err(err) = self.file.write_all(&bytes) {
			// A write that failed part-way left the file longer than the
			// running offset says, and the next append would then hand out
			// an address inside that torn row. Ask the file where it
			// actually ends; if even that refuses, stop handing out offsets.
			match self.file.metadata() {
				Ok(m) => self.reach = m.len(),
				Err(_) => self.lost = true,
			}
			return Err(err);
		}
		let offset = self.reach;
		self.reach += bytes.len() as u64;
		Ok(offset)
	}

	/// One row into a caller's own buffer: `out.len()` floats straight
	/// off the f16 bytes, no allocation per row. `false` past the end — a
	/// truncated sidecar reads as "no vector", never a panic. A reader
	/// working off [`VectorFile::map`] gets the same answer out of
	/// [`decode_into`], which is the only other way these bytes are read.
	///
	/// Reads go through the map taken at [`Sidecar::open`] (re-taken by
	/// [`Sidecar::sync`]); a mapping never grows with its file, so a row
	/// appended since then is read through a fresh one. The stale map is
	/// never *wrong* about what it covers — this file only ever appends,
	/// so bytes under it never move — it is only ever short.
	pub fn get_into(&self, offset: u64, out: &mut [f32]) -> bool {
		let row = out.len() * 2;
		if offset.saturating_add(row as u64) > self.reach {
			return false;
		}
		let Ok(start) = usize::try_from(offset) else {
			return false;
		};
		let Some(end) = start.checked_add(row) else {
			return false;
		};
		if let Some(bytes) = self.map.as_ref().and_then(|m| m.get(start..end)) {
			decode_into(bytes, out);
			return true;
		}
		// Appended since the map was taken, so a fresh one sees it — and
		// where the file is shorter than the running offset believes, the
		// fresh map is short too and the row is honestly not there.
		let Some(map) = Self::map_now(&self.file, self.reach) else {
			return false;
		};
		match map.get(start..end) {
			Some(bytes) => {
				decode_into(bytes, out);
				true
			},
			None => false,
		}
	}

	/// fsyncs the floats, and re-takes the map so rows written since the
	/// last one read off it again.
	///
	/// **A store that names these offsets is written after this call,
	/// never before.** The other order loses vectors silently: an offset
	/// map that reaches the disk ahead of its floats names rows whose
	/// pages a `data=writeback` filesystem may persist as zeros after a
	/// power cut — and a zero row is a *valid* vector here ("nothing to
	/// say"), so nothing downstream can tell it from a text that had
	/// nothing to say. [`Sidecar::reach`] catches a file cut *short*; it
	/// cannot catch a long one full of holes.
	pub fn sync(&mut self) -> std::io::Result<()> {
		self.file.sync_all()?;
		if let Some(map) = Self::map_now(&self.file, self.reach) {
			self.map = Some(map);
		}
		Ok(())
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

/// Scale to unit length in place; answers whether it did. `false` — and
/// untouched — for an empty or zero vector, which has no direction and
/// is similar to nothing ([`cosine`]'s own rule).
///
/// Cosine of raw vectors is dot of unit ones, so a caller comparing
/// many pairs normalizes each vector once and pays [`dot`] per pair
/// instead of recomputing two norms it already knew.
pub fn normalize(v: &mut [f32]) -> bool {
	let n2: f32 = v.iter().map(|x| x * x).sum();
	if n2 == 0.0 {
		return false;
	}
	let inv = 1.0 / n2.sqrt();
	for x in v {
		*x *= inv;
	}
	true
}

/// Dot product, wearing [`cosine`]'s refusals: 0 for mismatched or
/// empty inputs. Eight running sums over `as_chunks`, so LLVM may
/// vectorize — float addition doesn't reassociate on its own.
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
	if a.len() != b.len() || a.is_empty() {
		return 0.0;
	}
	let (ca, ra) = a.as_chunks::<8>();
	let (cb, rb) = b.as_chunks::<8>();
	let mut acc = [0.0f32; 8];
	for (xs, ys) in ca.iter().zip(cb) {
		for ((slot, x), y) in acc.iter_mut().zip(xs).zip(ys) {
			*slot += x * y;
		}
	}
	let tail: f32 = ra.iter().zip(rb).map(|(x, y)| x * y).sum();
	acc.iter().sum::<f32>() + tail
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

	/// The read-only door, and the property it exists for: a caller that
	/// only ever reads must leave no file behind. lanli opens this on
	/// every door a person merely visits.
	#[test]
	fn mapping_a_sidecar_that_is_not_there_creates_nothing() {
		let dir = std::env::temp_dir().join(format!("smuni_vec_{}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let vf = VectorFile::in_dir(&dir, "household-embed");
		std::fs::remove_file(&vf.path).ok();

		assert!(vf.map().is_none(), "no file, no map, no error");
		assert!(!vf.path.exists(), "…and no file where there was none");

		// The name rule: any identity string is a legal filename, and two
		// models never share a file
		assert!(
			vf.path.file_name() == Some("household_embed.vec".as_ref()),
			"{:?}",
			vf.path
		);
		assert_ne!(
			VectorFile::in_dir(&dir, "potion-base-8M-f16").path,
			vf.path,
			"two models, two files"
		);

		// An empty file reads the same way as an absent one — nothing to
		// scan is honestly nothing, never an error
		std::fs::write(&vf.path, []).unwrap();
		assert!(vf.map().is_none(), "an empty file has no rows either");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// One test's own directory under the system temp, so the suite still
	/// runs in parallel. The caller takes it away again.
	fn a_dir(name: &str) -> PathBuf {
		let dir =
			std::env::temp_dir().join(format!("smuni_sidecar_{}_{name}", std::process::id()));
		std::fs::remove_dir_all(&dir).ok();
		std::fs::create_dir_all(&dir).unwrap();
		dir
	}

	#[test]
	fn what_goes_into_a_sidecar_comes_back_out() {
		let dir = a_dir("roundtrip");
		let mut s = Sidecar::open(&dir, "potion-base-8M-f16").unwrap();
		let vecs = [[1.0f32, 0.0, 0.5], [-0.25, 0.75, 1.0], [0.1, -0.1, 0.0]];
		let offsets: Vec<u64> = vecs.iter().map(|v| s.append(v).unwrap()).collect();
		// Before any sync: the map was taken on an empty file, so these
		// come through the fresh-map path
		let mut out = vec![0f32; 3];
		for (v, off) in vecs.iter().zip(&offsets) {
			assert!(s.get_into(*off, &mut out), "the row at {off} is there");
			assert_eq!(out, decode(&encode(v)), "…and it is the row we wrote");
		}
		// And again off the map that sync takes
		s.sync().unwrap();
		for (v, off) in vecs.iter().zip(&offsets) {
			assert!(s.get_into(*off, &mut out));
			assert_eq!(out, decode(&encode(v)), "the map answers the same");
		}
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_sidecars_offsets_are_the_rows_before_them() {
		let dir = a_dir("offsets");
		let mut s = Sidecar::open(&dir, "potion-base-8M-f16").unwrap();
		assert_eq!(s.reach(), 0, "a sidecar with nothing in it reaches nothing");
		let row = row_bytes(4) as u64;
		for i in 0..3u64 {
			let landed = s.append(&[i as f32; 4]).unwrap();
			assert_eq!(landed, i * row, "one row after the last");
			assert_eq!(s.reach(), (i + 1) * row, "…and reach follows it");
		}
		assert_eq!(
			s.reach(),
			std::fs::metadata(s.path()).unwrap().len(),
			"the running offset is what the file actually holds"
		);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_row_cut_short_is_no_vector() {
		let dir = a_dir("truncated");
		let model = "potion-base-8M-f16";
		let mut s = Sidecar::open(&dir, model).unwrap();
		let row = row_bytes(4) as u64;
		s.append(&[1.0f32; 4]).unwrap();
		s.append(&[-1.0f32; 4]).unwrap();
		let cut = s.append(&[0.5f32; 4]).unwrap();
		s.sync().unwrap();
		let path = s.path().to_path_buf();
		drop(s);
		// What a crash mid-append leaves behind: three bytes of a row
		std::fs::OpenOptions::new()
			.write(true)
			.open(&path)
			.unwrap()
			.set_len(2 * row + 3)
			.unwrap();

		let s = Sidecar::open(&dir, model).unwrap();
		assert_eq!(s.reach(), 2 * row + 3, "reach is where the floats stop");
		let mut out = vec![0f32; 4];
		assert!(!s.get_into(cut, &mut out), "half a row is no vector");
		assert!(!s.get_into(u64::MAX - 2, &mut out), "…nor is a wild offset");
		assert!(s.get_into(0, &mut out), "the rows before it still read");
		assert_eq!(out, vec![1.0f32; 4]);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_reopened_sidecar_appends_after_what_is_there() {
		let dir = a_dir("reopen");
		let model = "potion-base-8M-f16";
		let row = row_bytes(3) as u64;
		// Seeded straight into the file: what a previous run left behind,
		// with no handle of ours open on it
		let first = vec![1.0f32, 0.5, 0.0];
		let vf = VectorFile::in_dir(&dir, model);
		std::fs::write(&vf.path, encode(&first)).unwrap();

		let mut s = Sidecar::open(&dir, model).unwrap();
		assert_eq!(s.reach(), row, "it starts from what the file already holds");
		let second = vec![0.0f32, -0.5, 1.0];
		let landed = s.append(&second).unwrap();
		assert_eq!(landed, row, "the next row lands after what was there");
		let mut out = vec![0f32; 3];
		assert!(s.get_into(0, &mut out), "the older row is still readable");
		assert_eq!(out, decode(&encode(&first)));
		s.sync().unwrap();
		drop(s);

		let mut s = Sidecar::open(&dir, model).unwrap();
		assert_eq!(s.append(&second).unwrap(), 2 * row, "and again, and again");
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_zero_vector_is_a_vector() {
		// "Nothing to say" is an answer, not a failure: it takes a row like
		// any other and reads back as what it is
		let dir = a_dir("zero");
		let mut s = Sidecar::open(&dir, "potion-base-8M-f16").unwrap();
		let off = s.append(&[0f32; 6]).unwrap();
		assert_eq!((off, s.reach()), (0, row_bytes(6) as u64));
		let mut out = vec![9f32; 6];
		assert!(s.get_into(off, &mut out), "the zero row is there");
		assert_eq!(out, vec![0f32; 6], "…and it is zeros, not an error");
		std::fs::remove_dir_all(&dir).ok();
	}

	/// The writing door and the reading door are one file — the exact
	/// path a reader takes: `in_dir` for the name, `map` for the bytes,
	/// `decode_into` for the floats.
	#[test]
	fn the_sidecar_and_the_vector_file_read_one_file() {
		let dir = a_dir("agree");
		let model = "household-embed";
		let mut s = Sidecar::open(&dir, model).unwrap();
		let (a, b) = (vec![1.0f32, 0.0, 0.5], vec![0.0f32, 1.0, -0.5]);
		let (off_a, off_b) = (s.append(&a).unwrap(), s.append(&b).unwrap());
		s.sync().unwrap();

		let vf = VectorFile::in_dir(&dir, model);
		assert_eq!(s.path(), vf.path, "one model, one name, one file");
		let map = vf.map().expect("synced floats are there to map");
		let row = |off: u64| {
			let mut out = vec![0f32; 3];
			let start = off as usize;
			let filled = decode_into(&map[start..start + row_bytes(3)], &mut out);
			assert_eq!(filled, 3);
			out
		};
		assert_eq!(row(off_a), a);
		assert_eq!(row(off_b), b);
		std::fs::remove_dir_all(&dir).ok();
	}

	#[test]
	fn a_sidecar_is_at_home_behind_a_lock() {
		// A handle kept beside the store and read from a door crosses
		// threads; nothing inside it may quietly become a `RefCell`
		fn both<T: Send + Sync>() {}
		both::<Sidecar>();
	}

	#[test]
	fn decode_into_fills_what_both_sides_hold() {
		let bytes = encode(&[1.0f32, -0.5, 0.25]);
		let mut out = vec![0f32; 3];
		assert_eq!(decode_into(&bytes, &mut out), 3);
		assert_eq!(out, decode(&bytes), "the same floats, without the Vec");
		let mut short = vec![0f32; 2];
		assert_eq!(decode_into(&bytes, &mut short), 2, "as many as fit");
		assert_eq!(short, decode(&bytes)[..2].to_vec());
		let mut long = vec![7f32; 5];
		let n = decode_into(&bytes, &mut long);
		assert_eq!(n, 3, "…and no more floats than there are");
		assert_eq!(long[3..].to_vec(), vec![7f32; 2], "the rest is left alone");
		assert_eq!(
			decode_into(&bytes[..5], &mut out),
			2,
			"a trailing odd byte is no float here either"
		);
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
	fn dot_over_unit_vectors_is_the_cosine() {
		// Long enough for two full chunks and a remainder
		let long_a: Vec<f32> = (0..19).map(|i| (i as f32 * 0.37).sin()).collect();
		let long_b: Vec<f32> = (0..19).map(|i| (i as f32 * 0.53).cos()).collect();
		let pairs: [(Vec<f32>, Vec<f32>); 4] = [
			(vec![1.0, 0.02, 0.0], vec![0.99, 0.05, 0.01]),
			(vec![1.0, 0.0, 0.0], vec![0.6, 0.8, 0.0]),
			(vec![0.3, -0.7], vec![-0.3, 0.7]),
			(long_a, long_b),
		];
		for (a, b) in &pairs {
			let want = cosine(a, b);
			let (mut ua, mut ub) = (a.clone(), b.clone());
			assert!(normalize(&mut ua) && normalize(&mut ub));
			let got = dot(&ua, &ub);
			assert!((got - want).abs() < 1e-5, "dot {got} vs cosine {want}");
		}
		// A zero vector has no direction: it refuses to normalize instead
		// of folding with everything — and nothing here NaNs
		let mut zero = vec![0.0f32; 4];
		assert!(!normalize(&mut zero), "zero has no unit");
		assert_eq!(zero, vec![0.0f32; 4], "…and stays untouched");
		assert_eq!(dot(&zero, &zero), 0.0, "zero folds with nothing");
		assert_eq!(
			dot(&[1.0, 0.0], &[1.0]),
			0.0,
			"mismatched dims are no match"
		);
		assert_eq!(dot(&[], &[]), 0.0, "empty is nothing");
	}
}
