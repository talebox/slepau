use std::collections::HashMap;

use common::utils::DbError;

use super::{
	meta::FileMeta,
	probe::{Probe, SourceKind},
	version::{Max, Version, VersionString},
	VersionInfo,
};

/// What to do with a version request — the single decision point for all
/// serving and conversion logic. Computed from metadata only, no IO.
///
/// A request is a set of *constraints on acceptable output*; the original and
/// every cached version are *artifacts* that may satisfy them. Resolution is:
/// the cheapest artifact that satisfies, else build the tightest version that
/// does. Cost order: original → existing → link → remux → transcode.
#[derive(Clone, Debug)]
pub enum Plan {
	/// The original file satisfies all constraints
	ServeOriginal,
	/// An already-built artifact satisfies (carries its version key)
	ServeExisting(VersionString),
	/// Only the container differs: `ffmpeg -c copy`
	Remux(Version),
	/// A real conversion is needed; the version is fully specified
	Transcode(Version),
	/// The request can never be satisfied (bad combination, unknown kind, ...)
	Invalid(DbError),
}

/// Rasters are decoded whole into RAM, so past some size a "picture" is just a
/// memory bomb: 250MP is ~1 GiB of RGBA before any work happens. Rejected in
/// the pure layer, because an OOM deep in a worker takes every route in the
/// binary with it — the original still serves raw, it's only *converting* that
/// is refused.
pub const MAX_SOURCE_PIXELS: u64 = 250_000_000;

pub fn plan(
	meta: &FileMeta,
	request: &Version,
	versions: &HashMap<VersionString, VersionInfo>,
) -> Plan {
	let effective = normalize(meta, request);
	if effective.is_empty() {
		return Plan::ServeOriginal;
	}
	let key = VersionString::from(&effective);
	if let Some(info) = versions.get(&key) {
		return match &info.error {
			Some(err) => Plan::Invalid(err.clone().into()),
			None => Plan::ServeExisting(key),
		};
	}
	if let Some(other) = find_satisfying(meta, &effective, versions) {
		return Plan::ServeExisting(other);
	}
	// Checked here, not earlier: serving the original or an artifact that
	// somehow already exists costs no decode. It's *building* that we refuse.
	if let Some(probe) = &meta.probe {
		if probe.kind == SourceKind::Raster && probe.pixels() > MAX_SOURCE_PIXELS {
			return Plan::Invalid(
				format!(
					"Source too large to convert ({} MP).",
					probe.pixels() / 1_000_000
				)
				.into(),
			);
		}
	}
	build(meta, effective)
}

