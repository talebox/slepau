//! The extractor registry: which converter can open a source kind, and which
//! of them this box actually has.
//!
//! Availability is probed once per process from the `PATH`, so installing a
//! tool gains a source kind with no code change — and a missing tool is a
//! planner `Invalid` at request time, never a recorded error, so the request
//! starts working the moment the binary appears (see the error lifecycle in
//! `docs/kurji_planner.md`).
//!
//! Hardware encoders live here for the same reason: version keys name codec
//! *families*, so *which* encoder builds one is a capability question — and
//! it's answered by running the encoder once, not by parsing `ffmpeg
//! -encoders` (which only proves the build has the code, not that the box has
//! the silicon or the permissions on `/dev/dri`).

use std::{collections::HashMap, sync::Mutex};

use common::utils::MutexRecover;
use image::ImageFormat;
use lazy_static::lazy_static;
use log::info;

use super::{plan, probe::SourceKind, tool};

/// Every converter we know how to drive.
const TOOLS: &[&str] = &[
	"ffmpeg",
	"ffprobe",
	"pdfinfo",
	"pdftoppm",
	"pdftotext",
	"mutool",
	"rsvg-convert",
	"resvg",
	"heif-convert",
	"dcraw_emu",
	"magick",
];

/// Codec families a hardware encoder may be tried for.
const HW_FAMILIES: &[&str] = &["h264", "hevc", "av1", "vp9", "vp8"];

lazy_static! {
	static ref AVAILABLE: Vec<&'static str> = {
		let found: Vec<&'static str> = TOOLS.iter().copied().filter(|t| in_path(t)).collect();
		info!("Converters found: {}.", found.join(", "));
		found
	};
	/// `KURJI_MEDIA_HW_ENCODE=0` (or `off`/`false`) keeps every encode on
	/// the CPU; anything else lets the capability probe decide. Read
	/// through `crate::var` like every other knob, so the `KURJI_` prefix
	/// works and the bare name stays the documented fallback
	/// ([`common::conf::Conf::var`]'s rule).
	static ref HW_ENABLED: bool = !matches!(
		crate::var("MEDIA_HW_ENCODE").unwrap_or_default().as_str(),
		"0" | "off" | "false"
	);
	/// One probe per codec family, memoized: hardware doesn't appear mid-process.
	static ref CHOSEN: Mutex<HashMap<String, Encoder>> = Default::default();
}

/// Forces the capability scan at boot, so the planner only ever reads memory.
pub fn probe_capabilities() { lazy_static::initialize(&AVAILABLE); }

/// Is this converter installed?
pub fn available(tool: &str) -> bool { AVAILABLE.iter().any(|t| *t == tool) }

/// A tiny `which`. Cheaper and less surprising than spawning every candidate
/// with a `--version` flag it may not have (`dcraw_emu` prints its usage and
/// exits non-zero).
fn in_path(tool: &str) -> bool {
	std::env::var_os("PATH").map_or(false, |paths| {
		std::env::split_paths(&paths).any(|dir| dir.join(tool).is_file())
	})
}

/// Who opens a source file.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opener {
	/// The in-process `image` crate, with the format it will read
	Image(ImageFormat),
	/// An external tool, writing an intermediate raster
	Tool(&'static str),
	/// ffmpeg: video frames, storyboard sheets, audio waveforms
	Ffmpeg,
	/// Nothing on this box can read it
	None,
}

/// The external tools that can open `kind`, best first — the registry's one
/// table, whether or not this box has them. [`opener`] picks the first one
/// installed; [`fallback`] hands the executor the next when that one
/// couldn't read the file.
fn candidates(kind: SourceKind, mime: &str) -> &'static [&'static str] {
	match kind {
		// A psd, a jxr or a djvu is still a picture; ImageMagick opens what
		// the in-process decoder can't
		SourceKind::Raster => &["magick"],
		// heic/avif are hevc/av1 stills in a heif box, so libheif reads them and
		// libraw doesn't
		SourceKind::Raw if is_heif(mime) => &["heif-convert", "magick"],
		// Camera raw: libraw's sample binary, or ImageMagick delegating to it.
		// ImageMagick second on purpose — a plain tiff the in-process reader
		// choked on wears the same header, and libraw refuses it ("not RAW")
		SourceKind::Raw if is_camera_raw(mime) => &["dcraw_emu", "magick"],
		// Whatever else the raster reader couldn't even measure — a psd, a jxr, a
		// corrupt png. ImageMagick is the only one worth asking.
		SourceKind::Raw => &["magick"],
		SourceKind::Vector => &["rsvg-convert", "resvg"],
		SourceKind::Document => &["pdftoppm", "mutool"],
		SourceKind::Video | SourceKind::Audio | SourceKind::Unknown => &[],
	}
}

