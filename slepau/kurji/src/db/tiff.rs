//! A TIFF directory walk for the probe: where a camera raw keeps its
//! picture.
//!
//! A DNG puts a small preview in IFD0 and the picture in a SubIFD; a CR2
//! puts a JPEG in IFD0 and the sensor's size in the EXIF directory; a
//! plain tiff puts the picture in IFD0 and, sometimes, a thumbnail in
//! IFD1. The `image` crate reads IFD0 and stops — right for the tiff, a
//! preview's size for the raws (a 47 MB DNG "measuring" 256 × 171). This
//! walks the directories those formats use and answers the main image's
//! size: the directory marked as the main image when one says so, else
//! the largest. A few small reads at offsets, never the file; a loop or
//! a hostile chain ends at a fixed count, not in a spin.

use std::{fs::File, os::unix::fs::FileExt, path::Path};

/// What the walk found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measured {
	pub width: u32,
	pub height: u32,
	/// The file says DNG (a `DNGVersion` tag in IFD0).
	pub dng: bool,
	/// The picture is not IFD0's: a decoder that reads IFD0 and stops would
	/// answer with a preview.
	pub preview_first: bool,
}

impl Measured {
	/// A raw for the external decoder: a DNG, or any tiff whose IFD0 is not
	/// the picture.
	pub fn raw(&self) -> bool { self.dng || self.preview_first }
}

const NEW_SUBFILE_TYPE: u16 = 0x00FE;
const IMAGE_WIDTH: u16 = 0x0100;
const IMAGE_LENGTH: u16 = 0x0101;
const SUB_IFDS: u16 = 0x014A;
const EXIF_IFD: u16 = 0x8769;
const PIXEL_X: u16 = 0xA002;
const PIXEL_Y: u16 = 0xA003;
const DNG_VERSION: u16 = 0xC612;
/// Directories read at most, chain and sub-directories together.
const MAX_IFDS: usize = 32;
/// Entries read per directory at most.
const MAX_ENTRIES: u16 = 512;
/// Sub-directories followed per `SubIFDs` tag at most.
const MAX_SUBS: usize = 8;

struct Reader {
	file: File,
	len: u64,
	le: bool,
}

impl Reader {
	fn bytes<const N: usize>(&self, at: u64) -> Option<[u8; N]> {
		if at.checked_add(N as u64)? > self.len {
			return None;
		}
		let mut b = [0u8; N];
		self.file.read_exact_at(&mut b, at).ok()?;
		Some(b)
	}
	fn u16_of(&self, b: [u8; 2]) -> u16 {
		if self.le {
			u16::from_le_bytes(b)
		} else {
			u16::from_be_bytes(b)
		}
	}
	fn u32_of(&self, b: [u8; 4]) -> u32 {
		if self.le {
			u32::from_le_bytes(b)
		} else {
			u32::from_be_bytes(b)
		}
	}
	fn u16(&self, at: u64) -> Option<u16> { self.bytes::<2>(at).map(|b| self.u16_of(b)) }
	fn u32(&self, at: u64) -> Option<u32> { self.bytes::<4>(at).map(|b| self.u32_of(b)) }
}

/// One directory entry: the tag, its value type, how many, and the four
/// value bytes — the value itself when it fits, else where it is.
struct Entry {
	tag: u16,
	kind: u16,
	count: u32,
	raw: [u8; 4],
}

/// Bytes per value, by TIFF type; 0 for a type the walk doesn't read.
fn size_of(kind: u16) -> u64 {
	match kind {
		1 | 2 | 6 | 7 => 1,
		3 | 8 => 2,
		4 | 9 | 11 | 13 => 4,
		5 | 10 | 12 | 16 | 17 | 18 => 8,
		_ => 0,
	}
}

impl Entry {
	fn inline(&self) -> bool { size_of(self.kind) * self.count as u64 <= 4 }

	/// The first value as a number — SHORT, LONG or IFD, inline or at its
	/// offset. Anything else is not a size or a pointer.
	fn first(&self, r: &Reader) -> Option<u32> {
		if self.count == 0 {
			return None;
		}
		let off = r.u32_of(self.raw) as u64;
		match self.kind {
			3 | 8 => Some(if self.inline() {
				r.u16_of([self.raw[0], self.raw[1]]) as u32
			} else {
				r.u16(off)? as u32
			}),
			4 | 9 | 13 => Some(if self.inline() {
				r.u32_of(self.raw)
			} else {
				r.u32(off)?
			}),
			_ => None,
		}
	}

