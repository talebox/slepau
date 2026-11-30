use std::{
	collections::HashMap,
	path::{Path, PathBuf},
	sync::OnceLock,
	time::Duration,
};

use common::{
	socket::ResourceSender,
	utils::{LockRecover, LockedAtomic},
};
use log::info;
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, watch};

use super::{
	DB, Media, MediaId, extract,
	meta::{Exif, FileMeta},
	spine::K_SNIFF,
	tool,
};

/// What family a source file belongs to: determines which extractor handles
/// it and which version constraints are meaningful for it.
#[derive(Default, Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SourceKind {
	Raster,
	/// A raster the in-process decoder can't open: camera raw, heic/avif.
	/// Same constraints as `Raster`, different reader.
	Raw,
	Vector,
	Video,
	Audio,
	Document,
	#[default]
	Unknown,
}
impl SourceKind {
	/// Kind from the mime type alone, no file sniffing. Pure — the planner
	/// uses this as a fallback when no probe is available.
	pub fn from_mime(mime: &str) -> Self {
		if mime == "application/pdf" {
			return Self::Document;
		}
		if mime == "image/svg+xml" {
			return Self::Vector;
		}
		if extract::is_heif(mime) || mime == "image/x-canon-cr2" {
			return Self::Raw;
		}
		match mime.split('/').next() {
			Some("image") => Self::Raster,
			Some("video") => Self::Video,
			Some("audio") => Self::Audio,
			_ => Self::Unknown,
		}
	}
	/// The prober's own word for this kind — what
	/// [`smuni::rules::kind_of_parts`] reads as its first, most
	/// authoritative leg. `None` for `Unknown`: a probe that came back
	/// blank has nothing to say, and the mime and the name get their turn.
	pub fn probe_word(self) -> Option<&'static str> {
		Some(match self {
			Self::Raster => "raster",
			Self::Raw => "raw",
			Self::Vector => "vector",
			Self::Video => "video",
			Self::Audio => "audio",
			Self::Document => "document",
			Self::Unknown => return None,
		})
	}

	/// Sources with no intrinsic resolution: for them `max` is a real render
	/// size, never a bound to tighten away against measured dims.
	pub fn scalable(self) -> bool { matches!(self, Self::Vector | Self::Document) }
	/// The mime family this kind belongs to, for criteria matching when the
	/// stored mime can't speak for the file — empty (an uploader that sent
	/// none) or lying (an svg uploaded as `text/plain`). The inverse of
	/// [`Self::from_mime`], collapsed to what a criteria string names.
	pub fn mime_family(self) -> Option<&'static str> {
		match self {
			Self::Raster | Self::Raw | Self::Vector => Some("image"),
			Self::Video => Some("video"),
			Self::Audio => Some("audio"),
			Self::Document => Some("application/pdf"),
			Self::Unknown => None,
		}
	}
	/// Could a probe recorded as `self` belong to a file of this mime?
	///
	/// Boot forgets probes that contradict the mime, because a failed probe is
	/// recorded as an empty one (kind `Unknown`) and that would downgrade a video
	/// to raw-serving forever. Kinds the mime *can't* know about are not
	/// contradictions: an svg served as `text/plain`, or a camera raw hiding
	/// inside `image/tiff`.
	///
	/// The raw-under-raster excuse is only good for mimes a camera raw can
	/// actually wear. A png or a gif recorded as raw doesn't mean "a raw in
	/// disguise", it means the raster probe *failed* — and keeping it would
	/// route the file to ImageMagick forever with no dimensions, which is
	/// exactly the bug this pairing was hiding.
	pub fn agrees_with(self, mime: &str) -> bool {
		let by_mime = Self::from_mime(mime);
		self == by_mime
			|| by_mime == Self::Unknown
			|| (by_mime == Self::Raster && self == Self::Raw && extract::is_camera_raw(mime))
	}
}

/// Facts about a file, probed once and persisted. All planner decisions are
/// made against this — never against the file at request time.
#[derive(Default, Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Probe {
	/// Display-space dimensions (EXIF orientation already applied)
	pub width: Option<u32>,
	pub height: Option<u32>,
	pub duration: Option<f32>,
	/// Source codecs as ffmpeg codec names ("h264", "aac", ...)
	pub c_v: Option<String>,
	pub c_a: Option<String>,
	/// Bits per second
	pub b_v: Option<u64>,
	pub b_a: Option<u64>,
	/// Average frame rate, parsed from ffprobe's `"30000/1001"` form
	pub fps: Option<f32>,
	/// Page count, for documents
	pub pages: Option<u32>,
	pub has_audio: bool,
	/// Is there an attached picture (cover art)?
	///
	/// Recorded, not acted on, at probe time: it lets the executor draw a music
	/// file's own artwork instead of a waveform *without* a speculative
	/// `-map 0:v` attempt on every audio file that has none. The artifact key is
	/// unchanged either way — which picture an `image/webp` of an mp3 is, is a
	/// property of the source, not of the request.
	pub has_cover: bool,
	/// What an audio file says about itself — the track's tags (ID3,
	/// Vorbis comments): the one thing that tells a song from a hearing
	/// before anyone listens. Audio only; a video's title tag is its
	/// encoder's.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub title: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub artist: Option<String>,
	#[serde(skip_serializing_if = "Option::is_none")]
	pub album: Option<String>,
	pub kind: SourceKind,
	/// When the shot was taken, seconds since epoch: EXIF
	/// `DateTimeOriginal`, or for av containers their creation time. The
	/// librarian's best date fact (`docs/lanli.md`) and the date ladder's
	/// top rung ([`super::taken`]); it rides the *probe* because the EXIF
	/// blob itself never touches the savefile (`FileMeta::exif` is
	/// `#[serde(skip)]`).
	pub taken: Option<u64>,
	/// Was a date looked for at all? A probe from before `taken` existed
	/// says `None` there for "never asked", not "none in the file" — and
	/// a raw's header is exactly what such a probe skipped. The sweep
	/// revisits those once ([`probe_sweep`]) and this flips, so a file with
	/// no date isn't re-read at every boot. Absent on old rows, i.e. false.
	pub date_read: bool,
	/// Were the tags looked for? Same story as `date_read`, for the audio
	/// tags: a probe from before them says nothing, and the sweep revisits
	/// it once. Absent on old rows, i.e. false.
	pub tags_read: bool,
	/// A 64-bit dHash of the display-space raster (`docs/lanli.md`, media
	/// ask #5) — near-dups fold on this without lanli ever touching a
	/// pixel. `None` for anything the in-process decoder can't open
	/// (a raw, a video, a document…) — those never had a raster to hash.
	#[serde(skip_serializing_if = "Option::is_none")]
	pub phash: Option<u64>,
	/// Was a phash attempted at all? Same story as `date_read`: a probe
	/// from before this field existed says nothing, and the sweep
	/// revisits it once. Absent on old rows, i.e. false. A raw's half is
	/// settled by its first rendered raster instead — the probe pass has
	/// none to compute ([`learn_phash_from_render`]).
	pub phash_read: bool,
}
impl Probe {
	/// What a file nothing here can read gets: no facts, and every pass
	/// marked done, so the sweep doesn't come back for it at every boot.
	pub fn unreadable() -> Self {
		Self {
			date_read: true,
			tags_read: true,
			phash_read: true,
			..Default::default()
		}
	}
	/// The tags in one line, the way a person reads a track: "Title —
	/// Artist · Album", whichever of the three the file has.
	pub fn tagged(&self) -> String {
		let mut out = self.title.clone().unwrap_or_default();
		if let Some(artist) = &self.artist {
			if !out.is_empty() {
				out.push_str(" — ");
			}
			out.push_str(artist);
		}
		if let Some(album) = &self.album {
			if !out.is_empty() {
				out.push_str(" · ");
			}
			out.push_str(album);
		}
		out
	}
	pub fn dims(&self) -> Option<(u32, u32)> { self.width.zip(self.height) }
	pub fn pixels(&self) -> u64 {
		self.dims().map(|(w, h)| w as u64 * h as u64).unwrap_or(0)
	}
}