/// The tools that can turn a document into *words*, best first — the same
/// registry question as [`candidates`], asked about text instead of pages.
///
/// A different binary for a different answer: `pdftoppm` draws a page,
/// `pdftotext` reads the whole document and writes its words, one form feed
/// (poppler's own page marker) between pages. `None` is the usual `Invalid`
/// at plan time, so a box without poppler degrades with a sentence rather
/// than a broken conversion.
const TEXT_TOOLS: &[&str] = &["pdftotext"];

/// Which converter opens `kind`, given the source's mime.
///
/// This is the whole registry: a pdf page, a waveform, an svg render and a
/// video frame are all `Transcode` to `image/webp` — they differ only in which
/// arm of this match the executor dispatches to.
pub fn opener(kind: SourceKind, mime: &str) -> Opener {
	match kind {
		SourceKind::Raster => match raster_format(mime) {
			Some(format) => Opener::Image(format),
			None => first_of(candidates(kind, mime)),
		},
		SourceKind::Raw | SourceKind::Vector | SourceKind::Document => {
			first_of(candidates(kind, mime))
		},
		// ffmpeg isn't driven like the one-shot extractors — it has its own filter
		// graph and its own timeouts — so it gets its own variant
		SourceKind::Video | SourceKind::Audio if available("ffmpeg") => Opener::Ffmpeg,
		SourceKind::Video | SourceKind::Audio | SourceKind::Unknown => Opener::None,
	}
}

/// The next installed converter after `failed`, when `failed` couldn't open
/// the source — a tiff dcraw calls "not RAW" is ImageMagick's to read, a pdf
/// poppler chokes on may still render in mupdf. `None` once the box has run
/// out of them.
pub fn fallback(kind: SourceKind, mime: &str, failed: &str) -> Option<&'static str> {
	candidates(kind, mime)
		.iter()
		.copied()
		.skip_while(|t| *t != failed)
		.skip(1)
		.find(|t| available(t))
}

/// Who reads `kind`'s words, when the request asked for text instead of a
/// picture. The counterpart of [`opener`]: one table per shape of answer,
/// and only a document has words to read today.
pub fn text_opener(kind: SourceKind) -> Option<&'static str> {
	match kind {
		SourceKind::Document => TEXT_TOOLS.iter().copied().find(|t| available(t)),
		_ => None,
	}
}

/// Can this box read `kind` as text at all? The planner's capability check
/// for `type=text/plain` — the same rule as [`supports`]: no reader is a
/// 400 that starts working the moment the binary is installed.
pub fn supports_text(kind: SourceKind) -> bool { text_opener(kind).is_some() }

/// Can this box convert `kind` at all? The planner's capability check.
pub fn supports(kind: SourceKind, mime: &str) -> bool {
	opener(kind, mime) != Opener::None
}

