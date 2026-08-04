use std::path::PathBuf;

use common::utils::{DbError, CACHE_FOLDER};
use image::{imageops::FilterType, ImageFormat};
use log::{error, info};
use media::MEDIA_FOLDER;

use crate::db::{
	meta::FileMeta,
	version::{Max, Version, VersionReference},
};

/// With the help of the FileMeta we're able to further constrain the version
pub fn version_mapping(meta: &FileMeta, mut version: Version) -> Version {
	if version._type.as_deref() == Some(&meta._type) {
		version._type = None
	}
	if meta._type.starts_with("image") {
		version.b_a = None;
		version.b_v = None;
		version.c_a = None;
		version.c_v = None;
	}
	// A video sourced image target is a thumbnail frame grab,
	// where a max constraint does make sense
	let targets_image = version
		._type
		.as_deref()
		.map_or(false, |t| t.starts_with("image"));
	if meta._type.starts_with("video") && !targets_image {
		version.max = None;
	}

	version
}

/// Resizes so the result fits within `max`, preserving aspect ratio
fn resize_max(img: image::DynamicImage, max: Max) -> image::DynamicImage {
	let mut width = img.width() as f32;
	let mut height = img.height() as f32;

	match max {
		Max::Absolute(x, y) => {
			if let Some(x) = x {
				width = x as f32
			}
			if let Some(y) = y {
				height = y as f32
			}
		},
		Max::Area(area) => {
			let max_area = area as f32;
			let max_to_current = (max_area / (width * height)).sqrt();
			if max_to_current < 1. {
				width *= max_to_current;
				height *= max_to_current;
			}
		},
	}
	img.resize(
		width.round() as u32,
		height.round() as u32,
		FilterType::Triangle,
	)
}