/// Tightens a request against what the source actually is: drops constraints
/// the source already satisfies, clamps upper bounds to the source's
/// properties. Idempotent, and canonical — requests with the same achievable
/// result normalize to the same version, collapsing the cache key space.
pub fn normalize(meta: &FileMeta, request: &Version) -> Version {
	let mut v = request.clone();

	// Container/format equality with the source
	if v._type.as_deref() == Some(meta._type.as_str()) {
		v._type = None;
	}

	let Some(probe) = &meta.probe else {
		return legacy_normalize(meta, v);
	};

	// "copy" means "whatever the source has" — always satisfied
	if v.c_v.as_deref() == Some("copy") {
		v.c_v = None;
	}
	if v.c_a.as_deref() == Some("copy") {
		v.c_a = None;
	}
	// Canonical encoder names, so equivalent requests converge on one key
	if let Some(c) = v.c_v {
		v.c_v = Some(canonical_encoder(&c));
	}
	if let Some(c) = v.c_a {
		v.c_a = Some(canonical_encoder(&c));
	}

	let targets_image = v._type.as_deref().map_or(false, |t| t.starts_with("image"));

	match probe.kind {
		SourceKind::Raster => {
			v.c_v = None;
			v.c_a = None;
			v.b_v = None;
			v.b_a = None;
			if let (Some(max), Some((w, h))) = (v.max.take(), probe.dims()) {
				v.max = tighten_max(max, w, h);
			}
		},
		SourceKind::Vector => {
			v.c_v = None;
			v.c_a = None;
			v.b_v = None;
			v.b_a = None;
			// max stays: vector sources have no intrinsic resolution
		},
		SourceKind::Video => {
			if targets_image {
				// A thumbnail frame grab: only format and size matter
				v.c_v = None;
				v.c_a = None;
				v.b_v = None;
				v.b_a = None;
				if let (Some(max), Some((w, h))) = (v.max.take(), probe.dims()) {
					v.max = tighten_max(max, w, h);
				}
			} else {
				v.max = None; // video scaling is a transform, lands with crop/cut
				if !probe.has_audio {
					v.c_a = None;
					v.b_a = None;
				}
				if let (Some(req), Some(src)) = (&v.c_v, &probe.c_v) {
					if codec_family(req) == codec_family(src) {
						v.c_v = None;
					}
				}
				if let (Some(req), Some(src)) = (&v.c_a, &probe.c_a) {
					if codec_family(req) == codec_family(src) {
						v.c_a = None;
					}
				}
				// Bitrate ceilings above the source are dropped: re-encoding
				// at a higher bitrate can't add quality, only cost
				if let (Some(req), Some(src)) = (&v.b_v, probe.b_v) {
					if parse_bitrate(req).map_or(false, |r| src <= r) {
						v.b_v = None;
					}
				}
				if let (Some(req), Some(src)) = (&v.b_a, probe.b_a) {
					if parse_bitrate(req).map_or(false, |r| src <= r) {
						v.b_a = None;
					}
				}
			}
		},
		SourceKind::Audio => {
			v.max = None;
			v.c_v = None;
			v.b_v = None;
			if let (Some(req), Some(src)) = (&v.c_a, &probe.c_a) {
				if codec_family(req) == codec_family(src) {
					v.c_a = None;
				}
			}
			if let (Some(req), Some(src)) = (&v.b_a, probe.b_a) {
				if parse_bitrate(req).map_or(false, |r| src <= r) {
					v.b_a = None;
				}
			}
		},
		SourceKind::Document | SourceKind::Unknown => {
			v.max = None;
			v.c_v = None;
			v.c_a = None;
			v.b_v = None;
			v.b_a = None;
		},
	}
	v
}