thread_local! {
	/// How many full image decodes **this thread** has made — `cfg(test)`
	/// only, for the hardening plan's "decodes once" gate.
	///
	/// Per thread and not per process on purpose: the test suite runs
	/// dozens of tests at once and several of them decode, so a shared
	/// counter would measure the whole suite. A build runs its probe and
	/// its raster pass on one thread, which is exactly the span the gate
	/// is about.
	#[cfg(test)]
	static DECODES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
#[cfg(test)]
pub(crate) fn decodes() -> usize { DECODES.with(|d| d.get()) }
/// Counts one whole-image decode made outside this module — the
/// conversion pipeline's own `load_limited`. Both count here so the gate
/// measures every decode of a build, not just the probe's.
#[cfg(test)]
pub(crate) fn count_decode() { DECODES.with(|d| d.set(d.get() + 1)); }

/// One whole-image decode, under the same limits the conversion pipeline
/// uses (`db::task::convert`'s `load_limited`): an image here is
/// attacker-supplied, and a 60000×60000 PNG would otherwise OOM the whole
/// binary rather than just this look.
fn decode_limited(path: &Path) -> Option<image::DynamicImage> {
	#[cfg(test)]
	count_decode();
	let mut reader = image::ImageReader::open(path)
		.ok()?
		.with_guessed_format()
		.ok()?;
	let mut limits = image::Limits::default();
	limits.max_alloc = Some(1 << 30); // 1 GiB
	limits.max_image_width = Some(32_768);
	limits.max_image_height = Some(32_768);
	reader.limits(limits);
	reader.decode().ok()
}

/// Probes a file, returning what we could learn. Never fails hard:
/// unknown/unreadable files just yield less information.
pub fn probe_path(path: &Path, mime: &str, exif: Option<&Exif>) -> Option<Probe> {
	probe_with_image(path, mime, exif, true).0
}

/// [`probe_path`], with the decode it made handed back.
///
/// Two things the conversion pipeline needs and the sweep doesn't (the
/// hardening plan's P6). `want_phash: false` skips the decode entirely
/// for a record that already has one — the phash of a file's pixels does
/// not change. And when a decode *does* happen, the image comes back
/// instead of being dropped, so `raster_pass` builds from it rather than
/// decoding the same file a second time. Already EXIF-oriented, which is
/// exactly what that pass wants.
///
/// The image is only ever `Some` for a [`SourceKind::Raster`]: every other
/// kind is measured without a full decode (ffprobe, the tiff walk) or
/// needs an external converter this pass never shells out to.
pub fn probe_with_image(
	path: &Path,
	mime: &str,
	exif: Option<&Exif>,
	want_phash: bool,
) -> (Option<Probe>, Option<image::DynamicImage>) {
	let kind = kind_of(mime, path);
	let probe = match kind {
		// A raw hiding in a tiff (a DNG) is measured by its picture before
		// the raster reader gets a word — that one reads IFD0 and stops,
		// which is the preview. Then the raster reader; and last, a file it
		// can't even measure is a raw for an external decoder to open —
		// which is how NEF/ARW masquerading as `image/tiff` get found
		SourceKind::Raster => probe_raw_in_tiff(path, mime, exif)
			.or_else(|| probe_raster(path, exif))
			.or_else(|| Some(probe_raw(path, SourceKind::Raw, exif))),
		SourceKind::Video | SourceKind::Audio => probe_av(path, kind),
		SourceKind::Document => Some(probe_document(path)),
		SourceKind::Raw => Some(probe_raw(path, kind, exif)),
		_ => Some(Probe {
			kind,
			..Default::default()
		}),
	};
	// The taken date is read whatever the kind turned out to be — a raw the
	// raster reader couldn't measure still knows when it was shot. EXIF
	// first; a container date the av probe already found stands otherwise.
	let mut img = None;
	let probe = probe.map(|mut p| {
		p.taken = exif.and_then(exif_taken).or(p.taken);
		p.date_read = true;
		p.tags_read = true;
		// Only a kind the in-process decoder resolved to a raster has one to
		// hash — a raw or heic's picture lives behind an external converter
		// the probe pass doesn't invoke.
		if p.kind == SourceKind::Raster && want_phash {
			let decoded = decode_limited(path).map(|i| bake_orientation(i, exif));
			p.phash = decoded.as_ref().map(dhash);
			img = decoded;
		}
		p.phash_read = true;
		p
	});
	(probe, img)
}

/// A raw/heic's phash, computed off its *first display raster* instead of
/// the source bytes (`docs/kurji.md`'s carried finding: the probe pass is
/// raster-only, so a HEIC or a camera raw — most of a phone library's
/// corpus, and lanli's near-dup seam's whole input — never got one).
/// `db/task/mod.rs`'s conversion completion calls this the moment the
/// pipeline (`db/task/convert.rs`) has produced a raster the in-process
/// decoder *can* open, since the probe pass itself never shells out to the
/// external converter those kinds need (heif-convert, dcraw_emu, ...).
/// Already display-oriented by the conversion that built it (`raster_pass`
/// bakes EXIF orientation before its own crop/resize) — no baking here.
pub(crate) fn phash_of_rendered(path: &Path) -> Option<u64> {
	Some(dhash(&decode_limited(path)?))
}

/// The conversion completion's hook (`db/task/mod.rs`): a build that just
/// produced a raster (`meta_out._type` starts with `image/`) for a record
/// whose probe is [`SourceKind::Raw`] (a camera raw or HEIC) and has no
/// phash yet gets one, off that output — a no-op once it already has one,
/// or for anything that isn't a raw/heic in the first place (a plain
/// raster already got its phash at probe time).
pub(crate) fn learn_phash_from_render(
	media: &LockedAtomic<Media>,
	out_path: &Path,
	meta_out: &FileMeta,
) {
	if !meta_out._type.starts_with("image/") {
		return;
	}
	let needs_it = media
		.rlock()
		.meta
		.probe
		.as_ref()
		.is_some_and(|p| p.kind == SourceKind::Raw && p.phash.is_none());
	if !needs_it {
		return;
	}
	if let Some(hash) = phash_of_rendered(out_path)
		&& let Some(p) = media.wlock().meta.probe.as_mut()
	{
		p.phash = Some(hash);
		// The half is settled now — by the one path that can settle it for
		// these kinds. Marking it keeps a later sweep visit from reading the
		// record as never hashed.
		p.phash_read = true;
	}
}

/// A 64-bit dHash of the display-space raster (`docs/lanli.md`, media ask
/// #5): downscale to 9×8 grayscale and record, for each row, whether each
/// pixel is darker than its right neighbour — the classic horizontal-
/// gradient dHash, 64 bits. A re-encode that keeps the picture keeps the
/// hash (the gradient survives recompression); two unrelated pictures
/// differ in roughly half their bits.
///
/// The math alone, off an already-decoded, already-oriented image —
/// shared by [`probe_with_image`] (which bakes EXIF orientation first,
/// and only ever for a [`SourceKind::Raster`]: a raw or a heic's picture
/// lives behind the same external converter the thumbnail pipeline calls,
/// which the probe pass never shells out to) and [`phash_of_rendered`]
/// (already oriented by the conversion that built its input).
///
/// Decoded in-process with the crate's existing `image` dependency — no
/// new one added.
fn dhash(img: &image::DynamicImage) -> u64 {
	let small =
		image::imageops::resize(&img.to_luma8(), 9, 8, image::imageops::FilterType::Triangle);
	let mut hash = 0u64;
	for y in 0..8u32 {
		for x in 0..8u32 {
			let left = small.get_pixel(x, y).0[0];
			let right = small.get_pixel(x + 1, y).0[0];
			if left < right {
				hash |= 1 << (y * 8 + x);
			}
		}
	}
	hash
}

/// EXIF orientation baked into the pixels themselves. A dHash is a
/// bit-pattern over pixel *positions*, so a sideways capture must be
/// turned upright before it means anything — the same tags
/// `db/task/convert.rs`'s `raster_pass` bakes before its own crop/resize,
/// duplicated here (not shared) since the probe pass never touches an
/// on-disk artifact and has nothing to hand that path.
fn bake_orientation(
	mut img: image::DynamicImage,
	exif: Option<&Exif>,
) -> image::DynamicImage {
	let Some(v) = exif
		.and_then(|e| e.to_exif())
		.and_then(|e| {
			e.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
				.cloned()
		})
		.and_then(|f| f.value.get_uint(0))
	else {
		return img;
	};
	if [2, 4].contains(&v) {
		img = img.fliph();
	} else if [5, 7].contains(&v) {
		img = img.flipv();
	}
	if [5, 6].contains(&v) {
		img = img.rotate90();
	}
	if [3, 4].contains(&v) {
		img = img.rotate180();
	}
	if [8, 7].contains(&v) {
		img = img.rotate270();
	}
	img
}

/// EXIF `DateTimeOriginal` as seconds since epoch. The camera's clock
/// carries no timezone, so it is read as UTC — as honest as EXIF gets.
fn exif_taken(exif: &Exif) -> Option<u64> {
	let exif = exif.to_exif()?;
	let field = exif.get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)?;
	let exif::Value::Ascii(ref ascii) = field.value else {
		return None;
	};
	let dt = exif::DateTime::from_ascii(ascii.first()?).ok()?;
	civil_secs(dt.year.into(), dt.month.into(), dt.day.into())
		.map(|d| d + dt.hour as u64 * 3600 + dt.minute as u64 * 60 + dt.second as u64)
}

/// Midnight of a civil date as seconds since epoch (days-from-civil,
/// Hinnant's algorithm). `None` before 1970 — a pre-epoch EXIF date is a
/// broken camera clock, not a fact worth a negative number.
pub(crate) fn civil_secs(y: i64, m: i64, d: i64) -> Option<u64> {
	if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
		return None;
	}
	let y = if m <= 2 { y - 1 } else { y };
	let era = if y >= 0 { y } else { y - 399 } / 400;
	let yoe = y - era * 400;
	let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
	let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
	let days = era * 146097 + doe - 719468;
	u64::try_from(days).ok().map(|days| days * 86400)
}

fn kind_of(mime: &str, path: &Path) -> SourceKind {
	let kind = SourceKind::from_mime(mime);
	if kind != SourceKind::Unknown {
		return kind;
	}
	// infer is magic-byte based; svg is text and slips through as text/plain
	if is_svg(path) {
		SourceKind::Vector
	} else {
		kind
	}
}

fn is_svg(path: &Path) -> bool {
	use std::io::Read;
	let mut buf = [0u8; 1024];
	let Ok(mut f) = std::fs::File::open(path) else {
		return false;
	};
	let Ok(n) = f.read(&mut buf) else {
		return false;
	};
	String::from_utf8_lossy(&buf[..n]).contains("<svg")
}

/// Page count from poppler. Documents deliberately get no dimensions: a page
/// has no intrinsic pixel size (see [`SourceKind::scalable`]), so the only fact
/// worth recording is how many pages a `page=N` request may address.
fn probe_document(path: &Path) -> Probe {
	let mut probe = Probe {
		kind: SourceKind::Document,
		..Default::default()
	};
	if !extract::available("pdfinfo") {
		return probe;
	}
	let mut command = tool::niced("pdfinfo");
	command.arg(path);
	let Ok(out) = tool::run(command, tool::PROBE) else {
		return probe;
	};
	if out.status.success() {
		probe.pages = String::from_utf8_lossy(&out.stdout)
			.lines()
			.find_map(|l| l.strip_prefix("Pages:")?.trim().parse().ok());
	}
	probe
}

/// ffprobe reports frame rates as rationals (`"30000/1001"`), and `"0/0"` for
/// streams that don't have one.
fn parse_rate(s: &str) -> Option<f32> {
	let (num, den) = s.split_once('/').unwrap_or((s, "1"));
	let num: f32 = num.parse().ok()?;
	let den: f32 = den.parse().ok()?;
	(den > 0. && num > 0.).then(|| num / den)
}

fn probe_raster(path: &Path, exif: Option<&Exif>) -> Option<Probe> {
	// Sniffed from the bytes, never from the path: originals are named by
	// proquint and artifacts by hash, so neither has an extension to guess
	// from. `image::image_dimensions` guesses from the path — here that is
	// always a guess with nothing to go on, so it failed for *every* raster
	// and dropped the lot into the `Raw` fallback below.
	let (width, height) = image::ImageReader::open(path)
		.ok()?
		.with_guessed_format()
		.ok()?
		.into_dimensions()
		.ok()?;
	let (width, height) = oriented(exif, width, height);
	Some(Probe {
		width: Some(width),
		height: Some(height),
		kind: SourceKind::Raster,
		..Default::default()
	})
}

/// A camera raw wearing a tiff's mime (a DNG, a NEF): measured by its
/// picture, marked raw for the external decoder. `None` for a tiff that is
/// just a tiff — the raster reader's to measure.
fn probe_raw_in_tiff(path: &Path, mime: &str, exif: Option<&Exif>) -> Option<Probe> {
	if !extract::is_camera_raw(mime) {
		return None;
	}
	let m = super::tiff::measure(path)?;
	if !m.raw() {
		return None;
	}
	let (width, height) = oriented(exif, m.width, m.height);
	Some(Probe {
		width: Some(width),
		height: Some(height),
		kind: SourceKind::Raw,
		..Default::default()
	})
}

/// A raw by its mime (a CR2, a HEIC): its size when the tiff walk finds
/// one, none when the container isn't a tiff at all.
fn probe_raw(path: &Path, kind: SourceKind, exif: Option<&Exif>) -> Probe {
	let dims = super::tiff::measure(path).map(|m| oriented(exif, m.width, m.height));
	Probe {
		width: dims.map(|d| d.0),
		height: dims.map(|d| d.1),
		kind,
		..Default::default()
	}
}