	/// Every LONG/IFD value, up to `cap` — the SubIFDs list.
	fn longs(&self, r: &Reader, cap: usize) -> Vec<u32> {
		if !matches!(self.kind, 4 | 13) || self.count == 0 {
			return Vec::new();
		}
		if self.inline() {
			return vec![r.u32_of(self.raw)];
		}
		let off = r.u32_of(self.raw) as u64;
		(0..(self.count as usize).min(cap))
			.filter_map(|i| r.u32(off + 4 * i as u64))
			.collect()
	}
}

/// A directory: its entries and where the next one is (0 for none).
fn ifd(r: &Reader, at: u64) -> Option<(Vec<Entry>, u32)> {
	let n = r.u16(at)?.min(MAX_ENTRIES);
	let mut entries = Vec::with_capacity(n as usize);
	for i in 0..n as u64 {
		let e = at + 2 + 12 * i;
		entries.push(Entry {
			tag: r.u16(e)?,
			kind: r.u16(e + 2)?,
			count: r.u32(e + 4)?,
			raw: r.bytes::<4>(e + 8)?,
		});
	}
	let next = r.u32(at + 2 + 12 * n as u64).unwrap_or(0);
	Some((entries, next))
}

fn tag<'a>(entries: &'a [Entry], t: u16) -> Option<&'a Entry> {
	entries.iter().find(|e| e.tag == t)
}

/// A directory's picture size, when it has one.
fn dims(entries: &[Entry], r: &Reader) -> Option<(u32, u32)> {
	let w = tag(entries, IMAGE_WIDTH)?.first(r)?;
	let h = tag(entries, IMAGE_LENGTH)?.first(r)?;
	(w > 0 && h > 0).then_some((w, h))
}

/// One directory that carries a picture: its size, and what it says it
/// is (`NewSubfileType`: 0 the main image, 1 a reduced one) when it says.
#[derive(Clone, Copy)]
struct Candidate {
	w: u32,
	h: u32,
	subfile: Option<u32>,
}

impl Candidate {
	fn area(&self) -> u64 { self.w as u64 * self.h as u64 }
}

