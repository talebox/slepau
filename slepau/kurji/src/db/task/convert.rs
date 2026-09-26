use std::{
	path::{Path, PathBuf},
	time::Duration,
};

use common::utils::{DbError, LockRecover, LockedAtomic};
use image::{DynamicImage, ImageFormat};
use kurji::CACHE_FOLDER;
use log::{debug, error, info, warn};

use crate::db::{
	DB,
	blobs::fsync_dir,
	extract::{self, Opener},
	meta::{Exif, FileMeta},
	plan::{self, Plan},
	probe::{self, Probe, SourceKind},
	tool,
	version::{Max, Ss, Version, VersionReference},
};

pub(crate) type Converted =
	Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)>;

/// Does conversion, this is the function spawned
/// that actually does the conversion and updates accordingly
///
/// Re-plans against a fresh probe, so decisions are right even when the
/// request-time probe was missing (legacy media) or stale. When the fresh
/// look says no conversion is needed at all, the output is hard-linked
/// instead of transcoded.
///
/// `threads` is the task's slot count in the conversion service: ffmpeg is
/// handed exactly that as `-threads`, or the weighting that bought the slots
/// is undone by ffmpeg's own oversubscription.
pub fn do_convert(
	db: LockedAtomic<DB>,
	_ref: VersionReference,
	threads: usize,
) -> Converted {
	let out_folder = std::path::Path::new(CACHE_FOLDER.as_str());
	// Idempotent: parallel tasks (the worker pool spawns several at once) all
	// race to create the cache folder, and `create_dir` panics on EEXIST.
	std::fs::create_dir_all(out_folder).expect("Should be able to mkdir?");
	let path_in = db.rlock().original_path(_ref.id);
	let path_out = out_folder.join(_ref.filename_out());
	// Written with a `.part` suffix first: a crash never leaves a file that
	// looks complete, the rename is atomic, and cache_sweep reaps leftovers
	let path_part = out_folder.join(format!("{}.part", _ref.filename_out()));

	// What the record already knows about its own bytes. The original is
	// content-addressed, so its hash and size were settled the moment it
	// landed; re-blake3ing the whole file per task was one of the three
	// reads of the source the hardening plan's P6 counted. A phash it
	// already has is the other: the probe only decodes when there is one
	// to learn.
	let (known_b3, known_size, wants_phash) = match db.rlock().get(_ref.id) {
		Some(m) => {
			let m = m.rlock();
			let phash = m.meta.probe.as_ref().and_then(|p| p.phash);
			(m.meta.b3(), Some(m.meta.size), phash.is_none())
		},
		None => (None, None, true),
	};
	let (meta, decoded) = {
		let mut m = match known_b3 {
			Some(b3) => FileMeta::from_path_parts(&path_in, Some(b3), known_size),
			// A record from before the blob store, or none at all: hash it
			None => FileMeta::from_path(&path_in),
		};
		// A whole-file container's EXIF isn't retained (`meta::EXIF_RETAIN_MAX`).
		// This meta is the task's own — dropped with it, never a record's — so
		// the transient look rides it: the probe and the orientation bake
		// (`raster_pass`) both read it.
		if m.exif.is_none() {
			m.exif = Exif::transient_from_path(&path_in).map(Box::new);
		}
		// …and the decode the probe makes for that phash is handed straight
		// to the raster pass, which used to do its own (P6's "decodes twice")
		let (probe, decoded) =
			probe::probe_with_image(&path_in, &m._type, m.exif.as_deref(), wants_phash);
		m.probe = probe.map(Box::new);
		(m, decoded)
	};
	// Write the probe back if the DB didn't have it yet
	if let Some(media) = db.rlock().get(_ref.id) {
		let mut media = media.wlock();
		if media.meta.probe.is_none() && meta.probe.is_some() {
			media.meta.probe = meta.probe.clone();
		}
	}

	let request: Version = (&_ref.version).into();
	let mut plan = {
		let db = db.rlock();
		match db.get(_ref.id) {
			Some(m) => {
				let m = m.rlock();
				plan::plan(&meta, &request, &m.versions)
			},
			// Media deleted mid-flight; convert anyway, the task loop discards it
			None => plan::plan(&meta, &request, &Default::default()),
		}
	};

	// The artifact we were told to reference vanished (a cache wipe mid-flight).
	// Re-plan against *no* index at all: that re-enters `build()`, so the version
	// we produce is exactly the fully-specified one the planner would have
	// produced — anything else and the key would lie about its contents.
	if let Plan::ServeExisting(key) = &plan
		&& !VersionReference::from((_ref.id, key.clone()))
			.path_out()
			.exists()
	{
		plan = plan::plan(&meta, &request, &Default::default());
	}

	let id = _ref.id;
	let built = match plan {
		Plan::Invalid(e) => Err((_ref, e)),
		// The output *is* the original: its probe is the one we just took,
		// so nothing re-reads the file to learn what it already says
		Plan::ServeOriginal => link_or_copy(
			&path_in,
			&path_part,
			&path_out,
			_ref,
			meta.probe.as_deref().cloned(),
		),
		Plan::ServeExisting(key) => {
			let src = VersionReference::from((_ref.id, key)).path_out();
			link_or_copy(&src, &path_part, &path_out, _ref, None)
		},
		Plan::Remux(v) => remux(&meta, &v, &path_in, &path_part, &path_out, _ref),
		// A closure so the `?` below leaves *this arm*, not `do_convert` —
		// the phash step after the match has to run whatever happened
		Plan::Transcode(v) => (|| {
			let (_ref, meta_out, path) = transcode(
				&meta, &v, &path_in, &path_part, &path_out, _ref, threads, decoded,
			)?;
			// Backstop on the pipeline's promise: a viewing copy is never heavier
			// than its source. When the encode comes out at least as big (a
			// well-compressed original, a marginal resize) and nothing about the
			// content changed, the original is strictly better — full quality,
			// fewer bytes — so reference it instead. Only for stills a browser
			// renders as-is; a tiff or a pdf can't stand in for its own preview.
			// And never for a strict ask: that one wants the format, not the
			// lightest bytes (`Version::strict`).
			let displayable = matches!(
				meta._type.as_ref(),
				"image/jpeg" | "image/png" | "image/webp" | "image/gif"
			);
			if displayable && !v.strict && !v.has_transform() && meta_out.size >= meta.size {
				return link_or_copy(
					&path_in,
					&path_part,
					&path_out,
					_ref,
					meta.probe.as_deref().cloned(),
				);
			}
			Ok((_ref, meta_out, path))
		})(),
	};

	// A raw/heic's first display raster is the earliest point the in-process
	// decoder can compute a phash at all (`docs/kurji.md`'s carried finding:
	// the probe pass is raster-only, so a HEIC or a camera raw never got
	// one) — off this build's output, once. It runs here, on the blocking
	// pool that just wrote the file, rather than on the async loop under the
	// DB's read guard where the completion path used to do it (the
	// hardening plan's P4).
	if let Ok((_, meta_out, path)) = &built
		&& let Some(m) = db.rlock().get(id)
	{
		probe::learn_phash_from_render(&m, path, meta_out);
	}
	built
}

/// The request turned out satisfiable by an existing file: reference it
/// instead of transcoding. Hard link (zero extra disk, same volume), copy as
/// a cross-filesystem fallback.
fn link_or_copy(
	src: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	probe: Option<Probe>,
) -> Converted {
	std::fs::remove_file(path_part).ok(); // stale .part from a crash
	let linked = match std::fs::hard_link(src, path_part) {
		Ok(()) => true,
		// Cross-filesystem (the supported HDD-originals/SSD-cache tiering):
		// a copy is real bytes, so it must be counted as such
		Err(_) => {
			std::fs::copy(src, path_part).map_err(|e| {
				(
					_ref.clone(),
					format!("Couldn't reference '{}': {e}", src.to_string_lossy()).into(),
				)
			})?;
			false
		},
	};
	info!(
		"{} {_ref} instead of converting",
		if linked { "Linked" } else { "Copied" }
	);
	finish(path_part, path_out, _ref, linked, probe)
}

/// Container swap without re-encoding: seconds instead of minutes, lossless
fn remux(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Converted {
	let container = v
		._type
		.as_deref()
		.and_then(|t| t.split('/').next_back())
		.unwrap_or("mp4");
	let muxer = ffmpeg_format(container);
	let mut command = ffmpeg();
	command.arg("-i").arg(path_in).args(["-c", "copy"]);
	// Explicit silence during a remux is just a dropped stream
	if v.c_a.as_deref() == Some("none") {
		command.arg("-an");
	}
	command.args(["-f", muxer]);
	faststart(&mut command, muxer);
	command.arg(path_part);
	run_tool(
		command,
		"ffmpeg",
		path_part,
		&_ref,
		tool::remux(duration(meta)),
	)?;
	finish(path_part, path_out, _ref, false, None)
}

/// `decoded` is the probe's own decode of `path_in`, when it made one —
/// handed on so the raster pass doesn't decode the same file twice (the
/// hardening plan's P6). Already EXIF-oriented, like the pass's own
/// decode would be.
// The decode's own context: what it reads, what it writes, and for which
// version — a struct would only move these apart.
#[allow(
	clippy::too_many_arguments,
	reason = "the decode's own context: the paths it reads and writes, and for which version"
)]
fn transcode(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	threads: usize,
	decoded: Option<DynamicImage>,
) -> Converted {
	let kind = meta
		.probe
		.as_ref()
		.map(|p| p.kind)
		.unwrap_or_else(|| SourceKind::from_mime(&meta._type));
	let targets_image = v._type.as_deref().is_some_and(|t| t.starts_with("image"));
	match kind {
		SourceKind::Video => {
			transcode_video(meta, v, path_in, path_part, path_out, _ref, threads)
		},
		// An audio file has no frames, but it has a shape — or a cover
		SourceKind::Audio if targets_image => {
			audio_poster(meta, v, path_in, path_part, path_out, _ref)
		},
		SourceKind::Audio => {
			transcode_audio(meta, v, path_in, path_part, path_out, _ref, threads)
		},
		// A document's words: the registry's text reader, and nothing between
		// it and the artifact — there are no pixels here to crop, size or
		// encode, so no `raster_pass`
		SourceKind::Document if plan::targets_text(v) => {
			extract_text(meta, path_in, path_part, path_out, _ref)
		},
		// Everything else is a still: whoever can open it writes an intermediate
		// raster, and one shared pass crops, resizes and encodes it
		other => match extract::opener(other, &meta._type) {
			Opener::Image(format) => raster_pass_with(
				path_in,
				format,
				meta.exif.as_deref(),
				v,
				path_part,
				path_out,
				_ref,
				decoded,
			),
			Opener::Tool(tool) => {
				let mut tried = tool;
				let mut result =
					extract_image(tool, meta, v, path_in, path_part, path_out, _ref.clone());
				// A tool that couldn't read the source isn't the last word: the
				// next converter in the registry gets its turn (a tiff dcraw calls
				// "not RAW" is ImageMagick's), until the box runs out of them
				while let Err((_, err)) = &result {
					let Some(next) = extract::fallback(other, &meta._type, tried) else {
						break;
					};
					info!("{tried} couldn't open {_ref} ({err:?}); trying {next}");
					result =
						extract_image(next, meta, v, path_in, path_part, path_out, _ref.clone());
					tried = next;
				}
				result
			},
			_ => Err((
				_ref.clone(),
				format!("No converter for '{}' on this server.", meta._type).into(),
			)),
		},
	}
}