fn first_of(candidates: &[&'static str]) -> Opener {
	candidates
		.iter()
		.copied()
		.find(|t| available(t))
		.map_or(Opener::None, Opener::Tool)
}

/// Is this a heif-family still (heic, avif)?
pub fn is_heif(mime: &str) -> bool {
	mime.starts_with("image/heif") || mime.starts_with("image/heic") || mime == "image/avif"
}

/// Does this mime mean sensor data?
///
/// Includes `image/tiff`, but only ever reached for a tiff the in-process reader
/// *failed* on — which is exactly the disguise most camera raws wear (a DNG, a
/// NEF and an ARW all show a tiff header to a magic-byte detector).
pub fn is_camera_raw(mime: &str) -> bool {
	mime == "image/tiff" || mime.starts_with("image/x-")
}

/// Raster formats the in-process `image` crate can both read and write with the
/// features we build.
///
/// An allowlist, deliberately not `ImageFormat::from_mime_type`: that maps
/// `image/avif` onto a format whose codec isn't compiled in. The planner uses
/// this to answer "can this kind produce that target?", and a wrong *yes* is a
/// recorded conversion error instead of an honest 400.
pub fn raster_format(mime: &str) -> Option<ImageFormat> {
	Some(match mime {
		"image/png" => ImageFormat::Png,
		"image/jpeg" => ImageFormat::Jpeg,
		"image/webp" => ImageFormat::WebP,
		"image/gif" => ImageFormat::Gif,
		"image/bmp" => ImageFormat::Bmp,
		"image/tiff" => ImageFormat::Tiff,
		"image/vnd.microsoft.icon" | "image/x-icon" => ImageFormat::Ico,
		"image/qoi" => ImageFormat::Qoi,
		"image/x-portable-anymap" | "image/x-portable-pixmap" => ImageFormat::Pnm,
		_ => return None,
	})
}

/// `type=auto`: let the client's `Accept` pick the output format.
pub const TYPE_AUTO: &str = "auto";

/// The one text a document's words can be written as.
///
/// An allowlist of one, for [`raster_format`]'s reason: poppler writes plain
/// text and nothing else, so a key that said `text/markdown` would lie about
/// the artifact behind it.
pub const TYPE_TEXT: &str = "text/plain";

/// Is this a target a document's words can be served as?
pub fn is_text(mime: &str) -> bool { mime == TYPE_TEXT }

/// What `type=auto` may resolve to, best first.
///
/// Capability-driven, and that's the whole point: browsers put `image/avif`
/// *first* in their `Accept`, and we can't encode one (see [`raster_format`]) —
/// offering it would turn a content negotiation into a 400. Adding a format here
/// means adding it to `raster_format` first.
const OFFERED: &[&str] = &["image/webp", "image/jpeg", "image/png"];
/// A client that accepts none of what we can produce still asked for a picture.
/// Jpeg decodes everywhere; a 406 would just be a broken `<img>` with extra
/// steps.
const OFFERED_FALLBACK: &str = "image/jpeg";

/// The best raster type we can produce that this `Accept` header wants.
///
/// Quality values are honoured (`q=0` excludes), and the most *specific*
/// matching range wins per candidate — `image/webp;q=0, image/*` means "any image
/// but webp", not "webp at 1.0". Ties go to our own order, since between two
/// equally acceptable formats the choice is ours to make.
pub fn negotiate_raster(accept: &str) -> &'static str {
	let ranges: Vec<(&str, f32)> = accept
		.split(',')
		.filter_map(|part| {
			let mut params = part.split(';');
			let range = params.next()?.trim();
			if range.is_empty() {
				return None;
			}
			let q = params
				.find_map(|p| p.trim().strip_prefix("q=")?.parse::<f32>().ok())
				.unwrap_or(1.0);
			Some((range, q))
		})
		.collect();
	let quality = |mime: &str| {
		let top = format!("{}/*", mime.split('/').next().unwrap_or_default());
		let mut best = (0u8, 0f32);
		for (range, q) in &ranges {
			let specificity = if *range == mime {
				3
			} else if *range == top {
				2
			} else if *range == "*/*" {
				1
			} else {
				0
			};
			if specificity > best.0 {
				best = (specificity, *q);
			}
		}
		best.1
	};
	let mut chosen: Option<(&'static str, f32)> = None;
	for mime in OFFERED {
		let q = quality(mime);
		// Strictly greater, so the first of equally-acceptable formats wins
		if q > 0. && chosen.map_or(true, |(_, best)| q > best) {
			chosen = Some((mime, q));
		}
	}
	chosen.map_or(OFFERED_FALLBACK, |(mime, _)| mime)
}

/// The intermediate an external converter writes: dcraw speaks TIFF, everything
/// else PNG.
pub fn intermediate(tool: &str) -> (&'static str, ImageFormat) {
	match tool {
		"dcraw_emu" => ("tiff", ImageFormat::Tiff),
		_ => ("png", ImageFormat::Png),
	}
}

/// The encoder that will build a codec family, plus what the command line needs
/// around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Encoder {
	pub name: String,
	/// VAAPI opens a render node before the input, and needs the frames uploaded
	/// to it at the end of the filter graph
	pub vaapi_device: Option<String>,
}
impl Encoder {
	fn sw(family: &str) -> Self {
		Self {
			name: plan::encoder_for(family).to_string(),
			vaapi_device: None,
		}
	}
}