/// The main image's size, walking IFD0's chain, its SubIFDs and — when no
/// directory carries a size at all — the EXIF directory's pixel dimensions
/// (a CR2). `None` for anything that isn't a TIFF with a picture in it.
pub fn measure(path: &Path) -> Option<Measured> {
	let file = File::open(path).ok()?;
	let len = file.metadata().ok()?.len();
	let mut head = [0u8; 2];
	file.read_exact_at(&mut head, 0).ok()?;
	let le = match &head {
		b"II" => true,
		b"MM" => false,
		_ => return None,
	};
	let r = Reader { file, len, le };
	if r.u16(2)? != 42 {
		return None;
	}
	let mut visited: Vec<u64> = Vec::new();
	let mut candidates: Vec<Candidate> = Vec::new();
	let mut exif_dims: Option<(u32, u32)> = None;
	let mut ifd0_dims: Option<(u32, u32)> = None;
	let mut dng = false;
	let mut next = r.u32(4)? as u64;
	let mut first = true;
	while next != 0 && visited.len() < MAX_IFDS && !visited.contains(&next) {
		visited.push(next);
		let Some((entries, after)) = ifd(&r, next) else {
			break;
		};
		let here = dims(&entries, &r);
		if first {
			ifd0_dims = here;
			dng = tag(&entries, DNG_VERSION).is_some();
		}
		if let Some((w, h)) = here {
			candidates.push(Candidate {
				w,
				h,
				subfile: tag(&entries, NEW_SUBFILE_TYPE).and_then(|e| e.first(&r)),
			});
		}
		// The sub-directories, one level down: where a DNG keeps its picture
		if let Some(e) = tag(&entries, SUB_IFDS) {
			for off in e.longs(&r, MAX_SUBS) {
				let off = off as u64;
				if off == 0 || visited.len() >= MAX_IFDS || visited.contains(&off) {
					continue;
				}
				visited.push(off);
				let Some((sub, _)) = ifd(&r, off) else {
					continue;
				};
				if let Some((w, h)) = dims(&sub, &r) {
					candidates.push(Candidate {
						w,
						h,
						subfile: tag(&sub, NEW_SUBFILE_TYPE).and_then(|e| e.first(&r)),
					});
				}
			}
		}
		// The EXIF directory: the sensor's output size, a CR2's only word
		if exif_dims.is_none()
			&& let Some(off) = tag(&entries, EXIF_IFD).and_then(|e| e.first(&r))
			&& off != 0
			&& !visited.contains(&(off as u64))
			&& visited.len() < MAX_IFDS
		{
			visited.push(off as u64);
			if let Some((exif, _)) = ifd(&r, off as u64) {
				let w = tag(&exif, PIXEL_X).and_then(|e| e.first(&r));
				let h = tag(&exif, PIXEL_Y).and_then(|e| e.first(&r));
				if let (Some(w), Some(h)) = (w, h)
					&& w > 0
					&& h > 0
				{
					exif_dims = Some((w, h));
				}
			}
		}
		first = false;
		next = after as u64;
	}
	// The main image: a directory that says it is, the largest of those;
	// else the largest directory; else what EXIF says the sensor put out
	let largest = |c: &[Candidate]| c.iter().max_by_key(|c| c.area()).copied();
	let main: Vec<Candidate> = candidates
		.iter()
		.filter(|c| c.subfile == Some(0))
		.copied()
		.collect();
	let (width, height) = match largest(&main).or_else(|| largest(&candidates)) {
		Some(c) => (c.w, c.h),
		None => exif_dims?,
	};
	Some(Measured {
		width,
		height,
		dng,
		preview_first: ifd0_dims != Some((width, height)),
	})
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;

	/// One entry, the value inline when it fits (a SHORT in the first two
	/// bytes, a LONG in all four), else the offset it was given.
	pub(crate) fn entry(le: bool, tag: u16, kind: u16, count: u32, value: u32) -> Vec<u8> {
		let mut b = Vec::with_capacity(12);
		let (t, k, c) = if le {
			(tag.to_le_bytes(), kind.to_le_bytes(), count.to_le_bytes())
		} else {
			(tag.to_be_bytes(), kind.to_be_bytes(), count.to_be_bytes())
		};
		b.extend(t);
		b.extend(k);
		b.extend(c);
		match (kind, count) {
			(3, 1) if le => {
				b.extend((value as u16).to_le_bytes());
				b.extend([0, 0]);
			},
			(3, 1) => {
				b.extend((value as u16).to_be_bytes());
				b.extend([0, 0]);
			},
			(1, 4) => b.extend(value.to_le_bytes()), // four BYTEs, as given
			_ if le => b.extend(value.to_le_bytes()),
			_ => b.extend(value.to_be_bytes()),
		}
		b
	}

	/// A directory from its entries and the next-IFD pointer.
	pub(crate) fn ifd_bytes(le: bool, entries: &[Vec<u8>], next: u32) -> Vec<u8> {
		let n = entries.len() as u16;
		let mut b = if le {
			n.to_le_bytes().to_vec()
		} else {
			n.to_be_bytes().to_vec()
		};
		for e in entries {
			b.extend(e);
		}
		b.extend(if le {
			next.to_le_bytes()
		} else {
			next.to_be_bytes()
		});
		b
	}

	fn header(le: bool, ifd0: u32) -> Vec<u8> {
		let mut b = if le { b"II".to_vec() } else { b"MM".to_vec() };
		b.extend(if le {
			42u16.to_le_bytes()
		} else {
			42u16.to_be_bytes()
		});
		b.extend(if le {
			ifd0.to_le_bytes()
		} else {
			ifd0.to_be_bytes()
		});
		b
	}

	/// A DNG the way Adobe writes one: a 256 × 171 preview in IFD0 (reduced,
	/// `NewSubfileType` 1) with `DNGVersion`, and the picture in a SubIFD
	/// marked as the main image.
	pub(crate) fn dng_bytes() -> Vec<u8> {
		let le = true;
		// IFD0: 5 entries → 2 + 60 + 4 = 66 bytes, at 8; the SubIFD at 74
		let sub_at = 8 + 66;
		let ifd0 = ifd_bytes(
			le,
			&[
				entry(le, NEW_SUBFILE_TYPE, 4, 1, 1),
				entry(le, IMAGE_WIDTH, 4, 1, 256),
				entry(le, IMAGE_LENGTH, 4, 1, 171),
				entry(le, SUB_IFDS, 13, 1, sub_at),
				entry(le, DNG_VERSION, 1, 4, u32::from_le_bytes([1, 4, 0, 0])),
			],
			0,
		);
		let sub = ifd_bytes(
			le,
			&[
				entry(le, NEW_SUBFILE_TYPE, 4, 1, 0),
				entry(le, IMAGE_WIDTH, 4, 1, 5344),
				entry(le, IMAGE_LENGTH, 4, 1, 3516),
			],
			0,
		);
		let mut b = header(le, 8);
		b.extend(ifd0);
		assert_eq!(b.len(), sub_at as usize);
		b.extend(sub);
		b
	}

	/// A CR2 the way Canon writes one, as far as sizes go: IFD0 is a JPEG
	/// with no size tags and an EXIF pointer; the EXIF directory carries the
	/// sensor's output as pixel dimensions.
	pub(crate) fn cr2_bytes() -> Vec<u8> {
		let le = true;
		// Header, then Canon's mark at 8, IFD0 at 16 (1 entry → 18 bytes), EXIF at 34
		let exif_at = 16 + 18;
		let mut b = header(le, 16);
		b.extend(b"CR\x02\x00\0\0\0\0");
		b.extend(ifd_bytes(le, &[entry(le, EXIF_IFD, 4, 1, exif_at)], 0));
		assert_eq!(b.len(), exif_at as usize);
		b.extend(ifd_bytes(
			le,
			&[
				entry(le, PIXEL_X, 3, 1, 5184),
				entry(le, PIXEL_Y, 3, 1, 3456),
			],
			0,
		));
		b
	}

	/// A plain tiff: the picture in IFD0, a thumbnail chained as IFD1 — and
	/// an EXIF directory whose pixel dimensions lie (an export that kept
	/// the original's EXIF), which must not win.
	fn plain_bytes(le: bool) -> Vec<u8> {
		// IFD0: 4 entries → 54 bytes at 8; IFD1 at 62 (3 entries → 42); EXIF at 104
		let ifd1_at = 8 + 54;
		let exif_at = ifd1_at + 42;
		let mut b = header(le, 8);
		b.extend(ifd_bytes(
			le,
			&[
				entry(le, NEW_SUBFILE_TYPE, 4, 1, 0),
				entry(le, IMAGE_WIDTH, 3, 1, 640),
				entry(le, IMAGE_LENGTH, 3, 1, 480),
				entry(le, EXIF_IFD, 4, 1, exif_at),
			],
			ifd1_at,
		));
		assert_eq!(b.len(), ifd1_at as usize);
		b.extend(ifd_bytes(
			le,
			&[
				entry(le, NEW_SUBFILE_TYPE, 4, 1, 1),
				entry(le, IMAGE_WIDTH, 3, 1, 160),
				entry(le, IMAGE_LENGTH, 3, 1, 120),
			],
			0,
		));
		assert_eq!(b.len(), exif_at as usize);
		b.extend(ifd_bytes(
			le,
			&[
				entry(le, PIXEL_X, 3, 1, 6000),
				entry(le, PIXEL_Y, 3, 1, 4000),
			],
			0,
		));
		b
	}

	fn tmp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
		let dir =
			std::env::temp_dir().join(format!("media_tiff_{}_{name}", std::process::id()));
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join(name);
		std::fs::write(&path, bytes).unwrap();
		path
	}

	#[test]
	fn a_dng_is_measured_by_its_picture_not_its_preview() {
		let m = measure(&tmp("shot.dng", &dng_bytes())).unwrap();
		assert_eq!((m.width, m.height), (5344, 3516));
		assert!(m.dng && m.preview_first && m.raw());
	}

	#[test]
	fn a_cr2_is_measured_by_what_exif_says_the_sensor_put_out() {
		let m = measure(&tmp("shot.cr2", &cr2_bytes())).unwrap();
		assert_eq!((m.width, m.height), (5184, 3456));
		assert!(!m.dng && m.preview_first && m.raw());
	}

	#[test]
	fn a_plain_tiff_is_its_first_directory_whatever_else_it_carries() {
		for le in [true, false] {
			let m =
				measure(&tmp(if le { "le.tif" } else { "be.tif" }, &plain_bytes(le))).unwrap();
			assert_eq!((m.width, m.height), (640, 480), "le: {le}");
			assert!(!m.raw(), "a tiff with a thumbnail is still a tiff");
		}
	}

	#[test]
	fn what_is_not_a_tiff_or_has_no_picture_measures_as_nothing() {
		assert_eq!(measure(&tmp("x.png", b"\x89PNG\r\n\x1a\n")), None);
		assert_eq!(measure(&tmp("empty.tif", b"")), None);
		assert_eq!(
			measure(&tmp("magic.tif", b"II\x2b\x00\x08\x00\x00\x00")),
			None,
			"BigTIFF is not read"
		);
		// A chain that points at itself ends, and answers nothing
		let mut looped = header(true, 8);
		looped.extend(ifd_bytes(true, &[entry(true, EXIF_IFD, 4, 1, 8)], 8));
		assert_eq!(measure(&tmp("loop.tif", &looped)), None);
		// A size with no picture behind it is a size all the same — the
		// walk measures, the decoder decides
		let mut bare = header(true, 8);
		bare.extend(ifd_bytes(true, &[entry(true, IMAGE_WIDTH, 3, 1, 10)], 0));
		assert_eq!(
			measure(&tmp("half.tif", &bare)),
			None,
			"a width alone is not a size"
		);
	}
}