/// The pre-probe rules: what we can infer from the mime type alone.
fn legacy_normalize(meta: &FileMeta, mut version: Version) -> Version {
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

/// Decides how a missing artifact gets built: remux when only the container
/// differs, transcode otherwise. Fills container/codec defaults so the
/// resulting version — and its cache key — is fully specified.
fn build(meta: &FileMeta, mut v: Version) -> Plan {
	let kind = meta
		.probe
		.as_ref()
		.map(|p| p.kind)
		.unwrap_or_else(|| SourceKind::from_mime(&meta._type));
	let targets_image = v._type.as_deref().map_or(false, |t| t.starts_with("image"));
	match kind {
		SourceKind::Raster => {
			if v._type.is_some() && !targets_image {
				return Plan::Invalid(
					format!("Can't turn '{}' into '{}'.", meta._type, v._type.unwrap()).into(),
				);
			}
			Plan::Transcode(v)
		},
		SourceKind::Video => {
			if targets_image {
				return Plan::Transcode(v);
			}
			let container = v._type.clone().unwrap_or_else(|| "video/mp4".into());
			let probe = meta.probe.as_ref();
			let only_container =
				v.c_v.is_none() && v.c_a.is_none() && v.b_v.is_none() && v.b_a.is_none();
			if only_container {
				let ok = probe.map_or(false, |p| {
					remux_ok(&container, p.c_v.as_deref(), p.c_a.as_deref())
				});
				if ok {
					v._type = Some(container);
					return Plan::Remux(v);
				}
			}
			if v.c_v.is_none() {
				v.c_v = Some(default_v_codec(&container).into());
			}
			// No audio stream → no audio codec, so silent sources converge
			if v.c_a.is_none() && probe.map_or(true, |p| p.has_audio) {
				v.c_a = Some(default_a_codec(&container).into());
			}
			v._type = Some(container);
			Plan::Transcode(v)
		},
		SourceKind::Audio => {
			if targets_image {
				// Waveform posters land with the extractor registry
				return Plan::Invalid("Can't turn audio into an image (yet).".into());
			}
			if v.c_a.is_none() {
				v.c_a = Some("aac".into());
			}
			if v._type.is_none() {
				v._type = Some(if codec_family(v.c_a.as_deref().unwrap()) == "mp3" {
					"audio/mpeg".into()
				} else {
					"audio/mp4".into()
				});
			}
			Plan::Transcode(v)
		},
		SourceKind::Vector | SourceKind::Document => {
			Plan::Invalid(format!("No extractor for '{}' yet.", meta._type).into())
		},
		SourceKind::Unknown => {
			Plan::Invalid(format!("Can't convert from unknown type '{}'.", meta._type).into())
		},
	}
}

/// The biggest already-built artifact that fits the request's bounds.
/// `max` is an upper bound, so smaller artifacts satisfy it — but not *much*
/// smaller: a 21px avatar is no answer to an 800px request.
fn find_satisfying(
	meta: &FileMeta,
	effective: &Version,
	versions: &HashMap<VersionString, VersionInfo>,
) -> Option<VersionString> {
	let src_probe = meta.probe.as_ref()?;
	if !matches!(
		src_probe.kind,
		SourceKind::Raster | SourceKind::Video | SourceKind::Audio
	) {
		return None;
	}
	let bound = src_probe
		.dims()
		.map(|(w, h)| bound_pixels(&effective.max, w, h));
	let mut best: Option<(u64, &VersionString)> = None;
	for (key, info) in versions {
		if info.error.is_some() {
			continue;
		}
		let Some(aprobe) = &info.meta.probe else {
			continue;
		};
		if !artifact_satisfies(meta, effective, &info.meta, aprobe) {
			continue;
		}
		// Quality floor: don't serve less than a quarter of the bound's pixels
		if let (Some(b), Some((w, h))) = (bound, aprobe.dims()) {
			if b > 0 && (w as u64 * h as u64) * 4 < b {
				continue;
			}
		}
		let pixels = aprobe.pixels();
		if best.map_or(true, |(bp, _)| pixels > bp) {
			best = Some((pixels, key));
		}
	}
	best.map(|(_, key)| key.clone())
}

fn artifact_satisfies(
	src: &FileMeta,
	eff: &Version,
	ameta: &FileMeta,
	aprobe: &Probe,
) -> bool {
	// Format/container: unconstrained means "the source's format"
	if ameta._type != eff._type.as_deref().unwrap_or(src._type.as_str()) {
		return false;
	}
	if let Some(max) = &eff.max {
		let Some((w, h)) = aprobe.dims() else {
			return false;
		};
		if !fits(w, h, max) {
			return false;
		}
	}
	if let Some(c) = &eff.c_v {
		if aprobe.c_v.as_deref().map(codec_family) != Some(codec_family(c)) {
			return false;
		}
	}
	if let Some(c) = &eff.c_a {
		if aprobe.c_a.as_deref().map(codec_family) != Some(codec_family(c)) {
			return false;
		}
	}
	if let Some(b) = &eff.b_v {
		let Some(req) = parse_bitrate(b) else {
			return false;
		};
		if aprobe.b_v.map_or(false, |ab| ab > req) {
			return false;
		}
	}
	if let Some(b) = &eff.b_a {
		let Some(req) = parse_bitrate(b) else {
			return false;
		};
		if aprobe.b_a.map_or(false, |ab| ab > req) {
			return false;
		}
	}
	true
}

/// Clamps a max bound to the source's dims, dropping constraints that don't
/// shrink anything. Returns None when the bound is a no-op.
pub fn tighten_max(max: Max, w: u32, h: u32) -> Option<Max> {
	match max {
		Max::Absolute(x, y) => {
			let x = x.filter(|v| *v < w as usize);
			let y = y.filter(|v| *v < h as usize);
			if x.is_none() && y.is_none() {
				None
			} else {
				Some(Max::Absolute(x, y))
			}
		},
		Max::Area(a) => {
			if a >= w as usize * h as usize {
				None
			} else {
				Some(Max::Area(a))
			}
		},
	}
}

/// Are (w, h) within the bound?
pub fn fits(w: u32, h: u32, max: &Max) -> bool {
	match max {
		Max::Absolute(x, y) => {
			x.map_or(true, |x| w as usize <= x) && y.map_or(true, |y| h as usize <= y)
		},
		Max::Area(a) => w as usize * h as usize <= *a,
	}
}

/// Output dims for fitting (w, h) within `max`, aspect preserved,
/// never upscaling.
pub fn target_dims(w: u32, h: u32, max: &Max) -> (u32, u32) {
	let scale = match max {
		Max::Absolute(x, y) => {
			let sx = x.map_or(f32::INFINITY, |v| v as f32 / w as f32);
			let sy = y.map_or(f32::INFINITY, |v| v as f32 / h as f32);
			sx.min(sy)
		},
		Max::Area(a) => ((*a as f32) / (w as f32 * h as f32)).sqrt(),
	};
	let scale = scale.min(1.0);
	(
		((w as f32 * scale).round() as u32).max(1),
		((h as f32 * scale).round() as u32).max(1),
	)
}

/// Rounds down to even dims — yuv420 video codecs require them
pub fn even((w, h): (u32, u32)) -> (u32, u32) { (w & !1, h & !1) }

/// The pixel count an artifact would have if built exactly to the bound
/// (uncapped bounds count as the source's pixels).
fn bound_pixels(max: &Option<Max>, w: u32, h: u32) -> u64 {
	match max {
		Some(m) => {
			let (tw, th) = target_dims(w, h, m);
			tw as u64 * th as u64
		},
		None => w as u64 * h as u64,
	}
}

/// Codec family: what ffprobe reports. Encoder names map onto their family
/// so "libx264" and "h264" compare equal.
pub fn codec_family(c: &str) -> &str {
	match c {
		"libx264" | "h264" => "h264",
		"libx265" | "hevc" | "h265" => "hevc",
		"libsvtav1" | "libaom-av1" | "librav1e" | "av1" => "av1",
		"libvpx-vp9" | "vp9" => "vp9",
		"libvpx" | "vp8" => "vp8",
		"libmp3lame" | "mp3" => "mp3",
		"aac" | "libfdk_aac" => "aac",
		"libopus" | "opus" => "opus",
		"libvorbis" | "vorbis" => "vorbis",
		other => other,
	}
}

/// Canonical encoder names, so equivalent requests converge on one cache key
pub fn canonical_encoder(c: &str) -> String {
	match codec_family(c) {
		"h264" => "libx264",
		"hevc" => "libx265",
		"av1" => "libsvtav1",
		"vp9" => "libvpx-vp9",
		"vp8" => "libvpx",
		"mp3" => "libmp3lame",
		"opus" => "libopus",
		"vorbis" => "libvorbis",
		// aac's encoder is also "aac"; unknown names pass through
		other => other,
	}
	.to_string()
}

/// Can the source streams live in the target container without re-encoding?
fn remux_ok(container: &str, c_v: Option<&str>, c_a: Option<&str>) -> bool {
	let v_ok =
		|families: &[&str]| c_v.map_or(false, |c| families.contains(&codec_family(c)));
	let a_ok =
		|families: &[&str]| c_a.map_or(true, |c| families.contains(&codec_family(c)));
	match container {
		"video/mp4" => v_ok(&["h264", "hevc", "av1", "vp9"]) && a_ok(&["aac", "mp3", "opus"]),
		"video/webm" => v_ok(&["vp8", "vp9", "av1"]) && a_ok(&["opus", "vorbis"]),
		_ => false,
	}
}

fn default_v_codec(container: &str) -> &'static str {
	match container {
		"video/webm" => "libvpx-vp9",
		_ => "libx264",
	}
}
fn default_a_codec(container: &str) -> &'static str {
	match container {
		"video/webm" => "libopus",
		_ => "aac",
	}
}