/// EXIF orientation 5-8 swaps width/height in display space.
fn oriented(exif: Option<&Exif>, width: u32, height: u32) -> (u32, u32) {
	let rotated = exif
		.and_then(|e| e.to_exif())
		.and_then(|e| {
			e.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
				.cloned()
		})
		.and_then(|f| f.value.get_uint(0))
		.is_some_and(|v| (5..=8).contains(&v));
	if rotated {
		(height, width)
	} else {
		(width, height)
	}
}

/// ffprobe JSON output (only the fields we use)
#[derive(Deserialize)]
struct FfProbe {
	streams: Option<Vec<FfStream>>,
	format: Option<FfFormat>,
}
#[derive(Deserialize)]
struct FfStream {
	codec_type: Option<String>,
	codec_name: Option<String>,
	width: Option<u32>,
	height: Option<u32>,
	bit_rate: Option<String>,
	avg_frame_rate: Option<String>,
	disposition: Option<FfDisposition>,
	tags: Option<HashMap<String, String>>,
}
#[derive(Deserialize)]
struct FfDisposition {
	attached_pic: Option<u32>,
}
#[derive(Deserialize)]
struct FfFormat {
	duration: Option<String>,
	tags: Option<HashMap<String, String>>,
}

/// One tag by name, whichever case the container wrote it in: ID3 says
/// `title`, Vorbis comments say `TITLE`. Blank counts as absent.
fn tag<'a>(tags: Option<&'a HashMap<String, String>>, name: &str) -> Option<&'a str> {
	tags?
		.iter()
		.find(|(k, _)| k.eq_ignore_ascii_case(name))
		.map(|(_, v)| v.trim())
		.filter(|v| !v.is_empty())
}

/// A container's `creation_time` (`2019-07-12T18:30:00.000000Z`) as
/// seconds since epoch. The date, and the time when one follows; the
/// fraction and any zone suffix are ignored (read as UTC — as honest as
/// a camera's container gets).
fn iso_secs(s: &str) -> Option<u64> {
	let field = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
	let mut secs = civil_secs(field(0..4)?, field(5..7)?, field(8..10)?)?;
	if let (Some(h), Some(m), Some(sec)) = (field(11..13), field(14..16), field(17..19))
		&& h < 24
		&& m < 60
		&& sec < 60
	{
		secs += (h * 3600 + m * 60 + sec) as u64;
	}
	Some(secs)
}

fn probe_av(path: &Path, kind: SourceKind) -> Option<Probe> {
	let mut command = tool::niced("ffprobe");
	command
		.args([
			"-v",
			"error",
			"-print_format",
			"json",
			"-show_format",
			"-show_streams",
		])
		.arg(path);
	let out = tool::run(command, tool::PROBE)
		.map_err(|e| log::warn!("ffprobe on '{}': {e}", path.to_string_lossy()))
		.ok()?;
	if !out.status.success() {
		return None;
	}
	let ff: FfProbe = serde_json::from_slice(&out.stdout).ok()?;
	let streams = ff.streams.unwrap_or_default();
	let attached_pic = |s: &&FfStream| {
		s.codec_type.as_deref() == Some("video")
			&& s
				.disposition
				.as_ref()
				.and_then(|d| d.attached_pic)
				.unwrap_or(0)
				!= 0
	};
	// Attached pictures (cover art) are video streams too — skip them here, and
	// record their existence separately
	let video = streams
		.iter()
		.find(|s| s.codec_type.as_deref() == Some("video") && !attached_pic(s));
	let audio = streams
		.iter()
		.find(|s| s.codec_type.as_deref() == Some("audio"));
	let bitrate = |s: Option<&FfStream>| {
		s.and_then(|s| s.bit_rate.as_ref())
			.and_then(|b| b.parse::<u64>().ok())
	};
	let format = ff.format;
	// The track's tags: the container's first, the audio stream's where
	// the container keeps none (ogg). Video never — its title is junk
	let track = |name: &str| -> Option<String> {
		if kind != SourceKind::Audio {
			return None;
		}
		tag(format.as_ref().and_then(|f| f.tags.as_ref()), name)
			.or_else(|| tag(audio.and_then(|a| a.tags.as_ref()), name))
			.map(|v| v.chars().take(200).collect())
	};
	Some(Probe {
		title: track("title"),
		artist: track("artist"),
		album: track("album"),
		fps: video
			.and_then(|v| v.avg_frame_rate.as_deref())
			.and_then(parse_rate),
		width: video.and_then(|v| v.width),
		height: video.and_then(|v| v.height),
		duration: format
			.as_ref()
			.and_then(|f| f.duration.as_ref())
			.and_then(|d| d.parse::<f32>().ok()),
		c_v: video.and_then(|v| v.codec_name.clone()),
		c_a: audio.and_then(|a| a.codec_name.clone()),
		b_v: bitrate(video),
		b_a: bitrate(audio),
		pages: None,
		has_audio: audio.is_some(),
		has_cover: streams.iter().any(|s| attached_pic(&s)),
		kind,
		// The container's creation time: what a phone's video has instead
		// of EXIF. A video's is the recording; an audio file's is its
		// encoding — a track, a ringtone, a UI sound — so no audio is dated
		// off it: a voice memo is dated by its name or by hand.
		taken: if matches!(kind, SourceKind::Video) {
			tag(
				format.as_ref().and_then(|f| f.tags.as_ref()),
				"creation_time",
			)
			.and_then(iso_secs)
		} else {
			None
		},
		// `probe_path` marks the passes done, whatever the kind
		date_read: false,
		tags_read: false,
		// Never a raster — nothing here for a dHash to measure
		phash: None,
		phash_read: false,
	})
}

/// Wakes [`probe_sweep`]: something unprobed just landed. Cheap,
/// coalescing, sync — `ingest::blobs` calls it after a batch.
pub fn nudge() { wake().notify_one(); }

fn wake() -> &'static Notify {
	static WAKE: OnceLock<Notify> = OnceLock::new();
	WAKE.get_or_init(Notify::new)
}

/// The sniff generation this box's records have been healed to
/// ([`retag_sweep`]). Bumping it is the whole "run that one-shot pass again"
/// ask: a new rule in the birth sniffer (`meta::mime_of`) can make records it
/// already wrote wrong, and nothing else would ever re-read them.
const SNIFF_GENERATION: &str = "id3-past-1";

/// **The one-shot type heal** (`docs/kurji.md`, the type rule).
///
/// A record's `_type` is its birth sniff's word — written once and answered by
/// the door for the record's life — and the sweep only heals it on a visit it
/// owes (`probe_sweep`). A record that is already whole owes none, so one born
/// under a sniffer that was fooled keeps the wrong header for ever; a re-upload
/// cannot fix it either (same bytes, same `b3`, a dedup join, never a birth).
/// This pass is the one that reaches those.
///
/// Scoped hard, because it is the one pass that reads bytes nothing asked for:
/// `audio/mpeg` alone (the word `infer`'s ID3 matcher wrote over FLAC bytes) and
/// records whose bytes this box holds (a peer's record is theirs to heal).
/// **One 8 KiB header window each** (`meta::mime_of_path`) — two for a file
/// that leads with an ID3 tag — and a row is written and announced only where
/// the bytes disagree. Idempotent, and once per corpus per generation: the
/// spine's config row is what makes a second boot read nothing at all.
fn retag_sweep(db: &LockedAtomic<DB>, tx: &ResourceSender) {
	// No spine, no durable corpus: nothing to key the once on. (A box that
	// serves always has one — `serve`'s boot attaches it.)
	let Some(spine) = db.rlock().spine() else {
		return;
	};
	if spine.config_get::<String>(K_SNIFF).as_deref() == Some(SNIFF_GENERATION) {
		return;
	}
	// A pass that loses a row write must not be stamped done: its commits are
	// the hint lane, so a failure is logged and swallowed (`persist_media`),
	// and the counter is the only way to know.
	let failures = spine.commit_failures();
	let candidates: Vec<(MediaId, PathBuf)> = {
		let db = db.rlock();
		let mut out = vec![];
		db.for_each_record_lossy(|m| {
			if &*m.meta._type != "audio/mpeg" {
				return;
			}
			let path = m.original_path();
			// Bytes the store doesn't have here are the holding box's to
			// read; this one keeps the row for the librarian's sake.
			if path.exists() {
				out.push((m.id, path));
			}
		});
		out
	};
	for (id, path) in candidates {
		let Some(sniffed) = super::meta::mime_of_path(&path) else {
			continue;
		};
		let Some(m) = db.rlock().get(id) else {
			continue;
		};
		let moved = {
			let mut m = m.wlock();
			if m.meta._type.as_ref() == sniffed {
				false
			} else {
				m.meta._type = sniffed.into();
				true
			}
		};
		if !moved {
			continue;
		}
		// Derived facts: the row updates, no journal entry — the sweep's own
		// rule, and a crash just means one re-read. The type is a fact the
		// fanout reads, so the record's owners hear about it.
		db.rlock().persist_media(&m, false);
		let owners: std::collections::HashSet<String> =
			db.rlock().owners_of(id).into_iter().collect();
		if !owners.is_empty() {
			tx.send((format!("media/{id}").as_str(), owners).into())
				.ok();
		}
	}
	// Written last, and only when the walk finished with every write landed: a
	// marker over a pass whose rows didn't stick is a corpus half healed and
	// never asked again.
	if spine.commit_failures() != failures {
		log::warn!("The one-shot type heal lost a row write — it runs again next boot.");
	} else if let Err(e) = spine.config_put(K_SNIFF, &SNIFF_GENERATION) {
		log::warn!("sniff generation ({K_SNIFF}): {e} — the pass runs again next boot");
	}
}

