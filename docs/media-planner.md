# Media conversion planner

How `media` should decide what to serve and what to build: a constraint-based
planner replacing per-field ad-hoc normalization, plus retuned defaults,
performance tuning, and a path to supporting many more source file types.

Status: **phases 1–2 implemented** (probe, planner, executor rewrite,
retuned defaults). Transforms, the extractor registry, and X-Accel are not
yet.

## Background

Today (`slepau/media/src/`):

- A request carries a `Version` (`db/version.rs`): constraints `type`, `max`,
  `c_v`, `c_a`, `b_v`, `b_a`. `deny_unknown_fields` keeps the grammar tight.
- `version_mapping()` (`db/task/convert.rs`) normalizes a request against the
  source's `FileMeta`: drops `type` when equal to the source, strips codec
  fields for images, strips `max` for video→video. If the result is empty,
  `version_path()` (`db/def.rs`) serves the original file directly.
- Otherwise a conversion `Task` is queued; `do_convert()` runs the `image`
  crate (raster) or shells out to `ffmpeg` (video), writing to
  `CACHE_FOLDER/<hash(id:version)>`. The versions map doubles as the artifact
  index; `cache_sweep` and `media_delete` key off it.

Weaknesses this design fixes:

- `FileMeta` has no dimensions/codecs/duration, so no-op requests
  (`max=4000x` on a 1000px image) trigger full decode + lossy re-encode —
  strictly worse output for strictly more CPU.
- `resize_max` with `Max::Absolute` **upscales** when both bounds are
  proportionally larger than the source.
- Matching video codecs are never detected: the default `c_v=libsvtav1` version
  re-encodes even already-AV1 uploads (minutes of ffmpeg).
- Container-only changes (mov→mp4 with same codecs) transcode instead of
  remuxing.
- Crash mid-ffmpeg leaves a corrupt cache file that `version_path` serves as
  `Ready` (it only checks `exists()`).
- Unknown types (pdf, svg, raw, audio, …) can't be previewed at all.

## The reframe: requests are constraints, files are artifacts

A `Version` is not a command ("make a 500px webp") but a **set of constraints
on acceptable output**. Every file on disk — the original *and* each cached
version — is an **artifact** that may satisfy them. Constraints split into
two kinds:

| Kind | Fields | Semantics |
|---|---|---|
| Quality constraints | `type`, `max`, `c_v`, `c_a`, `b_v`, `b_a` | Bounds on the artifact: equality (`type`, codecs) or upper bounds (`max`, bitrates). Satisfiable by "lesser" artifacts. |
| Content transforms | `crop`, `cut`, `ss`, `page` (new) | Change the *identity* of the content. Must match exactly — a non-cropped artifact never satisfies a crop request. |

Resolution rule:

> Find the cheapest artifact with a matching transform chain that satisfies
> the quality constraints. If none exists, build the tightest version that does.

Cost order: original (free) → existing version (free) → hard link (≈free,
one-time) → remux (seconds) → transcode (minutes).

## Pillar 1 — Probe: give the DB eyes

Extend `FileMeta` (`db/meta.rs`) with an optional probe block, captured once:

```rust
pub struct Probe {
    width: u32, height: u32,      // display space (EXIF orientation applied)
    duration: Option<f32>,        // video/audio
    c_v: Option<String>, c_a: Option<String>,
    b_v: Option<u64>, b_a: Option<u64>,
    has_audio: bool,
    kind: SourceKind,             // see "File types" below
}
```

- **Display-space dims**: EXIF orientation is resolved once at probe time;
  every downstream comparison (max-tightening, crop clamping) is
  orientation-free.
- Acquisition: eager at upload (raster = header read; video = one
  `ffprobe -print_format json`, ~50ms), a low-priority background sweep at
  boot for legacy media, and re-probed inside `do_convert` so conversion
  decisions are always authoritative.