/// Does conversion, this is the function spawned
/// that actually does the conversion and updates accordingly
pub fn do_convert(
	_ref: VersionReference,
) -> Result<(VersionReference, FileMeta, PathBuf), (VersionReference, DbError)> {
	let out_folder = std::path::Path::new(CACHE_FOLDER.as_str());
	if !out_folder.exists() {
		std::fs::create_dir(out_folder).expect("Should be able to mkdir?");
	}
	let path_in = std::path::Path::new(MEDIA_FOLDER.as_str()).join(_ref.filename_in());
	let path_out = out_folder.join(_ref.filename_out());

	// let data = std::fs::read(&path).map_err(|e| (_ref.clone(), DbError::NotFound))?;
	let meta = FileMeta::from_path(&path_in);
	let version: Version = (&_ref.version).into();

	if meta._type.starts_with("image") {
		// let mut format = image::guess_format(&data).unwrap();
		let mut format =
			ImageFormat::from_mime_type(meta._type.clone()).ok_or_else(|| {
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

		if let Some(orientation) = meta.exif.and_then(|v| v.to_exif()).and_then(|e| {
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

		if let Some(max) = version.max {
			img = resize_max(img, max);
		}

		if let Some(_type) = version._type {
			format = ImageFormat::from_mime_type(_type.clone()).ok_or_else(|| {
				(
					_ref.clone(),
					DbError::from(format!("Unknown image type '{}'.", _type)),
				)
			})?;
		}

		img
			.save_with_format(path_out.clone(), format)
			.map_err(|err| (_ref.clone(), err.to_string().into()))?;

		let meta_out = FileMeta::from_path(&path_out);

		Ok((_ref, meta_out, path_out))
	} else if meta._type.clone().starts_with("video") {
		info!(
			"In {}, out {}",
			path_in.to_str().unwrap(),
			path_out.to_str().unwrap()
		);

		let targets_image = version
			._type
			.as_deref()
			.map_or(false, |t| t.starts_with("image"));

		let mut command = std::process::Command::new("ffmpeg");
		command.args(["-y", "-i", path_in.to_str().unwrap()]);

		if targets_image {
			// Export first frame as an image
			// ffmpeg -i inputfile -vf "select=eq(n\,0)" -c:v png output_image

			command.args(["-frames:v", "1", "-f", "image2"]);

			command.args([
				"-c:v",
				version
					._type
					.clone()
					.and_then(|t| t.split('/').last().map(|t| t.to_string()))
					.or(version.c_v.clone())
					.unwrap_or_else(|| "webp".into())
					.as_str(),
			]);

		// I was thinking of going over the output with the image conversion processor above but nah, too much work.
		} else {
			// Set video output options

			// Codec video
			// let c_v = version.c_v.or_else(|| Some("libsvtav1".into()));
			if let Some(c_v) = version.c_v {
				command.args(["-c:v", c_v.as_str()]);
			}
			// Codec audio
			// let c_a = version.c_a.or_else(|| Some("mp3".into()));
			if let Some(c_a) = version.c_a {
				command.args(["-c:a", c_a.as_str()]);
			}

			// Bitrate video
			// let b_v = version.b_v.or_else(|| Some("2M".into()));
			if let Some(b_v) = version.b_v {
				command.args(["-b:v", b_v.as_str()]);
			}
			// Bitrate audio
			// let b_a = version.b_a.or_else(|| Some("90k".into()));
			if let Some(b_a) = version.b_a {
				command.args(["-b:a", b_a.as_str()]);
			}

			let _type = Some("video/mp4".to_string())// version._type.or(Some(meta._type))
			;
			if let Some(_type) = _type.and_then(|t| t.split('/').last().map(|t| t.to_string()))
			{
				command.args(["-f", _type.as_str()]);
			}
		}

		command.arg(path_out.to_str().unwrap());
		match command.output() {
			Ok(out) => {
				if !out.status.success() {
					let stderr = String::from_utf8_lossy(&out.stderr);
					error!("ffmpeg failed for {}: {}", _ref, stderr);
					// Don't keep a partial/corrupt output file around
					std::fs::remove_file(&path_out).ok();
					return Err((
						_ref,
						format!(
							"ffmpeg failed: '{}'.",
							stderr.chars().take(500).collect::<String>()
						)
						.into(),
					));
				}
			},
			Err(err) => {
				return Err((_ref, format!("ffmpeg error: '{}'.", err).into()));
			},
		}

		// Shrink thumbnail frames in place when a max was requested
		if targets_image {
			if let (Some(_type), Some(max)) = (version._type.clone(), version.max) {
				let format = ImageFormat::from_mime_type(_type.clone()).ok_or_else(|| {
					(
						_ref.clone(),
						DbError::from(format!("Unknown image type '{}'.", _type)),
					)
				})?;
				let img = image::load(
					std::io::BufReader::new(
						std::fs::File::open(&path_out)
							.map_err(|err| (_ref.clone(), err.to_string().into()))?,
					),
					format,
				)
				.map_err(|err| (_ref.clone(), err.to_string().into()))?;
				resize_max(img, max)
					.save_with_format(&path_out, format)
					.map_err(|err| (_ref.clone(), err.to_string().into()))?;
			}
		}

		let meta_out = FileMeta::from_path(&path_out);

		return Ok((_ref, meta_out, path_out));
	} else {
		return Err((
			_ref,
			format!("Can't convert from unknown type '{}'.", meta._type).into(),
		));
	}
}

#[cfg(test)]
mod test {
	use super::{version_mapping, Max, Version};
	use crate::db::meta::FileMeta;

	fn meta(_type: &str) -> FileMeta {
		let mut m = FileMeta::default();
		m._type = _type.into();
		m
	}

	#[test]
	fn mapping_video_thumbnail_keeps_max() {
		// A video sourced image target (thumbnail) keeps its max constraint
		let v = version_mapping(&meta("video/mp4"), Version {
			_type: Some("image/webp".into()),
			max: Some(Max::Area(500 * 500)),
			..Default::default()
		});
		assert_eq!(v.max, Some(Max::Area(500 * 500)));
		assert_eq!(v._type.as_deref(), Some("image/webp"));
	}

	#[test]
	fn mapping_video_to_video_strips_max() {
		// Video targets don't support max (no scaling implemented there)
		let v = version_mapping(&meta("video/mp4"), Version {
			c_v: Some("libsvtav1".into()),
			max: Some(Max::Area(500 * 500)),
			..Default::default()
		});
		assert_eq!(v.max, None);
	}

	#[test]
	fn mapping_strips_same_type_and_codecs_for_images() {
		let v = version_mapping(&meta("image/png"), Version {
			_type: Some("image/png".into()),
			c_v: Some("libx264".into()),
			..Default::default()
		});
		// Same type as source maps back to the original, codecs are stripped
		assert!(v.is_empty(), "{v:?}");
	}
}