/// Parses ffmpeg-style bitrate strings ("2M", "90k", "500Ki") to bits/sec.
/// Plain suffixes are SI (k=1000), 'i' suffixes binary — matching ffmpeg.
pub fn parse_bitrate(s: &str) -> Option<u64> {
	let s = s.trim();
	let split = s.find(|c: char| c.is_ascii_alphabetic());
	let (num, suffix) = match split {
		Some(i) => (&s[..i], &s[i..]),
		None => (s, ""),
	};
	let mult: u64 = match suffix {
		"" => 1,
		"k" | "K" => 1_000,
		"Ki" | "ki" => 1_024,
		"M" => 1_000_000,
		"Mi" => 1_048_576,
		"G" => 1_000_000_000,
		"Gi" => 1_073_741_824,
		_ => return None,
	};
	Some((num.parse::<f64>().ok()? * mult as f64) as u64)
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::db::VersionInfo;

	fn raster_meta(w: u32, h: u32, mime: &str) -> FileMeta {
		let mut m = FileMeta::default();
		m._type = mime.into();
		m.probe = Some(Probe {
			width: Some(w),
			height: Some(h),
			kind: SourceKind::Raster,
			..Default::default()
		});
		m
	}

	fn video_meta(mime: &str, c_v: &str, c_a: Option<&str>, b_v: u64) -> FileMeta {
		let mut m = FileMeta::default();
		m._type = mime.into();
		m.probe = Some(Probe {
			width: Some(1920),
			height: Some(1080),
			duration: Some(30.0),
			c_v: Some(c_v.into()),
			c_a: c_a.map(|c| c.into()),
			b_v: Some(b_v),
			has_audio: c_a.is_some(),
			kind: SourceKind::Video,
			..Default::default()
		});
		m
	}

	fn request(s: &str) -> Version { VersionString::from(s).to_version().unwrap() }

	fn raster_artifact(mime: &str, w: u32, h: u32) -> VersionInfo {
		let mut info = VersionInfo::default();
		info.meta._type = mime.into();
		info.meta.probe = Some(Probe {
			width: Some(w),
			height: Some(h),
			kind: SourceKind::Raster,
			..Default::default()
		});
		info
	}

	// --- Legacy (probe-less) behavior, ported from version_mapping tests ---

	#[test]
	fn legacy_video_thumbnail_keeps_max() {
		let mut m = FileMeta::default();
		m._type = "video/mp4".into();
		let v = normalize(&m, &request("type=image/webp&max=500_2"));
		assert_eq!(v.max, Some(Max::Area(500 * 500)));
		assert_eq!(v._type.as_deref(), Some("image/webp"));
	}

	#[test]
	fn legacy_video_to_video_strips_max() {
		let mut m = FileMeta::default();
		m._type = "video/mp4".into();
		let v = normalize(&m, &request("c_v=libsvtav1&max=500_2"));
		assert_eq!(v.max, None);
		assert_eq!(v.c_v.as_deref(), Some("libsvtav1"));
	}

	#[test]
	fn legacy_strips_same_type_and_codecs_for_images() {
		let mut m = FileMeta::default();
		m._type = "image/png".into();
		let v = normalize(&m, &request("type=image/png&c_v=libx264"));
		assert!(v.is_empty(), "{v:?}");
	}

	// --- Normalization: never-worse ---

	#[test]
	fn oversized_max_collapses_to_original() {
		let m = raster_meta(1000, 500, "image/png");
		assert!(matches!(
			plan(&m, &request("max=4000x"), &Default::default()),
			Plan::ServeOriginal
		));
		assert!(matches!(
			plan(
				&m,
				&request("max=4000x4000&type=image/png"),
				&Default::default()
			),
			Plan::ServeOriginal
		));
		// Area above the source's pixels is a no-op too
		assert!(matches!(
			plan(&m, &request("max=800_2"), &Default::default()),
			Plan::ServeOriginal
		));
	}

	#[test]
	fn oversized_max_tightens_but_real_resize_survives() {
		let m = raster_meta(1000, 500, "image/png");
		// 4000 wide is unconstrained, 250 high is real
		let v = normalize(&m, &request("max=4000x250"));
		assert_eq!(v.max, Some(Max::Absolute(None, Some(250))));
		// Format change still transcodes, but the size constraint dropped away
		assert!(matches!(
			plan(&m, &request("max=4000x4000&type=image/webp"), &Default::default()),
			Plan::Transcode(v) if v.is_empty() == false && v.max.is_none()
		));
	}

	#[test]
	fn target_dims_never_upscales() {
		assert_eq!(
			target_dims(100, 100, &Max::Absolute(Some(4000), Some(4000))),
			(100, 100)
		);
		assert_eq!(
			target_dims(1000, 500, &Max::Absolute(Some(500), None)),
			(500, 250)
		);
		assert_eq!(target_dims(1000, 500, &Max::Area(500 * 500)), (707, 354));
	}

	#[test]
	fn video_matching_codecs_serve_original() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		assert!(matches!(
			plan(&m, &request("c_v=libx264&c_a=aac"), &Default::default()),
			Plan::ServeOriginal
		));
		// Bitrate ceilings above the source are dropped
		assert!(matches!(
			plan(&m, &request("c_v=libx264&b_v=2M"), &Default::default()),
			Plan::ServeOriginal
		));
		// "copy" always matches the source
		assert!(matches!(
			plan(&m, &request("c_v=copy&c_a=copy"), &Default::default()),
			Plan::ServeOriginal
		));
	}

	#[test]
	fn video_bitrate_below_source_stays() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		let v = normalize(&m, &request("b_v=1M"));
		assert_eq!(v.b_v.as_deref(), Some("1M"));
	}

	#[test]
	fn silent_video_strips_audio_constraints() {
		let m = video_meta("video/mp4", "h264", None, 1_500_000);
		let v = normalize(&m, &request("c_v=libx264&c_a=aac&b_a=128k"));
		assert!(v.is_empty(), "{v:?}");
	}

	// --- Remux vs transcode ---

	#[test]
	fn container_only_difference_remuxes() {
		// iPhone upload: h264/aac in a mov container
		let m = video_meta("video/quicktime", "h264", Some("aac"), 8_000_000);
		match plan(&m, &request("type=video/mp4"), &Default::default()) {
			Plan::Remux(v) => {
				assert_eq!(v._type.as_deref(), Some("video/mp4"));
				assert!(v.c_v.is_none() && v.c_a.is_none());
			},
			other => panic!("expected remux, got {other:?}"),
		}
	}

	#[test]
	fn incompatible_container_transcodes_with_defaults() {
		// h264 can't live in webm
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		match plan(&m, &request("type=video/webm"), &Default::default()) {
			Plan::Transcode(v) => {
				assert_eq!(v._type.as_deref(), Some("video/webm"));
				assert_eq!(v.c_v.as_deref(), Some("libvpx-vp9"));
				assert_eq!(v.c_a.as_deref(), Some("libopus"));
			},
			other => panic!("expected transcode, got {other:?}"),
		}
	}

	#[test]
	fn transcode_fills_container_and_codecs() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		match plan(&m, &request("b_v=1M"), &Default::default()) {
			Plan::Transcode(v) => {
				assert_eq!(v._type.as_deref(), Some("video/mp4"));
				assert_eq!(v.c_v.as_deref(), Some("libx264"));
				assert_eq!(v.c_a.as_deref(), Some("aac"));
				assert_eq!(v.b_v.as_deref(), Some("1M"));
			},
			other => panic!("expected transcode, got {other:?}"),
		}
	}

	// --- Canonicalness & idempotence ---

	#[test]
	fn normalize_is_idempotent() {
		let cases = [
			"max=4000x4000&type=image/webp",
			"max=250x",
			"c_v=libvpx-vp9&b_v=1M",
			"type=video/webm",
			"",
		];
		let metas = [
			raster_meta(1000, 500, "image/png"),
			video_meta("video/mp4", "h264", Some("aac"), 1_500_000),
		];
		for m in &metas {
			for c in cases {
				let once = normalize(m, &request(c));
				let twice = normalize(m, &once);
				assert_eq!(once, twice, "not idempotent for {c:?}");
			}
		}
	}

	#[test]
	fn equivalent_requests_converge() {
		let m = video_meta("video/webm", "vp9", Some("opus"), 1_500_000);
		// Codec aliases canonicalize to the same encoder name
		assert_eq!(
			normalize(&m, &request("c_v=vp9")),
			normalize(&m, &request("c_v=libvpx-vp9")),
		);
		// Oversized requests collapse onto the same key
		let m = raster_meta(1000, 500, "image/png");
		assert_eq!(
			normalize(&m, &request("max=4000x&type=image/webp")),
			normalize(&m, &request("max=8000x&type=image/webp")),
		);
	}

	// --- Artifact satisfaction ---

	#[test]
	fn smaller_existing_artifact_satisfies() {
		let m = raster_meta(1000, 500, "image/png");
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=500x500&type=image/webp"),
			raster_artifact("image/webp", 500, 250),
		);
		// 500px fits within the 800px bound
		match plan(&m, &request("max=800x800&type=image/webp"), &versions) {
			Plan::ServeExisting(key) => {
				assert_eq!(key, VersionString::from("max=500x500&type=image/webp"))
			},
			other => panic!("expected serve-existing, got {other:?}"),
		}
	}

	#[test]
	fn much_smaller_artifact_does_not_satisfy() {
		let m = raster_meta(1000, 500, "image/png");
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=21x21&type=image/webp"),
			raster_artifact("image/webp", 21, 21),
		);
		// A 21px avatar is no answer to an 800px request
		assert!(matches!(
			plan(&m, &request("max=800x800&type=image/webp"), &versions),
			Plan::Transcode(_)
		));
	}

	#[test]
	fn unbounded_request_picks_biggest_artifact() {
		let m = raster_meta(1000, 500, "image/png");
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=21x21&type=image/webp"),
			raster_artifact("image/webp", 21, 21),
		);
		versions.insert(
			VersionString::from("max=500x500&type=image/webp"),
			raster_artifact("image/webp", 500, 250),
		);
		match plan(&m, &request("type=image/webp"), &versions) {
			Plan::ServeExisting(key) => {
				assert_eq!(key, VersionString::from("max=500x500&type=image/webp"))
			},
			other => panic!("expected serve-existing, got {other:?}"),
		}
	}

	#[test]
	fn exact_error_replays_as_invalid() {
		let m = raster_meta(1000, 500, "image/png");
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		let mut info = raster_artifact("image/webp", 0, 0);
		info.error = Some("boom".into());
		versions.insert(VersionString::from("type=image/webp"), info);
		assert!(matches!(
			plan(&m, &request("type=image/webp"), &versions),
			Plan::Invalid(_)
		));
	}

	// --- Helpers ---

	#[test]
	fn bitrate_parsing() {
		assert_eq!(parse_bitrate("2M"), Some(2_000_000));
		assert_eq!(parse_bitrate("90k"), Some(90_000));
		assert_eq!(parse_bitrate("500Ki"), Some(512_000));
		assert_eq!(parse_bitrate("1500000"), Some(1_500_000));
		assert_eq!(parse_bitrate("2.5M"), Some(2_500_000));
		assert_eq!(parse_bitrate("banana"), None);
	}

	#[test]
	fn codec_families() {
		assert_eq!(codec_family("libx264"), codec_family("h264"));
		assert_eq!(codec_family("libsvtav1"), codec_family("av1"));
		assert_eq!(canonical_encoder("vp9"), "libvpx-vp9");
		assert_eq!(canonical_encoder("aac"), "aac");
	}

	#[test]
	fn raster_rejects_video_target() {
		let m = raster_meta(1000, 500, "image/png");
		assert!(matches!(
			plan(&m, &request("type=video/mp4"), &Default::default()),
			Plan::Invalid(_)
		));
	}

	#[test]
	fn huge_raster_is_rejected_before_decoding() {
		// 400MP: ~1.6 GiB of RGBA, i.e. a memory bomb, not a picture
		let m = raster_meta(20_000, 20_000, "image/png");
		assert!(matches!(
			plan(&m, &request("type=image/webp"), &Default::default()),
			Plan::Invalid(_)
		));
		// ...but serving the original decodes nothing, so it stays allowed
		assert!(matches!(
			plan(&m, &Version::default(), &Default::default()),
			Plan::ServeOriginal
		));
		// An artifact that somehow already exists costs no decode to serve
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("type=image/webp"),
			raster_artifact("image/webp", 20_000, 20_000),
		);
		assert!(matches!(
			plan(&m, &request("type=image/webp"), &versions),
			Plan::ServeExisting(_)
		));

		// A merely large image is still converted
		let m = raster_meta(10_000, 10_000, "image/png");
		assert!(matches!(
			plan(&m, &request("type=image/webp"), &Default::default()),
			Plan::Transcode(_)
		));
	}

	#[test]
	fn unknown_kind_is_invalid_but_original_serves() {
		let mut m = FileMeta::default();
		m._type = "application/zip".into();
		m.probe = Some(Probe::default());
		assert!(matches!(
			plan(&m, &request("type=image/webp"), &Default::default()),
			Plan::Invalid(_)
		));
		// Constraints that get stripped collapse to the original
		assert!(matches!(
			plan(&m, &request("max=500x"), &Default::default()),
			Plan::ServeOriginal
		));
	}
}