/// Fills in probes for media that have none — legacy uploads at boot, and
/// the attic's ingested records as they land. This is the **probe-only
/// pass** the librarian asked for (`docs/lanli.md`, ask #2): header reads,
/// local to the box that holds the bytes — it fills `probe` (the EXIF date
/// included) on the record and stops. No thumbnails, no transcodes, no
/// versions; `kept` stays never-ticked. Sequential and paced — background
/// maintenance, not a hurry.
///
/// A record probed before dates were read ([`Probe::date_read`]) gets one
/// more visit, for the date alone: the facts already on it stand, so a
/// header read that fails today can't blank what a good look recorded
/// (`join` is that rule, and a visit it moves nothing in stays owed).
pub async fn probe_sweep(
	db: LockedAtomic<DB>,
	tx_resource: ResourceSender,
	shutdown: &mut watch::Receiver<()>,
) {
	// The one-shot type heal comes before the first visit (`docs/kurji.md`,
	// the type rule): the sweep heals what it owes, and the records this pass
	// exists for are the ones that owe nothing. It reads a header per
	// `audio/mpeg` record, so it runs off the runtime like a probe — and a
	// panic in it is a boot pass aborted, never the sweep's death.
	{
		let db = db.clone();
		let tx = tx_resource.clone();
		if let Err(e) = tokio::task::spawn_blocking(move || retag_sweep(&db, &tx)).await {
			log::error!("The one-shot type heal aborted: {e} — the probe sweep goes on.");
		}
	}
	loop {
		let pending = db.rlock().unprobed();
		if pending.is_empty() {
			// Parked until an ingest lands something unprobed; the timer
			// catches a wake that slipped between the drain and here.
			tokio::select! {
				_ = shutdown.changed() => return,
				_ = wake().notified() => {},
				_ = tokio::time::sleep(Duration::from_secs(60)) => {},
			}
			continue;
		}
		for id in pending {
			if shutdown.has_changed().unwrap_or(true) {
				return;
			}
			// The record already knows its hash and its weight. Handing them
			// over is the difference between reading the file for its mime and
			// its exif — the two facts this sweep is after — and re-hashing
			// every byte the box holds to learn what it already wrote down.
			let (path, b3, size) = {
				let db = db.rlock();
				let known = db.get(id).map(|m| {
					let m = m.rlock();
					(m.meta.b3(), m.meta.size)
				});
				let (b3, size) = known.unwrap_or((None, 0));
				(db.original_path(id), b3, (size > 0).then_some(size))
			};
			let reading = tokio::task::spawn_blocking(move || {
				let mut meta = super::meta::FileMeta::from_path_parts(&path, b3, size);
				// A whole-file container's EXIF isn't retained
				// (`meta::EXIF_RETAIN_MAX`) — take the transient look for this
				// one probe, dropped with it
				let exif = meta
					.exif
					.take()
					.or_else(|| Exif::transient_from_path(&path).map(Box::new));
				let probed = probe_path(&path, &meta._type, exif.as_deref());
				// The bytes' own answer travels out with the probe: the record's
				// stored type is healed from it below.
				(meta._type, probed)
			});
			// A probe reads a file, and a blocking read can't be cancelled — on
			// a two-gigabyte video it runs for seconds. So the *wait* gives way
			// at shutdown, not the read: the sweep leaves rather than hold the
			// whole service past its grace, and one probe it never heard back
			// about is one it does again next boot. The alternative is a box
			// that misses its window and gets killed mid-checkpoint.
			let (sniffed, probed) = tokio::select! {
				_ = shutdown.changed() => return,
				read = reading => read.unwrap_or_default(),
			};
			let mut filled = false;
			// The guard must not live into this block: `set_taken` below takes
			// the write lock, and an `if let` scrutinee's read guard survives
			// the then-branch — a self-deadlock that parks a writer and (the
			// lock preferring writers) wedges every reader behind it.
			let media = db.rlock().get(id);
			if let Some(m) = media {
				{
					let mut m = m.wlock();
					// **The bytes' word heals the record's.** `_type` is the birth
					// sniff's, written once (`meta::FileMeta::from_path_parts`) and
					// answered by the door for the record's life (`ends.rs`'s
					// `media_get`) — so a sniff that was ever fooled keeps serving
					// the wrong header: a FLAC an ID3 tag put ahead of its magic
					// read as `audio/mpeg` (`meta::mime_of`) and Firefox refused
					// it. This visit read the bytes anyway; a recognised answer
					// wins. Silence is not a contradiction — a file with no magic
					// of its own keeps the type it has.
					if !sniffed.is_empty() && m.meta._type.as_ref() != sniffed.as_ref() {
						m.meta._type = sniffed;
						filled = true;
					}
					match m.meta.probe.as_mut() {
						None => {
							// A failed probe still gets recorded (as an empty one)
							// so we don't retry it on every boot
							m.meta.probe = Some(Box::new(probed.unwrap_or_else(Probe::unreadable)));
							filled = true;
						},
						// A record already probed once: the join rule ([`join`]).
						// `false` is a visit that moved nothing — a failed re-probe —
						// and it is not "filled": no row write, no date ladder, no
						// fanout, and the half stays owed (`DB::unprobed`).
						Some(old) => filled |= join(old, probed),
					}
				}
				if filled {
					// Derived facts — the row updates, no journal entry; a
					// crash just means one re-probe
					db.rlock().persist_media(&m, false);
					// The date ladder rides the fresh probe: capture metadata
					// first, the name second — never mtime, and never over a
					// date already on the record (`super::taken`)
					super::taken::date_fresh_probe(&db, id);
				}
			}
			if filled {
				// Facts just landed on the record — tell the fanout, so the
				// librarian (and any open view) re-reads them. **Scoped to
				// this record's owners** (the hardening plan's P12): a big
				// import sends one of these every 100 ms for hours, and an
				// unscoped ping woke every open socket on the box, whoever
				// they were and whatever they were looking at.
				let owners: std::collections::HashSet<String> =
					db.rlock().owners_of(id).into_iter().collect();
				if !owners.is_empty() {
					tx_resource
						.send((format!("media/{id}").as_str(), owners).into())
						.ok();
				}
			}
			tokio::time::sleep(Duration::from_millis(100)).await;
		}
		info!("Probe sweep done.");
	}
}

/// **The join: what a re-probe may write over the probe an older binary
/// left.** `true` when anything moved, which is what tells the sweep a
/// visit was worth persisting and announcing.
///
/// Two rules, both about not losing what a good look already recorded:
///
/// - **A fact joins only where the fresh look found one.** A visit that
///   failed at the source (`probed` is `None`: the bytes are gone, the blob
///   was evicted, a blind holder has none, ffprobe timed out) has nothing
///   to say, and copying its blanks over a standing title, date or phash
///   would be a silent loss — with the half then marked read, `unprobed`
///   would never ask again.
/// - **A half is marked done only where this visit settled it.** The
///   probe's own flags say it looked; a failed visit left them `false`, so
///   `unprobed` asks again next pass. The phash half is settled by a phash
///   and nothing else: the probe pass never computes one for a raw or heic
///   — its first rendered raster does ([`learn_phash_from_render`]) — and a
///   raster whose decode failed here has not been hashed either. Marking
///   that half on a look that produced none is how a render-learned phash
///   became unrecoverable the moment a boot sweep walked past it.
fn join(old: &mut Probe, probed: Option<Probe>) -> bool {
	let fresh = probed.unwrap_or_default();
	let before = old.clone();
	if !old.date_read {
		// Probed before anyone looked for a date: the date — and, where the
		// look happened to bring them, the tags and the phash — joins,
		// nothing else moves
		if fresh.taken.is_some() {
			old.taken = fresh.taken;
		}
		if fresh.title.is_some() {
			old.title = fresh.title;
		}
		if fresh.artist.is_some() {
			old.artist = fresh.artist;
		}
		if fresh.album.is_some() {
			old.album = fresh.album;
		}
		if fresh.phash.is_some() {
			old.phash = fresh.phash;
		}
		old.date_read |= fresh.date_read;
		old.tags_read |= fresh.tags_read;
		old.phash_read |= fresh.phash.is_some();
	} else if !old.tags_read {
		// Probed before anyone read the tags: those join
		if fresh.title.is_some() {
			old.title = fresh.title;
		}
		if fresh.artist.is_some() {
			old.artist = fresh.artist;
		}
		if fresh.album.is_some() {
			old.album = fresh.album;
		}
		old.tags_read |= fresh.tags_read;
	} else if !old.phash_read && old.kind == SourceKind::Raster {
		// Probed before the phash existed: one pass, Raster only — a raw's
		// phash is its render's to learn
		if fresh.phash.is_some() {
			old.phash = fresh.phash;
			old.phash_read = true;
		}
	}
	*old != before
}

#[cfg(test)]
mod test {
	use kurji::test_env::TmpDir;

	use super::*;

	#[test]
	fn a_tag_is_read_whatever_its_case_and_blank_is_absent() {
		let tags: HashMap<String, String> = [
			("TITLE", "Always Remember Us This Way"),
			("artist", "  "),
			("Album", "A Star Is Born"),
		]
		.into_iter()
		.map(|(k, v)| (k.to_string(), v.to_string()))
		.collect();
		assert_eq!(
			tag(Some(&tags), "title"),
			Some("Always Remember Us This Way")
		);
		assert_eq!(tag(Some(&tags), "artist"), None);
		assert_eq!(tag(Some(&tags), "album"), Some("A Star Is Born"));
		assert_eq!(tag(None, "title"), None);
		let probe = Probe {
			title: Some("The Beast".into()),
			album: Some("Nightmare".into()),
			..Default::default()
		};
		assert_eq!(probe.tagged(), "The Beast · Nightmare");
		assert_eq!(Probe::default().tagged(), "");
		assert!(Probe::unreadable().tags_read, "nothing to come back for");
	}

	/// A throwaway folder for this test's fixtures. Removes itself unless
	/// the test failed — see [`TmpDir`].
	fn tmp(test: &str) -> TmpDir { TmpDir::new("probe_test", test) }

	#[test]
	fn raster_probe_reads_dimensions() {
		let dir = tmp("raster");
		let path = dir.join("raster.png");
		image::ImageBuffer::from_pixel(64, 32, image::Rgb([0u8; 3]))
			.save(&path)
			.unwrap();

		let probe = probe_path(&path, "image/png", None).unwrap();
		assert_eq!(probe.kind, SourceKind::Raster);
		assert_eq!(probe.dims(), Some((64, 32)));
		assert_eq!(probe.taken, None, "no EXIF, no taken date — and no error");
	}

	/// A minimal TIFF whose only content is an EXIF `DateTimeOriginal` —
	/// enough container for the exif reader and the mime sniffer, no image
	/// data at all (the raster probe's failure is part of the point: the
	/// taken date must survive the `Raw` fallback).
	fn tiff_with_taken(date: &str) -> Vec<u8> { exif_tiff(date, false) }

	/// The same header wearing Canon's CR2 mark (`CR` + major version 2 at
	/// offset 8 — what the mime sniffer keys on), so it reads as
	/// `image/x-canon-cr2`: a raw the in-process decoder can't render, whose
	/// EXIF is a plain TIFF IFD chain all the same.
	fn cr2_with_taken(date: &str) -> Vec<u8> { exif_tiff(date, true) }

	fn exif_tiff(date: &str, cr2: bool) -> Vec<u8> {
		assert_eq!(date.len(), 19, "EXIF dates are 'YYYY:MM:DD HH:MM:SS'");
		let ifd0: u32 = if cr2 { 16 } else { 8 };
		let exif_ifd = ifd0 + 2 + 12 + 4;
		let date_at = exif_ifd + 2 + 12 + 4;
		let mut b = Vec::new();
		b.extend(b"II"); // little-endian TIFF
		b.extend(42u16.to_le_bytes());
		b.extend(ifd0.to_le_bytes()); // IFD0 offset
		if cr2 {
			b.extend(b"CR\x02\x00\0\0\0\0");
		}
		// IFD0: one entry — the Exif sub-IFD pointer (LONG)
		b.extend(1u16.to_le_bytes());
		b.extend(0x8769u16.to_le_bytes());
		b.extend(4u16.to_le_bytes());
		b.extend(1u32.to_le_bytes());
		b.extend(exif_ifd.to_le_bytes());
		b.extend(0u32.to_le_bytes()); // no next IFD
		// Exif IFD: one entry — DateTimeOriginal (ASCII × 20)
		b.extend(1u16.to_le_bytes());
		b.extend(0x9003u16.to_le_bytes());
		b.extend(2u16.to_le_bytes());
		b.extend(20u32.to_le_bytes());
		b.extend(date_at.to_le_bytes());
		b.extend(0u32.to_le_bytes()); // no next IFD
		// The date, nul-terminated
		b.extend(date.as_bytes());
		b.push(0);
		b
	}

