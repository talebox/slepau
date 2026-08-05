use std::{
	path::{Path, PathBuf},
	time::Duration,
};

use common::utils::{DbError, LockedAtomic, CACHE_FOLDER};
use image::{imageops::FilterType, DynamicImage, ImageFormat};
use log::{error, info};
use media::MEDIA_FOLDER;

use crate::db::{
	meta::FileMeta,
	plan::{self, Plan},
	probe::{self, Probe, SourceKind},
	tool,
	version::{Ss, Version, VersionReference},
	DB,
};

type Converted =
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
	if !out_folder.exists() {
		std::fs::create_dir(out_folder).expect("Should be able to mkdir?");
	}
	let path_in = std::path::Path::new(MEDIA_FOLDER.as_str()).join(_ref.filename_in());
	let path_out = out_folder.join(_ref.filename_out());
	// Written with a `.part` suffix first: a crash never leaves a file that
	// looks complete, the rename is atomic, and cache_sweep reaps leftovers
	let path_part = out_folder.join(format!("{}.part", _ref.filename_out()));

	let meta = {
		let mut m = FileMeta::from_path(&path_in);
		m.probe = probe::probe_path(&path_in, &m._type, m.exif.as_ref());
		m
	};
	// Write the probe back if the DB didn't have it yet
	if let Some(media) = db.read().unwrap().get(_ref.id) {
		let mut media = media.write().unwrap();
		if media.meta.probe.is_none() && meta.probe.is_some() {
			media.meta.probe = meta.probe.clone();
		}
	}

	let request: Version = (&_ref.version).into();
	let mut plan = {
		let db = db.read().unwrap();
		match db.get(_ref.id) {
			Some(m) => {
				let m = m.read().unwrap();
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
	if let Plan::ServeExisting(key) = &plan {
		if !VersionReference::from((_ref.id, key.clone()))
			.path_out()
			.exists()
		{
			plan = plan::plan(&meta, &request, &Default::default());
		}
	}

	match plan {
		Plan::Invalid(e) => Err((_ref, e)),
		Plan::ServeOriginal => link_or_copy(&path_in, &path_part, &path_out, _ref),
		Plan::ServeExisting(key) => {
			let src = VersionReference::from((_ref.id, key)).path_out();
			link_or_copy(&src, &path_part, &path_out, _ref)
		},
		Plan::Remux(v) => remux(&meta, &v, &path_in, &path_part, &path_out, _ref),
		Plan::Transcode(v) => {
			transcode(&meta, &v, &path_in, &path_part, &path_out, _ref, threads)
		},
	}
}

/// The request turned out satisfiable by an existing file: reference it
/// instead of transcoding. Hard link (zero extra disk, same volume), copy as
/// a cross-filesystem fallback.
fn link_or_copy(
	src: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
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
	finish(path_part, path_out, _ref, linked)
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
		.and_then(|t| t.split('/').last())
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
	run_ffmpeg(command, path_part, &_ref, tool::remux(duration(meta)))?;
	finish(path_part, path_out, _ref, false)
}

fn transcode(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	threads: usize,
) -> Converted {
	let kind = meta
		.probe
		.as_ref()
		.map(|p| p.kind)
		.unwrap_or_else(|| SourceKind::from_mime(&meta._type));
	match kind {
		SourceKind::Raster => transcode_raster(meta, v, path_in, path_part, path_out, _ref),
		SourceKind::Video => {
			transcode_video(meta, v, path_in, path_part, path_out, _ref, threads)
		},
		SourceKind::Audio => {
			transcode_audio(meta, v, path_in, path_part, path_out, _ref, threads)
		},
		other => Err((
			_ref.clone(),
			format!("No extractor for {other:?} sources yet.").into(),
		)),
	}
}

fn transcode_raster(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Converted {
	let mut format = ImageFormat::from_mime_type(meta._type.clone()).ok_or_else(|| {
		(
			_ref.clone(),
			DbError::from(format!("Unknown image type '{}'.", meta._type)),
		)
	})?;

	let mut img =
		load_limited(path_in, format).map_err(|err| (_ref.clone(), err.into()))?;

	// Bake EXIF orientation in before anything else; probe dims are
	// display-space, so downstream math never thinks about orientation
	if let Some(orientation) = meta.exif.as_ref().and_then(|v| v.to_exif()).and_then(|e| {
		e.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
			.cloned()
	}) {
		if let Some(v) = orientation.value.get_uint(0) {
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
	}

	// Orientation bake → crop → resize → encode. Probe dims are display-space,
	// so by this point the crop rectangle means what the requester meant.
	if let Some(c) = &v.crop {
		img = img.crop_imm(c.x, c.y, c.w, c.h);
	}

	if let Some(max) = &v.max {
		let (tw, th) = plan::target_dims(img.width(), img.height(), max);
		if (tw, th) != (img.width(), img.height()) {
			img = img.resize_exact(tw, th, FilterType::Triangle);
		}
	}

	if let Some(_type) = &v._type {
		format = ImageFormat::from_mime_type(_type.clone()).ok_or_else(|| {
			(
				_ref.clone(),
				DbError::from(format!("Unknown image type '{}'.", _type)),
			)
		})?;
	}

	img
		.save_with_format(path_part, format)
		.map_err(|err| (_ref.clone(), err.to_string().into()))?;

	finish(path_part, path_out, _ref, false)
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
	let targets_image = v._type.as_deref().map_or(false, |t| t.starts_with("image"));
	let probe = meta.probe.as_ref();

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
	command.arg("-i").arg(path_in);
	command.args(["-threads", &threads.to_string()]);

	let filters = video_filters(v, probe);
	if let Some(filters) = &filters {
		command.args(["-vf", filters]);
	}

	if targets_image {
		// Export a single frame as an image — one pass, scaling included
		command.args(["-frames:v", "1"]);
		command.args(["-f", "image2"]);
		command.args([
			"-c:v",
			v._type
				.as_deref()
				.and_then(|t| t.split('/').last())
				.unwrap_or("webp"),
		]);
		command.arg(path_part);
		run_ffmpeg(command, path_part, &_ref, tool::THUMBNAIL)?;

		// Probe-less legacy fallback: without source dims there was nothing to
		// scale to, so shrink the grabbed frame after the fact
		if filters.is_none() {
			if let (Some(_type), Some(max)) = (v._type.clone(), v.max.clone()) {
				let format = ImageFormat::from_mime_type(_type.clone()).ok_or_else(|| {
					(
						_ref.clone(),
						DbError::from(format!("Unknown image type '{}'.", _type)),
					)
				})?;
				let img =
					load_limited(path_part, format).map_err(|err| (_ref.clone(), err.into()))?;
				let (tw, th) = plan::target_dims(img.width(), img.height(), &max);
				img
					.resize_exact(tw, th, FilterType::Triangle)
					.save_with_format(path_part, format)
					.map_err(|err| (_ref.clone(), err.to_string().into()))?;
			}
		}
	} else {
		if let Some(len) = cut_len(v) {
			command.args(["-t", &secs(len)]);
		}
		if let Some(c_v) = &v.c_v {
			// Keys name codec families; picking the encoder is the executor's job
			let encoder = plan::encoder_for(c_v);
			command.args(["-c:v", encoder]);
			preset(&mut command, encoder);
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
			.and_then(|t| t.split('/').last())
			.unwrap_or("mp4");
		let muxer = ffmpeg_format(container);
		command.args(["-f", muxer]);
		faststart(&mut command, muxer);
		command.arg(path_part);
		run_ffmpeg(command, path_part, &_ref, tool::transcode(duration(meta)))?;
	}

	finish(path_part, path_out, _ref, false)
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
		.and_then(|t| t.split('/').last())
		.unwrap_or("mp4");
	let muxer = ffmpeg_format(container);
	command.args(["-f", muxer]);
	faststart(&mut command, muxer);
	command.arg(path_part);
	run_ffmpeg(command, path_part, &_ref, tool::transcode(duration(meta)))?;
	finish(path_part, path_out, _ref, false)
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
	let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
	let mut reader = image::ImageReader::with_format(std::io::BufReader::new(file), format);
	let mut limits = image::Limits::default();
	limits.max_alloc = Some(1 << 30); // 1 GiB
	limits.max_image_width = Some(32_768);
	limits.max_image_height = Some(32_768);
	reader.limits(limits);
	reader.decode().map_err(|e| e.to_string())
}

fn run_ffmpeg(
	command: std::process::Command,
	path_part: &Path,
	_ref: &VersionReference,
	timeout: Duration,
) -> Result<(), (VersionReference, DbError)> {
	let fail = |msg: String| {
		error!("ffmpeg failed for {}: {}", _ref, msg);
		// Don't keep a partial/corrupt output file around
		std::fs::remove_file(path_part).ok();
		(
			_ref.clone(),
			format!(
				"ffmpeg failed: '{}'.",
				msg.chars().take(500).collect::<String>()
			)
			.into(),
		)
	};
	match tool::run(command, timeout) {
		Ok(out) if out.status.success() => Ok(()),
		Ok(out) => Err(fail(String::from_utf8_lossy(&out.stderr).to_string())),
		Err(err) => Err(fail(err)),
	}
}

/// Renames the `.part` into place and probes the result for the versions map
fn finish(
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	is_link: bool,
) -> Converted {
	std::fs::rename(path_part, path_out)
		.map_err(|e| (_ref.clone(), format!("Rename error: {e}").into()))?;
	let mut meta_out = FileMeta::from_path(&path_out.to_path_buf());
	meta_out.probe = probe::probe_path(path_out, &meta_out._type, None);
	if is_link {
		// A hard link isn't new bytes: don't double-count the user quota.
		// A cross-volume *copy* is, and keeps its real size.
		meta_out.size = 0;
	}
	Ok((_ref, meta_out, path_out.to_path_buf()))
}

#[cfg(test)]
mod test {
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
}