/// Crop, resize, encode. The last stage of *every* image build: the source may
/// be the original raster, a rendered pdf page, an svg, a decoded raw or a
/// waveform, and none of those need their own idea of what `max` means.
fn raster_pass(
	path_in: &Path,
	format_in: ImageFormat,
	exif: Option<&Exif>,
	v: &Version,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Converted {
	raster_pass_with(path_in, format_in, exif, v, path_part, path_out, _ref, None)
}

/// [`raster_pass`] with the source already decoded, when somebody up the
/// line had to decode it anyway (the probe's phash — the hardening plan's
/// P6). A handed-in image is **already EXIF-oriented**; the bake below is
/// for the ones this pass decodes itself.
#[allow(clippy::too_many_arguments)]
fn raster_pass_with(
	path_in: &Path,
	format_in: ImageFormat,
	exif: Option<&Exif>,
	v: &Version,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	decoded: Option<DynamicImage>,
) -> Converted {
	// A stale `.part` from an earlier attempt is not this pass's output:
	// clear it before the encoder writes, so a build that dies on the way can
	// never have the previous attempt's bytes renamed in as its own
	std::fs::remove_file(path_part).ok();
	let mut format = format_in;
	let reused = decoded.is_some();
	// Three instants, one `debug!`: the profile harness
	// (`profile_a_cold_derive`) and a `RUST_LOG=kurji=debug` lane run both
	// read where a cold derive's seconds go. Nothing is paid here at the
	// default level beyond the clock reads.
	let t_phase = std::time::Instant::now();
	let mut img = match decoded {
		Some(img) => img,
		None => load_limited(path_in, format).map_err(|err| (_ref.clone(), err.into()))?,
	};
	let decode_ms = t_phase.elapsed();
	let t_phase = std::time::Instant::now();

	// Bake EXIF orientation in before anything else; probe dims are
	// display-space, so downstream math never thinks about orientation
	if let Some(orientation) = (!reused)
		.then_some(exif)
		.flatten()
		.and_then(|v| v.to_exif())
		.and_then(|e| {
			e.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
				.cloned()
		}) && let Some(v) = orientation.value.get_uint(0)
	{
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
	}

	// Orientation bake → crop → resize → encode. Probe dims are display-space,
	// so by this point the crop rectangle means what the requester meant.
	if let Some(c) = &v.crop {
		img = img.crop_imm(c.x, c.y, c.w, c.h);
	}

	if let Some(max) = &v.max {
		let (tw, th) = plan::target_dims(img.width(), img.height(), max);
		if (tw, th) != (img.width(), img.height()) {
			img = resize(&img, tw, th).map_err(|err| (_ref.clone(), err.into()))?;
		}
	}
	let resize_ms = t_phase.elapsed();
	let t_phase = std::time::Instant::now();

	if let Some(_type) = &v._type {
		format = extract::raster_format(_type).ok_or_else(|| {
			(
				_ref.clone(),
				DbError::from(format!("Can't produce '{_type}'.")),
			)
		})?;
	}

	if format == ImageFormat::WebP {
		save_webp_lossy(&img, path_part).map_err(|err| (_ref.clone(), err.into()))?;
	} else {
		img
			.save_with_format(path_part, format)
			.map_err(|err| (_ref.clone(), err.to_string().into()))?;
	}
	let encode_ms = t_phase.elapsed();
	debug!(
		"derive {_ref}: decode {} ms, resize {} ms, encode {} ms{}",
		decode_ms.as_millis(),
		resize_ms.as_millis(),
		encode_ms.as_millis(),
		if reused {
			" (source already decoded)"
		} else {
			""
		}
	);

	// The pass knows exactly what it just wrote: no re-decode to find out
	// (the hardening plan's P6). Display-space by construction — the
	// orientation was baked before the crop and the resize. An artifact's
	// own phash is nobody's input (the *record*'s is what near-dup reads),
	// so it is honestly absent rather than paid for.
	let probe = Probe {
		width: Some(img.width()),
		height: Some(img.height()),
		kind: SourceKind::Raster,
		date_read: true,
		tags_read: true,
		phash_read: true,
		..Default::default()
	};
	finish(path_part, path_out, _ref, false, Some(probe))
}

/// SIMD downscale via `fast_image_resize`: an order of magnitude faster than
/// the `image` crate's scalar convolution on the multi-megapixel sources
/// previews start from. Defaults are Lanczos3 — sharper on a downscale than
/// the Triangle used before — with alpha premultiplied around the convolution,
/// which `image` never did (dark fringes on transparent edges).
fn resize(img: &DynamicImage, tw: u32, th: u32) -> Result<DynamicImage, String> {
	let mut dst = DynamicImage::new(tw, th, img.color());
	fast_image_resize::Resizer::new()
		.resize(img, &mut dst, None)
		.map_err(|e| e.to_string())?;
	Ok(dst)
}

/// libwebp's quality knob, cwebp's own default. At 80 a photograph lands
/// around a tenth of its lossless size with no artifacts a preview would show.
const WEBP_QUALITY: f32 = 80.0;

/// Lossy WebP via libwebp. The `image` crate's WebP encoder is lossless-only —
/// it made "previews" of photographs *bigger* than their JPEG originals, at
/// ten times the encode time. Only the encoder is C: these are our own decoded
/// pixels, while attacker-supplied bytes keep meeting the memory-safe readers
/// in [`load_limited`].
fn save_webp_lossy(img: &DynamicImage, path: &Path) -> Result<(), String> {
	// libwebp's ceiling is a hard abort, not an error. The planner fits
	// every webp target inside it (`plan::WEBP_MAX_DIMENSION`); this is the
	// backstop for a source it couldn't measure — a smaller preview beats
	// a dead conversion thread retried to the same end every boot
	let limit = plan::WEBP_MAX_DIMENSION;
	let fitted;
	let img = if img.width() > limit || img.height() > limit {
		let (tw, th) = plan::target_dims(
			img.width(),
			img.height(),
			&Max::Absolute(Some(limit as usize), Some(limit as usize)),
		);
		warn!(
			"{}×{} is past what webp can hold ({limit} a side) — fitting it to {tw}×{th}.",
			img.width(),
			img.height()
		);
		fitted = resize(img, tw, th)?;
		&fitted
	} else {
		img
	};
	let bytes = if img.color().has_alpha() {
		let rgba = img.to_rgba8();
		webp::Encoder::from_rgba(&rgba, rgba.width(), rgba.height()).encode(WEBP_QUALITY)
	} else {
		let rgb = img.to_rgb8();
		webp::Encoder::from_rgb(&rgb, rgb.width(), rgb.height()).encode(WEBP_QUALITY)
	};
	std::fs::write(path, &*bytes).map_err(|e| e.to_string())
}

/// Where an extractor writes its intermediate: `<out>.part.<ext>`, which is
/// never a name that looks final and is reaped by `cache_sweep` if we crash.
fn intermediate(path_part: &Path, ext: &str) -> PathBuf {
	PathBuf::from(format!("{}.{ext}", path_part.to_string_lossy()))
}

/// The long side to render a source that has no resolution of its own at.
///
/// An `Area` bound is square by construction; an absolute one renders to its
/// larger axis and lets the raster pass do the exact fit — which never upscales,
/// so overshooting here is safe and undershooting would not be.
fn render_side(max: Option<&Max>) -> Option<usize> {
	match max? {
		Max::Area(a) => Some((*a as f64).sqrt().round() as usize),
		Max::Absolute(x, y) => (*x).max(*y),
	}
}

/// One extractor call, then the shared raster pass. Which tool is the registry's
/// decision (`db::extract`); *how* to drive it is the only thing that lives here,
/// and every one of them runs under the same nice + timeout + captured-stderr
/// harness — poppler and libraw are handed untrusted input.
fn extract_image(
	tool_name: &'static str,
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Converted {
	let (ext, format) = extract::intermediate(tool_name);
	let tmp = intermediate(path_part, ext);
	let command = extract_command(tool_name, path_in, &tmp, v);
	info!("Extracting {_ref} from '{}' with {tool_name}", meta._type);
	let result = match run_tool(command, tool_name, &tmp, &_ref, tool::THUMBNAIL) {
		Ok(()) => raster_pass(&tmp, format, None, v, path_part, path_out, _ref),
		Err(err) => Err(err),
	};
	std::fs::remove_file(&tmp).ok();
	result
}

fn extract_command(
	tool_name: &str,
	path_in: &Path,
	tmp: &Path,
	v: &Version,
) -> std::process::Command {
	let side = render_side(v.max.as_ref()).map(|s| s.to_string());
	// Pages are zero-based in a version key, one-based in every pdf tool
	let page = (v.page.unwrap_or(0) + 1).to_string();
	let mut command = tool::niced(tool_name);
	match tool_name {
		"pdftoppm" => {
			command.args(["-png", "-singlefile", "-f", &page, "-l", &page]);
			if let Some(side) = &side {
				// `-scale-to` fits the page in a side×side box: our exact semantics
				command.args(["-scale-to", side]);
			}
			// `-singlefile` appends only the extension, so the prefix *is* the
			// intermediate minus its `.png`
			command.arg(path_in).arg(strip_ext(tmp));
		},
		"mutool" => {
			command.args(["draw", "-F", "png", "-o"]).arg(tmp);
			if let Some(side) = &side {
				command.args(["-w", side]);
			}
			command.arg(path_in).arg(&page);
		},
		"rsvg-convert" => {
			// Width alone keeps the aspect ratio
			if let Some(side) = &side {
				command.args(["-w", side]);
			}
			command.arg("-o").arg(tmp).arg(path_in);
		},
		"resvg" => {
			if let Some(side) = &side {
				command.args(["--width", side]);
			}
			command.arg(path_in).arg(tmp);
		},
		// libheif and libraw decode at the sensor's size; the raster pass resizes
		"heif-convert" => {
			command.arg(path_in).arg(tmp);
		},
		"dcraw_emu" => {
			// Camera white balance, fastest demosaic, TIFF out. `-Z` names the
			// file, or libraw would write next to the *original* — and it has
			// to be absolute: a `-Z` value starting with `.` is read as a
			// *suffix* to append to the input path, which the dev lane's
			// `.tmp/…` cache folder is exactly
			command
				.args(["-w", "-q", "0", "-T", "-Z"])
				.arg(absolute(tmp))
				.arg(absolute(path_in));
		},
		// ImageMagick is the catch-all: psd, jxr, and whatever else it delegates
		_ => {
			// A multi-frame source (an animated gif, a layered psd, a multi-page
			// tiff) makes it write one file *per frame* — `out.png.0`, `.1`, … —
			// and none at the name we asked for. It still exits 0, so the failure
			// surfaces as the raster pass opening a file that was never written.
			// `[0]` is its frame selector: one file, the still we came for.
			let mut first_frame = path_in.as_os_str().to_owned();
			first_frame.push("[0]");
			command.arg(first_frame).arg(tmp);
		},
	}
	command
}

fn strip_ext(path: &Path) -> PathBuf { path.with_extension("") }

/// One text reader call, and the artifact *is* what it writes: `pdftotext`
/// reads the whole document, one form feed (poppler's own page marker)
/// between pages — which is also what lets a reader count how far it got and
/// say so (`tavla`'s "pages 1-8 of 40").
///
/// No intermediate and no `raster_pass`, deliberately: every *picture* build
/// ends there because one place must decide size, crop and format, and words
/// have none of those to decide.
fn extract_text(
	meta: &FileMeta,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Converted {
	let Some(tool_name) = extract::text_opener(SourceKind::Document) else {
		return Err((
			_ref,
			format!("No way to read '{}' as text on this server.", meta._type).into(),
		));
	};
	// A stale `.part` from a crashed task is not an input, and the tool gets
	// a file that isn't there rather than one it has to decide about
	std::fs::remove_file(path_part).ok();
	let command = text_command(tool_name, path_in, path_part);
	info!("Reading {_ref} from '{}' with {tool_name}", meta._type);
	run_tool(command, tool_name, path_part, &_ref, tool::THUMBNAIL)?;
	finish_text(path_part, path_out, _ref)
}

/// How every text reader is driven: `-enc UTF-8` whatever the host's locale
/// is, the document in, the artifact out. The default page break stays in —
/// it is poppler's own page marker, and the page count a reader gets out of
/// the text is the whole reason to keep it.
fn text_command(
	tool_name: &str,
	path_in: &Path,
	path_part: &Path,
) -> std::process::Command {
	let mut command = tool::niced(tool_name);
	command.args(["-enc", "UTF-8"]).arg(path_in).arg(path_part);
	command
}

/// [`finish`], for words: `infer` names a file by its magic and text has
/// none, so the artifact keeps the type the request asked for. The probe is
/// [`Probe::unreadable`]'s shape exactly — no pixels, no duration, every
/// pass marked done — which is also what keeps the boot sweep from coming
/// back for a text artifact at every boot.
fn finish_text(path_part: &Path, path_out: &Path, _ref: VersionReference) -> Converted {
	let (_ref, mut meta_out, path) =
		finish(path_part, path_out, _ref, false, Some(Probe::unreadable()))?;
	meta_out._type = extract::TYPE_TEXT.into();
	Ok((_ref, meta_out, path))
}

/// The path as the tool must see it: anchored at the cwd, no `.` in front.
fn absolute(path: &Path) -> PathBuf {
	std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The picture an audio file gets: its own cover art when it has one, a drawn
/// waveform when it doesn't.
///
/// Same artifact key either way (`type=image/webp&max=…`) — *which* picture an
/// image of an mp3 is, is a property of the source, not of the request, so the
/// planner never has to know. The probe already answered "is there an attached
/// picture", which is what keeps this from costing a speculative `-map 0:v`
/// spawn on every audio file that has none.
fn audio_poster(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Converted {
	if meta.probe.as_ref().is_some_and(|p| p.has_cover) {
		match cover_art(v, path_in, path_part, path_out, _ref.clone()) {
			Ok(done) => return Ok(done),
			// An attached picture that won't decode is no reason to have no poster
			// at all; the fallback costs one extra spawn, and only on failure
			Err((_, err)) => {
				info!("Cover art for {_ref} failed ({err:?}), drawing a waveform")
			},
		}
	}
	waveform(meta, v, path_in, path_part, path_out, _ref)
}

/// The attached picture, pulled out as a still and then treated like any other
/// raster — so `max`, `crop` and the target format are the shared pass's job, as
/// always. Strictly nicer than a waveform for music, which is the entire reason
/// it exists.
fn cover_art(
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Converted {
	let tmp = intermediate(path_part, "png");
	let mut command = ffmpeg();
	command
		.arg("-i")
		.arg(path_in)
		// The cover *is* the first video stream; default stream selection would
		// pick it too, but saying so makes the intent unmistakable
		.args([
			"-map",
			"0:v:0",
			"-frames:v",
			"1",
			"-f",
			"image2",
			"-c:v",
			"png",
		])
		.arg(&tmp);
	let result = match run_tool(command, "ffmpeg", &tmp, &_ref, tool::THUMBNAIL) {
		Ok(()) => raster_pass(&tmp, ImageFormat::Png, None, v, path_part, path_out, _ref),
		Err(err) => Err(err),
	};
	std::fs::remove_file(&tmp).ok();
	result
}

/// A picture of the audio. Not a thumbnail of anything — there are no frames —
/// but it makes an audio upload a first-class gallery item with no frontend
/// change, because the grid already asks every media for an `image/webp`.
fn waveform(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Converted {
	let tmp = intermediate(path_part, "png");
	let (w, h) = waveform_size(v.max.as_ref());
	let mut command = ffmpeg();
	command
		.arg("-i")
		.arg(path_in)
		.args([
			"-filter_complex",
			// sqrt + peak, or a quiet track draws as a flat line: perceptual
			// amplitude, and the loudest sample per column instead of the mean
			&format!("showwavespic=s={w}x{h}:colors={WAVEFORM_COLOR}:scale=sqrt:filter=peak"),
		])
		.args(["-frames:v", "1", "-f", "image2", "-c:v", "png"])
		.arg(&tmp);
	// Drawing the shape means decoding the whole track
	let timeout = tool::transcode(duration(meta));
	let result = match run_tool(command, "ffmpeg", &tmp, &_ref, timeout) {
		Ok(()) => raster_pass(&tmp, ImageFormat::Png, None, v, path_part, path_out, _ref),
		Err(err) => Err(err),
	};
	std::fs::remove_file(&tmp).ok();
	result
}

const WAVEFORM_COLOR: &str = "#8ab4f8";

/// A waveform is a strip, not a square: 5:2 is the gallery's widest tile
/// shape (`AR_MAX` in `web/common/utils/media.js`), so the strip fills its
/// cell edge-to-edge with nothing cropped and nothing letterboxed. The bound
/// is honoured by the raster pass either way.
fn waveform_size(max: Option<&Max>) -> (usize, usize) {
	let side = render_side(max).unwrap_or(1000).clamp(64, 4000);
	(side, (side * 2 / 5).max(1))
}

/// Where to seek to before decoding: the frame a thumbnail wants, or the start
/// of a trim. Resolving `ss=50%` here is also what heals the percent form for
/// probe-less legacy media.
fn seek_ms(v: &Version, probe: Option<&Probe>, targets_image: bool) -> Option<u64> {
	if targets_image {
		match v.ss? {
			Ss::Ms(ms) => Some(ms),
			Ss::Percent(p) => probe
				.and_then(|p| p.duration)
				.map(|d| (d * 1000.) as u64 * p as u64 / 100),
		}
	} else {
		v.cut.map(|c| c.start).filter(|s| *s > 0)
	}
}

fn secs(ms: u64) -> String { format!("{}.{:03}", ms / 1000, ms % 1000) }

/// One filter graph, ordered `fps → crop → scale`: drop frames before doing
/// per-frame work — identical output, strictly less CPU.
///
/// Scale dims are computed here in Rust rather than with ffmpeg's
/// `force_original_aspect_ratio`, and that's a design point: the planner must be
/// able to predict an artifact's exact dims to reason about reuse, so the
/// dimension math lives in exactly one place both sides share.
fn video_filters(v: &Version, probe: Option<&Probe>) -> Option<String> {
	// A storyboard sheet is its own graph: sample the whole media at a derived
	// interval, scale the samples to the tile width, tile them into one image.
	// Nothing else in the version can apply (the gate strips it), so this returns
	// early rather than composing.
	if let Some(tile) = v.sprite {
		let interval = plan::sprite_interval(probe.and_then(|p| p.duration));
		let cols = plan::SPRITE_COLS;
		return Some(format!(
			"fps=1/{interval:.3},scale={tile}:-1,tile={cols}x{cols}"
		));
	}
	let mut parts: Vec<String> = Vec::new();
	if let Some(fps) = v.fps {
		parts.push(format!("fps={fps}"));
	}
	if let Some(c) = &v.crop {
		parts.push(format!("crop={}:{}:{}:{}", c.w, c.h, c.x, c.y));
	}
	// When a crop is present, scale from the *cropped* dims
	let dims = v
		.crop
		.map(|c| (c.w, c.h))
		.or_else(|| probe.and_then(|p| p.dims()));
	if let (Some(max), Some((w, h))) = (&v.max, dims) {
		let (tw, th) = plan::even(plan::target_dims(w, h, max));
		if (tw, th) != (w, h) {
			parts.push(format!("scale={tw}:{th}"));
		}
	}
	(!parts.is_empty()).then(|| parts.join(","))
}

fn transcode_video(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	threads: usize,
) -> Converted {
	let targets_image = v._type.as_deref().is_some_and(|t| t.starts_with("image"));
	let probe = meta.probe.as_deref();
	// Version keys name codec *families*, so picking the encoder is the executor's
	// job — and it's the seam hardware acceleration plugs into
	let encoder = v.c_v.as_deref().map(extract::video_encoder);

	info!(
		"In {}, out {}",
		path_in.to_str().unwrap(),
		path_part.to_str().unwrap()
	);

	let mut command = ffmpeg();
	// `-ss` *before* `-i` with a re-encode = keyframe-seek then decode forward:
	// fast *and* frame-accurate.
	if let Some(ms) = seek_ms(v, probe, targets_image) {
		command.args(["-ss", &secs(ms)]);
	}
	let vaapi = encoder.as_ref().and_then(|e| e.vaapi_device.as_deref());
	if let Some(device) = vaapi {
		// The render node has to be open before the input
		command.args(["-vaapi_device", device]);
	}
	command.arg("-i").arg(path_in);
	command.args(["-threads", &threads.to_string()]);

	let mut filters = video_filters(v, probe);
	if vaapi.is_some() {
		// Software filters first, then hand the frames to the GPU
		let graph = filters.take().map(|f| format!("{f},")).unwrap_or_default();
		filters = Some(format!("{graph}format=nv12,hwupload"));
	}
	if let Some(filters) = &filters {
		command.args(["-vf", filters]);
	}

	if targets_image {
		// Export a single frame as an image — one pass, scaling included
		command.args(["-frames:v", "1"]);
		command.args(["-f", "image2"]);
		// The encoder by the type's subtype — except that ffmpeg's JPEG
		// encoder answers to `mjpeg`; there is no `jpeg`, and a poster asked
		// for as image/jpeg (the librarian's strict thumb) used to fail on it
		let still = match v._type.as_deref().and_then(|t| t.split('/').next_back()) {
			Some("jpeg") | Some("jpg") => "mjpeg",
			Some(sub) => sub,
			None => "webp",
		};
		command.args(["-c:v", still]);
		command.arg(path_part);
		// A storyboard sheet samples the whole media, a frame grab is one seek
		let timeout = match v.sprite {
			Some(_) => tool::transcode(duration(meta)),
			None => tool::THUMBNAIL,
		};
		run_tool(command, "ffmpeg", path_part, &_ref, timeout)?;

		// Probe-less legacy fallback: without source dims there was nothing to
		// scale to, so shrink the grabbed frame after the fact
		if filters.is_none()
			&& let (Some(_type), Some(max)) = (v._type.clone(), v.max.clone())
		{
			let format = extract::raster_format(&_type).ok_or_else(|| {
				(
					_ref.clone(),
					DbError::from(format!("Can't produce '{_type}'.")),
				)
			})?;
			let img =
				load_limited(path_part, format).map_err(|err| (_ref.clone(), err.into()))?;
			let (tw, th) = plan::target_dims(img.width(), img.height(), &max);
			let img = resize(&img, tw, th).map_err(|err| (_ref.clone(), err.into()))?;
			if format == ImageFormat::WebP {
				save_webp_lossy(&img, path_part).map_err(|err| (_ref.clone(), err.into()))?;
			} else {
				img
					.save_with_format(path_part, format)
					.map_err(|err| (_ref.clone(), err.to_string().into()))?;
			}
		}
	} else {
		if let Some(len) = cut_len(v) {
			command.args(["-t", &secs(len)]);
		}
		if let Some(encoder) = &encoder {
			command.args(["-c:v", &encoder.name]);
			preset(&mut command, &encoder.name);
		}
		if v.c_a.as_deref() == Some("none") {
			command.arg("-an");
		} else {
			if let Some(c_a) = &v.c_a {
				command.args(["-c:a", plan::encoder_for(c_a)]);
			}
			if let Some(b_a) = &v.b_a {
				command.args(["-b:a", b_a.as_str()]);
			}
		}
		if let Some(b_v) = &v.b_v {
			command.args(["-b:v", b_v.as_str()]);
		}
		let container = v
			._type
			.as_deref()
			.and_then(|t| t.split('/').next_back())
			.unwrap_or("mp4");
		let muxer = ffmpeg_format(container);
		command.args(["-f", muxer]);
		faststart(&mut command, muxer);
		command.arg(path_part);
		run_tool(
			command,
			"ffmpeg",
			path_part,
			&_ref,
			tool::transcode(duration(meta)),
		)?;
	}

	finish(path_part, path_out, _ref, false, None)
}

/// The `-t` value for a trim. Always a duration, never an end timestamp:
/// input seeking (`-ss` before `-i`) rebases timestamps, so `-to` would
/// silently mean something else.
fn cut_len(v: &Version) -> Option<u64> {
	let cut = v.cut?;
	cut.end.map(|end| end.saturating_sub(cut.start))
}

fn transcode_audio(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	threads: usize,
) -> Converted {
	let mut command = ffmpeg();
	if let Some(start) = v.cut.map(|c| c.start).filter(|s| *s > 0) {
		command.args(["-ss", &secs(start)]);
	}
	command
		.arg("-i")
		.arg(path_in)
		.args(["-threads", &threads.to_string()])
		.arg("-vn")
		.args(["-c:a", plan::encoder_for(v.c_a.as_deref().unwrap_or("aac"))]);
	if let Some(len) = cut_len(v) {
		command.args(["-t", &secs(len)]);
	}
	if let Some(b_a) = &v.b_a {
		command.args(["-b:a", b_a.as_str()]);
	}
	let container = v
		._type
		.as_deref()
		.and_then(|t| t.split('/').next_back())
		.unwrap_or("mp4");
	let muxer = ffmpeg_format(container);
	command.args(["-f", muxer]);
	faststart(&mut command, muxer);
	command.arg(path_part);
	run_tool(
		command,
		"ffmpeg",
		path_part,
		&_ref,
		tool::transcode(duration(meta)),
	)?;
	finish(path_part, path_out, _ref, false, None)
}

/// Fast presets: conversions run in the background, server responsiveness
/// beats compression ratio
fn preset(command: &mut std::process::Command, c_v: &str) {
	match c_v {
		"libx264" | "libx265" => {
			command.args(["-preset", "veryfast"]);
		},
		"libsvtav1" => {
			command.args(["-preset", "8"]);
		},
		_ => {},
	}
}

/// mime subtype → ffmpeg muxer/encoder name
fn ffmpeg_format(subtype: &str) -> &str {
	match subtype {
		"quicktime" => "mov",
		"x-matroska" => "matroska",
		"mpeg" => "mp3",
		other => other,
	}
}

/// mp4-family outputs put the moov atom up front, so playback starts before
/// the download finishes instead of after a range-probe of the file tail.
/// Costs one rewrite pass per build — seconds, once, cached forever.
fn faststart(command: &mut std::process::Command, muxer: &str) {
	if matches!(muxer, "mp4" | "mov" | "ipod" | "m4a") {
		command.args(["-movflags", "+faststart"]);
	}
}

/// Every ffmpeg invocation, with the flags that are never optional:
/// niced (background work yields to the web server) and `-nostdin` (a tool
/// waiting on a tty it doesn't have is a wedged task).
fn ffmpeg() -> std::process::Command {
	let mut command = tool::niced("ffmpeg");
	command.args(["-y", "-nostdin"]);
	command
}

fn duration(meta: &FileMeta) -> Option<f32> {
	meta.probe.as_ref().and_then(|p| p.duration)
}

/// Decodes with resource limits: an image is attacker-supplied, and a
/// 60000×60000 PNG would otherwise OOM the whole binary (every route in it),
/// not just this task.
fn load_limited(path: &Path, format: ImageFormat) -> Result<DynamicImage, String> {
	#[cfg(test)]
	probe::count_decode();
	let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
	let mut reader = image::ImageReader::with_format(std::io::BufReader::new(file), format);
	let mut limits = image::Limits::default();
	limits.max_alloc = Some(1 << 30); // 1 GiB
	limits.max_image_width = Some(32_768);
	limits.max_image_height = Some(32_768);
	reader.limits(limits);
	reader.decode().map_err(|e| e.to_string())
}

/// Runs one converter under the harness and cleans up after a failure. Every
/// extractor goes through here, so "a tool failed" has exactly one shape.
fn run_tool(
	command: std::process::Command,
	tool_name: &str,
	path_part: &Path,
	_ref: &VersionReference,
	timeout: Duration,
) -> Result<(), (VersionReference, DbError)> {
	let fail = |msg: String, truncated: bool| {
		error!("{tool_name} failed for {}: {}", _ref, msg);
		// Don't keep a partial/corrupt output file around
		std::fs::remove_file(path_part).ok();
		(
			_ref.clone(),
			format!(
				"{tool_name} failed: '{}'{}.",
				msg.chars().take(500).collect::<String>(),
				// Only a prefix of a long stream was kept
				// ([`tool::OUT_CAP`]), so the sentence must not read as the
				// tool's whole complaint
				if truncated { " (output truncated)" } else { "" }
			)
			.into(),
		)
	};
	// A stale `.part` from an earlier attempt must not stand in for what
	// this tool writes: clear it before the spawn, so a tool that exits 0
	// having written nothing (ffmpeg's `-frames:v 1` past EOF does) leaves
	// nothing behind for `finish` to rename in
	std::fs::remove_file(path_part).ok();
	match tool::run(command, timeout) {
		Ok(out) if out.status.success() => Ok(()),
		Ok(out) => Err(fail(
			String::from_utf8_lossy(&out.stderr).to_string(),
			out.truncated,
		)),
		Err(err) => Err(fail(err, false)),
	}
}

/// Renames the `.part` into place and describes the result for the
/// versions map.
///
/// **The bytes reach the disk before the name does** (the hardening plan's
/// R2). The artifact's URL is served `immutable, max-age=31536000` and the
/// version row commits *durably* right after, so a power cut between the
/// rename and the data hitting the platter used to pin a truncated file
/// under a URL nothing would ever re-check. `sync_all` on the `.part`,
/// then the rename, then an fsync of the directory that now carries the
/// name — and a build that produced nothing never reaches the rename at
/// all, nor does one whose bytes would not sync: the row gets an error
/// instead of a name.
///
/// `probe` is what the pass that built the file already knows about it;
/// `None` falls back to reading the output, which is what a container
/// remux or a linked artifact still needs (the hardening plan's P6).
fn finish(
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	is_link: bool,
	probe: Option<Probe>,
) -> Converted {
	// An exit status is not an artifact: `-ss` past the end makes ffmpeg
	// exit 0 having written nothing at all, and a truncated leftover from an
	// earlier attempt in this boot is not this build's output either.
	// Publish neither — and say what actually happened, rather than what
	// `rename` made of a name that was never written.
	let size = match std::fs::metadata(path_part) {
		Ok(m) => m.len(),
		Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
		Err(e) => {
			return Err((
				_ref.clone(),
				format!("Couldn't stat the output: {e}").into(),
			));
		},
	};
	if size == 0 {
		return Err((_ref.clone(), "The tool produced nothing.".into()));
	}
	match std::fs::File::open(path_part) {
		Ok(f) => {
			if let Err(e) = f.sync_all() {
				warn!("Couldn't sync {_ref}'s output: {e}");
				// A failed sync must not publish: the row is committed durably
				// the moment this returns and its URL is immutable, so a file
				// that may not have reached the platter would stay truncated
				// for ever, invisibly. Treat it exactly like a failed build —
				// no rename, the failure in the row.
				return Err((_ref.clone(), format!("Sync error: {e}").into()));
			}
		},
		Err(e) => {
			warn!("Couldn't open {_ref}'s output to sync it: {e}");
			return Err((_ref.clone(), format!("Sync error: {e}").into()));
		},
	}
	std::fs::rename(path_part, path_out)
		.map_err(|e| (_ref.clone(), format!("Rename error: {e}").into()))?;
	if let Some(dir) = path_out.parent() {
		fsync_dir(dir);
	}
	let mut meta_out = FileMeta::from_path(&path_out.to_path_buf());
	meta_out.probe = probe
		.or_else(|| probe::probe_path(path_out, &meta_out._type, None))
		.map(Box::new);
	if is_link {
		// A hard link isn't new bytes: don't double-count the user quota.
		// A cross-volume *copy* is, and keeps its real size.
		meta_out.size = 0;
	}
	Ok((_ref, meta_out, path_out.to_path_buf()))
}

#[cfg(test)]
mod test {
	use kurji::test_env::TmpDir;

	use super::*;
	use crate::db::{
		probe::SourceKind,
		version::{Crop, Cut, VersionString},
	};

	fn version(s: &str) -> Version { VersionString::from(s).to_version().unwrap() }

	fn video_probe() -> Probe {
		Probe {
			width: Some(1920),
			height: Some(1080),
			duration: Some(30.0),
			c_v: Some("h264".into()),
			c_a: Some("aac".into()),
			fps: Some(30.0),
			has_audio: true,
			kind: SourceKind::Video,
			..Default::default()
		}
	}

	#[test]
	fn filters_run_fps_then_crop_then_scale() {
		let probe = video_probe();
		// Dropping frames before per-frame work is identical output for
		// strictly less CPU
		let v = version("fps=15&crop=1000x500+10+20&max=500x500");
		assert_eq!(
			video_filters(&v, Some(&probe)).as_deref(),
			// The scale is computed from the *cropped* dims, and floored to even
			Some("fps=15,crop=1000:500:10:20,scale=500:250")
		);
		// Nothing to do is no filter graph at all
		assert_eq!(video_filters(&Version::default(), Some(&probe)), None);
		// A bound the source already satisfies produces no scale
		assert_eq!(video_filters(&version("max=4000x4000"), Some(&probe)), None);
		// Without a probe there are no dims to scale from
		assert_eq!(video_filters(&version("max=500x500"), None), None);
	}

	#[test]
	fn seeks_resolve_percentages_and_trims() {
		let probe = video_probe();
		// A thumbnail seeks to its frame
		assert_eq!(
			seek_ms(&version("ss=1&type=image/webp"), Some(&probe), true),
			Some(1000)
		);
		// The percent form heals here for probe-less legacy media
		assert_eq!(
			seek_ms(&version("ss=50%&type=image/webp"), Some(&probe), true),
			Some(15_000)
		);
		assert_eq!(seek_ms(&version("ss=50%"), None, true), None);
		// A video output seeks to the start of its trim, if it has one
		assert_eq!(
			seek_ms(&version("cut=2-10"), Some(&probe), false),
			Some(2000)
		);
		assert_eq!(seek_ms(&version("cut=-10"), Some(&probe), false), None);
		assert_eq!(seek_ms(&Version::default(), Some(&probe), false), None);
	}

	#[test]
	fn trims_are_durations_not_end_stamps() {
		// `-ss` before `-i` rebases timestamps, so ffmpeg needs `-t`, and `-t`
		// is a length
		assert_eq!(
			cut_len(&Version {
				cut: Some(Cut {
					start: 2000,
					end: Some(10_000)
				}),
				..Default::default()
			}),
			Some(8000)
		);
		// "to the end" has no length to give
		assert_eq!(
			cut_len(&Version {
				cut: Some(Cut {
					start: 2000,
					end: None
				}),
				..Default::default()
			}),
			None
		);
		assert_eq!(cut_len(&Version::default()), None);
		assert_eq!(secs(1500), "1.500");
	}

	#[test]
	fn crop_scales_from_the_cropped_frame() {
		let probe = video_probe();
		let v = Version {
			crop: Some(Crop {
				w: 800,
				h: 800,
				x: 0,
				y: 0,
			}),
			max: Some(crate::db::version::Max::Area(250 * 250)),
			..Default::default()
		};
		// 250_2 of an 800x800 crop, not of the 1920x1080 source
		assert_eq!(
			video_filters(&v, Some(&probe)).as_deref(),
			Some("crop=800:800:0:0,scale=250:250")
		);
	}

	// --- P5: extractors ---

	#[test]
	fn a_storyboard_sheet_tiles_the_whole_media() {
		let probe = video_probe();
		// 30 seconds over 100 tiles: one frame every 0.3s, at the tile width
		assert_eq!(
			video_filters(&version("type=image/webp&sprite=160"), Some(&probe)).as_deref(),
			Some("fps=1/0.300,scale=160:-1,tile=10x10")
		);
		// The sheet is its own graph — nothing composes with it (and the gate has
		// already stripped everything that would try)
		assert_eq!(
			video_filters(
				&version("type=image/webp&sprite=160&fps=15&max=500_2"),
				Some(&probe)
			)
			.as_deref(),
			Some("fps=1/0.300,scale=160:-1,tile=10x10")
		);
		// Without a duration, one tile per second
		assert_eq!(
			video_filters(&version("type=image/webp&sprite=160"), None).as_deref(),
			Some("fps=1/1.000,scale=160:-1,tile=10x10")
		);
	}

	#[test]
	fn a_waveform_is_a_strip() {
		// The gallery's key, in the shape of the tile it lands in (5:2)
		assert_eq!(waveform_size(Some(&Max::Area(500 * 500))), (500, 200));
		assert_eq!(waveform_size(None), (1000, 400));
		// Never a zero-height image, never a gigapixel one
		assert_eq!(waveform_size(Some(&Max::Area(4))), (64, 25));
		assert_eq!(waveform_size(Some(&Max::Area(100_000 * 100_000))).0, 4000);
	}

	#[test]
	fn render_sides_come_from_the_bound() {
		assert_eq!(render_side(Some(&Max::Area(1000 * 1000))), Some(1000));
		// The larger axis, so the raster pass only ever has to shrink
		assert_eq!(
			render_side(Some(&Max::Absolute(Some(300), Some(900)))),
			Some(900)
		);
		assert_eq!(
			render_side(Some(&Max::Absolute(None, Some(400)))),
			Some(400)
		);
		assert_eq!(render_side(None), None);
	}

	#[test]
	fn extract_commands_drive_their_tool() {
		let v = version("type=image/webp&max=500_2&page=3");
		let args = |tool: &str, ext: &str| {
			extract_command(
				tool,
				Path::new("/in/doc"),
				&PathBuf::from(format!("/out/x.part.{ext}")),
				&v,
			)
			.get_args()
			.map(|a| a.to_string_lossy().to_string())
			.collect::<Vec<_>>()
			.join(" ")
		};
		let pdftoppm = args("pdftoppm", "png");
		// Pages are zero-based in a key and one-based in every pdf tool
		assert!(pdftoppm.contains("-f 4 -l 4"), "{pdftoppm}");
		assert!(pdftoppm.contains("-scale-to 500"), "{pdftoppm}");
		// `-singlefile` appends the extension itself, so it gets the prefix
		assert!(pdftoppm.ends_with("/in/doc /out/x.part"), "{pdftoppm}");

		let rsvg = args("rsvg-convert", "png");
		assert!(rsvg.contains("-w 500"), "{rsvg}");
		assert!(rsvg.ends_with("-o /out/x.part.png /in/doc"), "{rsvg}");

		// libraw writes next to the *original* unless told otherwise
		let dcraw = args("dcraw_emu", "tiff");
		assert!(dcraw.contains("-Z /out/x.part.tiff"), "{dcraw}");
		assert!(dcraw.ends_with("/in/doc"), "{dcraw}");
		// …and told with an absolute path: a `-Z` value starting with `.` is a
		// *suffix* to libraw, glued onto the input — the dev lane's `.tmp/` is
		// exactly that, so a relative cache folder must never reach it
		let cwd = std::env::current_dir().unwrap();
		let relative = extract_command(
			"dcraw_emu",
			Path::new(".tmp/in/raw"),
			&PathBuf::from(".tmp/cache/x.part.tiff"),
			&v,
		)
		.get_args()
		.map(|a| a.to_string_lossy().to_string())
		.collect::<Vec<_>>();
		let z = relative.iter().position(|a| a == "-Z").unwrap();
		assert_eq!(
			relative[z + 1],
			cwd.join(".tmp/cache/x.part.tiff").to_string_lossy(),
			"{relative:?}"
		);
		assert_eq!(
			relative.last().unwrap(),
			&cwd.join(".tmp/in/raw").to_string_lossy(),
			"{relative:?}"
		);

		// A request with no bound renders at the source's own size
		let plain = extract_command(
			"pdftoppm",
			Path::new("/in/doc"),
			&PathBuf::from("/out/x.part.png"),
			&Version::default(),
		)
		.get_args()
		.map(|a| a.to_string_lossy().to_string())
		.collect::<Vec<_>>()
		.join(" ");
		assert!(!plain.contains("-scale-to"), "{plain}");
		assert!(plain.contains("-f 1 -l 1"), "{plain}");
	}

	/// The smallest pdf that actually renders: one 200×100pt page with a line on
	/// it. There's no xref table because poppler reconstructs one, which keeps
	/// this fixture readable.
	const MINIMAL_PDF: &str = concat!(
		"%PDF-1.4\n",
		"1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n",
		"2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n",
		"3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]",
		"/Contents 4 0 R/Resources<<>>>>endobj\n",
		"4 0 obj<</Length 31>>stream\n",
		"1 0 0 RG 4 w 10 10 m 190 90 l S\n",
		"endstream\nendobj\ntrailer<</Root 1 0 R>>\n"
	);

	/// A throwaway folder for this test's fixtures. Removes itself unless
	/// the test failed — see [`TmpDir`]. It also covers the early `return`s
	/// below, which used to leak a folder every time a converter was absent.
	fn temp_dir(name: &str) -> TmpDir { TmpDir::new("extract_test", name) }

	/// **A cold derive's parts, measured** — the codec half of the
	/// instrument behind `docs/kurji_planner.md`, "A cold derive's four
	/// seconds" (the door's own half is `ends.rs`'s
	/// `profile_a_fresh_drop`). Not a gate: the milliseconds are this box's,
	/// and the split is the section's argument.
	///
	/// ```text
	/// PROFILE_PHOTO=/some/photo.jpg \
	///   cargo test -p kurji --lib profile_a_cold_derive -- --ignored --nocapture
	/// ```
	///
	/// Without `PROFILE_PHOTO` it draws a deterministic JPEG (12 MP,
	/// `PROFILE_MP` to change it), so the shape reproduces anywhere; the doc
	/// names the corpus its own numbers came from. The drop door's own steps
	/// are timed in order — the hash+meta, then the probe whose decode is
	/// what gives a fresh record its phash — and then every rung of the
	/// pre-warm's fan-out is built once through [`transcode`], the very call
	/// the conversion service makes, with the phases [`raster_pass_with`]
	/// logs caught off a local logger.
	#[ignore = "a measurement, not a gate — `--ignored --nocapture` runs it"]
	#[test]
	fn profile_a_cold_derive() {
		use std::time::Instant;
		crate::test_env::init();
		let dir = TmpDir::new_disk("derive_profile", "corpus");
		let src = crate::test_env::profile_photo(dir.path());

		let t = Instant::now();
		let mut meta = FileMeta::from_path(&src);
		let hashed = t.elapsed();
		let t = Instant::now();
		meta.probe = probe::probe_path(&src, &meta._type, None).map(Box::new);
		let probed = t.elapsed();
		// The decode inside that probe, timed the same way (`decode_limited`
		// is this crate's reader; the subtraction is the phash's own work)
		let t = Instant::now();
		let decoded = image::ImageReader::open(&src)
			.unwrap()
			.with_guessed_format()
			.unwrap()
			.decode()
			.unwrap();
		let decode_only = t.elapsed();
		drop(decoded);
		println!(
			"\n== profile: {} — {}, {:.1} MB, {:?} =\n   the drop door: hash+meta {}, probe {} (decode {}, phash {})",
			src.display(),
			meta._type,
			meta.size as f64 / 1e6,
			meta.probe.as_ref().and_then(|p| p.dims()),
			human(hashed),
			human(probed),
			human(decode_only),
			human(probed.saturating_sub(decode_only)),
		);

		install_phases();
		for (label, q) in [
			("500_2", "type=image/webp&max=500_2"),
			("1000_2", "type=image/webp&max=1000_2"),
			("2000_2", "type=image/webp&max=2000_2"),
		] {
			let v = version(q);
			let part = dir.join(format!("out-{label}.part"));
			let out = dir.join(format!("out-{label}"));
			std::fs::remove_file(&part).ok();
			take_phases();
			let t = Instant::now();
			let r = transcode(
				&meta,
				&v,
				&src,
				&part,
				&out,
				VersionReference::default(),
				1,
				None,
			);
			let took = t.elapsed();
			let bytes = r.as_ref().map(|(_, m, _)| m.size).unwrap_or(0);
			println!(
				"   {label}: {} -> {bytes} B   [{}]",
				human(took),
				take_phases().join(" ")
			);
		}
	}

	fn human(d: std::time::Duration) -> String {
		if d.as_secs_f32() >= 1.0 {
			format!("{:.2} s", d.as_secs_f32())
		} else {
			format!("{:.2} ms", d.as_secs_f32() * 1000.)
		}
	}

	/// The phase line [`raster_pass_with`] logs at `debug!`, caught for the
	/// report — the test binary installs no logger, and the split is the
	/// whole answer this harness exists to print.
	static PHASES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

	fn install_phases() {
		use common::utils::MutexRecover;
		struct Catch;
		impl log::Log for Catch {
			fn enabled(&self, m: &log::Metadata) -> bool { m.level() <= log::Level::Debug }
			fn log(&self, r: &log::Record) { PHASES.mlock().push(r.args().to_string()); }
			fn flush(&self) {}
		}
		log::set_boxed_logger(Box::new(Catch)).ok();
		log::set_max_level(log::LevelFilter::Debug);
	}

	/// Everything the phase logger has caught since the last drain — the
	/// `derive …` lines only, so a dependency's own debug chatter can never
	/// read as a phase.
	fn take_phases() -> Vec<String> {
		use common::utils::MutexRecover;
		PHASES
			.mlock()
			.drain(..)
			.filter(|l| l.starts_with("derive "))
			.collect()
	}

	/// The hardening plan's P6: a build reads its source once and decodes
	/// it once. The record already carries the bytes' hash, so nothing
	/// re-blake3s the original; the probe's decode is the raster pass's
	/// decode; and a record that already has a phash gets no decode at
	/// all beyond the encode's own.
	#[test]
	fn a_conversion_reuses_the_records_hash_and_decodes_once() {
		use common::utils::LockedAtomic;

		use crate::db::{DB, Media, MediaId, probe::SourceKind};
		kurji::test_env::init();
		let dir = temp_dir("decode_once");
		let id = MediaId::from(7100u64);
		// Into the blob store, the way an upload lands: the record knows its
		// bytes' hash, which is the half this test is about
		let staged = dir.path().join("in.png");
		image::RgbImage::from_fn(300, 200, |x, y| {
			image::Rgb([(x % 251) as u8, (y % 241) as u8, ((x ^ y) % 239) as u8])
		})
		.save_with_format(&staged, image::ImageFormat::Png)
		.unwrap();
		let meta = FileMeta::from_path(&staged);
		let recorded = meta.b3().expect("an upload knows its bytes");
		let original = crate::db::blobs::path(&recorded);
		crate::db::blobs::stage(&staged, &recorded).unwrap();

		let db = LockedAtomic::new(std::sync::RwLock::new(DB::default()));
		db.wlock().add(
			Media {
				id,
				meta,
				..Default::default()
			},
			"anna".into(),
		);

		// A cold build: one decode, for the phash it is about to learn —
		// and the raster pass builds from that same image
		let _ref = VersionReference::from((id, VersionString::from("max=100_2")));
		let before = probe::decodes();
		let (_, meta_out, out) = do_convert(db.clone(), _ref.clone(), 1).expect("built");
		assert_eq!(
			probe::decodes() - before,
			1,
			"one decode for the whole build"
		);
		assert!(
			meta_out.probe.is_some(),
			"…and it still describes its output"
		);
		let probe = meta_out.probe.unwrap();
		assert_eq!(probe.kind, SourceKind::Raster);
		assert_eq!(
			probe.dims(),
			Some(dims_of(&out)),
			"the row describes the file the encoder actually wrote"
		);

		// The record's own hash is untouched, and it learned its phash
		{
			let m = db.rlock().get(id).unwrap();
			let m = m.rlock();
			assert_eq!(
				m.meta.b3(),
				Some(recorded),
				"nothing re-hashed the original"
			);
			assert!(
				m.meta.probe.as_ref().and_then(|p| p.phash).is_some(),
				"the one decode paid for the phash too"
			);
		}

		// A second build of the same source: the phash is already known, so
		// the probe skips its decode and only the raster pass decodes
		std::fs::remove_file(&out).ok();
		let _ref2 = VersionReference::from((id, VersionString::from("max=50_2")));
		let before = probe::decodes();
		do_convert(db.clone(), _ref2.clone(), 1).expect("built");
		assert_eq!(
			probe::decodes() - before,
			1,
			"still one decode — the probe's is skipped, the pass's is the build"
		);

		std::fs::remove_file(_ref2.path_out()).ok();
		std::fs::remove_file(original).ok();
	}

	/// Artifacts are named by hash, with no extension, so the format has to be
	/// sniffed rather than guessed from the path.
	fn dims_of(path: &Path) -> (u32, u32) {
		image::ImageReader::open(path)
			.unwrap()
			.with_guessed_format()
			.unwrap()
			.into_dimensions()
			.unwrap()
	}

	/// Runs one extractor for real, all the way to a finished artifact.
	fn extracted_dims(source: &Path, v: &str, tool: &'static str) -> (u32, u32) {
		let dir = source.parent().unwrap();
		let meta = FileMeta::from_path(&source.to_path_buf());
		let converted = extract_image(
			tool,
			&meta,
			&version(v),
			source,
			&dir.join("out.part"),
			&dir.join("out"),
			VersionReference::default(),
		);
		let (_, meta_out, path) = converted.expect("extraction failed");
		// The intermediate is cleaned up, whatever it was
		assert!(!dir.join("out.part.png").exists());
		assert_eq!(meta_out._type.as_ref(), "image/webp");
		dims_of(&path)
	}

	/// MEDIA-6: libwebp's encoder aborts past 16383 px on a side. The
	/// planner keeps every webp target inside it; this is the encoder's
	/// own backstop for a source the planner couldn't measure — a smaller
	/// preview, never a dead conversion thread.
	#[test]
	fn the_webp_encoder_never_takes_a_side_past_libwebps_limit() {
		let dir = temp_dir("webp_limit");
		let out = dir.join("wide.webp");
		let img = DynamicImage::new_rgb8(plan::WEBP_MAX_DIMENSION + 1, 2);
		save_webp_lossy(&img, &out).unwrap();
		let (w, h) = image::image_dimensions(&out).unwrap();
		assert!(
			w <= plan::WEBP_MAX_DIMENSION && h <= plan::WEBP_MAX_DIMENSION,
			"{w}×{h}"
		);
		assert_eq!(h, 2, "the short side keeps its size");
	}

	#[test]
	fn webp_previews_are_lossy() {
		let dir = temp_dir("webp_lossy");
		let src = dir.join("in.png");
		// A gradient: content a lossless encode can't shrink much
		image::ImageBuffer::from_fn(64, 64, |x, y| {
			image::Rgb([(x * 4) as u8, (y * 4) as u8, (x ^ y) as u8])
		})
		.save(&src)
		.unwrap();
		let converted = raster_pass(
			&src,
			ImageFormat::Png,
			None,
			&version("type=image/webp&max=32_2"),
			&dir.join("out.part"),
			&dir.join("out"),
			VersionReference::default(),
		);
		let (_, meta_out, path) = converted.expect("conversion failed");
		assert_eq!(meta_out._type.as_ref(), "image/webp");
		let bytes = std::fs::read(&path).unwrap();
		// The RIFF fourcc must be lossy VP8. The `image` crate's encoder only
		// writes VP8L (lossless), which made photo "previews" *bigger* than
		// their JPEG originals — this pins the libwebp path.
		assert_eq!(&bytes[8..16], b"WEBPVP8 ");

		// Alpha keeps its channel (VP8X + ALPH) without falling back to VP8L
		let src = dir.join("in_alpha.png");
		image::ImageBuffer::from_fn(64, 64, |x, y| {
			image::Rgba([(x * 4) as u8, (y * 4) as u8, 0, (x + y) as u8])
		})
		.save(&src)
		.unwrap();
		let converted = raster_pass(
			&src,
			ImageFormat::Png,
			None,
			&version("type=image/webp&max=32_2"),
			&dir.join("out_a.part"),
			&dir.join("out_a"),
			VersionReference::default(),
		);
		let (_, _, path) = converted.expect("conversion failed");
		let bytes = std::fs::read(&path).unwrap();
		assert_eq!(&bytes[8..16], b"WEBPVP8X");
		assert!(
			!bytes.windows(4).any(|w| w == b"VP8L"),
			"alpha must not silently fall back to lossless"
		);
	}

	#[test]
	fn a_pdf_page_becomes_a_real_image() {
		if !extract::available("pdftoppm") {
			return;
		}
		let dir = temp_dir("pdf");
		let pdf = dir.join("doc.pdf");
		std::fs::write(&pdf, MINIMAL_PDF).unwrap();
		// A 200×100pt page rendered into a 250px box
		assert_eq!(
			extracted_dims(&pdf, "type=image/webp&max=250_2", "pdftoppm"),
			(250, 125)
		);
	}

	/// How the text reader is driven, whatever this box has installed: the
	/// document in, the artifact out, UTF-8 whatever the locale says, and the
	/// page break the reader puts between pages left in — that form feed is
	/// how far a reader got, and the whole reason a trimmed read can say so.
	#[test]
	fn the_text_reader_is_driven_at_the_whole_document() {
		let args = text_command(
			"pdftotext",
			Path::new("/in/doc.pdf"),
			Path::new("/out/x.part"),
		)
		.get_args()
		.map(|a| a.to_string_lossy().to_string())
		.collect::<Vec<_>>()
		.join(" ");
		// (`nice -n 10` may be in front of all of it — the harness's wrapper,
		// see `tool::niced`)
		assert!(
			args.ends_with("-enc UTF-8 /in/doc.pdf /out/x.part"),
			"{args}"
		);
		// No page flags, deliberately: a text version is the whole document
		// (`plan::targets_text`), and poppler's own breaks are what split it
		for flag in ["-f", "-l", "-nopgbrk"] {
			assert!(!args.contains(flag), "{args}");
		}
	}

	/// The smallest pdf that actually *reads*: two 200×100pt pages with a line
	/// of words each. No xref table (poppler reconstructs one, which keeps the
	/// fixture legible), and the streams' `/Length`s are computed rather than
	/// counted by hand — a wrong one is exactly the kind of quiet difference
	/// between two poppler versions a test shouldn't rest on.
	fn text_pdf() -> String {
		let streams = [
			"BT /F1 12 Tf 10 50 Td (the lake trip was 2019) Tj ET",
			"BT /F1 12 Tf 10 50 Td (and page two) Tj ET",
		];
		let mut pdf = String::from("%PDF-1.4\n");
		pdf.push_str("1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n");
		pdf.push_str("2 0 obj<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>endobj\n");
		for (i, _) in streams.iter().enumerate() {
			pdf.push_str(&format!(
				"{} 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Contents {} 0 R/Resources<</Font<</F1 7 0 R>>>>>>endobj\n",
				3 + i,
				5 + i
			));
		}
		for (i, stream) in streams.iter().enumerate() {
			pdf.push_str(&format!(
				"{} 0 obj<</Length {}>>stream\n{stream}\nendstream\nendobj\n",
				5 + i,
				stream.len() + 1
			));
		}
		pdf.push_str("7 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\n");
		pdf.push_str("trailer<</Root 1 0 R>>\n");
		pdf
	}

	/// Runs the text reader for real, all the way to a finished artifact.
	fn extracted_text(source: &Path) -> (String, FileMeta) {
		let dir = source.parent().unwrap();
		let meta = FileMeta::from_path(&source.to_path_buf());
		let converted = extract_text(
			&meta,
			source,
			&dir.join("out.part"),
			&dir.join("out"),
			VersionReference::default(),
		);
		let (_, meta_out, path) = converted.expect("reading failed");
		(std::fs::read_to_string(path).unwrap(), meta_out)
	}

	/// A document's words, end to end: the text the reader wrote *is* the
	/// artifact, its own type is the one the request named (nothing can sniff
	/// words), and the page breaks are still in it — one form feed a page is
	/// what lets a reader count how far it got.
	#[test]
	fn a_pdf_with_a_text_layer_comes_out_as_words() {
		if !extract::available("pdftotext") {
			return;
		}
		let dir = temp_dir("pdftext");
		let pdf = dir.join("doc.pdf");
		std::fs::write(&pdf, text_pdf()).unwrap();
		let (text, meta_out) = extracted_text(&pdf);
		assert_eq!(meta_out._type.as_ref(), extract::TYPE_TEXT);
		assert!(text.contains("the lake trip was 2019"), "{text:?}");
		assert!(text.contains("and page two"), "{text:?}");
		assert_eq!(
			text.matches('\u{c}').count(),
			2,
			"one break a page: {text:?}"
		);
		// Words have no pixels to describe, and the artifact's probe says so
		// without pretending the file was unreadable
		let probe = meta_out
			.probe
			.expect("a text artifact still describes itself");
		assert_eq!(probe.dims(), None);
		assert!(probe.date_read && probe.tags_read && probe.phash_read);

		// A document with no text layer reads as nothing at all — the page
		// breaks and not one word, which is exactly how a scan is told from a
		// document
		let scanned = dir.join("scan.pdf");
		std::fs::write(&scanned, MINIMAL_PDF).unwrap();
		let (text, _) = extracted_text(&scanned);
		assert_eq!(
			text.matches(char::is_whitespace).count(),
			text.len(),
			"a page with no words yields only its break: {text:?}"
		);
	}

	#[test]
	fn an_svg_renders_at_the_size_it_was_asked_for() {
		let Opener::Tool(tool) = extract::opener(SourceKind::Vector, "image/svg+xml") else {
			return;
		};
		let dir = temp_dir("svg");
		let svg = dir.join("v.svg");
		std::fs::write(
			&svg,
			concat!(
				"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"5\">",
				"<rect width=\"10\" height=\"5\" fill=\"red\"/></svg>"
			),
		)
		.unwrap();
		// A vector has no resolution of its own, so 1000_2 is a real render size —
		// *up* from the nominal 10×5, which no raster request would ever be
		assert_eq!(
			extracted_dims(&svg, "type=image/webp&max=1000_2", tool),
			(1000, 500)
		);
	}

	/// ffmpeg is a required system dependency, but skip gracefully if it's absent
	fn ffmpeg_makes(args: &[&str], out: &Path) -> bool {
		std::process::Command::new("ffmpeg")
			.args(["-y", "-v", "error"])
			.args(args)
			.arg(out)
			.status()
			.is_ok_and(|s| s.success())
	}

	#[test]
	fn a_waveform_is_drawn_from_the_whole_track() {
		let dir = temp_dir("wave");
		let audio = dir.join("a.wav");
		if !ffmpeg_makes(
			&["-f", "lavfi", "-i", "sine=frequency=440:duration=2"],
			&audio,
		) {
			return;
		}
		let meta = FileMeta::from_path(&audio);
		let converted = waveform(
			&meta,
			&version("type=image/webp&max=500_2"),
			&audio,
			&dir.join("out.part"),
			&dir.join("out"),
			VersionReference::default(),
		);
		let (_, meta_out, path) = converted.expect("waveform failed");
		assert_eq!(meta_out._type.as_ref(), "image/webp");
		assert_eq!(dims_of(&path), (500, 200));
	}

	#[test]
	fn cover_art_beats_a_waveform_when_there_is_one() {
		let dir = temp_dir("cover");
		let art = dir.join("art.png");
		// A 64×32 cover: not 5:2, so the output shape alone tells the two paths
		// apart (a waveform of the same bound would be 500×200)
		image::ImageBuffer::from_pixel(64, 32, image::Rgb([10u8, 200, 40]))
			.save(&art)
			.unwrap();
		let audio = dir.join("a.mp3");
		let made = std::process::Command::new("ffmpeg")
			.args([
				"-y",
				"-v",
				"error",
				"-f",
				"lavfi",
				"-i",
				"sine=frequency=440:duration=1",
			])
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
			.arg(&audio)
			.status()
			.is_ok_and(|s| s.success());
		if !made {
			return;
		}

		let mut meta = FileMeta::from_path(&audio);
		meta.probe = probe::probe_path(&audio, &meta._type, None).map(Box::new);
		assert!(meta.probe.as_ref().unwrap().has_cover);
		let (_, meta_out, path) = audio_poster(
			&meta,
			&version("type=image/webp&max=500_2"),
			&audio,
			&dir.join("out.part"),
			&dir.join("out"),
			VersionReference::default(),
		)
		.expect("cover art failed");
		assert_eq!(meta_out._type.as_ref(), "image/webp");
		// The cover's own aspect, never upscaled: the bound is a ceiling
		assert_eq!(dims_of(&path), (64, 32));
		assert!(
			!dir.join("out.part.png").exists(),
			"intermediate is cleaned"
		);

		// No cover recorded → the drawn strip, same key, same request
		meta.probe.as_mut().unwrap().has_cover = false;
		let (_, _, path) = audio_poster(
			&meta,
			&version("type=image/webp&max=500_2"),
			&audio,
			&dir.join("out2.part"),
			&dir.join("out2"),
			VersionReference::default(),
		)
		.expect("waveform failed");
		assert_eq!(dims_of(&path), (500, 200));
	}

	/// The librarian's strict thumb of a video is a JPEG frame — ffmpeg's
	/// encoder for it is `mjpeg`, and asking for `jpeg` used to fail every
	/// poster the look wanted.
	#[test]
	fn a_jpeg_poster_grabs_a_frame() {
		let dir = temp_dir("jpeg_poster");
		let video = dir.join("v.mp4");
		if !ffmpeg_makes(
			&[
				"-f",
				"lavfi",
				"-i",
				"testsrc=duration=2:size=320x240:rate=10",
				"-c:v",
				"libx264",
				"-pix_fmt",
				"yuv420p",
			],
			&video,
		) {
			return;
		}
		let mut meta = FileMeta::from_path(&video);
		meta.probe = probe::probe_path(&video, &meta._type, None).map(Box::new);
		let converted = transcode_video(
			&meta,
			&version("type=image/jpeg&ss=1&strict=1&max=160_2"),
			&video,
			&dir.join("out.part"),
			&dir.join("out"),
			VersionReference::default(),
			1,
		);
		let (_, out, path) = converted.expect("a jpeg poster");
		assert_eq!(out._type.as_ref(), "image/jpeg", "{out:?}");
		assert_eq!(FileMeta::from_path(&path)._type.as_ref(), "image/jpeg");
	}

	#[test]
	fn a_sprite_sheet_is_one_image_of_many_frames() {
		let dir = temp_dir("sprite");
		let video = dir.join("v.mp4");
		if !ffmpeg_makes(
			&[
				"-f",
				"lavfi",
				"-i",
				"testsrc=duration=10:size=320x240:rate=10",
				"-c:v",
				"libx264",
				"-pix_fmt",
				"yuv420p",
			],
			&video,
		) {
			return;
		}
		let mut meta = FileMeta::from_path(&video);
		meta.probe = probe::probe_path(&video, &meta._type, None).map(Box::new);
		let converted = transcode_video(
			&meta,
			&version("type=image/webp&sprite=160"),
			&video,
			&dir.join("out.part"),
			&dir.join("out"),
			VersionReference::default(),
			1,
		);
		let (_, _, path) = converted.expect("sprite failed");
		// 10×10 tiles of a 160-wide scale of a 320×240 source
		assert_eq!(dims_of(&path), (1600, 1200));
	}

	/// An exit status is not an artifact. The finish path is the one place
	/// every writer publishes through, and it refuses a `.part` that is
	/// missing or empty — with a sentence that says so, not a rename error
	/// about a name nobody wrote.
	#[test]
	fn a_build_that_produced_nothing_is_never_published() {
		kurji::test_env::init();
		let dir = temp_dir("produced_nothing");
		let part = dir.join("out.part");
		let out = dir.join("out");

		// A write truncated by ENOSPC, a caught panic: a zero-byte part is
		// not an artifact
		std::fs::write(&part, b"").unwrap();
		let err = finish(&part, &out, VersionReference::default(), false, None)
			.expect_err("an empty part must not publish");
		assert!(err.1.to_string().contains("produced nothing"), "{err:?}");
		assert!(!out.exists(), "nothing was published");

		// …and the same when the writer never made the file at all
		// (`ffmpeg -frames:v 1` past EOF exits 0 writing nothing)
		std::fs::remove_file(&part).unwrap();
		let err = finish(&part, &out, VersionReference::default(), false, None)
			.expect_err("a missing part must not publish");
		assert!(err.1.to_string().contains("produced nothing"), "{err:?}");
		assert!(!out.exists(), "nothing was published");
	}

	/// A `.part` left behind by an earlier attempt in this boot is not an
	/// input. Every writer clears it before it starts, so a build that dies
	/// on the way leaves no leftovers for a later build to rename in.
	#[test]
	fn a_stale_part_is_cleared_before_the_writer_starts() {
		let dir = temp_dir("stale_part");
		let part = dir.join("out.part");
		let out = dir.join("out");
		std::fs::write(&part, b"truncated leftovers").unwrap();
		// The source is gone, so this pass dies before it encodes anything —
		// and the stale file goes with it rather than becoming a later
		// build's "success"
		let err = raster_pass(
			&dir.join("missing.png"),
			ImageFormat::Png,
			None,
			&version("type=image/webp&max=32_2"),
			&part,
			&out,
			VersionReference::default(),
		)
		.expect_err("a missing source must fail the pass");
		assert!(!out.exists(), "nothing was published: {err:?}");
		assert!(
			!part.exists(),
			"the stale part is gone, not left for a rename"
		);
	}

	/// Measured: `ffmpeg -ss` past EOF with `-frames:v 1 -c:v png` exits **0**
	/// and writes nothing (n9.0.2). A tool that produced nothing must not
	/// publish the `.part` an earlier attempt left, and the row must not
	/// report a rename error about a name the tool never wrote. Asserted by
	/// outcome, so an ffmpeg version that fails loudly passes too.
	#[test]
	fn a_tool_that_writes_nothing_never_publishes() {
		let dir = temp_dir("wrote_nothing");
		let video = dir.join("v.mp4");
		if !ffmpeg_makes(
			&[
				"-f",
				"lavfi",
				"-i",
				"testsrc=duration=2:size=320x240:rate=10",
				"-c:v",
				"libx264",
				"-pix_fmt",
				"yuv420p",
			],
			&video,
		) {
			return;
		}
		let mut meta = FileMeta::from_path(&video);
		meta.probe = probe::probe_path(&video, &meta._type, None).map(Box::new);
		let part = dir.join("out.part");
		let out = dir.join("out");
		// An earlier attempt (ENOSPC, a caught panic) left a truncated file
		// where this build's artifact would go
		std::fs::write(&part, b"truncated leftovers").unwrap();
		// 99 s of seek on a 2 s source: no frame to grab
		let err = transcode_video(
			&meta,
			&version("type=image/png&ss=99"),
			&video,
			&part,
			&out,
			VersionReference::default(),
			1,
		)
		.expect_err("no frame must not publish");
		assert!(!out.exists(), "nothing was published: {err:?}");
		assert!(!part.exists(), "no stale part is left for a later build");
		assert!(
			!err.1.to_string().contains("Rename error"),
			"the row says what happened, not what rename made of it: {err:?}"
		);
	}

	/// A build whose bytes can't be made durable must not publish either: the
	/// version row is committed durably the moment this returns and the name
	/// it carries is immutable, so a file that may never have reached the
	/// platter would stay truncated for ever, invisibly.
	///
	/// There is no seam to force a `sync_all` failure, so this drives the
	/// gate through the open-before-sync branch — the same return, and the
	/// same no-rename, as a failed sync.
	#[cfg(unix)]
	#[test]
	fn a_build_that_cannot_be_synced_is_not_published() {
		use std::os::unix::fs::PermissionsExt;
		kurji::test_env::init();
		let dir = temp_dir("unsyncable");
		let part = dir.join("out.part");
		let out = dir.join("out");
		std::fs::write(&part, b"real bytes").unwrap();
		std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o000)).unwrap();
		if std::fs::File::open(&part).is_ok() {
			// A root (or exotic) box opens a 000 file anyway; nothing to force
			std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o600)).ok();
			return;
		}
		let err = finish(&part, &out, VersionReference::default(), false, None)
			.expect_err("an unsyncable part must not publish");
		assert!(err.1.to_string().contains("Sync error"), "{err:?}");
		assert!(!out.exists(), "nothing was published");
		std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o600)).ok();
	}
}
