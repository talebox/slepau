// The one fallible function below answers `Result<_, Response>` — axum's own
// answer type, the shape `IntoResponse` routes are written in. Boxing it for
// a size lint would respell its signature for a memory hint.
#![allow(
	clippy::result_large_err,
	reason = "the Err half is axum's Response, the door's answer type — boxing it respells the route"
)]

use std::collections::HashMap;

use common::utils::DbError;

use super::{
	VersionInfo, extract,
	meta::FileMeta,
	probe::{Probe, SourceKind},
	version::{Crop, Cut, Max, Ss, Version, VersionString},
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

/// The widest a WebP can be on either side — libwebp's own ceiling
/// (`WEBP_MAX_DIMENSION`), which its encoder enforces by aborting, not by
/// answering an error. A 17000×100 panorama is a legal raster (1.7 MP,
/// nowhere near [`MAX_SOURCE_PIXELS`]) that used to take the conversion
/// thread down and be retried, to the same end, every boot (MEDIA-6). The
/// planner keeps every webp target inside it ([`fit_webp`]), so the key
/// says what gets built; the encoder keeps its own backstop for a source
/// the planner couldn't measure.
pub const WEBP_MAX_DIMENSION: u32 = 16383;

/// Dimension ladder. Doubling steps keep it at six values, and `500`/`1000` are
/// in it *exactly* because the gallery grid and the video poster are the
/// highest-volume requests in the system — a ladder anchored elsewhere would
/// silently bump every thumbnail a step up on the hottest path.
const DIM_LADDER: [usize; 6] = [125, 250, 500, 1000, 2000, 4000];
/// Bitrate ladder, in bits per second.
const BITRATE_LADDER: [u64; 17] = [
	64_000, 96_000, 128_000, 192_000, 256_000, 384_000, 512_000, 768_000, 1_000_000,
	1_500_000, 2_000_000, 3_000_000, 4_000_000, 6_000_000, 8_000_000, 12_000_000,
	16_000_000,
];
const FPS_LADDER: [u32; 6] = [5, 10, 15, 24, 30, 60];
/// Storyboard sheets are `SPRITE_COLS`² tiles, and the sampling interval is
/// derived from the duration so that's roughly the whole media.
pub const SPRITE_COLS: u32 = 10;
/// How many artifacts one media may keep. A backstop, not the main bound —
/// quantization is what makes the quality space finite; this catches the
/// transform space, which can't be quantized.
pub const VERSIONS_CAP: usize = 64;

pub fn plan(
	meta: &FileMeta,
	request: &Version,
	versions: &HashMap<VersionString, VersionInfo>,
) -> Plan {
	let effective = match normalize(meta, request) {
		Ok(v) => v,
		Err(e) => return Plan::Invalid(e),
	};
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
	if let Some(probe) = &meta.probe
		&& probe.kind == SourceKind::Raster
		&& probe.pixels() > MAX_SOURCE_PIXELS
	{
		return Plan::Invalid(
			format!(
				"Source too large to convert ({} MP).",
				probe.pixels() / 1_000_000
			)
			.into(),
		);
	}
	build(meta, effective)
}

fn targets_image(v: &Version) -> bool {
	v._type.as_deref().is_some_and(|t| t.starts_with("image"))
}

/// Does this request ask for a document's *words*?
///
/// One target, [`extract::TYPE_TEXT`], and it is the reason a document has
/// two shapes instead of one: a page is a picture, a text version is the
/// whole document as poppler reads it. The gate drops `page` and `max` for
/// it — words have no pixels and no page to pick — so the two never fork
/// each other's key space.
pub fn targets_text(v: &Version) -> bool {
	v._type.as_deref().is_some_and(extract::is_text)
}

/// Seconds between storyboard tiles: ~`SPRITE_COLS`² of them, whatever the
/// media's length.
///
/// Derived rather than requested, which is what makes a sprite key canonical —
/// every `sprite=160` request for one media lands on the same artifact. Shared
/// with the executor so the planner can predict what it builds.
pub fn sprite_interval(duration: Option<f32>) -> f32 {
	let tiles = (SPRITE_COLS * SPRITE_COLS) as f32;
	let duration = duration.filter(|d| *d > 0.).unwrap_or(tiles);
	// Never sample faster than 10/s: a 3s clip gets 30 tiles, not 100
	(duration / tiles).max(0.1)
}

/// Past this predicted build time, `media_get` answers `202 Accepted` +
/// `Retry-After` instead of holding the connection open toward the 600s route
/// timeout. Pre-warm makes the cold path rare; when it does happen on a long
/// video, "come back in a bit" beats a browser spinner that may still lose.
pub const LONG_BUILD_SECS: f32 = 30.0;

/// Anything that only decodes one still: a raster, a page, a render, a frame.
const STILL_SECS: f32 = 2.0;
/// Sampling a whole video (a storyboard sheet): decode-bound, no real encode.
const SAMPLE_RATIO: f32 = 0.1;
/// A video encode, as a fraction of the media's own duration.
const ENCODE_RATIO: f32 = 0.5;
/// Audio is cheap even when the whole track has to be read (waveform, encode):
/// ~100× realtime, so only audiobook lengths ever get close to the threshold.
const AUDIO_RATIO: f32 = 0.01;

/// Roughly how many seconds a cold build of `request` will take.
///
/// Deliberately crude — it decides one thing only: whether to answer this
/// request with bytes or with `202 + Retry-After`. Being wrong by 2× changes
/// nothing; being *shaped* wrong (treating a 2-hour transcode like a thumbnail)
/// is what would hurt. Pure, so the decision is testable and costs no IO.
///
/// A remux is several times cheaper than the transcode this predicts, and isn't
/// distinguished: it still scales with the file, still rewrites every byte for
/// faststart, and over-predicting only ever means an extra round trip.
pub fn build_eta(meta: &FileMeta, request: &Version) -> f32 {
	let probe = meta.probe.as_ref();
	let kind = probe
		.map(|p| p.kind)
		.unwrap_or_else(|| SourceKind::from_mime(&meta._type));
	let duration = probe.and_then(|p| p.duration).unwrap_or(0.).max(0.);
	let targets_image = targets_image(request);
	match kind {
		SourceKind::Raster | SourceKind::Raw | SourceKind::Vector | SourceKind::Document => {
			STILL_SECS
		},
		// One image — that decodes the whole media to build it
		SourceKind::Video if request.sprite.is_some() => STILL_SECS + duration * SAMPLE_RATIO,
		// A poster is a keyframe seek and a single frame, whatever the length
		SourceKind::Video if targets_image => STILL_SECS,
		SourceKind::Video => STILL_SECS + duration * ENCODE_RATIO,
		// A waveform reads the whole track, which is still just audio
		SourceKind::Audio => STILL_SECS + duration * AUDIO_RATIO,
		// Nothing will be built at all (`build()` answers Invalid)
		SourceKind::Unknown => 0.,
	}
}

/// Tightens a request against what the source actually is: drops constraints
/// the source already satisfies, clamps upper bounds and transforms to the
/// source's properties, and snaps bounds to their ladders. Idempotent, and
/// canonical — requests with the same achievable result normalize to the same
/// version, collapsing the cache key space onto a finite set.
///
/// The pipeline order is part of the contract: canonicalize → type equality →
/// kind gate → clamp transforms → quantize → tighten. Quantizing before
/// tightening is what keeps the whole thing idempotent: ladder values map to
/// themselves, and tightening either keeps a ladder value or drops it.
pub fn normalize(meta: &FileMeta, request: &Version) -> Result<Version, DbError> {
	let mut v = request.clone();

	canonicalize(&mut v);

	// Container/format equality with the source
	if v._type.as_deref() == Some(meta._type.as_ref()) {
		v._type = None;
	}
	// `strict` qualifies the type: with none asked (or the source's own,
	// just dropped) there is nothing to be strict about, and it must not
	// fork the key
	if v._type.is_none() {
		v.strict = false;
	}
	let targets_image = targets_image(&v);

	let Some(probe) = &meta.probe else {
		// Probe-less legacy media: the same kind gate keyed on the mime alone,
		// no clamping (there's nothing to clamp against). Convert-time
		// re-planning fixes whatever this gets wrong, at worst costing one
		// redundant link.
		let kind = SourceKind::from_mime(&meta._type);
		gate(&mut v, kind, targets_image);
		quantize(&mut v)?;
		if kind.scalable() {
			// The render bound is a real resource bound, so it applies with or
			// without measurements
			v.max = v.max.take().map(clamp_render);
		}
		return Ok(v);
	};

	gate(&mut v, probe.kind, targets_image);
	clamp_transforms(
		&mut v,
		probe,
		probe.kind == SourceKind::Video && !targets_image,
	)?;
	quantize(&mut v)?;
	tighten(&mut v, probe);
	fit_webp(&mut v, probe);
	Ok(v)
}

/// Step 7: a webp target never asks libwebp for a side past
/// [`WEBP_MAX_DIMENSION`]. What the request would produce — the crop, or
/// the source, through `max` — is measured; past the ceiling, `max`
/// becomes a bound on the long side alone (aspect does the rest, and the
/// fit is inside whatever the request asked, since it only ever shrinks
/// it). The constant itself, one axis: above the ladder's top it
/// quantizes to itself and below the source it tightens to itself, so the
/// fitted version is its own normal form. Only rasters are decoded whole
/// and handed to libwebp; a scalable source is already clamped to the
/// ladder's top, and video posters are ffmpeg's to size.
fn fit_webp(v: &mut Version, probe: &Probe) {
	if v._type.as_deref() != Some("image/webp") || probe.kind != SourceKind::Raster {
		return;
	}
	let Some((w, h)) = v.crop.map(|c| (c.w, c.h)).or_else(|| probe.dims()) else {
		return;
	};
	let (tw, th) = v.max.as_ref().map_or((w, h), |m| target_dims(w, h, m));
	if tw.max(th) <= WEBP_MAX_DIMENSION {
		return;
	}
	let limit = Some(WEBP_MAX_DIMENSION as usize);
	let bound = if tw >= th {
		Max::Absolute(limit, None)
	} else {
		Max::Absolute(None, limit)
	};
	v.max = tighten_max(bound, w, h);
}

/// Step 1: one spelling per meaning, before anything is keyed on.
fn canonicalize(v: &mut Version) {
	// "copy" means "whatever the source has" — always satisfied, so it drops
	// out. Exception: alongside `cut` it selects the cheap keyframe-snapped
	// trim, which has to be *asked* for, so there it stays in the key.
	if v.cut.is_none() {
		if v.c_v.as_deref() == Some("copy") {
			v.c_v = None;
		}
		if v.c_a.as_deref() == Some("copy") {
			v.c_a = None;
		}
	}
	// Keys name codec *families*, not encoders: a constraint describes the
	// artifact, not the tool, which is what frees the executor to pick an
	// encoder (`h264` → `h264_vaapi` when the box has it). Encoder-named keys
	// from before this flip keep satisfying requests via family comparison, so
	// the migration is lazy.
	v.c_v = v.c_v.take().map(|c| codec_family(&c).to_string());
	v.c_a = v.c_a.take().map(|c| codec_family(&c).to_string());
	// One canonical bitrate spelling, so `2000k` and `2M` are one key
	v.b_v = v.b_v.take().map(canonical_bitrate);
	v.b_a = v.b_a.take().map(canonical_bitrate);
	// The first page is what a plain render gives you anyway
	if v.page == Some(0) {
		v.page = None;
	}
}

/// Step 3: strips fields that are meaningless for this source kind, so junk
/// constraints can't fork the key space. (The table lives in
/// `docs/kurji_planner.md`.)
fn gate(v: &mut Version, kind: SourceKind, targets_image: bool) {
	let strip_video = |v: &mut Version| {
		v.c_v = None;
		v.b_v = None;
	};
	let strip_audio = |v: &mut Version| {
		v.c_a = None;
		v.b_a = None;
	};
	let strip_time = |v: &mut Version| {
		v.cut = None;
		v.ss = None;
		v.fps = None;
	};
	// `page` belongs to documents, `sprite` to video frames; everywhere else
	// they'd only fork the key space
	v.page = (kind == SourceKind::Document).then_some(v.page).flatten();
	v.sprite = (kind == SourceKind::Video && targets_image)
		.then_some(v.sprite)
		.flatten();
	match kind {
		// A camera raw or a heic is a raster behind another reader: the
		// constraints that mean anything are the same ones
		SourceKind::Raster | SourceKind::Raw => {
			strip_video(v);
			strip_audio(v);
			strip_time(v);
		},
		SourceKind::Vector => {
			strip_video(v);
			strip_audio(v);
			strip_time(v);
			v.crop = None;
			// max stays, and is never tightened: vector sources have no
			// intrinsic resolution, so `max=4000x` is a real render size
		},
		// A storyboard sheet is its own framing *and* its own size: the tile width
		// is the scale, and the grid always covers the whole media
		SourceKind::Video if v.sprite.is_some() => {
			strip_video(v);
			strip_audio(v);
			strip_time(v);
			v.max = None;
			v.crop = None;
		},
		// A thumbnail frame grab: format, size, crop, and *where* to grab
		SourceKind::Video if targets_image => {
			strip_video(v);
			strip_audio(v);
			v.cut = None;
			v.fps = None;
		},
		// `ss` picks a single frame; for a video output that's `cut`'s job
		SourceKind::Video => v.ss = None,
		// A waveform is a picture of the *whole* track: no seek, no trim, and a
		// size (which a plain audio version has no use for)
		SourceKind::Audio if targets_image => {
			strip_video(v);
			strip_audio(v);
			strip_time(v);
			v.crop = None;
		},
		SourceKind::Audio => {
			strip_video(v);
			v.max = None;
			v.crop = None;
			v.ss = None;
			v.fps = None;
		},
		// A document's words: no page to choose and no pixels for a bound to
		// bound — the reader writes the whole document, whatever it measures
		SourceKind::Document if targets_text(v) => {
			strip_video(v);
			strip_audio(v);
			strip_time(v);
			v.crop = None;
			// Both are meaningless here rather than unsatisfiable, so they
			// are dropped and not refused: `max=500_2` on words would only
			// fork a key that means one thing
			v.page = None;
			v.max = None;
		},
		// A page image: which page, and how big to render it. Cropping is left out
		// on purpose — crop coordinates would mean different things at different
		// render sizes.
		SourceKind::Document => {
			strip_video(v);
			strip_audio(v);
			strip_time(v);
			v.crop = None;
		},
		// Nothing is meaningful; `_type` survives so `build()` can say why
		SourceKind::Unknown => {
			strip_video(v);
			strip_audio(v);
			strip_time(v);
			v.max = None;
			v.crop = None;
		},
	}
}

/// Step 4: transforms clamped to measured reality. Unlike bounds these can be
/// *unsatisfiable* (a crop outside the frame, a cut past the end), and that's a
/// deterministic function of metadata — so it's a 400, never a cached error.
fn clamp_transforms(v: &mut Version, probe: &Probe, video: bool) -> Result<(), DbError> {
	if let (Some(crop), Some((w, h))) = (v.crop, probe.dims()) {
		if crop.x >= w || crop.y >= h {
			return Err("Crop starts outside the source.".into());
		}
		let mut cw = crop.w.min(w - crop.x);
		let mut ch = crop.h.min(h - crop.y);
		if video {
			// yuv420 encoders reject odd dimensions
			cw &= !1;
			ch &= !1;
		}
		if cw == 0 || ch == 0 {
			return Err("Crop is empty.".into());
		}
		// A full-frame crop isn't a crop, and must not fork the key
		let full = crop.x == 0 && crop.y == 0 && cw == w && ch == h;
		v.crop = (!full).then_some(Crop {
			w: cw,
			h: ch,
			x: crop.x,
			y: crop.y,
		});
	}

	let duration_ms = probe
		.duration
		.filter(|d| *d > 0.)
		.map(|d| (d * 1000.) as u64);

	if let (Some(cut), Some(d)) = (v.cut, duration_ms) {
		if cut.start >= d {
			return Err("Cut starts past the end of the media.".into());
		}
		// An end at (or past) the duration *is* "to the end"
		let end = cut.end.filter(|e| *e < d);
		if end.is_some_and(|e| e <= cut.start) {
			return Err("Cut ends before it starts.".into());
		}
		let full = cut.start == 0 && end.is_none();
		v.cut = (!full).then_some(Cut {
			start: cut.start,
			end,
		});
	}

	if let (Some(ss), Some(d)) = (v.ss, duration_ms) {
		// Percentages are resolved here, so every request for "the middle frame"
		// converges on one key. Probe-less media keep the `%` form and heal at
		// convert time (a known canonicality leak, see the Gotchas).
		let ms = match ss {
			Ss::Ms(ms) => ms,
			Ss::Percent(p) => d * p as u64 / 100,
		};
		// Seeking to the very last frame is a coin flip; stay inside the media
		let ms = ms.min(d.saturating_sub(100));
		// Frame 0 is what a plain frame grab does anyway
		v.ss = (ms > 0).then_some(Ss::Ms(ms));
	}

	if let (Some(page), Some(pages)) = (v.page, probe.pages)
		&& page >= pages
	{
		return Err(
			format!(
				"Page {} is past the end of the document ({pages} pages).",
				page + 1
			)
			.into(),
		);
	}
	Ok(())
}

/// Step 5: snap bounds *up* to their ladders.
///
/// This is what makes the reachable artifact space per media finite.
/// Normalization alone only merges no-op-equivalent requests: `max=1x` …
/// `max=1999x` are 1999 distinct, real keys on a public endpoint that queues
/// work. Up and not down because `max` is a display hint — rounding down
/// degrades what the user sees, rounding up costs bytes the browser downscales
/// away invisibly.
fn quantize(v: &mut Version) -> Result<(), DbError> {
	v.max = v.max.take().map(quantize_max);
	v.b_v = v.b_v.take().map(quantize_bitrate).transpose()?;
	v.b_a = v.b_a.take().map(quantize_bitrate).transpose()?;
	v.fps = v.fps.map(|f| ladder_up(f, &FPS_LADDER));
	Ok(())
}

/// Next ladder value at or above `v`; above the top of the ladder, `v` itself
/// (those requests are rare, and tightening almost always drops them).
fn ladder_up<T: Copy + PartialOrd>(v: T, ladder: &[T]) -> T {
	ladder.iter().copied().find(|l| *l >= v).unwrap_or(v)
}
fn quantize_dim(v: usize) -> usize { ladder_up(v.max(1), &DIM_LADDER) }
/// The biggest rung *no larger* than `px` — the bottom one when `px` sits
/// below it. For a door that wants "about this big" without minting an
/// off-ladder key: [`quantize`] snaps up, which is right for a display bound
/// (never blurrier than asked) and wrong for a thumbnail, where `max=128`
/// would build `250_2` — 4× the pixels a 40px row paints.
pub fn rung_at_most(px: usize) -> usize {
	DIM_LADDER
		.iter()
		.copied()
		.rev()
		.find(|l| *l <= px)
		.unwrap_or(DIM_LADDER[0])
}
fn quantize_max(max: Max) -> Max {
	match max {
		Max::Absolute(x, y) => Max::Absolute(x.map(quantize_dim), y.map(quantize_dim)),
		// The *side* of an area bound is what walks the ladder, so `500_2`
		// (the gallery grid) stays exactly `500_2`
		Max::Area(a) => {
			let side = quantize_dim((a as f64).sqrt().ceil() as usize);
			Max::Area(side * side)
		},
	}
}
/// Snaps a bitrate onto the ladder — and an unparseable one is a 400, not a
/// key. Passing it through (the old rule) minted a fresh artifact space per
/// spelling on a public endpoint and failed visibly only much later, in
/// ffmpeg; refusing it here is [`quantize`]'s half of the same invariant
/// `type=`'s allowlist keeps.
fn quantize_bitrate(b: String) -> Result<String, DbError> {
	match parse_bitrate(&b) {
		Some(n) => Ok(format_bitrate(ladder_up(n, &BITRATE_LADDER))),
		None => Err(format!("'{b}' isn't a bitrate — try 2M or 128k.").into()),
	}
}

/// Step 6: drop what reality already satisfies.
fn tighten(v: &mut Version, probe: &Probe) {
	// The crop is the new reality: a `max` above the *cropped* dims is a no-op
	// and must not fork the key
	let dims = v.crop.map(|c| (c.w, c.h)).or_else(|| probe.dims());
	if let Some(max) = v.max.take() {
		v.max = match dims {
			// A scalable source has no dims to tighten against — the bound *is* the
			// render size — so all that's left to do is keep it off the moon
			_ if probe.kind.scalable() => Some(clamp_render(max)),
			Some((w, h)) => tighten_max(max, w, h),
			None => Some(max),
		};
	}
	if let (Some(req), Some(src)) = (&v.c_v, &probe.c_v)
		&& codec_family(req) == codec_family(src)
	{
		v.c_v = None;
	}
	if let (Some(req), Some(src)) = (&v.c_a, &probe.c_a)
		&& codec_family(req) == codec_family(src)
	{
		v.c_a = None;
	}
	// Bitrate ceilings above the source are dropped: re-encoding at a higher
	// bitrate can't add quality, only cost
	if let (Some(req), Some(src)) = (&v.b_v, probe.b_v)
		&& parse_bitrate(req).is_some_and(|r| src <= r)
	{
		v.b_v = None;
	}
	if let (Some(req), Some(src)) = (&v.b_a, probe.b_a)
		&& parse_bitrate(req).is_some_and(|r| src <= r)
	{
		v.b_a = None;
	}
	if let (Some(req), Some(src)) = (v.fps, probe.fps)
		&& src <= req as f32 + FPS_EPSILON
	{
		v.fps = None;
	}
	// No audio stream → every audio constraint is already satisfied, explicit
	// silence included, so silent sources converge with `c_a=none` requests
	if !probe.has_audio {
		v.c_a = None;
		v.b_a = None;
	}
}

/// Frame rates are rationals (29.97, 23.976); compare with a little slack.
const FPS_EPSILON: f32 = 0.01;

/// Decides how a missing artifact gets built: remux when only the container
/// differs, transcode otherwise. Fills container/codec defaults so the
/// resulting version — and its cache key — is fully specified.
fn build(meta: &FileMeta, mut v: Version) -> Plan {
	let kind = meta
		.probe
		.as_ref()
		.map(|p| p.kind)
		.unwrap_or_else(|| SourceKind::from_mime(&meta._type));
	let targets_image = targets_image(&v);
	// A missing converter is a 400 that starts working the moment the binary is
	// installed, never a recorded error (see the error lifecycle).
	if kind != SourceKind::Unknown && !extract::supports(kind, &meta._type) {
		return Plan::Invalid(
			format!("No converter for '{}' on this server.", meta._type).into(),
		);
	}
	match kind {
		SourceKind::Raster => {
			if let Some(wanted) = &v._type
				&& !targets_image
			{
				return Plan::Invalid(
					format!("Can't turn '{}' into '{}'.", meta._type, wanted).into(),
				);
			}
			// A raster keeps its own format when the request doesn't name one
			if let Err(why) = image_target_encodable(&v) {
				return why;
			}
			Plan::Transcode(v)
		},
		// A document's words: the reader writes text, not a raster, so nothing
		// an image build does (crop, size, encode) has anything to act on
		SourceKind::Document if targets_text(&v) => extract_to_text(meta, v),
		// Everything an external extractor opens produces exactly one thing: a
		// raster. Which is why an unconstrained request still names one.
		SourceKind::Raw | SourceKind::Vector | SourceKind::Document => {
			extract_to_image(meta, v)
		},
		SourceKind::Video => {
			if targets_image {
				// A frame grab ends in the same image encoder a raster source
				// does, so it refuses on the same list
				if let Err(why) = image_target_encodable(&v) {
					return why;
				}
				return Plan::Transcode(v);
			}
			let container = v._type.clone().unwrap_or_else(|| "video/mp4".into());
			// The container is the caller's to name and the box's to gate:
			// an unlisted one is a 400 here, where it used to become a key and
			// an ffmpeg invocation.
			if !video_container_encodable(&container) {
				return Plan::Invalid(format!("Can't produce '{container}'.").into());
			}
			let probe = meta.probe.as_ref();
			let drop_audio = v.c_a.as_deref() == Some("none");
			let copy = v.c_v.as_deref() == Some("copy");
			// A copy-cut hands ffmpeg the source's own packets; there is no filter
			// graph to hang a scale, a crop or an fps cap off of
			if copy && (v.max.is_some() || v.fps.is_some() || v.crop.is_some()) {
				return Plan::Invalid(
					"A 'copy' stream can't be scaled, cropped or re-timed.".into(),
				);
			}
			// A container swap is the only thing a stream copy can do; an fps cap,
			// a scale or a transform all mean real frames change.
			let only_container = v.c_v.is_none()
				&& (v.c_a.is_none() || drop_audio)
				&& v.b_v.is_none()
				&& v.b_a.is_none()
				&& v.max.is_none()
				&& v.fps.is_none()
				&& !v.has_transform();
			if only_container {
				let ok = probe.is_some_and(|p| {
					remux_ok(
						&container,
						p.c_v.as_deref(),
						// The audio stream is being deleted, so its compatibility with
						// the target container is irrelevant — demanding it would force
						// a pointless transcode
						if drop_audio { None } else { p.c_a.as_deref() },
					)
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
			if v.c_a.is_none() && probe.is_none_or(|p| p.has_audio) {
				// A copy-cut copies *both* streams: re-encoding the audio of a
				// stream-copy trim would defeat the point of asking for one
				v.c_a = Some(if copy {
					"copy".into()
				} else {
					default_a_codec(&container).to_string()
				});
			}
			pair_bitrate_with_resolution(meta, &mut v);
			v._type = Some(container);
			Plan::Transcode(v)
		},
		// A waveform: an audio file has no frames, but it has a shape
		SourceKind::Audio if targets_image => extract_to_image(meta, v),
		SourceKind::Audio => {
			// Same gate on the audio arm: only a container this box can mux
			// is a plan (a `type=video/mp4` on a song is the URL's fault)
			if let Some(target) = &v._type
				&& !audio_container_encodable(target)
			{
				return Plan::Invalid(format!("Can't produce '{target}'.").into());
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
		SourceKind::Unknown => {
			Plan::Invalid(format!("Can't convert from unknown type '{}'.", meta._type).into())
		},
	}
}

/// Is the raster this version names one this box can encode? The `Err` is the
/// refusal, because a target no encoder can write is the URL's fault, not a
/// failure to record on the version.
///
/// One allowlist for both arms that end in an image encoder — a raster source
/// and a frame grabbed out of a video — and it is [`extract::raster_format`]'s,
/// deliberately not `ImageFormat::from_mime_type`'s: that one claims avif,
/// whose codec isn't compiled in.
fn image_target_encodable(v: &Version) -> Result<(), Plan> {
	match v._type.as_deref() {
		Some(target) if extract::raster_format(target).is_none() => {
			Err(Plan::Invalid(format!("Can't produce '{target}'.").into()))
		},
		_ => Ok(()),
	}
}

/// The containers this box may write a **video** artifact in — an explicit
/// allowlist, like the raster one above and for the same reason: `type=` is a
/// request field every caller can spell, and passing it through to ffmpeg
/// minted a fresh key, a full-size transcode and a diskful per spelling
/// (`video/avi`, `video/x-flv`, `video/x-matroska`, …). These two are the
/// planning table's own remux pairs (`docs/kurji_planner.md`, "Remux
/// legality") and the pair every in-repo caller asks; every other container
/// is `Invalid`, a deterministic 400 about the URL.
fn video_container_encodable(container: &str) -> bool {
	matches!(container, "video/mp4" | "video/webm")
}

/// The audio containers this box may write, one list for [`build`]'s audio
/// arm. The five are the mimes the tree itself maps from filenames
/// (`attic.rs`'s extension table), and the planner's own defaults
/// (`audio/mpeg`, `audio/mp4`) are on it, so nothing the box builds by
/// itself is refused.
fn audio_container_encodable(container: &str) -> bool {
	matches!(
		container,
		"audio/mpeg" | "audio/mp4" | "audio/ogg" | "audio/flac" | "audio/wav"
	)
}

/// Kinds whose only possible artifact is an image: documents, vectors, raws and
/// audio waveforms. The target type is filled in because nothing else the source
/// could be is web-safe, and it has to be a raster we can actually encode.
fn extract_to_image(meta: &FileMeta, mut v: Version) -> Plan {
	let target = v._type.unwrap_or_else(|| "image/webp".into());
	if extract::raster_format(&target).is_none() {
		return Plan::Invalid(format!("Can't turn '{}' into '{target}'.", meta._type).into());
	}
	v._type = Some(target);
	Plan::Transcode(v)
}

/// A document's words, as one artifact: the reader's own text, and nothing
/// between it and the cache file.
///
/// The gate has already dropped `page` and `max` (a text version is the
/// whole document, and words have no pixels), so the only thing this fills
/// in is the target — which is also the capability the plan rests on: no
/// reader on this box is an `Invalid`, never a recorded error, exactly like
/// a missing page renderer.
fn extract_to_text(meta: &FileMeta, mut v: Version) -> Plan {
	if !extract::supports_text(SourceKind::Document) {
		return Plan::Invalid(
			format!("No way to read '{}' as text on this server.", meta._type).into(),
		);
	}
	v._type = Some(extract::TYPE_TEXT.into());
	Plan::Transcode(v)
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
	if src_probe.kind == SourceKind::Unknown {
		return None;
	}
	let dims = effective
		.crop
		.map(|c| (c.w, c.h))
		.or_else(|| src_probe.dims());
	let bound = match dims {
		// A measured source: the bound is what an artifact built to it would be
		Some((w, h)) if !src_probe.kind.scalable() => {
			Some(bound_pixels(&effective.max, w, h))
		},
		// A render has no source resolution to be capped by (vector, document), and
		// a raw's dims are never measured — the request's own bound is then all
		// there is to hold artifacts to, and without it a 125px thumbnail would
		// happily answer a 2000px request
		_ => effective.max.as_ref().map(max_pixels),
	};
	let mut best: Option<(u64, &VersionString)> = None;
	for (key, info) in versions {
		if info.error.is_some() {
			continue;
		}
		let Some(aprobe) = &info.meta.probe else {
			continue;
		};
		// What the artifact was *asked* to be. Its key is the only record of the
		// bounds it was built under (a 15fps artifact of a 15fps source looks the
		// same as an uncapped one).
		let Ok(akey) = key.to_version() else {
			continue;
		};
		// Transforms change content identity, so they must match exactly — as one
		// tuple, so a new transform field can't silently skip its comparison
		if akey.transform() != effective.transform() {
			continue;
		}
		if !artifact_satisfies(meta, src_probe, effective, &info.meta, aprobe, &akey) {
			continue;
		}
		// Quality floor: half the bound's pixels. With a doubling ladder,
		// adjacent steps differ by exactly 4× pixels, so ½ makes cross-step
		// substitution impossible — which leaves the floor doing only the job it
		// should, admitting *near-misses* (a legacy `1600_2` artifact answering
		// the new `2000_2` default instead of a stampede rebuild).
		if let (Some(b), Some((w, h))) = (bound, aprobe.dims())
			&& b > 0
			&& (w as u64 * h as u64) * 2 < b
		{
			continue;
		}
		let pixels = aprobe.pixels();
		if best.is_none_or(|(bp, _)| pixels > bp) {
			best = Some((pixels, key));
		}
	}
	best.map(|(_, key)| key.clone())
}

fn artifact_satisfies(
	src: &FileMeta,
	src_probe: &Probe,
	eff: &Version,
	ameta: &FileMeta,
	aprobe: &Probe,
	akey: &Version,
) -> bool {
	// A copy-cut's key carries `copy`, which family comparison can't reason
	// about; those artifacts are reusable by exact key match only
	if eff.c_v.as_deref() == Some("copy") || eff.c_a.as_deref() == Some("copy") {
		return false;
	}
	// Format/container: unconstrained means "the source's format"
	if ameta._type.as_ref() != eff._type.as_deref().unwrap_or(src._type.as_ref()) {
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
	if let Some(c) = &eff.c_v
		&& aprobe.c_v.as_deref().map(codec_family) != Some(codec_family(c))
	{
		return false;
	}
	if let Some(c) = &eff.c_a {
		if c == "none" {
			// Explicit silence is satisfied by an artifact with no audio stream
			if aprobe.c_a.is_some() {
				return false;
			}
		} else if aprobe.c_a.as_deref().map(codec_family) != Some(codec_family(c)) {
			return false;
		}
	}
	if let Some(b) = &eff.b_v {
		let Some(req) = parse_bitrate(b) else {
			return false;
		};
		if aprobe.b_v.is_some_and(|ab| ab > req) {
			return false;
		}
	}
	if let Some(b) = &eff.b_a {
		let Some(req) = parse_bitrate(b) else {
			return false;
		};
		if aprobe.b_a.is_some_and(|ab| ab > req) {
			return false;
		}
	}
	// fps is a bound: a slower artifact satisfies it, but not *much* slower. An
	// unconstrained request is bounded by the source's own rate, so a `fps=5`
	// artifact doesn't get to answer it.
	//
	// The floor is *strictly* above half, unlike the dimension floor: fps ladder
	// steps are ~1.5–2× apart, so "strictly more than half the cap" is what
	// admits exactly one step of slack (15 answers 24, but not 30).
	let cap = eff.fps.map(|f| f as f32).or(src_probe.fps);
	let art = aprobe.fps.or_else(|| akey.fps.map(|f| f as f32));
	if let (Some(cap), Some(art)) = (cap, art)
		&& (art > cap + FPS_EPSILON || art * 2. <= cap)
	{
		return false;
	}
	true
}

/// A queued build's provisional answer — the rung of the ladder to serve
/// *today*, while the real one builds.
#[derive(Clone, Debug)]
pub enum Standin {
	/// An already-built smaller (or other-format) member of the same family
	Artifact(VersionString),
	/// The original file, when a browser can render it as-is
	Original,
}

/// Rasters every mainstream browser decodes natively — what lets an original
/// stand in for its own conversion.
const WEB_SAFE_RASTERS: [&str; 5] = [
	"image/jpeg",
	"image/png",
	"image/webp",
	"image/gif",
	"image/avif",
];
/// Originals above this many bytes don't stand in: past it, "something now"
/// stops being now on a slow link, and the 202 dance is honest again.
const STANDIN_WIRE_CAP: u64 = 20_000_000;
/// The original only stands in for stage-class requests (the poster key and
/// up). A *grid* of cold thumbs answering with dozens of full originals is a
/// bandwidth spike, and a thumb build blocks for ~2s anyway.
const STANDIN_STAGE_PIXELS: u64 = 1000 * 1000;

/// The best answer a queued request can get *today* — the ladder's promise
/// that a display URL never returns nothing.
///
/// Deliberately not `find_satisfying`: that one asks "is this artifact *the*
/// answer?" and keeps its quality floor. This asks "what's the best rung that
/// exists right now?", where anything beats a blank stage — so the floor is
/// dropped, and even the raster format may differ (the served content-type is
/// sniffed from the bytes) — *unless the ask named its type strictly*, in
/// which case only that exact type qualifies. What may never differ is
/// *content*: the transform tuple must match exactly, and cross-family (a
/// waveform for a video) is nonsense.
pub fn standin(
	meta: &FileMeta,
	request: &Version,
	versions: &HashMap<VersionString, VersionInfo>,
) -> Option<Standin> {
	let effective = normalize(meta, request).ok()?;
	if effective.is_empty() {
		return None;
	}
	// Copy-cuts are exact-key-only, same as in `artifact_satisfies`
	if effective.c_v.as_deref() == Some("copy") || effective.c_a.as_deref() == Some("copy")
	{
		return None;
	}
	// Strictness belongs to the *ask*, and it must not evaporate on the way
	// here: `normalize` drops a type equal to the source's own — and `strict`
	// with it, since nothing is left to qualify — which would otherwise let a
	// sibling format (a webp rung of the same transform) stand in for a strict
	// same-type ask. The rung that answers has to be the format that was asked,
	// not the one normalize collapsed the ask to.
	let strict_type = if request.strict {
		request._type.as_deref()
	} else {
		None
	};
	let target = strict_type
		.or(effective._type.as_deref())
		.unwrap_or(meta._type.as_ref());
	let family = target.split('/').next().unwrap_or_default();
	let mut best: Option<(u64, &VersionString)> = None;
	for (key, info) in versions {
		if info.error.is_some() {
			continue;
		}
		let Some(aprobe) = &info.meta.probe else {
			continue;
		};
		let Ok(akey) = key.to_version() else {
			continue;
		};
		if akey.transform() != effective.transform() {
			continue;
		}
		if info.meta._type.split('/').next().unwrap_or_default() != family {
			continue;
		}
		// A strict ask wants the format, today included: nothing of another
		// type stands in for it
		if strict_type.is_some() && info.meta._type.as_ref() != target {
			continue;
		}
		// Never *bigger* than asked: a stand-in that outweighs the answer on
		// the wire defeats the point
		if let (Some(max), Some((w, h))) = (&effective.max, aprobe.dims())
			&& !fits(w, h, max)
		{
			continue;
		}
		let pixels = aprobe.pixels();
		if best.is_none_or(|(bp, _)| pixels > bp) {
			best = Some((pixels, key));
		}
	}
	if let Some((_, key)) = best {
		return Some(Standin::Artifact(key.clone()));
	}
	// No rung at all. The original itself then, when a browser could render
	// it as-is: same content (no transform), a raster it decodes natively,
	// asked at stage size, and light enough that "now" stays true on the wire.
	// A strict ask accepts it only when the original *is* the type it named —
	// a strict jpeg ask is answered by a jpeg original, never a webp one —
	// while a plain ask keeps the sibling-format fallback the gallery relies
	// on.
	let original_is_asked = strict_type.is_none_or(|t| meta._type.as_ref() == t);
	(!effective.has_transform()
		&& original_is_asked
		&& family == "image"
		&& WEB_SAFE_RASTERS.contains(&meta._type.as_ref())
		&& meta.size <= STANDIN_WIRE_CAP
		&& effective
			.max
			.as_ref()
			.is_none_or(|m| max_pixels(m) >= STANDIN_STAGE_PIXELS))
	.then_some(Standin::Original)
}

/// Pairs a bitrate ceiling with the size class it actually looks good at:
/// 2Mbps spread over 4k is visible starvation, 1080p-class at the same bits is
/// sharp — the same thing a rendition ladder encodes.
///
/// Lives in `build()`, not normalize, deliberately: it only applies when a
/// transcode is *already* happening (a 4k source whose bitrate passes the
/// ceiling still collapses to `ServeOriginal` untouched), and an explicit `max`
/// in the request always wins.
fn pair_bitrate_with_resolution(meta: &FileMeta, v: &mut Version) {
	if v.max.is_some() {
		return;
	}
	let Some(bits) = v.b_v.as_deref().and_then(parse_bitrate) else {
		return;
	};
	let side = if bits <= 1_000_000 {
		1000
	} else if bits <= 6_000_000 {
		2000
	} else if bits <= 16_000_000 {
		4000
	} else {
		return;
	};
	let max = Max::Absolute(Some(side), Some(side));
	let dims = v
		.crop
		.map(|c| (c.w, c.h))
		.or_else(|| meta.probe.as_ref().and_then(|p| p.dims()));
	v.max = match dims {
		Some((w, h)) => tighten_max(max, w, h),
		None => Some(max),
	};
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
			x.is_none_or(|x| w as usize <= x) && y.is_none_or(|y| h as usize <= y)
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

/// The pixels a bound asks for on its own terms, with no source to cap it.
fn max_pixels(max: &Max) -> u64 {
	match max {
		Max::Area(a) => *a as u64,
		// A one-axis bound says nothing about the other, so assume square — the
		// same guess `Area` makes. All-open means no floor at all.
		Max::Absolute(x, y) => x
			.or(*y)
			.zip(y.or(*x))
			.map_or(0, |(x, y)| x as u64 * y as u64),
	}
}

/// Renders aren't bounded by a source, so the ladder's top is the bound:
/// `max=100000x` on an svg is a ten-gigapixel decode bomb, not a request.
fn clamp_render(max: Max) -> Max {
	let top = DIM_LADDER[DIM_LADDER.len() - 1];
	match max {
		Max::Absolute(x, y) => Max::Absolute(x.map(|v| v.min(top)), y.map(|v| v.min(top))),
		Max::Area(a) => Max::Area(a.min(top * top)),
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

/// Which encoder builds a given codec family.
///
/// Keys name families, so this is the *executor's* decision, and the seam a
/// hardware-encoder probe plugs into (P5): `h264` → `h264_vaapi` when the box
/// has it, `libx264` otherwise. Same artifact contract either way.
pub fn encoder_for(family: &str) -> &str {
	match codec_family(family) {
		"h264" => "libx264",
		"hevc" => "libx265",
		"av1" => "libsvtav1",
		"vp9" => "libvpx-vp9",
		"vp8" => "libvpx",
		"mp3" => "libmp3lame",
		"opus" => "libopus",
		"vorbis" => "libvorbis",
		// aac's encoder is also "aac"; "copy" and unknown names pass through
		other => other,
	}
}

/// Can the source streams live in the target container without re-encoding?
fn remux_ok(container: &str, c_v: Option<&str>, c_a: Option<&str>) -> bool {
	let v_ok = |families: &[&str]| c_v.is_some_and(|c| families.contains(&codec_family(c)));
	let a_ok = |families: &[&str]| c_a.is_none_or(|c| families.contains(&codec_family(c)));
	match container {
		"video/mp4" => v_ok(&["h264", "hevc", "av1", "vp9"]) && a_ok(&["aac", "mp3", "opus"]),
		"video/webm" => v_ok(&["vp8", "vp9", "av1"]) && a_ok(&["opus", "vorbis"]),
		_ => false,
	}
}

fn default_v_codec(container: &str) -> &'static str {
	match container {
		"video/webm" => "vp9",
		_ => "h264",
	}
}
fn default_a_codec(container: &str) -> &'static str {
	match container {
		"video/webm" => "opus",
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

/// One canonical spelling per bitrate, so `2000k` and `2M` are the same key.
pub fn format_bitrate(bits: u64) -> String {
	if bits >= 1_000_000 && bits.is_multiple_of(1_000_000) {
		format!("{}M", bits / 1_000_000)
	} else if bits >= 1_000 && bits.is_multiple_of(1_000) {
		format!("{}k", bits / 1_000)
	} else {
		bits.to_string()
	}
}
fn canonical_bitrate(b: String) -> String {
	match parse_bitrate(&b) {
		Some(n) => format_bitrate(n),
		None => b,
	}
}

#[cfg(test)]
mod test {
	use super::*;
	use crate::db::{
		VersionInfo,
		version::{Crop, Cut, Ss},
	};

	fn raster_meta(w: u32, h: u32, mime: &str) -> FileMeta {
		let mut m = FileMeta::default();
		m._type = mime.into();
		m.probe = Some(Box::new(Probe {
			width: Some(w),
			height: Some(h),
			kind: SourceKind::Raster,
			..Default::default()
		}));
		m
	}

	fn video_meta(mime: &str, c_v: &str, c_a: Option<&str>, b_v: u64) -> FileMeta {
		let mut m = FileMeta::default();
		m._type = mime.into();
		m.probe = Some(Box::new(Probe {
			width: Some(1920),
			height: Some(1080),
			duration: Some(30.0),
			c_v: Some(c_v.into()),
			c_a: c_a.map(|c| c.into()),
			b_v: Some(b_v),
			b_a: None,
			fps: Some(30.0),
			has_audio: c_a.is_some(),
			kind: SourceKind::Video,
			..Default::default()
		}));
		m
	}

	fn audio_meta(mime: &str, c_a: &str, b_a: u64) -> FileMeta {
		let mut m = FileMeta::default();
		m._type = mime.into();
		m.probe = Some(Box::new(Probe {
			duration: Some(180.0),
			c_a: Some(c_a.into()),
			b_a: Some(b_a),
			has_audio: true,
			kind: SourceKind::Audio,
			..Default::default()
		}));
		m
	}

	fn request(s: &str) -> Version { VersionString::from(s).to_version().unwrap() }
	fn norm(m: &FileMeta, s: &str) -> Version { normalize(m, &request(s)).unwrap() }

	impl Plan {
		fn is_original(&self) -> bool { matches!(self, Plan::ServeOriginal) }
	}

	fn raster_artifact(mime: &str, w: u32, h: u32) -> VersionInfo {
		let mut info = VersionInfo::default();
		info.meta._type = mime.into();
		info.meta.probe = Some(Box::new(Probe {
			width: Some(w),
			height: Some(h),
			kind: SourceKind::Raster,
			..Default::default()
		}));
		info
	}

	fn video_artifact(mime: &str, w: u32, h: u32, fps: Option<f32>) -> VersionInfo {
		let mut info = VersionInfo::default();
		info.meta._type = mime.into();
		info.meta.probe = Some(Box::new(Probe {
			width: Some(w),
			height: Some(h),
			duration: Some(30.0),
			c_v: Some("h264".into()),
			c_a: Some("aac".into()),
			fps,
			has_audio: true,
			kind: SourceKind::Video,
			..Default::default()
		}));
		info
	}

	// --- Legacy (probe-less) behavior, ported from version_mapping tests ---

	#[test]
	fn legacy_video_thumbnail_keeps_max() {
		let mut m = FileMeta::default();
		m._type = "video/mp4".into();
		let v = norm(&m, "type=image/webp&max=500_2");
		assert_eq!(v.max, Some(Max::Area(500 * 500)));
		assert_eq!(v._type.as_deref(), Some("image/webp"));
	}

	#[test]
	fn legacy_video_to_video_keeps_max_and_families() {
		let mut m = FileMeta::default();
		m._type = "video/mp4".into();
		// P4: video `max` is a real scale, not a stripped field
		let v = norm(&m, "c_v=libsvtav1&max=500_2");
		assert_eq!(v.max, Some(Max::Area(500 * 500)));
		assert_eq!(
			v.c_v.as_deref(),
			Some("av1"),
			"keys name families, even without a probe"
		);
	}

	#[test]
	fn legacy_strips_same_type_and_codecs_for_images() {
		let mut m = FileMeta::default();
		m._type = "image/png".into();
		let v = norm(&m, "type=image/png&c_v=libx264");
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

	/// `strict=1`: the format asked for, not the lightest bytes.
	#[test]
	fn strict_wants_the_format_not_the_lightest_bytes() {
		let webp = raster_meta(2000, 1000, "image/webp");
		let jpeg = raster_meta(2000, 1000, "image/jpeg");
		let ask = "max=1000_2&type=image/jpeg&strict=1";

		// Another format: a transcode, and the flag rides the key so the
		// artifact can't be confused with the non-strict one the backstop
		// may have handed the original to
		let v = norm(&webp, ask);
		assert!(v.strict);
		assert_eq!(v._type.as_deref(), Some("image/jpeg"));
		assert_eq!(
			VersionString::from(&v).0,
			"max=1000_2&strict=1&type=image/jpeg"
		);
		assert!(matches!(
			plan(&webp, &request(ask), &Default::default()),
			Plan::Transcode(v) if v.strict
		));

		// The source's own format: nothing to be strict about — same key
		// as a plain ask, and an unbounded strict ask is the original itself
		let v = norm(&jpeg, ask);
		assert!(!v.strict);
		assert_eq!(VersionString::from(&v).0, "max=1000_2");
		assert!(
			plan(
				&jpeg,
				&request("type=image/jpeg&strict=1"),
				&Default::default()
			)
			.is_original()
		);
		// …but a webp asked for as a strict jpeg is never the original,
		// bound or no bound
		assert!(matches!(
			plan(&webp, &request("type=image/jpeg&strict=1"), &Default::default()),
			Plan::Transcode(v) if v.strict && v._type.as_deref() == Some("image/jpeg")
		));

		// The non-strict key's artifact is the original webp the backstop
		// linked (jpeg came out heavier). It fits the bound and sits under a
		// jpeg key — and still doesn't answer the strict ask
		let mut versions = HashMap::new();
		versions.insert(
			VersionString::from("max=1000_2&type=image/jpeg"),
			raster_artifact("image/webp", 1000, 500),
		);
		assert!(matches!(
			plan(&webp, &request(ask), &versions),
			Plan::Transcode(v) if v.strict
		));
		// Nor does it stand in while the strict one builds; a real jpeg does
		assert!(standin(&webp, &request(ask), &versions).is_none());
		versions.insert(
			VersionString::from("max=500_2&strict=1&type=image/jpeg"),
			raster_artifact("image/jpeg", 500, 250),
		);
		assert!(matches!(
			standin(&webp, &request(ask), &versions),
			Some(Standin::Artifact(k)) if k.0 == "max=500_2&strict=1&type=image/jpeg"
		));
		// A web-safe original stands in for a plain ask, never for a strict one
		let small = {
			let mut m = raster_meta(2000, 1000, "image/webp");
			m.size = 100_000;
			m
		};
		assert!(matches!(
			standin(
				&small,
				&request("max=1000_2&type=image/jpeg"),
				&Default::default()
			),
			Some(Standin::Original)
		));
		assert!(
			standin(
				&small,
				&request("max=1000_2&type=image/jpeg&strict=1"),
				&Default::default()
			)
			.is_none()
		);
	}

	/// The stand-in answers the *ask*, not the key `normalize` collapsed it to:
	/// a strict jpeg ask on a jpeg source still wants jpeg, so the box's own
	/// webp rungs — the ones its policy pre-warms (`db::INITIAL_VERSIONS`) — must
	/// not stand in for it. A plain ask keeps the sibling-format fallback the
	/// gallery's display URL relies on.
	#[test]
	fn a_strict_ask_never_takes_a_sibling_rung() {
		let jpeg = raster_meta(2000, 1000, "image/jpeg");
		let ask = request("max=1000_2&type=image/jpeg&strict=1");

		// No rung at all: the original *is* the jpeg the ask named
		assert!(matches!(
			standin(&jpeg, &ask, &Default::default()),
			Some(Standin::Original)
		));

		let mut webp_only = HashMap::new();
		webp_only.insert(
			VersionString::from("type=image/webp&max=1000_2"),
			raster_artifact("image/webp", 1000, 500),
		);
		// A webp rung of the same transform is another format: it doesn't stand
		// in, and the jpeg original does
		assert!(matches!(
			standin(&jpeg, &ask, &webp_only),
			Some(Standin::Original)
		));

		// A real jpeg rung does, and beats the original
		let mut with_jpeg = webp_only.clone();
		with_jpeg.insert(
			VersionString::from("max=500_2&type=image/jpeg"),
			raster_artifact("image/jpeg", 500, 250),
		);
		assert!(matches!(
			standin(&jpeg, &ask, &with_jpeg),
			Some(Standin::Artifact(k)) if k.0 == "max=500_2&type=image/jpeg"
		));

		// A webp source is the case the strict flag already covered: the jpeg
		// rung stands in, the source's own webp format never does
		let webp = raster_meta(2000, 1000, "image/webp");
		assert!(matches!(
			standin(&webp, &ask, &with_jpeg),
			Some(Standin::Artifact(k)) if k.0 == "max=500_2&type=image/jpeg"
		));

		// The plain ask still takes the sibling: the gallery asks every media
		// for webp, and a jpeg source answers it with its own rung
		assert!(matches!(
			standin(
				&jpeg,
				&request("type=image/webp&max=1000_2"),
				&HashMap::from([(
					VersionString::from("max=1000_2&type=image/jpeg"),
					raster_artifact("image/jpeg", 1000, 500),
				)])
			),
			Some(Standin::Artifact(k)) if k.0 == "max=1000_2&type=image/jpeg"
		));
	}

	#[test]
	fn oversized_max_tightens_but_real_resize_survives() {
		let m = raster_meta(1000, 500, "image/png");
		// 4000 wide is unconstrained, 250 high is real (and a ladder value)
		let v = norm(&m, "max=4000x250");
		assert_eq!(v.max, Some(Max::Absolute(None, Some(250))));
		// Format change still transcodes, but the size constraint dropped away
		assert!(matches!(
			plan(&m, &request("max=4000x4000&type=image/webp"), &Default::default()),
			Plan::Transcode(v) if !v.is_empty() && v.max.is_none()
		));
	}

	/// MEDIA-6: libwebp aborts past 16383 px on a side — a legal panorama
	/// well under the pixel ceiling used to take the conversion thread
	/// down. The plan never asks for it: a webp target is fitted to the
	/// limit whatever the request's own bound, the fitted key is stable,
	/// and a png target (no such ceiling) is left alone.
	#[test]
	fn a_webp_plan_never_asks_for_a_side_past_libwebps_limit() {
		let within = |v: &Version, w: u32, h: u32| {
			let (tw, th) = v.max.as_ref().map_or((w, h), |m| target_dims(w, h, m));
			assert!(
				tw <= WEBP_MAX_DIMENSION && th <= WEBP_MAX_DIMENSION,
				"{tw}×{th} from {:?}",
				v.max
			);
			(tw, th)
		};
		let wide = raster_meta(17000, 100, "image/jpeg");
		for req in [
			"type=image/webp",
			"type=image/webp&max=2000_2",
			"type=image/webp&max=100000x",
		] {
			match plan(&wide, &request(req), &Default::default()) {
				Plan::Transcode(v) => {
					let (tw, th) = within(&v, 17000, 100);
					assert!(
						tw > 16000 && th >= 90,
						"{req}: fitted, not shrunk: {tw}×{th}"
					);
				},
				other => panic!("{req}: {other:?}"),
			}
		}
		// Idempotent: the fitted version is its own normal form
		let v = norm(&wide, "type=image/webp");
		assert_eq!(normalize(&wide, &v).unwrap(), v);
		// The tall and the square, and a crop that is itself too wide
		let tall = raster_meta(100, 17000, "image/jpeg");
		within(&norm(&tall, "type=image/webp"), 100, 17000);
		let square = raster_meta(20000, 12000, "image/jpeg");
		within(&norm(&square, "type=image/webp"), 20000, 12000);
		let cropped = norm(&square, "type=image/webp&crop=17000x100+0+0");
		within(&cropped, 17000, 100);
		// A bound already inside the limit is left exactly as it was
		assert_eq!(
			norm(&wide, "type=image/webp&max=4000x").max,
			Some(Max::Absolute(Some(4000), None))
		);
		// Other formats have no such ceiling
		assert_eq!(norm(&wide, "type=image/png").max, None);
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
		// An fps cap at or above the source's rate is a no-op
		assert!(matches!(
			plan(&m, &request("fps=30"), &Default::default()),
			Plan::ServeOriginal
		));
		// So is a max above the source, now that video keeps `max`
		assert!(matches!(
			plan(&m, &request("max=4000_2"), &Default::default()),
			Plan::ServeOriginal
		));
	}

	#[test]
	fn video_bitrate_below_source_stays() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		assert_eq!(norm(&m, "b_v=1M").b_v.as_deref(), Some("1M"));
	}

	#[test]
	fn silent_video_strips_audio_constraints() {
		let m = video_meta("video/mp4", "h264", None, 1_500_000);
		let v = norm(&m, "c_v=libx264&c_a=aac&b_a=128k");
		assert!(v.is_empty(), "{v:?}");
		// Explicit silence converges with an already-silent source
		assert!(norm(&m, "c_a=none").is_empty());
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
	fn dropping_audio_stays_a_remux() {
		// vp9 video with aac audio: aac can't live in webm, but the stream is
		// being deleted, so demanding compatibility would force a transcode
		let m = video_meta("video/mp4", "vp9", Some("aac"), 4_000_000);
		match plan(
			&m,
			&request("type=video/webm&c_a=none"),
			&Default::default(),
		) {
			Plan::Remux(v) => {
				assert_eq!(v._type.as_deref(), Some("video/webm"));
				assert_eq!(v.c_a.as_deref(), Some("none"));
			},
			other => panic!("expected remux, got {other:?}"),
		}
	}

	#[test]
	fn transforms_and_scaling_are_never_a_remux() {
		let m = video_meta("video/quicktime", "h264", Some("aac"), 8_000_000);
		for r in ["type=video/mp4&crop=800x600+0+0", "type=video/mp4&cut=1-10"] {
			assert!(
				matches!(
					plan(&m, &request(r), &Default::default()),
					Plan::Transcode(_)
				),
				"'{r}' changes frames, so a stream copy can't do it"
			);
		}
		// ...but an explicit copy-cut can, and says so in its key
		match plan(&m, &request("cut=1-10&c_v=copy"), &Default::default()) {
			Plan::Transcode(v) => {
				assert_eq!(v.c_v.as_deref(), Some("copy"));
				assert_eq!(v.c_a.as_deref(), Some("copy"), "a copy-cut copies both");
			},
			other => panic!("expected transcode, got {other:?}"),
		}
		// A stream copy has no filter graph to scale with
		assert!(matches!(
			plan(
				&m,
				&request("cut=1-10&c_v=copy&max=500_2"),
				&Default::default()
			),
			Plan::Invalid(_)
		));
	}

	#[test]
	fn incompatible_container_transcodes_with_defaults() {
		// h264 can't live in webm
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		match plan(&m, &request("type=video/webm"), &Default::default()) {
			Plan::Transcode(v) => {
				assert_eq!(v._type.as_deref(), Some("video/webm"));
				assert_eq!(v.c_v.as_deref(), Some("vp9"));
				assert_eq!(v.c_a.as_deref(), Some("opus"));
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
				assert_eq!(v.c_v.as_deref(), Some("h264"));
				assert_eq!(v.c_a.as_deref(), Some("aac"));
				assert_eq!(v.b_v.as_deref(), Some("1M"));
			},
			other => panic!("expected transcode, got {other:?}"),
		}
	}

	// --- Quantization ---

	#[test]
	fn dimension_bounds_snap_up_to_the_ladder() {
		let m = raster_meta(4000, 4000, "image/png");
		// The whole 501..=1000 range collapses onto one artifact
		for s in ["max=501_2", "max=800_2", "max=1000_2"] {
			assert_eq!(norm(&m, s).max, Some(Max::Area(1000 * 1000)), "{s}");
		}
		// The hot paths are ladder values, so they're never bumped
		assert_eq!(norm(&m, "max=500_2").max, Some(Max::Area(500 * 500)));
		assert_eq!(
			norm(&m, "max=1000x1000").max,
			Some(Max::Absolute(Some(1000), Some(1000)))
		);
		// Overshoot on tiny thumbs is cheap
		assert_eq!(
			norm(&m, "max=8x8").max,
			Some(Max::Absolute(Some(125), Some(125)))
		);
		// Above the ladder, per-value keys are fine (and usually tighten away)
		assert_eq!(norm(&m, "max=8000x8000").max, None);
	}

	#[test]
	fn bitrate_and_fps_bounds_snap_up() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 20_000_000);
		// One canonical spelling *and* one ladder step
		assert_eq!(norm(&m, "b_v=2000k").b_v.as_deref(), Some("2M"));
		assert_eq!(norm(&m, "b_v=2M").b_v.as_deref(), Some("2M"));
		assert_eq!(norm(&m, "b_v=1700k").b_v.as_deref(), Some("2M"));
		assert_eq!(norm(&m, "b_a=100k").b_a.as_deref(), Some("128k"));
		assert_eq!(norm(&m, "fps=20").fps, Some(24));
		assert_eq!(norm(&m, "fps=24").fps, Some(24));
	}

	/// **The reachable artifact space is finite or gated** — `type=` is a
	/// request field any caller can spell, and the planner used to hand
	/// whatever container it named straight to ffmpeg: `video/x-matroska`,
	/// `video/avi`, `video/x-flv` … each one its own key and its own
	/// full-size transcode. A container off its kind's allowlist is now the
	/// same kind of 400 the raster arm has always answered, and every kind
	/// the tree serves still serves.
	#[test]
	fn a_container_off_its_kind_s_allowlist_is_refused() {
		let video = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		for r in [
			"type=video/x-matroska",
			"type=video/avi",
			"type=video/quicktime",
		] {
			assert!(
				matches!(
					plan(&video, &request(r), &Default::default()),
					Plan::Invalid(_)
				),
				"'{r}' has no place in the artifact space"
			);
		}
		// …and the two the planning table names still plan
		for r in ["type=video/mp4&c_v=hevc", "type=video/webm"] {
			assert!(
				matches!(
					plan(&video, &request(r), &Default::default()),
					Plan::Transcode(_)
				),
				"'{r}' is a container this box writes"
			);
		}

		let audio = audio_meta("audio/mpeg", "mp3", 192_000);
		for r in ["type=audio/x-ape", "type=video/mp4"] {
			assert!(
				matches!(
					plan(&audio, &request(r), &Default::default()),
					Plan::Invalid(_)
				),
				"'{r}' has no place in the artifact space"
			);
		}
		for r in [
			"type=audio/mp4&c_a=aac",
			"type=audio/ogg&c_a=opus",
			"type=audio/flac&c_a=flac",
			"type=audio/wav&c_a=pcm_s16le",
		] {
			match plan(&audio, &request(r), &Default::default()) {
				Plan::Transcode(v) => assert_eq!(
					v._type.as_deref(),
					Some(r.split('&').next().unwrap().trim_start_matches("type=")),
					"{r}"
				),
				other => panic!("'{r}' is a container this box writes, got {other:?}"),
			}
		}
	}

	/// The typo half of the same invariant: an unparseable bitrate used to
	/// pass through, so `?b_v=banana` and `?b_v=banana2` were two keys and
	/// two failed encoders. A bound that can't be read is a 400.
	#[test]
	fn an_unparseable_bitrate_is_a_refusal_not_a_key() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 20_000_000);
		for r in ["b_v=banana", "b_a=1.5x", "b_v=2.5Q"] {
			assert!(
				matches!(plan(&m, &request(r), &Default::default()), Plan::Invalid(_)),
				"'{r}' isn't a bound"
			);
		}
		// Every spelling that *is* a number still converges on one key
		assert_eq!(norm(&m, "b_v=2000k").b_v.as_deref(), Some("2M"));
		assert_eq!(norm(&m, "b_v=2.5M").b_v.as_deref(), Some("3M"));
	}

	// --- Transforms ---

	#[test]
	fn crop_is_clamped_to_the_source() {
		let m = raster_meta(1000, 500, "image/png");
		// Overhanging crops are trimmed to the frame
		assert_eq!(
			norm(&m, "crop=800x800+600+0&type=image/webp").crop,
			Some(Crop {
				w: 400,
				h: 500,
				x: 600,
				y: 0
			})
		);
		// A full-frame crop isn't a crop
		assert!(plan(&m, &request("crop=1000x500+0+0"), &Default::default()).is_original());
		assert!(plan(&m, &request("crop=4000x4000+0+0"), &Default::default()).is_original());
		// Outside the frame there's nothing to serve
		assert!(matches!(
			plan(&m, &request("crop=10x10+1000+0"), &Default::default()),
			Plan::Invalid(_)
		));
	}

	#[test]
	fn video_crops_are_even() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		// yuv420 encoders reject odd dimensions
		assert_eq!(
			norm(&m, "crop=101x51+1+1").crop,
			Some(Crop {
				w: 100,
				h: 50,
				x: 1,
				y: 1
			})
		);
	}

	#[test]
	fn crop_retightens_max() {
		let m = raster_meta(4000, 4000, "image/png");
		// The crop is the new reality: a 2000px bound on an 800px crop is a
		// no-op and must not fork the key
		let v = norm(&m, "crop=800x600+0+0&max=2000_2&type=image/webp");
		assert!(v.max.is_none(), "{v:?}");
		assert!(v.crop.is_some());
		// A bound below the crop is still real
		assert_eq!(
			norm(&m, "crop=800x600+0+0&max=250_2&type=image/webp").max,
			Some(Max::Area(250 * 250))
		);
	}

	#[test]
	fn cut_is_clamped_to_the_duration() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		// An end at or past the duration is "to the end"
		assert_eq!(
			norm(&m, "cut=5-60").cut,
			Some(Cut {
				start: 5000,
				end: None
			})
		);
		// A full-range cut isn't a cut
		assert!(plan(&m, &request("cut=-60"), &Default::default()).is_original());
		// Starting past the end can never be satisfied
		assert!(matches!(
			plan(&m, &request("cut=40-"), &Default::default()),
			Plan::Invalid(_)
		));
	}

	#[test]
	fn ss_percentages_resolve_against_the_duration() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		// Every request for "the middle frame" converges on one key
		assert_eq!(
			norm(&m, "type=image/webp&ss=50%").ss,
			norm(&m, "type=image/webp&ss=15").ss
		);
		// Clamped inside the media, never onto the last frame
		assert_eq!(norm(&m, "type=image/webp&ss=100%").ss, Some(Ss::Ms(29_900)));
		// Frame 0 is what a plain grab does anyway
		assert!(norm(&m, "type=image/webp&ss=0").ss.is_none());
		// Without a duration the percent form survives, and heals at convert time
		let mut legacy = FileMeta::default();
		legacy._type = "video/mp4".into();
		assert_eq!(
			norm(&legacy, "type=image/webp&ss=50%").ss,
			Some(Ss::Percent(50))
		);
	}

	#[test]
	fn kind_gate_strips_meaningless_transforms() {
		let raster = raster_meta(1000, 500, "image/png");
		assert!(plan(&raster, &request("cut=1-5"), &Default::default()).is_original());
		assert!(plan(&raster, &request("fps=5"), &Default::default()).is_original());
		assert!(plan(&raster, &request("ss=5"), &Default::default()).is_original());
		// `ss` picks one frame; for a video *output* that's `cut`'s job
		let video = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		assert!(plan(&video, &request("ss=5"), &Default::default()).is_original());
		// Audio has no frames to crop, scale or drop
		let audio = audio_meta("audio/mpeg", "mp3", 192_000);
		for r in ["max=500_2", "crop=10x10+0+0", "fps=5", "ss=5"] {
			assert!(
				plan(&audio, &request(r), &Default::default()).is_original(),
				"'{r}' is meaningless for audio"
			);
		}
		// ...but trimming it is real
		assert!(matches!(
			plan(&audio, &request("cut=1-5"), &Default::default()),
			Plan::Transcode(_)
		));
	}

	// --- Canonicalness & idempotence ---

	#[test]
	fn normalize_is_idempotent() {
		let cases = [
			"max=4000x4000&type=image/webp",
			"max=250x",
			"max=333_2&type=image/webp",
			"c_v=libvpx-vp9&b_v=1M",
			"c_v=libvpx-vp9&b_v=1700k&fps=20",
			"type=video/webm",
			"crop=101x51+1+1",
			"crop=800x800+600+0&type=image/webp",
			"cut=5-60",
			"cut=1-10&c_v=copy",
			"type=image/webp&ss=50%",
			"c_a=none",
			"",
		];
		let metas = [
			raster_meta(1000, 500, "image/png"),
			video_meta("video/mp4", "h264", Some("aac"), 1_500_000),
			audio_meta("audio/flac", "flac", 900_000),
			// Probe-less legacy media go through the same pipeline
			{
				let mut m = FileMeta::default();
				m._type = "video/mp4".into();
				m
			},
		];
		for m in &metas {
			for c in cases {
				let once = normalize(m, &request(c)).unwrap_or_default();
				let twice = normalize(m, &once).unwrap_or_default();
				assert_eq!(once, twice, "not idempotent for {c:?}");
			}
		}
	}

	#[test]
	fn equivalent_requests_converge() {
		let m = video_meta("video/webm", "vp9", Some("opus"), 1_500_000);
		// Codec aliases canonicalize to the same family
		assert_eq!(norm(&m, "c_v=vp9"), norm(&m, "c_v=libvpx-vp9"));
		// As do bitrate spellings
		assert_eq!(norm(&m, "b_v=1000k"), norm(&m, "b_v=1M"));
		// Oversized requests collapse onto the same key
		let m = raster_meta(1000, 500, "image/png");
		assert_eq!(
			norm(&m, "max=4000x&type=image/webp"),
			norm(&m, "max=8000x&type=image/webp"),
		);
		// And so does everything inside one ladder step
		assert_eq!(
			norm(&m, "max=126x&type=image/webp"),
			norm(&m, "max=250x&type=image/webp"),
		);
	}

	// --- Artifact satisfaction ---

	#[test]
	fn smaller_existing_artifact_satisfies() {
		let m = raster_meta(4000, 2000, "image/png");
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=1000x1000&type=image/webp"),
			raster_artifact("image/webp", 1000, 500),
		);
		// A 1000x500 artifact is exactly the 1000px bound's output
		match plan(&m, &request("max=1000x1000&type=image/webp"), &versions) {
			Plan::ServeExisting(key) => {
				assert_eq!(key, VersionString::from("max=1000x1000&type=image/webp"))
			},
			other => panic!("expected serve-existing, got {other:?}"),
		}
	}

	#[test]
	fn the_floor_stops_cross_step_substitution() {
		let m = raster_meta(4000, 4000, "image/png");
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=1000_2&type=image/webp"),
			raster_artifact("image/webp", 1000, 1000),
		);
		// Adjacent ladder steps differ by 4x pixels, so a 1000_2 artifact must
		// not permanently answer 2000_2 requests at half resolution
		assert!(matches!(
			plan(&m, &request("max=2000_2&type=image/webp"), &versions),
			Plan::Transcode(_)
		));
		// A near-miss does substitute, which is what keeps migrations calm: a
		// legacy 1600_2 artifact answers the retuned 2000_2 default
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=1600_2&type=image/webp"),
			raster_artifact("image/webp", 1600, 1600),
		);
		assert!(matches!(
			plan(&m, &request("max=2000_2&type=image/webp"), &versions),
			Plan::ServeExisting(_)
		));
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
			VersionString::from("max=800x800&type=image/webp"),
			raster_artifact("image/webp", 800, 400),
		);
		match plan(&m, &request("type=image/webp"), &versions) {
			Plan::ServeExisting(key) => {
				assert_eq!(key, VersionString::from("max=800x800&type=image/webp"))
			},
			other => panic!("expected serve-existing, got {other:?}"),
		}
	}

	#[test]
	fn transform_variants_never_substitute() {
		let m = raster_meta(4000, 4000, "image/png");
		let built = "crop=1000x1000+0+0&type=image/webp";
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from(built),
			raster_artifact("image/webp", 1000, 1000),
		);
		// Same artifact, same quality — but different content
		for other in [
			"crop=1000x1000+1+0&type=image/webp",
			"crop=1000x1000+0+1&type=image/webp",
			"crop=1000x1002+0+0&type=image/webp",
			"crop=1002x1000+0+0&type=image/webp",
			"type=image/webp",
		] {
			assert!(
				matches!(plan(&m, &request(other), &versions), Plan::Transcode(_)),
				"'{other}' must not be answered by '{built}'"
			);
		}
		assert!(matches!(
			plan(&m, &request(built), &versions),
			Plan::ServeExisting(_)
		));
	}

	// --- The ladder: stand-ins for queued builds ---

	#[test]
	fn standin_serves_smaller_rung_below_the_floor() {
		let m = raster_meta(4000, 4000, "image/png");
		let rung = "max=500_2&type=image/webp";
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from(rung),
			raster_artifact("image/webp", 500, 500),
		);
		// The floor keeps this a Transcode for `plan` — 8× under the bound —
		// which is exactly when the ladder has to answer with the 500
		let req = request("type=image/webp&max=2000_2");
		assert!(matches!(plan(&m, &req, &versions), Plan::Transcode(_)));
		assert!(matches!(
			standin(&m, &req, &versions),
			Some(Standin::Artifact(key)) if key == VersionString::from(rung)
		));
	}

	#[test]
	fn standin_never_crosses_transforms_or_families() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=500_2&ss=1&type=image/webp"),
			raster_artifact("image/webp", 500, 281),
		);
		// The poster (`ss=1`) is different content from a plain frame-less ask,
		// and a video original can't stand in for an image
		assert!(standin(&m, &request("type=image/webp&max=2000_2"), &versions).is_none());
		// …but it *is* the right stand-in for a bigger ask of the same frame
		assert!(matches!(
			standin(&m, &request("ss=1&type=image/webp&max=2000_2"), &versions),
			Some(Standin::Artifact(_))
		));
	}

	#[test]
	fn original_stands_in_for_stage_asks_only() {
		let m = raster_meta(4000, 4000, "image/jpeg");
		let none: HashMap<VersionString, VersionInfo> = Default::default();
		// A stage-class ask on a web-safe raster: the original beats a blank
		assert!(matches!(
			standin(&m, &request("type=image/webp&max=2000_2"), &none),
			Some(Standin::Original)
		));
		// A grid thumb doesn't get it: dozens of full originals is a bandwidth
		// spike, and a thumb build blocks briefly anyway
		assert!(standin(&m, &request("type=image/webp&max=500_2"), &none).is_none());
		// A source the browser can't render never stands in for its own page
		let mut pdf = FileMeta::default();
		pdf._type = "application/pdf".into();
		pdf.probe = Some(Box::new(Probe {
			kind: SourceKind::Document,
			..Default::default()
		}));
		assert!(standin(&pdf, &request("type=image/webp&max=2000_2"), &none).is_none());
	}

	#[test]
	fn standin_skips_errored_and_oversized_rungs() {
		let m = raster_meta(8000, 8000, "image/png");
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		let mut errored = raster_artifact("image/webp", 500, 500);
		errored.error = Some("boom".into());
		versions.insert(VersionString::from("max=500_2&type=image/webp"), errored);
		// Bigger than asked outweighs the answer on the wire — not a stand-in
		versions.insert(
			VersionString::from("max=4000_2&type=image/webp"),
			raster_artifact("image/webp", 4000, 4000),
		);
		assert!(matches!(
			standin(&m, &request("type=image/webp&max=2000_2"), &versions),
			Some(Standin::Original)
		));
	}

	#[test]
	fn video_rung_stands_in_but_video_original_never_does() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 8_000_000);
		let none: HashMap<VersionString, VersionInfo> = Default::default();
		assert!(standin(&m, &request("max=1000_2"), &none).is_none());
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=500_2"),
			video_artifact("video/mp4", 960, 540, Some(30.0)),
		);
		assert!(matches!(
			standin(&m, &request("max=1000_2"), &versions),
			Some(Standin::Artifact(_))
		));
	}

	#[test]
	fn cut_and_ss_variants_never_substitute() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("cut=5-10&type=video/webm&c_v=vp9&c_a=opus"),
			video_artifact("video/webm", 1920, 1080, Some(30.0)),
		);
		for other in [
			"cut=5-11&type=video/webm",
			"cut=6-10&type=video/webm",
			"type=video/webm",
		] {
			assert!(
				!matches!(plan(&m, &request(other), &versions), Plan::ServeExisting(_)),
				"'{other}' is different content"
			);
		}
		// Frame grabs differing only in `ss` are different frames
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("ss=1&type=image/webp"),
			raster_artifact("image/webp", 1920, 1080),
		);
		assert!(matches!(
			plan(&m, &request("ss=1&type=image/webp"), &versions),
			Plan::ServeExisting(_)
		));
		assert!(matches!(
			plan(&m, &request("ss=2&type=image/webp"), &versions),
			Plan::Transcode(_)
		));
	}

	#[test]
	fn fps_is_a_bound_with_a_floor() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("fps=15&type=video/webm&c_v=vp9&c_a=opus"),
			video_artifact("video/webm", 1920, 1080, Some(15.0)),
		);
		// A 15fps artifact satisfies a 24fps cap (fps is an upper bound)
		assert!(matches!(
			plan(&m, &request("fps=24&type=video/webm"), &versions),
			Plan::ServeExisting(_)
		));
		// ...but not an unconstrained request, which is bounded by the source's
		// own 30fps — same reasoning as the dimension floor
		assert!(!matches!(
			plan(&m, &request("type=video/webm"), &versions),
			Plan::ServeExisting(_)
		));
		// And never a *higher* rate than it has
		assert!(!matches!(
			plan(&m, &request("fps=10&type=video/webm"), &versions),
			Plan::ServeExisting(_)
		));
	}

	#[test]
	fn explicit_silence_needs_a_silent_artifact() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("type=video/webm&c_v=vp9&c_a=opus"),
			video_artifact("video/webm", 1920, 1080, Some(30.0)),
		);
		assert!(
			!matches!(
				plan(&m, &request("type=video/webm&c_a=none"), &versions),
				Plan::ServeExisting(_)
			),
			"an artifact with audio doesn't answer a request for silence"
		);
		let mut silent = video_artifact("video/webm", 1920, 1080, Some(30.0));
		if let Some(p) = silent.meta.probe.as_mut() {
			p.c_a = None;
			p.has_audio = false;
		}
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("type=video/webm&c_v=vp9&c_a=none"),
			silent,
		);
		assert!(matches!(
			plan(&m, &request("type=video/webm&c_a=none"), &versions),
			Plan::ServeExisting(_)
		));
	}

	#[test]
	fn bitrate_gets_paired_with_a_resolution() {
		// A 4k camera file at 50Mbps: the default's 2M ceiling bites
		let mut m = video_meta("video/mp4", "h264", Some("aac"), 50_000_000);
		if let Some(p) = m.probe.as_mut() {
			p.width = Some(3840);
			p.height = Some(2160);
		}
		match plan(&m, &request("b_v=2M"), &Default::default()) {
			// 2Mbps spread over 4k is mush; 1080p-class at the same bits is sharp
			Plan::Transcode(v) => {
				assert_eq!(v.max, Some(Max::Absolute(Some(2000), Some(2000))), "{v:?}")
			},
			other => panic!("expected transcode, got {other:?}"),
		}
		// An explicit bound always wins (a bound the source already satisfies
		// isn't one — it normalizes away before `build()` ever sees it)
		match plan(&m, &request("b_v=2M&max=1000_2"), &Default::default()) {
			Plan::Transcode(v) => assert_eq!(v.max, Some(Max::Area(1000 * 1000))),
			other => panic!("expected transcode, got {other:?}"),
		}
		// A source already inside the paired size class isn't resized at all
		let m = video_meta("video/mp4", "h264", Some("aac"), 50_000_000);
		match plan(&m, &request("b_v=2M"), &Default::default()) {
			Plan::Transcode(v) => assert!(v.max.is_none(), "{v:?}"),
			other => panic!("expected transcode, got {other:?}"),
		}
		// And a source that passes the ceiling isn't touched at all
		let m = video_meta("video/mp4", "h264", Some("aac"), 1_500_000);
		assert!(plan(&m, &request("b_v=2M"), &Default::default()).is_original());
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
		assert_eq!(format_bitrate(2_000_000), "2M");
		assert_eq!(format_bitrate(1_500_000), "1500k");
		assert_eq!(format_bitrate(128_000), "128k");
		assert_eq!(format_bitrate(999), "999");
	}

	#[test]
	fn codec_families() {
		assert_eq!(codec_family("libx264"), codec_family("h264"));
		assert_eq!(codec_family("libsvtav1"), codec_family("av1"));
		// Keys name families; the executor maps them onto encoders
		assert_eq!(encoder_for("vp9"), "libvpx-vp9");
		assert_eq!(encoder_for("aac"), "aac");
		assert_eq!(encoder_for("h264"), "libx264");
		// These deliberately fall through the family mapping
		assert_eq!(encoder_for("copy"), "copy");
		assert_eq!(codec_family("none"), "none");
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
		// — under the key the planner builds for this source (a webp target
		// is fitted to libwebp's ceiling, MEDIA-6)
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from(&norm(&m, "type=image/webp")),
			raster_artifact("image/webp", 16_383, 16_383),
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
		m.probe = Some(Box::new(Probe::default()));
		assert!(matches!(
			plan(&m, &request("type=image/webp"), &Default::default()),
			Plan::Invalid(_)
		));
		// Constraints that get stripped collapse to the original
		assert!(plan(&m, &request("max=500x"), &Default::default()).is_original());
		assert!(plan(&m, &request("crop=10x10+0+0"), &Default::default()).is_original());
	}

	// --- P5: more source kinds (extractor registry + capability check) ---

	fn kind_meta(mime: &str, kind: SourceKind) -> FileMeta {
		let mut m = FileMeta::default();
		m._type = mime.into();
		m.probe = Some(Box::new(Probe {
			kind,
			..Default::default()
		}));
		m
	}
	fn document_meta(pages: u32) -> FileMeta {
		let mut m = kind_meta("application/pdf", SourceKind::Document);
		m.probe.as_mut().unwrap().pages = Some(pages);
		m
	}

	/// A missing binary is a 400 (and starts working once it's installed), so
	/// which of the two a box gives depends on what's on it.
	fn transcodes_here(plan: Plan, kind: SourceKind, mime: &str) -> Version {
		match (plan, extract::supports(kind, mime)) {
			(Plan::Transcode(v), true) => v,
			(Plan::Invalid(_), false) => Version::default(),
			(other, supported) => {
				panic!("{other:?} with converter available = {supported}")
			},
		}
	}

	/// The same fork, for the text reader: `pdftotext` is its own binary, so a
	/// box can render pages and still have no way to read words.
	fn text_here(plan: Plan) -> Version {
		match (plan, extract::supports_text(SourceKind::Document)) {
			(Plan::Transcode(v), true) => v,
			(Plan::Invalid(_), false) => Version::default(),
			(other, reader) => panic!("{other:?} with a text reader available = {reader}"),
		}
	}

	#[test]
	fn documents_render_pages_as_images() {
		let m = document_meta(10);
		// The target is filled in: nothing else a pdf can become is web-safe
		let v = transcodes_here(
			plan(&m, &request("max=500_2"), &Default::default()),
			SourceKind::Document,
			"application/pdf",
		);
		if !v.is_empty() {
			assert_eq!(v._type.as_deref(), Some("image/webp"));
			assert_eq!(v.max, Some(Max::Area(500 * 500)));
		}
		// A pdf is not a video, and it isn't an svg either
		for bad in ["type=video/mp4", "type=image/svg+xml"] {
			assert!(
				matches!(
					plan(&m, &request(bad), &Default::default()),
					Plan::Invalid(_)
				),
				"{bad} should be impossible"
			);
		}
		// Bare `/kurji/{id}` still serves the pdf itself — browsers render those
		assert!(plan(&m, &Version::default(), &Default::default()).is_original());
	}

	#[test]
	fn a_document_can_be_asked_for_its_words() {
		let m = document_meta(40);
		let v = text_here(plan(&m, &request("type=text/plain"), &Default::default()));
		if !v.is_empty() {
			assert_eq!(v._type.as_deref(), Some(extract::TYPE_TEXT));
		}
		// Words have no page to pick and no pixels for a bound to bound, so
		// neither rides the key: the two requests mean one thing
		let plain = norm(&m, "type=text/plain");
		assert_eq!(norm(&m, "type=text/plain&page=3&max=500_2"), plain);
		// …which also holds before anything has been probed
		let mut legacy = FileMeta::default();
		legacy._type = "application/pdf".into();
		assert_eq!(
			normalize(&legacy, &norm(&legacy, "type=text/plain&max=500_2")).unwrap(),
			norm(&legacy, "type=text/plain")
		);
		// A page render is not an answer to a text request, however big it is
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=1000_2&type=image/webp"),
			raster_artifact("image/webp", 1000, 1000),
		);
		assert!(
			!matches!(
				plan(&m, &request("type=text/plain"), &versions),
				Plan::ServeExisting(_)
			),
			"a picture of a page is not the page's words"
		);
	}

	#[test]
	fn the_first_page_is_not_a_transform() {
		let m = document_meta(10);
		// `page=0` is what a plain render does, so it can't fork the key — which is
		// also what keeps the pre-warmed poster public (the transform gate)
		let v = norm(&m, "type=image/webp&page=0");
		assert_eq!(v.page, None);
		assert!(!v.has_transform());
		assert!(norm(&m, "type=image/webp&page=3").has_transform());
		// Past the end is unsatisfiable, and a deterministic 400
		assert!(matches!(
			plan(&m, &request("type=image/webp&page=10"), &Default::default()),
			Plan::Invalid(_)
		));
		// Unknown page count: nothing to clamp against, the tool will complain
		let unknown = kind_meta("application/pdf", SourceKind::Document);
		assert_eq!(norm(&unknown, "type=image/webp&page=999").page, Some(999));
	}

	#[test]
	fn render_bounds_are_clamped_not_tightened() {
		for m in [
			document_meta(1),
			kind_meta("image/svg+xml", SourceKind::Vector),
		] {
			// No intrinsic resolution, so a big bound is a real render size...
			assert_eq!(
				norm(&m, "type=image/webp&max=4000_2").max,
				Some(Max::Area(4000 * 4000))
			);
			// ...but only up to the top of the ladder: 10 gigapixels is a decode
			// bomb, not a request
			assert_eq!(
				norm(&m, "type=image/webp&max=100000x").max,
				Some(Max::Absolute(Some(4000), None))
			);
			assert_eq!(
				norm(&m, "type=image/webp&max=100000_2").max,
				Some(Max::Area(4000 * 4000))
			);
			// Still idempotent with the clamp in the pipeline
			let once = norm(&m, "type=image/webp&max=100000_2");
			assert_eq!(normalize(&m, &once).unwrap(), once);
		}
		// The same clamp applies before anything has been probed
		let mut legacy = FileMeta::default();
		legacy._type = "application/pdf".into();
		assert_eq!(
			norm(&legacy, "type=image/webp&max=100000_2").max,
			Some(Max::Area(4000 * 4000))
		);
	}

	#[test]
	fn a_render_is_held_to_the_bound_it_asked_for() {
		// A scalable source has no dims, so the floor has to come from the request
		// itself — otherwise a 125px page image would satisfy every larger request
		// forever and the right artifact would never be built
		let m = document_meta(1);
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("max=125_2&type=image/webp"),
			raster_artifact("image/webp", 125, 125),
		);
		assert!(
			!matches!(
				plan(&m, &request("type=image/webp&max=1000_2"), &versions),
				Plan::ServeExisting(_)
			),
			"a thumbnail is no answer to a full-size render"
		);
		// A near-miss still substitutes, same as everywhere else
		versions.insert(
			VersionString::from("max=1000_2&type=image/webp"),
			raster_artifact("image/webp", 800, 1000),
		);
		assert!(matches!(
			plan(&m, &request("type=image/webp&max=1000_2"), &versions),
			Plan::ServeExisting(_)
		));
	}

	#[test]
	fn audio_can_become_a_waveform() {
		let m = audio_meta("audio/mpeg", "mp3", 128_000);
		let v = transcodes_here(
			plan(
				&m,
				&request("type=image/webp&max=500_2"),
				&Default::default(),
			),
			SourceKind::Audio,
			"audio/mpeg",
		);
		if !v.is_empty() {
			// The size survives (a plain audio version has no use for one), the
			// codec constraints don't
			assert_eq!(v.max, Some(Max::Area(500 * 500)));
			assert_eq!(v.c_a, None);
		}
		// A picture of the whole track: no seek, no trim
		let v = norm(&m, "type=image/webp&max=500_2&cut=1-2&ss=5");
		assert_eq!((v.cut, v.ss), (None, None));
		assert!(!v.has_transform(), "so a waveform stays public");
	}

	#[test]
	fn raw_sources_are_rasters_behind_another_reader() {
		let m = kind_meta("image/heif", SourceKind::Raw);
		// Dims are never measured for a raw, so nothing is tightened away — but the
		// artifact is always something a browser can show
		let v = transcodes_here(
			plan(&m, &request("max=2000_2"), &Default::default()),
			SourceKind::Raw,
			"image/heif",
		);
		if !v.is_empty() {
			assert_eq!(v._type.as_deref(), Some("image/webp"));
		}
		// Same constraint gate as a raster: no codecs, no time
		let v = norm(
			&m,
			"type=image/webp&max=500_2&crop=100x100+0+0&fps=24&c_v=h264",
		);
		assert!(v.crop.is_some() && v.fps.is_none() && v.c_v.is_none());
		assert!(plan(&m, &Version::default(), &Default::default()).is_original());
	}

	#[test]
	fn unencodable_targets_are_invalid_not_recorded_errors() {
		// `ImageFormat::from_mime_type` claims avif; the codec isn't built in, and
		// finding that out in a worker would record an error on the version
		let m = raster_meta(1000, 500, "image/png");
		for bad in ["type=image/avif", "type=image/svg+xml"] {
			assert!(
				matches!(
					plan(&m, &request(bad), &Default::default()),
					Plan::Invalid(_)
				),
				"{bad} should be refused up front"
			);
		}
		assert!(matches!(
			plan(&m, &request("type=image/webp"), &Default::default()),
			Plan::Transcode(_)
		));
	}

	#[test]
	fn video_frame_grabs_refuse_unencodable_targets_too() {
		// A frame grabbed out of a video ends in the same image encoder a raster
		// source does, so it refuses on the same list: avif has no encoder on
		// this box, and a worker finding that out would record an error on the
		// version
		let m = video_meta("video/mp4", "h264", Some("aac"), 5_000_000);
		for bad in ["image/avif", "image/svg+xml"] {
			let ask = format!("type={bad}");
			let why = match plan(&m, &request(&ask), &Default::default()) {
				Plan::Invalid(e) => e.to_string(),
				other => panic!("'{ask}' should be refused up front; got {other:?}"),
			};
			assert_eq!(why, format!("Can't produce '{bad}'."));
		}
		// A storyboard sheet is an image artifact too: the tile width is the
		// scale, but the encoder behind it is that same one
		assert!(matches!(
			plan(
				&m,
				&request("type=image/avif&sprite=160"),
				&Default::default()
			),
			Plan::Invalid(_)
		));
		// Every target the box *can* encode keeps building as it did
		for good in ["type=image/webp", "type=image/png&sprite=160"] {
			assert!(
				matches!(
					plan(&m, &request(good), &Default::default()),
					Plan::Transcode(_)
				),
				"{good} builds a frame grab"
			);
		}
	}

	#[test]
	fn sprites_are_their_own_size_and_framing() {
		let m = video_meta("video/mp4", "h264", Some("aac"), 5_000_000);
		// The tile width *is* the scale, and the sheet covers the whole media
		let v = norm(
			&m,
			"type=image/webp&sprite=160&max=500_2&crop=100x100+0+0&ss=5",
		);
		assert_eq!(v.sprite, Some(160));
		assert_eq!((&v.max, &v.crop, &v.ss), (&None, &None, &None));
		// It's a transform, so building one needs an account
		assert!(v.has_transform());
		// A sheet is an image; asking for video output means no sheet
		assert_eq!(norm(&m, "type=video/mp4&sprite=160").sprite, None);
		// Nothing else can substitute for it, and it can't substitute for anything
		let mut versions: HashMap<VersionString, VersionInfo> = Default::default();
		versions.insert(
			VersionString::from("sprite=160&type=image/webp"),
			raster_artifact("image/webp", 1600, 1200),
		);
		assert!(!matches!(
			plan(&m, &request("type=image/webp&sprite=320"), &versions),
			Plan::ServeExisting(_)
		));
		assert!(!matches!(
			plan(&m, &request("type=image/webp&max=1000_2"), &versions),
			Plan::ServeExisting(_)
		));
		assert!(matches!(
			plan(&m, &request("type=image/webp&sprite=160"), &versions),
			Plan::ServeExisting(_)
		));
	}

	#[test]
	fn sprite_intervals_cover_the_media() {
		let tiles = (SPRITE_COLS * SPRITE_COLS) as f32;
		// A 20 minute video and a 2 minute one both end up with ~100 tiles
		for duration in [120., 1200., 3600.] {
			let covered = sprite_interval(Some(duration)) * tiles;
			assert!((covered - duration).abs() < 1., "{duration}s covered");
		}
		// Short clips hit the sampling ceiling instead of asking for 100 frames of
		// a 3 second video
		assert_eq!(sprite_interval(Some(3.)), 0.1);
		// No duration, no division by zero
		assert_eq!(sprite_interval(None), 1.0);
		assert_eq!(sprite_interval(Some(0.)), 1.0);
	}

	// --- P6: serving endgame ---

	#[test]
	fn long_builds_are_predicted_from_the_source_not_the_request() {
		let long = |mut meta: FileMeta, secs: f32| {
			meta.probe.as_mut().unwrap().duration = Some(secs);
			meta
		};
		let v = |s: &str| VersionString::from(s).to_version().unwrap();

		// A picture is a picture, however large the bound
		assert!(
			build_eta(
				&raster_meta(6000, 4000, "image/jpeg"),
				&v("type=image/webp")
			) <= LONG_BUILD_SECS
		);

		let clip = long(
			video_meta("video/mp4", "prores", Some("pcm_s16le"), 50_000_000),
			20.,
		);
		let feature = long(
			video_meta("video/mp4", "prores", Some("pcm_s16le"), 50_000_000),
			2. * 3600.,
		);
		let encode = v("type=video/mp4&c_v=h264&c_a=aac");
		// A short clip is worth waiting for inline; a feature film is not
		assert!(build_eta(&clip, &encode) <= LONG_BUILD_SECS);
		assert!(build_eta(&feature, &encode) > LONG_BUILD_SECS);

		// A poster is one keyframe seek, whatever the length — which is exactly why
		// the pre-warmed poster never answers 202
		assert!(
			build_eta(&feature, &v("type=image/webp&max=1000_2&ss=1")) <= LONG_BUILD_SECS
		);
		// ...but a storyboard sheet of the same file decodes all of it
		assert!(build_eta(&feature, &v("type=image/webp&sprite=160")) > LONG_BUILD_SECS);

		// Audio is cheap enough to wait for at track length, but an audiobook is
		// still hours of samples
		let track = long(audio_meta("audio/flac", "flac", 1_000_000), 10. * 60.);
		let audiobook = long(audio_meta("audio/flac", "flac", 1_000_000), 6. * 3600.);
		assert!(build_eta(&track, &v("c_a=aac&b_a=256k")) <= LONG_BUILD_SECS);
		assert!(build_eta(&audiobook, &v("c_a=aac&b_a=256k")) > LONG_BUILD_SECS);

		// Nothing is ever built for an unknown kind, so nothing is ever predicted
		let mut unknown = FileMeta::default();
		unknown._type = "application/zip".into();
		assert_eq!(build_eta(&unknown, &v("max=500_2")), 0.);
	}
}