/// Which encoder builds `family` — hardware, if this box proves it can.
///
/// Version keys name families (`c_v=h264`), so this is the executor's decision
/// and the artifact contract is untouched: same codec, same container, same key,
/// several times the throughput. The cost is quality-per-bit, which is the right
/// trade for capped-bitrate viewing copies and exactly the wrong one for
/// archival — and originals are never re-encoded anyway.
pub fn video_encoder(family: &str) -> Encoder {
	let family = plan::codec_family(family);
	if !*HW_ENABLED || !HW_FAMILIES.contains(&family) {
		return Encoder::sw(family);
	}
	CHOSEN
		.mlock()
		.entry(family.to_string())
		.or_insert_with(|| probe_hw(family).unwrap_or_else(|| Encoder::sw(family)))
		.clone()
}

fn probe_hw(family: &str) -> Option<Encoder> {
	if !available("ffmpeg") {
		return None;
	}
	let candidates = render_nodes()
		.into_iter()
		.map(|device| Encoder {
			name: format!("{family}_vaapi"),
			vaapi_device: Some(device),
		})
		// NVENC takes software frames directly, so it needs no device and no
		// upload. QSV is deliberately absent: on Linux, Intel hardware is
		// reachable through VAAPI, and a third code path buys nothing.
		.chain([Encoder {
			name: format!("{family}_nvenc"),
			vaapi_device: None,
		}]);
	for candidate in candidates {
		if test_encode(&candidate) {
			info!("Hardware encoder for {family}: {}.", candidate.name);
			return Some(candidate);
		}
	}
	None
}

fn render_nodes() -> Vec<String> {
	let mut nodes: Vec<String> = std::fs::read_dir("/dev/dri")
		.into_iter()
		.flatten()
		.flatten()
		.map(|entry| entry.path().to_string_lossy().to_string())
		.filter(|path| path.contains("renderD"))
		.collect();
	nodes.sort();
	nodes
}

/// One frame, with the exact flags a real conversion would use.
fn test_encode(encoder: &Encoder) -> bool {
	let mut command = tool::niced("ffmpeg");
	command.args(["-y", "-nostdin", "-v", "error"]);
	if let Some(device) = &encoder.vaapi_device {
		command.args(["-vaapi_device", device]);
	}
	command.args([
		"-f",
		"lavfi",
		"-i",
		"testsrc=duration=0.1:size=64x64:rate=10",
	]);
	if encoder.vaapi_device.is_some() {
		command.args(["-vf", "format=nv12,hwupload"]);
	}
	command.args(["-c:v", &encoder.name, "-f", "null", "-"]);
	tool::run(command, tool::PROBE).map_or(false, |out| out.status.success())
}

#[cfg(test)]
mod test {
	use super::*;

	#[test]
	fn ffmpeg_is_found_in_the_path() {
		// ffmpeg is a required system dependency; if it's missing here, the rest
		// of this module's contract can't be tested either
		assert_eq!(available("ffmpeg"), in_path("ffmpeg"));
		assert!(!available("definitely-not-a-real-converter"));
	}

	#[test]
	fn openers_follow_the_registry() {
		// The in-process decoder handles what it can read...
		assert_eq!(
			opener(SourceKind::Raster, "image/png"),
			Opener::Image(ImageFormat::Png)
		);
		// ...and hands the rest to a tool, if there is one
		let psd = opener(SourceKind::Raster, "image/vnd.adobe.photoshop");
		assert_eq!(
			psd,
			if available("magick") {
				Opener::Tool("magick")
			} else {
				Opener::None
			}
		);
		// avif/heic are heif stills, never libraw's job
		assert!(is_heif("image/avif") && is_heif("image/heif"));
		assert!(!is_heif("image/x-canon-cr2"));
		if available("heif-convert") {
			assert_eq!(
				opener(SourceKind::Raw, "image/heif"),
				Opener::Tool("heif-convert")
			);
		}
		if available("dcraw_emu") {
			assert_eq!(
				opener(SourceKind::Raw, "image/x-canon-cr2"),
				Opener::Tool("dcraw_emu")
			);
		}
		assert_eq!(opener(SourceKind::Unknown, "application/zip"), Opener::None);
	}

