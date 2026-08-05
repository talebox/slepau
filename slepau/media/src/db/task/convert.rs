use std::path::{Path, PathBuf};

use common::utils::{DbError, LockedAtomic, CACHE_FOLDER};
use image::{imageops::FilterType, ImageFormat};
use log::{error, info};
use media::MEDIA_FOLDER;

use crate::db::{
	meta::FileMeta,
	plan::{self, Plan},
	probe::{self, SourceKind},
	version::{Version, VersionReference},
	DB,
};

/// Does conversion, this is the function spawned
/// that actually does the conversion and updates accordingly
///
/// Re-plans against a fresh probe, so decisions are right even when the
/// request-time probe was missing (legacy media) or stale. When the fresh
/// look says no conversion is needed at all, the output is hard-linked
/// instead of transcoded.
pub fn do_convert(
	db: LockedAtomic<DB>,
	_ref: VersionReference,
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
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
	let plan = {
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

	match plan {
		Plan::Invalid(e) => Err((_ref, e)),
		Plan::ServeOriginal => link_or_copy(&path_in, &path_part, &path_out, _ref),
		Plan::ServeExisting(key) => {
			let src = VersionReference::from((_ref.id, key)).path_out();
			if src.exists() {
				link_or_copy(&src, &path_part, &path_out, _ref)
			} else {
				transcode(
					&meta,
					&plan::normalize(&meta, &request),
					&path_in,
					&path_part,
					&path_out,
					_ref,
				)
			}
		},
		Plan::Remux(v) => remux(&v, &path_in, &path_part, &path_out, _ref),
		Plan::Transcode(v) => transcode(&meta, &v, &path_in, &path_part, &path_out, _ref),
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
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
	std::fs::remove_file(path_part).ok(); // stale .part from a crash
	std::fs::hard_link(src, path_part)
		.or_else(|_| std::fs::copy(src, path_part).map(|_| ()))
		.map_err(|e| {
			(
				_ref.clone(),
				format!("Couldn't reference '{}': {e}", src.to_string_lossy()).into(),
			)
		})?;
	info!("Linked {_ref} instead of converting");
	finish(path_part, path_out, _ref, true)
}

/// Container swap without re-encoding: seconds instead of minutes, lossless
fn remux(
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
	let container = v
		._type
		.as_deref()
		.and_then(|t| t.split('/').last())
		.unwrap_or("mp4");
	let mut command = std::process::Command::new("ffmpeg");
	command
		.args(["-y", "-i"])
		.arg(path_in)
		.args(["-c", "copy", "-f", ffmpeg_format(container)])
		.arg(path_part);
	run_ffmpeg(command, path_part, &_ref)?;
	finish(path_part, path_out, _ref, false)
}

fn transcode(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
	let kind = meta
		.probe
		.as_ref()
		.map(|p| p.kind)
		.unwrap_or_else(|| SourceKind::from_mime(&meta._type));
	match kind {
		SourceKind::Raster => transcode_raster(meta, v, path_in, path_part, path_out, _ref),
		SourceKind::Video => transcode_video(meta, v, path_in, path_part, path_out, _ref),
		SourceKind::Audio => transcode_audio(v, path_in, path_part, path_out, _ref),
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
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
	let mut format = ImageFormat::from_mime_type(meta._type.clone()).ok_or_else(|| {
		(
			_ref.clone(),
			DbError::from(format!("Unknown image type '{}'.", meta._type)),
		)
	})?;

	let mut img = image::load(
		std::io::BufReader::new(
			std::fs::File::open(path_in)
				.map_err(|err| (_ref.clone(), err.to_string().into()))?,
		),
		format,
	)
	.map_err(|err| (_ref.clone(), err.to_string().into()))?;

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

fn transcode_video(
	meta: &FileMeta,
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
	let targets_image = v._type.as_deref().map_or(false, |t| t.starts_with("image"));

	info!(
		"In {}, out {}",
		path_in.to_str().unwrap(),
		path_part.to_str().unwrap()
	);

	let mut command = std::process::Command::new("ffmpeg");
	command.args(["-y", "-i"]).arg(path_in);

	if targets_image {
		// Export first frame as an image
		command.args(["-frames:v", "1"]);

		// Scale in the same pass when the source dims are known
		let scaled = match (&v.max, meta.probe.as_ref().and_then(|p| p.dims())) {
			(Some(max), Some((w, h))) => {
				let (tw, th) = plan::even(plan::target_dims(w, h, max));
				if (tw, th) != (w, h) {
					command.args(["-vf", &format!("scale={tw}:{th}")]);
				}
				true
			},
			_ => false,
		};

		command.args(["-f", "image2"]);
		command.args([
			"-c:v",
			v._type
				.as_deref()
				.and_then(|t| t.split('/').last())
				.unwrap_or("webp"),
		]);
		command.arg(path_part);
		run_ffmpeg(command, path_part, &_ref)?;

		// Probe-less legacy fallback: shrink the grabbed frame after the fact
		if !scaled {
			if let (Some(_type), Some(max)) = (v._type.clone(), v.max.clone()) {
				let format = ImageFormat::from_mime_type(_type.clone()).ok_or_else(|| {
					(
						_ref.clone(),
						DbError::from(format!("Unknown image type '{}'.", _type)),
					)
				})?;
				let img = image::load(
					std::io::BufReader::new(
						std::fs::File::open(path_part)
							.map_err(|err| (_ref.clone(), err.to_string().into()))?,
					),
					format,
				)
				.map_err(|err| (_ref.clone(), err.to_string().into()))?;
				let (tw, th) = plan::target_dims(img.width(), img.height(), &max);
				img
					.resize_exact(tw, th, FilterType::Triangle)
					.save_with_format(path_part, format)
					.map_err(|err| (_ref.clone(), err.to_string().into()))?;
			}
		}
	} else {
		if let Some(c_v) = &v.c_v {
			command.args(["-c:v", c_v.as_str()]);
			preset(&mut command, c_v);
		}
		if let Some(c_a) = &v.c_a {
			command.args(["-c:a", c_a.as_str()]);
		}
		if let Some(b_v) = &v.b_v {
			command.args(["-b:v", b_v.as_str()]);
		}
		if let Some(b_a) = &v.b_a {
			command.args(["-b:a", b_a.as_str()]);
		}
		let container = v
			._type
			.as_deref()
			.and_then(|t| t.split('/').last())
			.unwrap_or("mp4");
		command.args(["-f", ffmpeg_format(container)]);
		command.arg(path_part);
		run_ffmpeg(command, path_part, &_ref)?;
	}

	finish(path_part, path_out, _ref, false)
}

fn transcode_audio(
	v: &Version,
	path_in: &Path,
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
	let mut command = std::process::Command::new("ffmpeg");
	command
		.args(["-y", "-i"])
		.arg(path_in)
		.arg("-vn")
		.args(["-c:a", v.c_a.as_deref().unwrap_or("aac")]);
	if let Some(b_a) = &v.b_a {
		command.args(["-b:a", b_a.as_str()]);
	}
	let container = v
		._type
		.as_deref()
		.and_then(|t| t.split('/').last())
		.unwrap_or("mp4");
	command.args(["-f", ffmpeg_format(container)]);
	command.arg(path_part);
	run_ffmpeg(command, path_part, &_ref)?;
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

fn run_ffmpeg(
	mut command: std::process::Command,
	path_part: &Path,
	_ref: &VersionReference,
) -> Result<(), (VersionReference, DbError)> {
	match command.output() {
		Ok(out) if out.status.success() => Ok(()),
		Ok(out) => {
			let stderr = String::from_utf8_lossy(&out.stderr);
			error!("ffmpeg failed for {}: {}", _ref, stderr);
			// Don't keep a partial/corrupt output file around
			std::fs::remove_file(path_part).ok();
			Err((
				_ref.clone(),
				format!(
					"ffmpeg failed: '{}'.",
					stderr.chars().take(500).collect::<String>()
				)
				.into(),
			))
		},
		Err(err) => Err((_ref.clone(), format!("ffmpeg error: '{}'.", err).into())),
	}
}

/// Renames the `.part` into place and probes the result for the versions map
fn finish(
	path_part: &Path,
	path_out: &Path,
	_ref: VersionReference,
	is_reference: bool,
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
	std::fs::rename(path_part, path_out)
		.map_err(|e| (_ref.clone(), format!("Rename error: {e}").into()))?;
	let mut meta_out = FileMeta::from_path(&path_out.to_path_buf());
	meta_out.probe = probe::probe_path(path_out, &meta_out._type, None);
	if is_reference {
		// A link isn't new bytes: don't double-count the user quota
		meta_out.size = 0;
	}
	Ok((_ref, meta_out, path_out.to_path_buf()))
}