- Persisted via `#[serde(default)]`: old DB JSON loads fine; missing probe →
  conservative plans (today's behavior), self-healing over time.
- Version artifacts are probed too (at record time), turning
  `media.versions` into a searchable artifact index.

## Pillar 2 — The planner: one pure function, all the intelligence

New module `db/plan.rs`, no IO, fully unit-testable:

```rust
pub enum Plan {
    ServeOriginal,                 // original satisfies all constraints
    Serve(VersionString),          // an existing artifact satisfies them
    Remux(Version),                // only the container differs → ffmpeg -c copy
    Transcode(Version),            // tightened, effective version to build
    Link,                          // executor-side: transcode proved a no-op
    Invalid(DbError),              // unsatisfiable (crop outside bounds, ...)
}

pub fn plan(
    meta: &FileMeta,
    request: &Version,
    versions: &HashMap<VersionString, VersionInfo>,
) -> Plan
```

### Stage A — normalize (tighten the request against reality)

1. Drop equality constraints that match the source (`type=image/png` on a
   PNG, `c_v=libx264` on an h264 video).
2. Tighten upper bounds to the source: `max=4000x` on a 1000px image →
   `max=1000x` → no-op → **dropped**; `b_v=4M` on a 2M source → dropped
   (re-encoding up can't add quality).
3. Stream-aware drops: no audio stream → strip `c_a`/`b_a` (so `c_a=mp3` and
   `c_a=aac` on a silent video collapse to the same key).
4. Clamp transforms to validity: crop rect ∩ source dims, cut ∩
   [0, duration], page < page_count; empty intersection → `Invalid` (immediate
   400 instead of a cached ffmpeg failure — an upgrade over today's `error`
   field replay).
5. Chain-aware: `max` tightens against *cropped* dims when a crop is present.
6. Kind-aware: for `Vector` sources, `max` is **not** tightened away (an SVG
   has no intrinsic resolution; `max=4000x` is a real render request).

### Stage B — satisfy (search the artifact index)

```rust
fn satisfies(art: &Artifact, c: &Constraints) -> bool {
    art.transform == c.transform                  // crop/cut/ss/page match exactly
        && c._type.map_or(true, |t| art.meta._type == t)
        && c.max.map_or(true, |m| fits(art.probe.dims(), m))
        && c.b_v.map_or(true, |b| art.probe.b_v <= b)
        && c.c_v.map_or(true, |c| art.probe.c_v == c)
}
```

Check the original first, then existing versions, then fall to
`Remux`/`Transcode`.

### Properties to pin in tests

- **Idempotent**: planning on its own output changes nothing.
- **Canonical**: `max=4000x`, `max=8000x`, `max=1000x` on a 1000px source
  normalize to the same key — infinite request space collapses onto a finite
  cache (normalization runs before the `VersionString` key is computed).
- **Never-worse**: never upscales, never lossy-re-encodes when the original
  qualifies, never outputs a higher bitrate than the source had.
- **Total**: every request maps to exactly one plan; `Invalid` is explicit.

## Pillar 3 — The executor: plans, not parameter soup

`do_convert` re-plans with a fresh probe, then executes the plan:

- **Remux**: `ffmpeg -y -i in -c copy -f webm out` — container swap in
  seconds, lossless.
- **Link**: plan said transcode but fresh probe says no-op →
  `fs::hard_link(original, out)` (hard link, not symlink: same volume, zero
  disk, immune to deletion order in `media_delete`; record `meta.size = 0` so
  the user quota — which sums original + versions — doesn't double-count).
  Fall back to symlink/copy if cross-fs.
- **Transcode**: one ffmpeg pass, everything in a single filter graph:
  ```
  ffmpeg -y -ss {cut.start} -to {cut.end} -i in \
    -vf "crop=W:H:X:Y,scale=…:force_original_aspect_ratio=decrease:force_divisible_by=2,fps=…" \
    -c:v … -b:v … -c:a … -f mp4 out.part && mv out.part out
  ```
  `-ss` before `-i` + re-encode = frame-accurate *and* fast (keyframe seek +
  decode forward). Thumbnails (`type=image/*&ss=5`) become one pass too — no
  more "ffmpeg grabs a frame, image crate re-opens and resizes it".
- **Source selection**: when downscaling rasters, decode dominates runtime.
  If an existing version has dims ≥ target but ≪ original pixels, transcode
  *from the version* (~10× less decode on 50MP originals; generation loss is
  invisible at thumbnail sizes). Heuristic: smallest artifact with
  `dims ≥ target && pixels ≤ original/4`, else original.
- **Atomic outputs**: write `out.part` then rename — fixes the corrupt-file-
  served-as-Ready hole.
- Raster op order: EXIF orientation → crop → resize → encode.

## New controls

Each is an optional `Version` field + a normalize rule + an executor arm
(~10 lines each). The frontend needs zero changes: `query_from_uri`/
`make_query` (`web/apps/media/store.js`) are generic `&`/`=` passthroughs and
`Details.svelte` already has a free-form query box.

| Param | Example | Raster | Video |
|---|---|---|---|
| `crop` | `crop=800x600+100+50` | `crop_imm` (after orientation, before resize) | `-vf crop=800:600:100:50` |
| `cut` | `cut=10.5-30` (seconds) | — | `-ss`/`-to` before `-i` |
| `ss` | `ss=5` | — | thumbnail frame at t=5s (posters!) |
| `max` | `max=1280x720` | (exists) | `-vf scale=…` — **new for video→video** (currently stripped); on a 720p source with matching codecs it collapses to `ServeOriginal` |
| `fps` | `fps=24` | — | `-r 24` |
| `c_a=none` | — | — | `-an` (silent versions) |
| `page` | `page=2` | — | documents (see below) |

## Defaults, retuned for the planner

Strategy: **pick defaults that match what people actually upload**, so the
common case collapses to `ServeOriginal`/`Remux` and only unusual uploads
cost CPU.

| Criteria | Now | Proposed | Why |
|---|---|---|---|
| `image` | `type=image/webp&max=500_2` | `type=image/webp&max=1600_2` | 500_2 is thumbnail-size, sized for the gallery — but `All.svelte` passes its query explicitly. Bare `/media/{id}` links are for viewing: want ~1600px. Small/webp uploads collapse to original. |
| `video` | `c_v=libsvtav1&c_a=mp3` | `type=video/mp4&c_v=libx264&c_a=aac&b_v=2M&b_a=128k` | Phones upload h264/aac mp4 → common case is a no-op. iPhone MOV → remux. ProRes/VP9 → real transcode with a bitrate ceiling. SVT-AV1 stays available on request; as a default it's the priciest encode for the least hw-decode support. (aac, not mp3, in mp4 containers.) |
| `audio` (new) | — | `c_a=aac&b_a=128k` | mp3/aac uploads collapse; flac/ogg get web-safe versions. |

The `b_v=2M` ceiling tightens *away* on a 1.5Mbps phone video (never-worse)
but applies to a 50Mbps camera file — one default that is simultaneously a
passthrough and a compressor, decided per-file by data.

### Pre-warm: mirror defaults into `initial_versions`

Today `initial_versions` is empty, so the first viewer of a fresh upload eats
the full original while the default builds at priority 0. Normalization makes
collapsed defaults free (no task is even queued), so eager building is cheap
insurance:

```json
"initial_versions": {
  "image": ["type=image/webp&max=1600_2"],
  "video": ["type=image/webp&max=1000_2&ss=1", "type=video/mp4&c_v=libx264&c_a=aac&b_v=2M&b_a=128k"],
  "application/pdf": ["type=image/webp&max=1000_2&page=0"]
}
```

The video poster (`ss=1` — frame 0 is often black) is a one-frame grab:
trivial CPU, instant first paint in the gallery.

## Performance tuning

1. **Concurrency weights.** `conversion_service` runs up to `num_cpus`
   blocking tasks, but each ffmpeg already threads itself → oversubscription.
   Weight tasks: raster = 1, video/audio = `cpus/4` (min 1 slot); cap ffmpeg
   `-threads` to `cpus / video_slots`.
2. **Encoder presets in the executor** (not new `Version` fields):
   `x264 → veryfast`, `svtav1 → preset 8` for background tasks.
3. **OS-level niceness**: spawn ffmpeg via `nice -n 10` so rebuild storms
   never starve the web server on small machines.
4. **Streaming buffer**: `ReaderStream::new` reads 8KB chunks — syscall churn
   on large range requests. `ReaderStream::with_capacity(file, 64*1024)`.
5. **Optional endgame — X-Accel-Redirect**: after `media_get` resolves the
   path (and does auth *before* responding), return
   `X-Accel-Redirect: /internal/…` and let nginx `sendfile()` the bytes:
   zero-copy serving, native ranges (deleting the hand-rolled range code in
   `ends.rs`), Rust tasks stop babysitting long downloads. Needs `internal`
   locations in the nginx configs — separate phase.

## File types: extractor registry + capability check

The planner doesn't change — the executor grows an **extractor registry** and
the planner a **capability check** ("is this constraint meaningful for this
kind? can this kind produce that target?" — else strip it / `Invalid`).

`SourceKind` is classified at probe time and stored on `Probe`:

| Kind | Tools | Probe | Produces | Kind-specific rules |
|---|---|---|---|---|
| `Raster` (png/jpg/webp/gif/tiff/bmp/qoi/avif…) | `image` crate | header dims | any raster type, max, crop | current behavior |
| `Vector` (svg) | `resvg`/`rsvg-convert` | nominal dims | raster at any size | `max` never tightened away; `type=image/svg+xml` collapses |
| `Video` | ffmpeg | ffprobe json | video, audio extract, frames | current + new controls |
| `Audio` | ffmpeg | ffprobe json | audio transcodes; `type=image/*` → **waveform** via `showwavespic` | audio posters for the gallery, almost free |
| `Document` (pdf) | `pdftoppm`/`mutool draw` | page count + dims | page images (`page=N`), DPI matched to `max` | **no viewing default** — bare query serves the original, browsers render PDFs natively; only the *poster* is pre-warmed |
| `Raw`/`Heic` (dng/cr2/nef, heic) | `libraw`/`dcraw`, `libheif` | dims | raster | iPhone photos, camera files first-class |
| `Unknown` | — | size/hash | nothing | original always served; version requests → `Invalid` |

Consequences:

1. **MIME sniffing has limits** (SVG and some RAWs detect as
   `text/plain`/`image/tiff`). Kind detection is a fallback chain owned by
   the registry: infer magic bytes → content sniff (`<?xml`/`<svg`) →
   probe-tool attempt.
2. **Graceful degradation**: at startup, probe which binaries exist and set
   capability flags. Missing tool → `Invalid("converter unavailable")` at
   request time, not a poisoned version entry. Install more tools, get more
   kinds, zero code changes.
3. **Security/resource limits**: rendering untrusted PDFs means running
   poppler/ghostscript on hostile input — wrap every extractor in a hard
   timeout (~30s) and use tool sandbox flags where they exist.
4. **Uniformity**: a PDF page render, an audio waveform, and a video frame
   grab are all the same plan — `Transcode` with `type=image/webp` —
   differing only in which extractor the executor dispatches on. New file
   types add rows to the registry, not branches to the logic.

## Build order

1. **Probe + `SourceKind`** — `FileMeta.probe`, upload-time probing, boot
   sweep, `VersionInfo` probing. Foundation, no behavior change. ✅
2. **Planner + executor rewrite** — `db/plan.rs` with property tests, wired
   into `version_path` (replacing `version_mapping`) and `do_convert`
   (re-plan + execute). Lands original-serving, never-upscale, no-op
   collapse, remux, link, atomic `.part` writes — plus the retuned defaults
   and `initial_versions` mirroring. ✅
   Caveat: `default_version`/`initial_versions` are persisted in `DBData`,
   so existing deployments keep their saved values — the new defaults only
   apply to fresh DBs (or by editing the savefile).
3. **Concurrency weights + presets + streaming buffer** — small, independent.
4. **Transforms** — `crop`, `cut`, `ss`, video `max`, `fps`, `an`. Each
   independent.
5. **Extractor registry** — Document (pdf page images) and Audio (waveform)
   first, then Vector and Raw/Heic. Each independent.
6. **Optional** — X-Accel-Redirect offload; `type=auto` content negotiation
   via `Accept:`; size-bucket quantization of `max` (helps busy multi-user
   servers, unnecessary at current scale); probe serialized to the frontend
   (srcset clamping, dims/duration in `Details.svelte`).

## Gotchas

- **EXIF orientation**: probe stores display-space dims; when the planner
  serves the original for an oversized request the browser applies EXIF
  itself (default for `<img>`), while converted versions bake it in —
  visually consistent, just never apply it twice in the executor.
- **Bitrate parsing**: requests say `2M`, ffprobe says `2000000` — parse
  `k`/`M` suffixes when comparing.
- **Cache headers**: responses are cached a year, but version URLs are
  content-hashed (`filename_out`) and any new param changes the hash — no
  stale-cache risk.
- **Probe-less legacy media**: request-time plans are conservative;
  convert-time re-planning heals them (may leave one redundant link +
  version entry behind — harmless).
- **Hard links** require `MEDIA_FOLDER` and `CACHE_FOLDER` on one volume
  (true in dev and prod layouts); fall back to symlink/copy otherwise.
- **`Invalid` plans are not cached** as version entries — they return 400
  immediately. (Behavior change from today, where failures are recorded and
  replayed.)