	/// The text half of the registry: the same question as [`opener`], and
	/// the same rule — a box without the binary answers `None`, and the
	/// planner turns that into a sentence.
	#[test]
	fn words_have_their_own_reader() {
		assert_eq!(
			text_opener(SourceKind::Document),
			available("pdftotext").then_some("pdftotext")
		);
		assert_eq!(supports_text(SourceKind::Document), available("pdftotext"));
		// Nothing else has words to read: a picture is a picture, and a video's
		// frames are the picture path's business
		for kind in [
			SourceKind::Raster,
			SourceKind::Raw,
			SourceKind::Vector,
			SourceKind::Video,
			SourceKind::Audio,
			SourceKind::Unknown,
		] {
			assert_eq!(text_opener(kind), None, "{kind:?} has no words to read");
		}
		// One text target, and it is the plain one: poppler writes nothing else
		assert!(is_text(TYPE_TEXT));
		assert!(!is_text("text/markdown"));
	}

	#[test]
	fn a_tool_that_cant_read_the_file_hands_over_to_the_next() {
		// A tiff libraw refuses is ImageMagick's turn — when the box has it
		assert_eq!(
			fallback(SourceKind::Raw, "image/tiff", "dcraw_emu"),
			available("magick").then_some("magick")
		);
		// The last candidate has nobody behind it; nor does a tool that was
		// never in the list for that kind
		assert_eq!(fallback(SourceKind::Raw, "image/tiff", "magick"), None);
		assert_eq!(fallback(SourceKind::Raw, "image/heif", "dcraw_emu"), None);
		assert_eq!(fallback(SourceKind::Video, "video/mp4", "ffmpeg"), None);
	}

	#[test]
	fn raster_formats_are_an_allowlist() {
		assert_eq!(raster_format("image/webp"), Some(ImageFormat::WebP));
		// `ImageFormat::from_mime_type` says Avif here; we don't build its codec
		assert_eq!(raster_format("image/avif"), None);
		assert_eq!(raster_format("image/svg+xml"), None);
	}

	#[test]
	fn auto_negotiates_only_what_we_can_encode() {
		// What Chrome/Firefox actually send. avif is first and we can't make one,
		// so webp is the honest answer — the whole reason this list isn't
		// `ImageFormat::from_mime_type`
		assert_eq!(
			negotiate_raster("image/avif,image/webp,image/apng,*/*;q=0.8"),
			"image/webp"
		);
		// An old client that only knows the classics
		assert_eq!(
			negotiate_raster("image/png,image/jpeg;q=0.9,*/*;q=0.1"),
			"image/png"
		);
		// The most specific matching range decides, so this means "any image but
		// webp", not "webp at 1.0"
		assert_eq!(negotiate_raster("image/webp;q=0, image/*"), "image/jpeg");
		// A wildcard, or no header at all, leaves the choice to us
		assert_eq!(negotiate_raster("*/*"), "image/webp");
		assert_eq!(negotiate_raster(""), OFFERED_FALLBACK);
		// Nothing we can produce is acceptable; a broken `<img>` either way, so
		// send the one every decoder has
		assert_eq!(negotiate_raster("text/html"), OFFERED_FALLBACK);
		// Everything offered has to be encodable, or `auto` would 400
		assert!(OFFERED.iter().all(|m| raster_format(m).is_some()));
		assert!(raster_format(OFFERED_FALLBACK).is_some());
	}

	#[test]
	fn encoders_fall_back_to_software() {
		// Whatever this box has, a family always resolves to *some* encoder, and
		// a non-hardware family is never probed
		assert_eq!(video_encoder("copy").name, "copy");
		assert_eq!(video_encoder("libmp3lame").name, "libmp3lame");
		let h264 = video_encoder("libx264");
		assert!(
			h264.name == "libx264" || h264.name.starts_with("h264_"),
			"{h264:?}"
		);
		// vaapi is the only variant that needs frames uploaded
		assert_eq!(h264.vaapi_device.is_some(), h264.name.ends_with("_vaapi"));
		// Memoized: the second call can't disagree with the first
		assert_eq!(video_encoder("h264"), h264);
	}
}