	/// A minimal HEIF: `ftyp` (brand heic, compatible with mif1), a `meta`
	/// box whose one item is `Exif`, located in `mdat` — the container a
	/// phone's heic wraps its EXIF in, with the TIFF above as the payload.
	fn heic_with_taken(date: &str) -> Vec<u8> {
		fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
			let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
			b.extend(kind);
			b.extend(body);
			b
		}
		// A "full" box carries a version byte and three flag bytes first
		fn full(kind: &[u8; 4], version: u8, body: &[u8]) -> Vec<u8> {
			let mut b = vec![version, 0, 0, 0];
			b.extend(body);
			boxed(kind, &b)
		}
		let ftyp = boxed(b"ftyp", b"heic\0\0\0\0mif1heic");
		// The Exif item's payload: the TIFF header's offset, then "Exif\0\0"
		// and the TIFF itself — offset 6 says where that header starts
		let mut payload = 6u32.to_be_bytes().to_vec();
		payload.extend(b"Exif\0\0");
		payload.extend(exif_tiff(date, false));
		let mdat = boxed(b"mdat", &payload);
		// iinf: one entry, item 1 is of type Exif
		let mut infe = 1u16.to_be_bytes().to_vec(); // item id
		infe.extend(0u16.to_be_bytes()); // protection index
		infe.extend(b"Exif\0"); // item type, empty name
		let mut iinf = 1u16.to_be_bytes().to_vec(); // entry count
		iinf.extend(full(b"infe", 2, &infe));
		let iinf = full(b"iinf", 0, &iinf);
		// iloc: item 1 lives at one extent in the file, sized in 4-byte
		// fields, no base offset — filled in once the sizes are known
		let iloc_body = |offset: u32| {
			let mut b = vec![0x44u8, 0x00]; // offset and length sizes 4, base 0
			b.extend(1u16.to_be_bytes()); // item count
			b.extend(1u16.to_be_bytes()); // item id
			b.extend(0u16.to_be_bytes()); // data reference: this file
			b.extend(1u16.to_be_bytes()); // extent count
			b.extend(offset.to_be_bytes());
			b.extend((payload.len() as u32).to_be_bytes());
			b
		};
		let meta_len = |iloc: &[u8]| 8 + 4 + iinf.len() + iloc.len();
		let iloc_len = full(b"iloc", 0, &iloc_body(0)).len();
		let offset = (ftyp.len() + meta_len(&vec![0; iloc_len]) + 8) as u32;
		let mut meta = iinf.clone();
		meta.extend(full(b"iloc", 0, &iloc_body(offset)));
		let meta = full(b"meta", 0, &meta);
		let mut file = ftyp;
		file.extend(meta);
		file.extend(mdat);
		file
	}

	#[test]
	fn the_probe_reads_when_a_shot_was_taken() {
		let dir = tmp("taken");
		let path = dir.join("shot.tif");
		std::fs::write(&path, tiff_with_taken("2019:07:04 12:30:00")).unwrap();

		let meta = FileMeta::from_path(&path);
		assert_eq!(
			meta._type.as_ref(),
			"image/tiff",
			"the sniffer reads the container"
		);
		assert!(meta.exif.is_some(), "the exif reader reads it too");

		let probe = probe_path(&path, &meta._type, meta.exif.as_deref()).unwrap();
		// 2019-07-04 12:30:00 UTC
		assert_eq!(probe.taken, Some(1_562_243_400));
		assert!(probe.date_read, "the probe says it looked");
	}

	/// The retention cap (`meta::EXIF_RETAIN_MAX`): a TIFF-family file is
	/// its own EXIF container, so the reader hands the *whole file* back —
	/// retaining that pinned every ingested raw in RAM for good. Past the
	/// cap the record keeps no blob, and the date still rides the record
	/// off the sweep's transient look ([`probe_sweep`]'s shape).
	#[test]
	fn a_big_container_keeps_its_date_but_leaves_no_blob_behind() {
		let dir = tmp("retain_cap");
		let path = dir.join("big.tif");
		let mut bytes = tiff_with_taken("2019:07:04 12:30:00");
		// Pad past the cap: readers follow offsets, so the tail is inert —
		// only the buffer the exif reader hands back grows
		bytes.resize(crate::db::meta::EXIF_RETAIN_MAX + 1, 0);
		std::fs::write(&path, bytes).unwrap();

		let mut meta = FileMeta::from_path(&path);
		assert_eq!(
			meta._type.as_ref(),
			"image/tiff",
			"the sniffer still reads it"
		);
		assert!(meta.exif.is_none(), "no blob retained past the cap");

		let exif = meta
			.exif
			.take()
			.or_else(|| Exif::transient_from_path(&path).map(Box::new));
		assert!(exif.is_some(), "the transient look still reads it");
		let probe = probe_path(&path, &meta._type, exif.as_deref()).unwrap();
		// 2019-07-04 12:30:00 UTC
		assert_eq!(probe.taken, Some(1_562_243_400), "the date rides the probe");
	}

	/// A camera raw and a heic are rasters behind readers this box may not
	/// have — the date is in the header all the same, and the probe reads
	/// it whether or not anything can render the picture.
	#[test]
	fn raws_and_heics_date_by_their_headers() {
		let dir = tmp("raw_dates");
		for (name, bytes, mime) in [
			(
				"shot.cr2",
				cr2_with_taken("2022:09:13 08:56:24"),
				"image/x-canon-cr2",
			),
			(
				"shot.heic",
				heic_with_taken("2022:09:13 08:56:24"),
				"image/heif",
			),
		] {
			let path = dir.join(name);
			std::fs::write(&path, bytes).unwrap();
			let meta = FileMeta::from_path(&path);
			assert_eq!(
				meta._type.as_ref(),
				mime,
				"{name}: the sniffer names the container"
			);
			assert!(meta.exif.is_some(), "{name}: the exif reader reads it");
			let probe = probe_path(&path, &meta._type, meta.exif.as_deref()).unwrap();
			assert_eq!(probe.kind, SourceKind::Raw, "{name}");
			// 2022-09-13 08:56:24 UTC
			assert_eq!(probe.taken, Some(1_663_059_384), "{name}");
			assert!(probe.date_read, "{name}");
		}
	}

	/// A DNG sniffs as `image/tiff` and its IFD0 is a 256 × 171 preview the
	/// raster reader would happily measure; the probe must answer with the
	/// picture, and call it a raw so the external decoder renders it.
	#[test]
	fn a_dng_probes_as_a_raw_the_size_of_its_picture() {
		let dir = tmp("dng_size");
		let path = dir.join("shot.dng");
		std::fs::write(&path, super::super::tiff::tests::dng_bytes()).unwrap();
		let meta = FileMeta::from_path(&path);
		assert_eq!(meta._type.as_ref(), "image/tiff", "the sniffer sees a tiff");
		let probe = probe_path(&path, &meta._type, None).unwrap();
		assert_eq!(probe.kind, SourceKind::Raw);
		assert_eq!(probe.dims(), Some((5344, 3516)));
		// A CR2 by its mime gets its size the same way
		let path = dir.join("shot.cr2");
		std::fs::write(&path, super::super::tiff::tests::cr2_bytes()).unwrap();
		let probe = probe_path(&path, "image/x-canon-cr2", None).unwrap();
		assert_eq!(probe.kind, SourceKind::Raw);
		assert_eq!(probe.dims(), Some((5184, 3456)));
	}

	/// A record probed before dates were read — every raw uploaded before
	/// `Probe::taken` existed — gets one more visit from the sweep, for the
	/// date alone: the facts it already had stand, the date joins, the
	/// ladder dates the record, and the fanout hears about it.
	#[tokio::test]
	async fn the_sweep_revisits_probes_that_never_looked_for_a_date() {
		use std::sync::{Arc, RwLock};

		use crate::db::{Media, taken::Confidence};
		crate::test_env::init();
		crate::test_env::own_home();
		let bytes = cr2_with_taken("2022:09:13 08:56:24");
		let mut meta = FileMeta::from(&bytes);
		let blob = crate::db::blobs::path(&meta.b3().unwrap());
		std::fs::create_dir_all(blob.parent().unwrap()).unwrap();
		std::fs::write(&blob, &bytes).unwrap();
		// The probe an older binary recorded: the kind, and never a date
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Raw,
			width: Some(5184),
			height: Some(3456),
			..Default::default()
		}));
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = db.rlock().new_id().unwrap();
		db.wlock().add(
			Media {
				id,
				name: "IMG_8930.CR2".into(),
				meta,
				..Default::default()
			},
			"anna".into(),
		);
		assert_eq!(db.rlock().unprobed(), vec![id], "it's owed a visit");

		let (tx, mut rx) = tokio::sync::broadcast::channel(8);
		let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(());
		let sweep = {
			let db = db.clone();
			tokio::spawn(async move { probe_sweep(db, tx, &mut shutdown_rx).await })
		};
		let heard = tokio::time::timeout(Duration::from_secs(20), rx.recv())
			.await
			.expect("the sweep reaches the record")
			.unwrap();
		assert_eq!(heard.message.resource, format!("media/{id}"));
		shutdown_tx.send(()).unwrap();
		sweep.await.unwrap();

		let m = db.rlock().get(id).unwrap();
		let m = m.rlock();
		let probe = m.meta.probe.as_ref().unwrap();
		assert_eq!(probe.taken, Some(1_663_059_384), "the date joined");
		assert!(probe.date_read);
		assert_eq!(probe.dims(), Some((5184, 3456)), "the old facts stand");
		assert_eq!(m.taken.map(|t| t.confidence), Some(Confidence::Exif));
		assert!(db.rlock().unprobed().is_empty(), "once is enough");
	}

	/// The shortest real FLAC stream: the magic and a streaminfo block
	/// (header + its 34-byte body). Nothing here decodes — the sniff is a
	/// header read.
	fn flac_stream() -> Vec<u8> {
		let mut bytes = b"fLaC\x80\x00\x00\x22".to_vec();
		bytes.extend([0u8; 34]);
		bytes
	}

	/// [`flac_stream`] behind a tagger's ID3v2 header (an empty tag body, so
	/// the magic follows the 10-byte header directly) — the owner's file's
	/// shape (`db::meta::mime_of`).
	fn tagged_flac() -> Vec<u8> {
		let mut bytes = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
		bytes.extend(flac_stream());
		bytes
	}

	/// **The door serves the record's word, so a wrong word is a wrong
	/// header** (`docs/kurji.md`, the type rule) — the owner's FLAC, born
	/// `audio/mpeg` off its ID3 tag, refused in Firefox. The sweep already
	/// reads the bytes for a probe, and that read is an existing record's
	/// one chance to learn better: it takes it, without making the sweep
	/// visit anything it wasn't already probing.
	#[tokio::test]
	async fn the_sweep_heals_a_type_the_bytes_contradict() {
		use std::sync::{Arc, RwLock};

		use crate::db::Media;
		crate::test_env::init();
		crate::test_env::own_home();
		let bytes = tagged_flac();
		let mut meta = FileMeta::from(&bytes);
		assert_eq!(
			meta._type.as_ref(),
			"audio/x-flac",
			"the sniffer reads past a tag"
		);
		// What an older binary wrote down, and a probe it had already filled: the
		// type is the only thing this visit can move.
		meta._type = "audio/mpeg".into();
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Audio,
			..Default::default()
		}));
		let blob = crate::db::blobs::path(&meta.b3().unwrap());
		std::fs::create_dir_all(blob.parent().unwrap()).unwrap();
		std::fs::write(&blob, &bytes).unwrap();
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = db.rlock().new_id().unwrap();
		db.wlock().add(
			Media {
				id,
				name: "Amor_de_loca_juventud.flac".into(),
				meta,
				..Default::default()
			},
			"anna".into(),
		);

		let (tx, mut rx) = tokio::sync::broadcast::channel(8);
		let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(());
		let sweep = {
			let db = db.clone();
			tokio::spawn(async move { probe_sweep(db, tx, &mut shutdown_rx).await })
		};
		// Only a *fill* pings — so hearing one is the heal being persisted.
		tokio::time::timeout(Duration::from_secs(20), rx.recv())
			.await
			.expect("the heal is written and announced")
			.unwrap();
		shutdown_tx.send(()).unwrap();
		sweep.await.unwrap();

		let m = db.rlock().get(id).unwrap();
		assert_eq!(
			m.rlock().meta._type.as_ref(),
			"audio/x-flac",
			"the bytes' own answer replaced the row's"
		);
	}

	fn marker(db: &LockedAtomic<DB>) -> Option<String> {
		db.rlock().spine()?.config_get::<String>(K_SNIFF)
	}

	/// **A fully probed record owes the sweep nothing — and the door still
	/// answers its wrong word.** The one-shot boot heal is the only pass that
	/// reaches it: `audio/mpeg` over FLAC bytes becomes `audio/x-flac`, its
	/// config row is stamped in the spine, and a second boot — the spine
	/// reopened from the file, as the next process finds it — reads nothing.
	#[test]
	fn the_boot_heal_retypes_an_mp3_word_once_and_never_again() {
		crate::test_env::init();
		crate::test_env::own_home();
		let dir = crate::db::fixture::tmp("probe", "boot_heal");
		let (flac, ogg) = {
			let db: LockedAtomic<DB> =
				std::sync::Arc::new(std::sync::RwLock::new(crate::db::fixture::adopted(&dir)));
			let seed = |bytes: &[u8], name: &str, mime: &str| {
				let mut meta = FileMeta::from(&bytes.to_vec());
				meta._type = mime.into();
				// Whole: nothing for `DB::unprobed` to owe, so `probe_sweep`
				// would never visit it — the heal has to be its own pass.
				meta.probe = Some(Box::new(Probe {
					kind: SourceKind::Audio,
					date_read: true,
					tags_read: true,
					..Default::default()
				}));
				let blob = crate::db::blobs::path(&meta.b3().unwrap());
				std::fs::create_dir_all(blob.parent().unwrap()).unwrap();
				std::fs::write(&blob, bytes).unwrap();
				let id = db.rlock().new_id().unwrap();
				db.wlock().add(
					Media {
						id,
						name: name.into(),
						meta,
						..Default::default()
					},
					"anna".into(),
				);
				id
			};
			let flac = seed(&tagged_flac(), "Amor_de_loca_juventud.flac", "audio/mpeg");
			// Another container's word is not this pass's business, even when
			// the bytes behind it are a FLAC: nothing outside `audio/mpeg` is
			// re-read.
			let ogg = seed(&flac_stream(), "a song.ogg", "audio/ogg");
			assert!(
				db.rlock().unprobed().is_empty(),
				"nothing owed — the sweep is not the road"
			);

			let (tx, mut rx) = tokio::sync::broadcast::channel(8);
			retag_sweep(&db, &tx);
			let heard = rx.try_recv().expect("the heal is announced");
			assert_eq!(heard.message.resource, format!("media/{flac}"));
			assert!(rx.try_recv().is_err(), "one heal, one ping");
			assert_eq!(
				db.rlock().get(flac).unwrap().rlock().meta._type.as_ref(),
				"audio/x-flac"
			);
			assert_eq!(
				db.rlock().get(ogg).unwrap().rlock().meta._type.as_ref(),
				"audio/ogg",
				"the pass reads `audio/mpeg` and nothing else"
			);
			assert_eq!(
				marker(&db).as_deref(),
				Some(SNIFF_GENERATION),
				"the generation is stamped in the spine"
			);
			(flac, ogg)
		};

		// The next boot finds the same spine: the healed row and the stamped
		// generation both survived, so the pass is already done.
		let db: LockedAtomic<DB> = std::sync::Arc::new(std::sync::RwLock::new(
			crate::db::spine::load(crate::db::fixture::spine_at(&dir)),
		));
		assert_eq!(
			db.rlock().get(flac).unwrap().rlock().meta._type.as_ref(),
			"audio/x-flac",
			"the heal was written, not just announced"
		);
		assert_eq!(
			db.rlock().get(ogg).unwrap().rlock().meta._type.as_ref(),
			"audio/ogg"
		);
		// The wrong word back on the row, the bytes untouched: a pass that ran
		// would heal it all over again, and none runs.
		db.rlock().get(flac).unwrap().wlock().meta._type = "audio/mpeg".into();
		let (tx, mut rx) = tokio::sync::broadcast::channel(8);
		retag_sweep(&db, &tx);
		assert!(
			rx.try_recv().is_err(),
			"a second boot reads and announces nothing"
		);
		assert_eq!(
			db.rlock().get(flac).unwrap().rlock().meta._type.as_ref(),
			"audio/mpeg",
			"the stamped generation kept the pass from running"
		);

		// The row, not the records, is what says the corpus has run it: take it
		// away and the same generation is owed all over again.
		db.rlock().spine().unwrap().config_del(&[K_SNIFF]).unwrap();
		retag_sweep(&db, &tx);
		assert_eq!(
			db.rlock().get(flac).unwrap().rlock().meta._type.as_ref(),
			"audio/x-flac",
			"a missing row means the pass is owed"
		);
	}

	#[test]
	fn civil_dates_convert_and_refuse_nonsense() {
		assert_eq!(civil_secs(1970, 1, 1), Some(0));
		assert_eq!(civil_secs(2019, 7, 4), Some(1_562_198_400));
		assert_eq!(civil_secs(2000, 2, 29), Some(951_782_400), "leap day");
		assert_eq!(civil_secs(1969, 12, 31), None, "pre-epoch is no fact");
		assert_eq!(civil_secs(2019, 13, 1), None);
		assert_eq!(civil_secs(2019, 0, 10), None);
	}

	#[test]
	fn video_probe_reads_streams() {
		// ffmpeg is a required system dependency, but skip gracefully if absent
		if std::process::Command::new("ffprobe")
			.arg("-version")
			.output()
			.is_err()
		{
			return;
		}
		let dir = tmp("video");
		let path = dir.join("video.mp4");
		let out = std::process::Command::new("ffmpeg")
			.args([
				"-y",
				"-f",
				"lavfi",
				"-i",
				"testsrc=duration=0.5:size=320x240:rate=10",
				"-f",
				"lavfi",
				"-i",
				"sine=frequency=440:duration=0.5",
				"-c:v",
				"libx264",
				"-c:a",
				"aac",
				"-pix_fmt",
				"yuv420p",
			])
			.arg(&path)
			.output()
			.unwrap();
		assert!(out.status.success(), "ffmpeg test video generation failed");

		let probe = probe_path(&path, "video/mp4", None).unwrap();
		assert_eq!(probe.kind, SourceKind::Video);
		assert_eq!(probe.dims(), Some((320, 240)));
		assert_eq!(probe.c_v.as_deref(), Some("h264"));
		assert_eq!(probe.c_a.as_deref(), Some("aac"));
		assert!(probe.has_audio);
		assert!(!probe.has_cover, "a real video stream isn't cover art");
		assert!(probe.duration.unwrap() > 0.3);
		assert_eq!(probe.fps, Some(10.0));
	}

	#[test]
	fn cover_art_is_recorded_without_pretending_to_be_video() {
		if std::process::Command::new("ffprobe")
			.arg("-version")
			.output()
			.is_err()
		{
			return;
		}
		let dir = tmp("cover");
		let art = dir.join("cover.png");
		image::ImageBuffer::from_pixel(32, 32, image::Rgb([200u8, 30, 30]))
			.save(&art)
			.unwrap();
		let path = dir.join("withcover.mp3");
		let out = std::process::Command::new("ffmpeg")
			.args(["-y", "-v", "error", "-f", "lavfi", "-i", "sine=duration=1"])
			.arg("-i")
			.arg(&art)
			.args([
				"-map",
				"0:a",
				"-map",
				"1:v",
				"-c:v",
				"mjpeg",
				"-disposition:v",
				"attached_pic",
				"-id3v2_version",
				"3",
			])
			.arg(&path)
			.output()
			.unwrap();
		if !out.status.success() {
			// Old ffmpeg builds without `-disposition` support: nothing to assert
			return;
		}

		let probe = probe_path(&path, "audio/mpeg", None).unwrap();
		assert_eq!(probe.kind, SourceKind::Audio);
		assert!(probe.has_cover, "an attached picture is cover art");
		// ...and it still must not make the file look like a video: `c_v`/dims stay
		// empty, or every mp3 would plan as one
		assert_eq!(probe.c_v, None);
		assert_eq!(probe.dims(), None);
		assert!(probe.has_audio);
	}

	#[test]
	fn unreadable_rasters_fall_back_to_an_external_reader() {
		// The last step of the detection chain is a tool attempt, which is how a
		// camera raw wearing a tiff header gets found
		let dir = tmp("raw");
		let path = dir.join("not-really.tiff");
		std::fs::write(&path, b"II*\0garbage that no tiff reader will take").unwrap();
		let probe = probe_path(&path, "image/tiff", None).unwrap();
		assert_eq!(probe.kind, SourceKind::Raw);
		assert_eq!(probe.dims(), None, "a raw's size isn't measured");
	}

	/// The two codecs this crate's `image` build deliberately leaves out
	/// (`avif`, `exr`), against real files made by ImageMagick.
	///
	/// What matters is the route, not the feature flag: an AVIF is a heif
	/// still (`SourceKind::Raw` by mime) and an EXR gets *no* mime from the
	/// sniffer at all, so neither ever reaches [`probe_raster`] /
	/// [`decode_limited`] — and [`extract::raster_format`] refuses both as
	/// conversion *targets*. ImageMagick reads them when a version is asked
	/// for, which is the tool the registry already points these sources at.
	#[test]
	fn avif_and_exr_are_routed_past_the_in_process_decoder() {
		// The samples are real files, and the box's ImageMagick both makes
		// them and is the reader the registry sends them to.
		if !extract::available("magick") {
			return;
		}
		let dir = tmp("avif_exr_routing");
		let avif = dir.join("shot.avif");
		let out = std::process::Command::new("magick")
			.args(["-size", "8x6", "xc:#123456"])
			.arg(&avif)
			.output()
			.expect("magick runs");
		assert!(
			out.status.success(),
			"magick couldn't write the avif sample"
		);

		// The sniffer names the heif box; the kind routes to the external
		// reader, with no in-process decode, no phash and no in-process
		// conversion target
		let meta = FileMeta::from_path(&avif);
		assert_eq!(meta._type.as_ref(), "image/avif");
		let probe = probe_path(&avif, &meta._type, None).unwrap();
		assert_eq!(probe.kind, SourceKind::Raw);
		assert_eq!(probe.phash, None);
		assert_eq!(extract::raster_format("image/avif"), None);
		assert!(
			!matches!(
				extract::opener(probe.kind, &meta._type),
				extract::Opener::Image(_)
			),
			"an avif is never the in-process decoder's to open"
		);

		// An EXR is further out still: `infer` has no matcher for it, so
		// the record carries no mime and the probe never calls it a raster
		let exr = dir.join("shot.exr");
		let out = std::process::Command::new("magick")
			.args(["-size", "8x6", "xc:red"])
			.arg(&exr)
			.output()
			.expect("magick runs");
		assert!(out.status.success(), "magick couldn't write the exr sample");
		let meta = FileMeta::from_path(&exr);
		assert_eq!(meta._type.as_ref(), "", "no sniffer names an exr");
		let probe = probe_path(&exr, &meta._type, None).unwrap();
		assert_eq!(probe.kind, SourceKind::Unknown);
		// The names an EXR could wear on another box's sniffer are still
		// refused as in-process *targets*, and ImageMagick reads the source
		assert_eq!(extract::raster_format("image/aces"), None);
		assert_eq!(extract::raster_format("image/x-exr"), None);
	}

	#[test]
	fn kinds_the_mime_cant_know_about_are_not_contradictions() {
		// Boot forgets a probe that contradicts the mime, so a transient ffprobe
		// failure (recorded as kind Unknown) can't permanently downgrade a video
		assert!(!SourceKind::Unknown.agrees_with("video/mp4"));
		assert!(SourceKind::Video.agrees_with("video/mp4"));
		// ...but a sniffed kind the mime has no way of naming survives
		assert!(SourceKind::Vector.agrees_with("text/plain"));
		// A camera raw wearing a tiff header is the one raw-under-raster case
		assert!(SourceKind::Raw.agrees_with("image/tiff"));
		assert!(SourceKind::Raw.agrees_with("image/x-sony-arw"));
		// A png/gif recorded as raw is a failed probe, not a disguise — boot
		// must forget it so the file gets measured again
		assert!(!SourceKind::Raw.agrees_with("image/png"));
		assert!(!SourceKind::Raw.agrees_with("image/gif"));
		assert!(!SourceKind::Raw.agrees_with("video/mp4"));
		// heic/cr2 are raws by mime alone
		assert_eq!(SourceKind::from_mime("image/heif"), SourceKind::Raw);
		assert_eq!(SourceKind::from_mime("image/x-canon-cr2"), SourceKind::Raw);
		assert_eq!(SourceKind::from_mime("image/tiff"), SourceKind::Raster);
	}

	#[test]
	fn documents_are_probed_for_their_page_count() {
		let dir = tmp("pages");
		let path = dir.join("pages.pdf");
		std::fs::write(
			&path,
			concat!(
				"%PDF-1.4\n",
				"1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n",
				"2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n",
				"3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]>>endobj\n",
				"trailer<</Root 1 0 R>>\n"
			),
		)
		.unwrap();
		let probe = probe_path(&path, "application/pdf", None).unwrap();
		assert_eq!(probe.kind, SourceKind::Document);
		// A page has no pixel size, so that's deliberately all we record
		assert_eq!(probe.dims(), None);
		if extract::available("pdfinfo") {
			assert_eq!(probe.pages, Some(1));
		}
	}

	#[test]
	fn container_dates_parse_and_refuse_garbage() {
		assert_eq!(iso_secs("2019-07-12T18:30:00.000000Z"), Some(1_562_956_200));
		// The date alone still answers midnight
		assert_eq!(iso_secs("2019-07-12"), Some(1_562_889_600));
		assert_eq!(iso_secs("not a date"), None);
		assert_eq!(iso_secs("1969-12-31T23:00:00Z"), None, "pre-epoch refused");
	}

	#[test]
	fn frame_rates_are_rationals() {
		assert_eq!(parse_rate("30"), Some(30.0));
		assert_eq!(
			parse_rate("30000/1001").map(|f| (f * 100.).round()),
			Some(2997.)
		);
		// Streams without a rate report 0/0 — not a rate of zero, no rate at all
		assert_eq!(parse_rate("0/0"), None);
		assert_eq!(parse_rate("25/0"), None);
		assert_eq!(parse_rate("banana"), None);
	}

	// ── media #5 — phash ──────────────────────────────────────────────

	/// A diagonal gradient: distinctive enough that another picture won't
	/// hash the same by accident, plain enough that a lossless re-encode
	/// reproduces its pixels exactly.
	fn gradient(w: u32, h: u32) -> image::RgbImage {
		image::ImageBuffer::from_fn(w, h, |x, y| {
			let v = (((x + y) * 255) / (w + h)) as u8;
			image::Rgb([v, v, v])
		})
	}

	fn hamming(a: u64, b: u64) -> u32 { (a ^ b).count_ones() }

	#[test]
	fn a_dhash_is_stable_across_a_reprobe_and_a_lossless_reencode() {
		let dir = tmp("phash_stable");
		let img = gradient(64, 64);
		let png = dir.join("shot.png");
		img.save(&png).unwrap();

		let first = probe_path(&png, "image/png", None).unwrap().phash;
		assert!(first.is_some(), "a raster gets a phash");
		let second = probe_path(&png, "image/png", None).unwrap().phash;
		assert_eq!(first, second, "re-probing the same bytes hashes the same");

		// A lossless re-encode of the same picture — same pixels, a
		// different container — must not move the hash
		let bmp = dir.join("shot.bmp");
		img.save(&bmp).unwrap();
		let reencoded = probe_path(&bmp, "image/bmp", None).unwrap().phash;
		assert_eq!(first, reencoded, "a lossless re-encode keeps the hash");
	}

	#[test]
	fn near_duplicate_pictures_hash_close_unrelated_ones_dont() {
		let dir = tmp("phash_distance");
		let base = gradient(64, 64);
		let base_path = dir.join("base.png");
		base.save(&base_path).unwrap();

		// A re-save with a little per-pixel jitter — the same shot, not the
		// same bytes: a phone's recompress, not a byte-identical copy
		let jittered = image::ImageBuffer::from_fn(64, 64, |x, y| {
			let v = base.get_pixel(x, y).0[0] as i16;
			let n = ((x * 7 + y * 13) % 5) as i16 - 2; // -2..=2, zero-mean
			image::Rgb([(v + n).clamp(0, 255) as u8; 3])
		});
		let jittered_path = dir.join("jittered.png");
		jittered.save(&jittered_path).unwrap();

		// A different picture entirely: the gradient runs the other axis
		let unrelated = image::ImageBuffer::from_fn(64, 64, |_x, y| {
			let v = ((y * 255) / 63) as u8;
			image::Rgb([v, v, v])
		});
		let unrelated_path = dir.join("unrelated.png");
		unrelated.save(&unrelated_path).unwrap();

		let base_hash = probe_path(&base_path, "image/png", None)
			.unwrap()
			.phash
			.unwrap();
		let near_hash = probe_path(&jittered_path, "image/png", None)
			.unwrap()
			.phash
			.unwrap();
		let unrelated_hash = probe_path(&unrelated_path, "image/png", None)
			.unwrap()
			.phash
			.unwrap();

		let near_dist = hamming(base_hash, near_hash);
		let unrelated_dist = hamming(base_hash, unrelated_hash);
		assert!(
			near_dist <= 8,
			"a re-saved near-duplicate should hash close: {near_dist} bits apart"
		);
		assert!(
			unrelated_dist >= 24,
			"an unrelated picture should hash far: only {unrelated_dist} bits apart"
		);
		assert!(
			unrelated_dist > near_dist,
			"the near-duplicate must be closer than the unrelated shot"
		);
	}

	#[test]
	fn a_non_image_records_no_phash_and_is_never_retried() {
		let dir = tmp("phash_none");
		let path = dir.join("notes.bin");
		std::fs::write(&path, b"binary blob, not a picture").unwrap();
		let probe = probe_path(&path, "application/octet-stream", None).unwrap();
		assert_eq!(probe.kind, SourceKind::Unknown);
		assert_eq!(probe.phash, None, "nothing here for a dHash to measure");
		assert!(
			probe.phash_read,
			"the pass ran and found nothing — not retried forever"
		);
	}

	/// A record probed before the phash field existed — every raster
	/// uploaded before this ask landed — gets one more visit from the
	/// sweep, for the phash alone: everything else it already had stands.
	#[tokio::test]
	async fn the_sweep_revisits_rasters_that_never_had_a_phash() {
		use std::sync::{Arc, RwLock};

		use crate::db::Media;
		crate::test_env::init();
		crate::test_env::own_home();

		let dir = tmp("phash_sweep");
		let img_path = dir.join("old.png");
		gradient(64, 64).save(&img_path).unwrap();
		let bytes = std::fs::read(&img_path).unwrap();

		let mut meta = FileMeta::from(&bytes);
		let blob = crate::db::blobs::path(&meta.b3().unwrap());
		std::fs::create_dir_all(blob.parent().unwrap()).unwrap();
		std::fs::write(&blob, &bytes).unwrap();
		// The probe an older binary recorded: dims and dates, no phash yet
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Raster,
			width: Some(64),
			height: Some(64),
			date_read: true,
			tags_read: true,
			..Default::default()
		}));
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = db.rlock().new_id().unwrap();
		db.wlock().add(
			Media {
				id,
				name: "old.png".into(),
				meta,
				..Default::default()
			},
			"anna".into(),
		);
		assert_eq!(db.rlock().unprobed(), vec![id], "it's owed a phash visit");

		let (tx, mut rx) = tokio::sync::broadcast::channel(8);
		let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(());
		let sweep = {
			let db = db.clone();
			tokio::spawn(async move { probe_sweep(db, tx, &mut shutdown_rx).await })
		};
		let heard = tokio::time::timeout(Duration::from_secs(20), rx.recv())
			.await
			.expect("the sweep reaches the record")
			.unwrap();
		assert_eq!(heard.message.resource, format!("media/{id}"));
		shutdown_tx.send(()).unwrap();
		sweep.await.unwrap();

		let m = db.rlock().get(id).unwrap();
		let m = m.rlock();
		let probe = m.meta.probe.as_ref().unwrap();
		assert!(probe.phash.is_some(), "the phash joined");
		assert!(probe.phash_read);
		assert_eq!(probe.dims(), Some((64, 64)), "the old facts still stand");
		assert!(db.rlock().unprobed().is_empty(), "once is enough");
	}

	/// The raster hash and the "rendered" hash are the same math — a
	/// display raster with no orientation to bake hashes identically
	/// either way this crate reaches it.
	#[test]
	fn phash_of_rendered_agrees_with_the_probes_own_dhash() {
		let dir = tmp("phash_rendered_agrees");
		let png = dir.join("shot.png");
		gradient(64, 64).save(&png).unwrap();
		let from_probe = probe_path(&png, "image/png", None).unwrap().phash;
		let from_render = phash_of_rendered(&png);
		assert!(from_render.is_some());
		assert_eq!(from_probe, from_render);
	}

	/// The carried finding's fix, at the unit that matters: a record whose
	/// probe already says `Raw` (a HEIC or camera raw — the probe pass
	/// never shells out to the external converter those kinds need, so it
	/// never gets one) learns a phash the moment a display raster renders
	/// for it — the conversion path's hook, exercised directly. Nothing
	/// happens for a kind that already got its phash at probe time
	/// (`Raster`), and nothing happens twice.
	#[test]
	fn a_raw_records_phash_learns_from_its_first_rendered_raster() {
		use std::sync::{Arc, RwLock};

		let dir = tmp("phash_learn_from_render");
		let rendered = dir.join("thumb.webp");
		gradient(32, 32).save(&rendered).unwrap();
		let expected = phash_of_rendered(&rendered).unwrap();

		let mut meta = FileMeta::from(&vec![1u8, 2, 3]);
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Raw,
			..Default::default()
		}));
		let media: LockedAtomic<Media> = Arc::new(RwLock::new(Media {
			meta,
			..Default::default()
		}));
		let mut meta_out = FileMeta::from(&vec![4u8, 5, 6]);
		meta_out._type = "image/webp".into();
		learn_phash_from_render(&media, &rendered, &meta_out);
		assert_eq!(
			media.rlock().meta.probe.as_ref().unwrap().phash,
			Some(expected)
		);

		// A second render (a different version, same source) doesn't
		// overwrite an existing phash — it's a "first render" fact, not a
		// maintained one
		let other = dir.join("other.webp");
		gradient(8, 8).save(&other).unwrap();
		learn_phash_from_render(&media, &other, &meta_out);
		assert_eq!(
			media.rlock().meta.probe.as_ref().unwrap().phash,
			Some(expected),
			"already has one — not re-learned from a different render"
		);
	}

	/// A plain raster's probe already has its phash from probe time — the
	/// render hook is a no-op for it, so a thumbnail build never redoes
	/// work the probe pass already did.
	#[test]
	fn a_raster_records_phash_is_untouched_by_the_render_hook() {
		use std::sync::{Arc, RwLock};

		let dir = tmp("phash_learn_skips_raster");
		let rendered = dir.join("thumb.webp");
		gradient(16, 16).save(&rendered).unwrap();

		let mut meta = FileMeta::from(&vec![1u8, 2, 3]);
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Raster,
			phash: None,
			..Default::default()
		}));
		let media: LockedAtomic<Media> = Arc::new(RwLock::new(Media {
			meta,
			..Default::default()
		}));
		let mut meta_out = FileMeta::from(&vec![4u8, 5, 6]);
		meta_out._type = "image/webp".into();
		learn_phash_from_render(&media, &rendered, &meta_out);
		assert_eq!(
			media.rlock().meta.probe.as_ref().unwrap().phash,
			None,
			"a plain raster's phash comes from the probe pass, not this hook"
		);
	}

	/// **A failed re-probe keeps the facts and asks again** — the sweep's own
	/// contract ("the facts already on it stand"), which the join used to
	/// break: `probe_av` answering `None` (a blob evicted or
	/// orphan-collected, a blind holder without the bytes, an ffprobe
	/// timeout) became `Probe::default()` written over the standing tags and
	/// date, with every half marked read — so `unprobed` never came back and
	/// the facts were gone for good.
	#[test]
	fn a_failed_re_probe_keeps_the_facts_and_asks_again() {
		use std::sync::{Arc, RwLock};

		crate::test_env::init();
		crate::test_env::own_home();

		let mut meta = FileMeta::from(&vec![1u8, 2, 3]);
		meta._type = "audio/mpeg".into();
		// The probe an older binary recorded: the track's facts, no pass
		// marked done yet (which is why the sweep owes it a visit)
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Audio,
			title: Some("A Song".into()),
			artist: Some("A Band".into()),
			album: Some("A Record".into()),
			taken: Some(1_663_059_384),
			..Default::default()
		}));
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = db.rlock().new_id().unwrap();
		db.wlock().add(
			Media {
				id,
				name: "song.mp3".into(),
				meta,
				..Default::default()
			},
			"anna".into(),
		);
		assert_eq!(db.rlock().unprobed(), vec![id], "it's owed a visit");

		// The look that failed at the source: nothing came back at all
		let m = db.rlock().get(id).unwrap();
		assert!(
			!join(m.wlock().meta.probe.as_mut().unwrap(), None),
			"a failed visit moves nothing"
		);

		let m = m.rlock();
		let probe = m.meta.probe.as_ref().unwrap();
		assert_eq!(probe.taken, Some(1_663_059_384), "the date stands");
		assert_eq!(probe.title.as_deref(), Some("A Song"), "the tags stand");
		assert_eq!(probe.artist.as_deref(), Some("A Band"));
		assert_eq!(probe.album.as_deref(), Some("A Record"));
		assert!(
			!probe.date_read && !probe.tags_read,
			"a visit that read nothing settles no half"
		);
		drop(m);
		assert_eq!(db.rlock().unprobed(), vec![id], "the pass asks again");
	}

	/// **A raw keeps the phash its render learned** — the upgrade road: the
	/// old binary learned a raw's phash from its first rendered raster
	/// ([`learn_phash_from_render`]) but left `phash_read` false, and the
	/// boot sweep then wrote the probe's own `None` over it (a raw's probe
	/// never computes one) while marking the half read. The render settles
	/// that half now, a date visit may not blank what it settled, and the
	/// phash branch is Raster-only as its comment always claimed.
	#[test]
	fn a_raws_render_learned_phash_survives_the_join() {
		use std::sync::{Arc, RwLock};

		let dir = tmp("raw_phash_join");
		let rendered = dir.join("thumb.webp");
		gradient(32, 32).save(&rendered).unwrap();

		// The one road that gives a raw a phash: the render hook
		let mut meta = FileMeta::from(&vec![1u8, 2, 3]);
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Raw,
			..Default::default()
		}));
		let learned_from: LockedAtomic<Media> = Arc::new(RwLock::new(Media {
			meta,
			..Default::default()
		}));
		let mut meta_out = FileMeta::from(&vec![4u8, 5, 6]);
		meta_out._type = "image/webp".into();
		learn_phash_from_render(&learned_from, &rendered, &meta_out);
		let learned = {
			let m = learned_from.rlock();
			let probe = m.meta.probe.as_ref().unwrap();
			assert!(probe.phash_read, "the render settles the half");
			probe.phash.expect("the render's raster hashes")
		};

		// The row an updated box carries: the phash learned, the flag the old
		// binary left it with — and the date the sweep is still owed
		let mut meta = learned_from.rlock().meta.clone();
		meta.probe.as_mut().unwrap().phash_read = false;
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = db.rlock().new_id().unwrap();
		db.wlock().add(
			Media {
				id,
				name: "IMG_0001.CR2".into(),
				meta,
				..Default::default()
			},
			"anna".into(),
		);
		assert_eq!(db.rlock().unprobed(), vec![id], "the date is owed");

		// A raw's own look: the header date, and no phash at all
		let fresh = Probe {
			kind: SourceKind::Raw,
			taken: Some(1_663_059_384),
			date_read: true,
			tags_read: true,
			phash_read: true,
			..Default::default()
		};
		let m = db.rlock().get(id).unwrap();
		assert!(
			join(m.wlock().meta.probe.as_mut().unwrap(), Some(fresh)),
			"the date joins"
		);
		{
			let m = m.rlock();
			let probe = m.meta.probe.as_ref().unwrap();
			assert_eq!(probe.phash, Some(learned), "the render's phash stands");
			assert!(!probe.phash_read, "and the look did not claim the half");
			assert_eq!(probe.taken, Some(1_663_059_384), "the date joined");
		}
		assert!(db.rlock().unprobed().is_empty(), "the date half is settled");
	}

	/// **The sweep's own road over a render-learned phash.** The join above is
	/// the unit; this drives the pass end to end: a raw that owes a date
	/// visit, carrying a phash the conversion lane learned from its first
	/// render, keeps that phash and comes out with the date half settled —
	/// the phash half never claimed by a probe that cannot compute one.
	#[tokio::test]
	async fn the_sweep_keeps_a_raws_render_learned_phash() {
		use std::sync::{Arc, RwLock};

		crate::test_env::init();
		crate::test_env::own_home();

		let bytes = cr2_with_taken("2022:09:13 08:56:24");
		let mut meta = FileMeta::from(&bytes);
		let blob = crate::db::blobs::path(&meta.b3().unwrap());
		std::fs::create_dir_all(blob.parent().unwrap()).unwrap();
		std::fs::write(&blob, &bytes).unwrap();
		// The probe an older binary recorded: the kind, a phash learned from
		// a render, and never a date
		meta.probe = Some(Box::new(Probe {
			kind: SourceKind::Raw,
			phash: Some(0x1234_5678_9abc_def0),
			..Default::default()
		}));
		let db: LockedAtomic<DB> = Arc::new(RwLock::new(DB::default()));
		let id = db.rlock().new_id().unwrap();
		db.wlock().add(
			Media {
				id,
				name: "IMG_8930.CR2".into(),
				meta,
				..Default::default()
			},
			"anna".into(),
		);
		assert_eq!(db.rlock().unprobed(), vec![id], "it's owed a date visit");

		let (tx, mut rx) = tokio::sync::broadcast::channel(8);
		let (shutdown_tx, mut shutdown_rx) = tokio::sync::watch::channel(());
		let sweep = {
			let db = db.clone();
			tokio::spawn(async move { probe_sweep(db, tx, &mut shutdown_rx).await })
		};
		let heard = tokio::time::timeout(Duration::from_secs(20), rx.recv())
			.await
			.expect("the sweep reaches the record")
			.unwrap();
		assert_eq!(heard.message.resource, format!("media/{id}"));
		shutdown_tx.send(()).unwrap();
		sweep.await.unwrap();

		let m = db.rlock().get(id).unwrap();
		let m = m.rlock();
		let probe = m.meta.probe.as_ref().unwrap();
		assert_eq!(
			probe.phash,
			Some(0x1234_5678_9abc_def0),
			"the render-learned phash stands"
		);
		assert!(!probe.phash_read, "no visit claimed the phash half");
		assert_eq!(probe.taken, Some(1_663_059_384), "the date joined");
	}
}
