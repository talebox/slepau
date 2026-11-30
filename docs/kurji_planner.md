# kurji — the media conversion planner

How `kurji` decides what to serve and what to build: a constraint-based
planner replacing per-field ad-hoc normalization — transforms
(crop/cut/ss/fps/page/sprite), a quantized request space, abuse and resource
bounds, retuned defaults, an extractor registry that turns pdfs, svgs, raws
and audio into previewable images, and a serving edge that offloads bytes to
nginx, negotiates formats and tells slow builds to come back later.

Status:

- **Built: phases 1–6** — probe, planner, executor, atomic writes, retuned
  defaults, pre-warm; bounded tools, weighted concurrency, decode limits, boot
  self-healing, honest cache headers; transforms, quantization, cap +
  eviction, family-canonical codec keys; the extractor registry; X-Accel
  offload, `type=auto`, `202 + Retry-After`, scrub previews, cover art.
- Deferred on purpose: decode-source selection (§Deliberate non-goals).
  **Owed:** one progressive JPEG XL artifact to replace the *stage's* rungs
  (§Owed — the stage's one codestream, 2026-10-26) — kept for later, and worth
  doing only if the derive/blob count ever starts to hurt.
- **Swept 2026-09-07.** The phase-by-phase story is git history; later dated
  notes that changed behaviour (pre-warm demand-driven 2026-09-08, the poster
  rungs 2026-09-22 and 2026-09-25) live in the sections they changed.

## Design principles

1. **Requests are constraints, files are artifacts** — a `Version` is a set of
   constraints on acceptable output; the original and every cached version are
   artifacts that may satisfy them.
2. **Normalize before keying** — the request is tightened against the probe
   *before* the key is computed, so equivalent requests converge on one
   artifact.
3. **One pure decision point** — `plan()` sees metadata only, does no IO, and
   is exhaustively unit-testable; the executor obeys plans, it doesn't decide.
4. **Cheapest artifact wins** — original (free) → existing artifact (free) →
   hard link (≈free, once) → remux (seconds) → transcode (minutes).
5. **Self-healing** — plans made with missing/stale probes are re-made with a
   fresh probe at execution time; legacy media converge.
6. **Bounded by construction** — the reachable artifact space per media is
   finite (quantization), gated (transforms) or allowlisted (containers), and
   every external tool runs under limits: a public endpoint must not be an
   unmetered compute API.
7. **Data-driven defaults** — chosen so what people actually upload collapses
   to `ServeOriginal`/`Remux`; only unusual uploads cost CPU.
8. **Pre-warm the common, JIT the rest, cache every build** — our JIT output
   is a durable artifact, not a session, which is why hardware acceleration is
   an optimization here, not a requirement.

## The constraint model

The class of a constraint determines its satisfaction rule:

| Class | Fields | Satisfaction rule |
|---|---|---|
| Format equality | `type`, `c_v`, `c_a` | Must match, codecs compared by *family* (`libx264` ≡ `h264`); `c_a=none` means "no audio stream" — satisfied by silence. |
| Upper bounds | `max`, `b_v`, `b_a`, `fps` | Must be ≤ the bound; smaller artifacts qualify, down to a floor. |
| Content transforms | `crop`, `cut`, `ss`, `page`, `sprite` | Change the *identity* of the content — must match **exactly**; an uncropped artifact never satisfies a crop request, whatever its quality. |

`fps` is a **bound**, not a transform: a 24fps artifact satisfies `fps=30`.

> Find the cheapest artifact whose transform chain matches exactly and whose quality satisfies the bounds. If none exists, build the tightest version that does.

**`max` is a size class, not an exact size.** Bounds are quantized to a ladder (below), so the served artifact may be up to one ladder step larger than literally asked — never larger than the source. Browsers downscale perfectly, and the whole size request space collapses onto ~6 artifacts per media.

## Pillar 1 — Probe: give the DB eyes

`FileMeta.probe: Option<Box<Probe>>` (`db/probe.rs`), captured once:

```rust
pub struct Probe {
    width: Option<u32>, height: Option<u32>, // display space (EXIF applied)
    duration: Option<f32>,                   // seconds, from ffprobe format
    c_v: Option<String>, c_a: Option<String>,// ffprobe codec names ("h264")
    b_v: Option<u64>, b_a: Option<u64>,      // bits/second, per stream
    fps: Option<f32>,   // parsed from avg_frame_rate "30000/1001"
    pages: Option<u32>, // documents, from pdfinfo
    has_audio: bool,
    kind: SourceKind,   // Raster | Raw | Vector | Video | Audio | Document | Unknown
}
```

`avg_frame_rate` is a rational and `"0/0"` means *no rate*, not zero: `parse_rate` returns `None` for a zero numerator or denominator, so a cover-art stream can't donate a bogus frame rate.

- **Display-space dims**: EXIF orientation (5–8 swaps w/h) is resolved once at
  probe time, so every downstream comparison — max-tightening, crop clamping,
  floor math — is orientation-free forever.
- **Acquisition**: eager at upload (`media_post` spawns the probe
  off-runtime), a paced sweep at boot for legacy media (100ms between files),
  a fresh re-probe inside `do_convert`, and every *built artifact* is probed
  in `finish()` — which is what turns `media.versions` into a searchable
  artifact index.
- **Kind detection**: mime → content sniff (`<svg`) → tool attempt. A "raster"
  whose dimensions can't even be measured is recorded `Raw` for an external
  decoder, which is how a DNG, NEF or ARW wearing a tiff header gets found
  (`infer` sees the same tiff magic in all three). `Raw` covers heic/avif too
  and carries **no dimensions** — there is no cheap way to measure one and
  nothing downstream needs it (see the substitution floor).
- **Documents** record only `pages` (via `pdfinfo`): a page has no intrinsic
  pixel size, so dimensions would invite tightening a render bound against a
  number in points.
- **Failed probes are recorded as an empty `Probe`** so boots don't retry
  forever; empty means `kind: Unknown`, which normalizes every constraint
  away, so boot *forgets* a probe whose recorded kind contradicts the mime
  (`heal()` in `db/def.rs`) and the sweep re-probes it — a transient ffprobe
  failure must not permanently downgrade a video. "Contradicts" is
  `SourceKind::agrees_with`: sniffed kinds the mime *can't* know about survive
  — svg served as `text/plain`, `Raw` for an `image/*` mime. The same visit
  heals the record's own `_type` where the bytes' magic disagrees with it
  (`docs/kurji.md`, the type rule): the door answers that word, so a wrong one
  is a wrong `Content-Type`. The records no visit will ever reach — fully
  probed, nothing owed — are a one-shot boot pass's instead
  (`probe::retag_sweep`, `audio/mpeg` only, once per corpus generation).
- Persisted with `#[serde(default)]`: old savefiles load, missing probe →
  conservative legacy path, heals at first conversion.
- **`phash`**: a 64-bit dHash of the display-space raster, keyed off the
  content hash like everything else here (`Probe` lives on `FileMeta`,
  per-`b3`), gated by a `phash_read` flag the shape of
  `date_read`/`tags_read`, carried to lanli as `FactsRow.phash`
  (`docs/lanli.md`). A raw or heic's picture lives behind a converter the
  probe pass never shells out to, so that half comes from
  `probe::learn_phash_from_render` — the first *rendered* display raster, in
  the conversion path, a no-op once a record has one.

## Pillar 2 — The planner

`db/plan.rs`, pure, no IO:

```rust
pub enum Plan {
    ServeOriginal,             // original satisfies everything
    ServeExisting(VersionString), // a built artifact satisfies
    Remux(Version),            // container-only diff → ffmpeg -c copy
    Transcode(Version),        // fully-specified version to build
    Invalid(DbError),          // unsatisfiable — immediate 400, never cached
}

pub fn plan(meta, request, versions) -> Plan   // normalize → search → build
```

`normalize` returns `Result<Version, DbError>`: transform clamping is the one step that can find a request unsatisfiable (a crop outside the frame, a cut past the end), and `plan` turns that into `Invalid`. There is no `Link` variant — linking is an *executor* discovery: a fresh probe at build time may show the transcode is a no-op, and the executor hard-links instead.

### Stage A — normalize

An ordered pipeline; order matters and is part of the contract:

1. **Canonicalize.** Codec requests collapse to the *family* name describing
   the output (`libx264`, `x264` → `h264`) — constraints describe artifacts,
   not tools, and naming families frees the executor to pick encoders (the
   hardware-acceleration enabler); old encoder-named keys keep satisfying
   requests via family comparison, so migration is lazy. `c_v/c_a=copy` →
   dropped ("whatever the source has" is always satisfied — exception: kept
   alongside `cut`, see copy-cut). Bitrates reparsed to one canonical SI
   string (`2000k` ≡ `2M`; `1_500_000` → `1500k`, not `1.5M`, since
   `format_bitrate` prefers the exact integer form). Runs *before* the probe
   check, so probe-less legacy media get canonical keys too, and `page=0`
   drops out here as well — it's what a plain render does anyway, which is
   what keeps the pre-warmed pdf poster public.
2. **Type equality** — `type` equal to the source's mime → dropped (and with
   it `strict`: nothing is left to qualify it). The stand-in reads the
   *ask's* own `strict`/`type` (`plan::standin`), so a strict same-type
   request still can't be answered by a sibling-format rung.
3. **Kind gate** — strip fields meaningless for the source kind (table below),
   so junk constraints can't fork the key space.
4. **Transforms**, clamped to reality: `crop` intersected with the source rect
   (video crops floored to even w/h, yuv420 requires it; full-frame → dropped;
   empty → `Invalid`); `cut` clamped to `[0, duration]` (full-range → dropped;
   `start ≥ duration` or `start ≥ end` → `Invalid`); `ss=50%` → absolute ms
   via duration, clamped to `duration − 100ms` (probe-less media keep the `%`
   form and heal at convert time — a known canonicality leak, see Gotchas);
   `page ≥ pages` → `Invalid` (an unknown page count means no clamp — the tool
   complains instead).
5. **Quantize** — snap bounds up to ladders (next section), *before*
   tightening so tightening's output is final; also on the probe-less path,
   since quantization needs no measurements.
6. **Tighten against the (cropped) source** — drop what reality already
   satisfies: `max` ≥ source dims (against the *cropped* dims when `crop` is
   present — the crop is the new reality); `b_v`/`b_a` ≥ source bitrate
   (re-encoding upward can't add quality, only cost); `fps` ≥ source fps;
   `c_v`/`c_a` whose family equals the source's; and for a silent source
   `c_a`/`b_a`/`c_a=none` (silent sources converge with explicit-silence
   requests). **Scalable** sources (vector, document) have no dims to tighten
   against — `max` *is* the render size — so it's clamped **down** to the top
   of the dimension ladder (4000). That clamp is a resource bound, not a
   canonicalization, so it applies on the probe-less path too: `max=100000x`
   on an svg is a ten-gigapixel decode bomb, not a request.

Empty result → `ServeOriginal`. That single rule serves originals for oversized requests, matching codecs and no-op bounds — none are special cases.

Per-kind gate (step 3):

| Source kind | Keeps | Strips |
|---|---|---|
| Raster, Raw | `type(image/*)`, `max`, `crop` | codecs, bitrates, `cut`, `ss`, `fps`, `page`, `sprite` |
| Vector | `type`, `max` (**never tightened** — no intrinsic resolution; `max=4000x` on an SVG is a real render size) | codecs, bitrates, all transforms |
| Video → video | `type`, `max`, codecs, bitrates, `crop`, `cut`, `fps`, `c_a=none` | `ss`, `page`, `sprite` |
| Video → image (thumbnail) | `type`, `max`, `crop`, `ss` | codecs, bitrates, `cut`, `fps`, `page` |
| Video → image with `sprite` | `type`, `sprite` | everything else — the tile width *is* the scale, and the sheet always covers the whole media |
| Audio → audio | `type`, `c_a`, `b_a`, `cut` | video fields, `max`, `crop`, `ss`, `fps`, `page`, `sprite` |
| Audio → image (waveform) | `type`, `max` | everything else — a waveform pictures the *whole* track, so no seek and no trim |
| Document | `type`, `max`, `page` — and for `type=text/plain`, `type` alone: `page`/`max` are meaningless for a whole-document read | codecs, bitrates, `cut`, `ss`, `fps`, `crop`, `sprite` |
| Unknown | `type` only | everything else |

`crop` is stripped for documents on purpose: crop coordinates would mean different things at different render sizes, and the render size is a *bound*. `type` survives the Unknown row so `build()` can say *why* a request is impossible (`"Can't convert from unknown type 'application/zip'."`) instead of silently serving the original for `type=image/webp`; constraints that *do* get stripped collapse to `ServeOriginal`.

The probe-less legacy path applies the same table keyed on mime alone and skips clamping; convert-time re-planning fixes any resulting mistake (at worst one redundant link + version entry, reaped on delete).

### Quantization: what makes the cache actually finite

Normalization alone does **not** collapse the request space — it only merges *no-op-equivalent* requests. `max=1x`…`max=1599x` are 1599 distinct, real keys; `b_v` is caller-spelled, and an unreadable one is a 400 rather than a key; `type` is the per-kind container allowlist below; and `media_get` is public and queues work. Without quantization the "finite cache" claimed by this design is false, and anonymous traffic can mint unbounded CPU and disk.

Ladders (round **up**; step 5 of normalize):

- **Dimensions** (each `Absolute` axis, and the side of `Area(n²)`): `{125,
  250, 500, 1000, 2000, 4000}` — below 125 → 125 (overshoot on tiny thumbs is
  cheap); above 4000 left as-is, since tightening almost always drops it
  against the source and >4k artifacts are rare.
- **Bitrates**: `{64k, 96k, 128k, 192k, 256k, 384k, 512k, 768k, 1M, 1500k, 2M,
  3M, 4M, 6M, 8M, 12M, 16M}` — an unparseable bitrate is **refused** as a 400
  rather than passed through, which minted a fresh key per spelling and
  silently *unbounded* the request instead of failing visibly.
- **fps**: `{5, 10, 15, 24, 30, 60}`.

Why these anchors: the frontend's real queries are `125_2` (the dense tile's
counted cell — `web/common/utils/media.js`'s `poster_q_box` scales
`poster_q`'s rung to the box's own 34–46px), `500_2` (the gallery grid, every
kind's poster rung — `poster_q`) and `1000_2` (the video stage's poster, and
the one picture that *is* a message — `web/apps/tavla/lib/media.js`'s
`band_url`). The
ladder must contain them exactly: they are the highest-volume requests in the
system and the gallery multiplies its choice by N items per page, so a ladder
anchored elsewhere (400/800/1600) would silently bump every gallery thumbnail
to `800_2`, 2.6× the bytes on the hottest path. Doubling steps keep the ladder
at 6 values; overshoot is bounded at one step (≤4× pixels) and only ever *up
in quality*, never above the source. Round up, never down: `max` is a display
hint, and browsers downscale invisibly.

The poster path names its rungs as `IMAGE_LADDER` — a *subset*
(`125/500/1000/2000/4000`, no `250`): the first four are policy pre-warms, the
`250` is the attic thumb door's own and the `4000` is the stage's zoom rung,
both built on demand behind a `202`. `4000` is what `Details.svelte`'s `sizes`
climbs to once a box is magnified past the `2000` candidate's pixels — without
it a zoomed view painted the rung fit chose, upscaled (2026-10-26).
Callers that want the rung *under* their number ask before the planner sees a
key: the attic's thumb door (`attic::thumb_version`, `?max=`) and the dense
grid's counted tiles (`poster_q_box`/`poster_rung`, the thumb door's
`thumb_max` shape over the pre-warmed rungs). Their surfaces are 40px rows,
34–46px cells and 170–270px rows, where up is the wrong bias — `max=128` would
build `250_2`, 4× the pixels the cell paints — so both snap their ask down
with `plan::rung_at_most`, never above the door's own default (`500_2`, the
browse flow's own look).

Quantizing before tightening keeps normalize idempotent: ladder values map to
themselves, and tightening either keeps a ladder value or drops it. Transforms
**cannot be quantized** — `crop=800x600+10+20` and `+11+20` are legitimately
different content — so their key space stays unbounded and is policy-gated
instead (§Bounded resources). `sprite` is a transform for the same reason, but
its *sampling interval* is derived from the duration rather than requested, so
every `sprite=160` request for one media lands on one artifact: quantization
by construction.

### Stage B — search the artifact index

1. **Exact key hit** — `versions[key]`: done, or replay its recorded error.
2. **Satisfying artifact** (`find_satisfying`) — the *largest* artifact (by
   pixels) with transforms equal **exactly**, compared as one tuple
   (`Version::transform()`) rather than field-by-field, so adding a transform
   field without wiring its comparison is a compile-visible change instead of
   a silent cache-poisoning bug; type equal (unconstrained = the source's
   type); dims within `max`, bitrates within bounds, codec families equal;
   plus:
   - **fps** ≤ the bound (the request's cap, or the *source's* rate when
     unconstrained) and **strictly more than half** of it — ladder steps are
     ~1.5–2× apart, so that admits exactly one step of slack (a 15fps artifact
     answers `fps=24`, but not an unconstrained request on a 30fps source);
   - **substitution floor**: artifact pixels ≥ ½ of the bound's pixels. An
     unconstrained `max` means the bound is the source's own pixel count, so a
     thumbnail can't answer a full-size request; when the source has no pixel
     count — a scalable render, or a raw whose dims were never measured — the
     floor comes from the **request's own** `max`, or a 125px page image would
     satisfy every larger request forever.
3. Neither → **build** (`Remux` when only the container differs and the codec
   pair is legal in the target container; else `Transcode`, with container and
   codec defaults filled in so the key is fully specified).

Why ½: `max` is an upper bound, so a 21px avatar *technically* satisfies an
800px request — the floor keeps "satisfies" aligned with "acceptable to look
at". Adjacent ladder steps differ by exactly 4× pixels, so a ¼ floor would let
a `1000_2` artifact answer a `2000_2` request: a permanent, visible
half-resolution substitution that stops the right artifact from ever being
built. At ½, cross-step substitution is impossible and the floor only admits
*near-miss* artifacts — a legacy `1600_2` default (2.56MP) serving the new
`2000_2` default (4MP bound → 2MP floor), so migrations don't
stampede-rebuild.

`build()` starts with the **capability check**: no converter for this kind on
this box → `Invalid`, never a recorded error, so installing the binary makes
the request work at the next restart. It also refuses targets it cannot encode:
a raster off `extract::raster_format`'s list (`type=image/avif` —
`ImageFormat::from_mime_type` claims it, the codec isn't compiled in;
`type=image/svg+xml` — nothing rasterizes *to* a vector), and a container off
its kind's **allowlist** — video `video/mp4`/`video/webm` (the planning table's
remux pairs), audio `audio/mpeg`/`audio/mp4`/`audio/ogg`/`audio/flac`/
`audio/wav` (the tree's extension table) — an unlisted container is a
deterministic 400 about the URL. It fills `type=image/webp` in for kinds whose
only possible artifact is an image (document, vector, raw, audio waveform);
finding any of that out inside a worker would record an error instead of
answering 400.

"Only the container differs" also requires **no `max`, no `fps` and no transform** — those change actual frames, which a stream copy cannot do — and for the same reason a `c_v=copy` request carrying `max`/`fps`/`crop` is `Invalid`.

`build()` also **pairs bitrate with resolution**: a video transcode carrying a
`b_v` ceiling but no `max` gets the matching size class (`≤1M → 1000`, `≤6M →
2000`, `≤16M → 4000`, square `Absolute` bounds — the pairing a rendition
ladder encodes), because 2Mbps spread over 4k is visible starvation. It lives
in `build()`, not normalize, deliberately: it applies only when a transcode is
*already* happening (a 4k source whose bitrate passes the ceiling still
collapses to `ServeOriginal` untouched), an explicit `max` always wins, and a
`max` the source already satisfies is not a constraint at all.

### Error lifecycle

- **Planner `Invalid` is never cached** — it's a deterministic function of
  metadata. Immediate 400 with the reason as the body, via a local mapping in
  `media_get`: `DbError::Custom` is 500 everywhere else in the workspace, and
  a "no converter for this file" 500 tells browsers, proxies and monitoring
  the service is broken.
- **Executor failures are recorded** on the version entry and replayed on
  request (protects against retry-hammering a crashing conversion).
- **Recorded errors are cleared at boot** — a disk-full or OOM yesterday must
  not poison a version forever; the cost is one retry per broken file per
  boot. Implemented by *dropping* the failed entry rather than nulling its
  error: a failed entry has no file, so "no artifact, no entry" keeps the
  index honest and the request re-plans from scratch.
- **Deleted mid-build**: `DB::del` purges the record's queued conversions and
  answers their waiters (`media_get` says `410 Gone`); a build already running
  finishes into nothing, and the task loop removes the artifact it made
  instead of leaving it for the next boot's `cache_sweep`.

### Properties pinned by tests

- **Idempotent**: `normalize(normalize(x)) == normalize(x)` — including
  quantization and transforms, and on the probe-less path.
- **Canonical & finite**: equivalent requests produce one key; the whole
  quality-constraint space per media is enumerable (ladder × ladder × codec
  families × types).
- **Never-worse**: no upscaling, no lossy re-encode when the original
  qualifies, no bitrate above source, no fps above source.
- **Transform-exact**: artifacts differing in any transform field never
  substitute for each other (one test per field — `crop`, `cut`, `ss`, `page`,
  `sprite` — plus the tuple test).
- **Convertible-or-honest**: every kind either has an opener on this box or
  answers `Invalid`; tests that depend on a tool assert against
  `extract::supports`, so the suite is green without poppler and meaningful
  with it. Real extractions (pdf page, svg render, waveform, sprite sheet) run
  end to end where the tools exist.
- **Total**: every request maps to exactly one plan.
- **Round-trip**: every field survives `Version → VersionString → Version`
  unchanged, so a key always describes its artifact exactly.
- **Derived artifacts are outside this vocabulary**: a key of the form
  `@<kind>:<of>` (`db/version.rs::derived`) names an artifact built from
  another artifact of the same record — a record's f16 row, a transcript, a
  listen's excerpt — so it inherits the base's constraint instead of carrying
  one of its own, and it deliberately never parses as a `Version`:
  `find_satisfying` skips it and no request can name one.

## Pillar 3 — The executor

`do_convert` re-probes, writes the probe back if the DB lacked it, re-plans against fresh metadata, then executes:

- **ServeOriginal / ServeExisting** → `link_or_copy`: hard link (same volume:
  zero bytes, immune to deletion-order problems), copy as cross-fs fallback.
  Linked versions record `meta.size = 0` so quota (original + versions)
  doesn't double-count. If a `ServeExisting` source vanished, re-plan against
  an **empty** version index — which re-enters `build()` by construction, so
  executor and planner produce byte-identical fully-specified versions;
  anything else and the artifact's key would lie about its contents.
- **Remux** → `ffmpeg -y -nostdin -i in -c copy -f <muxer> [-movflags
  +faststart] out.part`. `c_a=none` adds `-an`, and remux legality must then
  ignore the source's *audio* codec entirely (vp9+aac → webm with `c_a=none`
  is legal; requiring aac-in-webm for a stream being deleted would force a
  pointless transcode).
- **Transcode** → one ffmpeg pass, one filter graph:

  ```
  ffmpeg -y -nostdin  [-ss {ss|cut.start}]  -i in  -threads {weight}
    [-vf "fps={fps},crop={w}:{h}:{x}:{y},scale={tw}:{th}"]
    [-t {cut.end - cut.start}]  [-an | -c:a {c_a} -b:a {b_a}]
    [-c:v {c_v} -preset …] [-b:v {b_v}]  -f {muxer}
    [-movflags +faststart]  out.part
  && rename out.part → out
  ```

  - `-ss` **before** `-i` + re-encode = keyframe-seek then decode forward:
    fast *and* frame-accurate. Use `-t` (duration), never `-to` — input
    seeking rebases timestamps and `-to` silently becomes wrong.
  - Filter order `fps → crop → scale`: drop frames before doing per-frame
    work, for identical output and strictly less CPU.
  - **Scale dims are computed in Rust** (`target_dims` + `even`), not with
    ffmpeg's `force_original_aspect_ratio`: the planner must predict an
    artifact's exact dims to reason about reuse (`artifact_satisfies`), so the
    dimension math lives in exactly one place both sides share. With `crop`,
    scale from the cropped dims.
  - Thumbnails (`type=image/*` from video) are the same single pass: `-ss …
    -frames:v 1 -vf … -f image2` — no "ffmpeg grabs a frame, image crate
    re-opens and resizes" double decode (a probe-less shrink survives for
    legacy media).
  - Raster order: EXIF orientation bake → crop → resize → encode. Probe dims
    are display-space, so this order means no other code thinks about
    orientation, ever; that pass (`raster_pass`) is the last stage of
    **every** image build — see §Extractors.
  - **Storyboard sheet** (`sprite=160`): `fps=1/N,scale={tile}:-1,tile=10x10`
    with `-frames:v 1`, `N` from `plan::sprite_interval` so planner and
    executor agree on what the key describes. It returns *instead of* the
    ordinary graph (the gate has stripped everything that would compose), and
    it costs a full encode's slots: the output is one image, but producing it
    decodes the whole video.
  - ffmpeg's default stream selection (best video + best audio) is intentional
    — it drops data streams (`tmcd`, GoPro `gpmd`) that would abort mp4 muxing
    under `-map 0`.
  - Fast presets (`veryfast` / svt-av1 `8`): background conversions optimize
    server responsiveness, not archival compression. The preset is chosen from
    the *encoder* name, after family → encoder mapping.
- **Atomicity**: everything writes `name.part`, then renames. A crash never
  leaves a servable-looking corpse; boot reaps `.part` leftovers; ffmpeg
  failures delete their partial before recording the error.
- **mp4 outputs get `-movflags +faststart`** so the moov atom moves to the
  front and playback starts before the download finishes (without it browsers
  range-probe the file tail and non-range clients fetch everything). One
  rewrite pass per remux/transcode — seconds, once, cached forever, and the
  cheap 90% of what HLS chunking would buy (see non-goals).
- **Encoder selection is an executor decision**: version keys name codec
  *families* (`c_v=h264`) and `extract::video_encoder` answers which encoder
  builds one — `plan::encoder_for` (`h264` → `libx264`; `copy` and unknown
  names pass through) unless the box proves it can do better. Same artifact
  contract, several× the throughput; hardware encoders trade quality-per-bit
  for speed, the right trade for capped-bitrate viewing copies and the wrong
  one for archival (originals are never re-encoded anyway).
  - **Probed by doing**: one real 1-frame encode with the exact flags a
    conversion would use, memoized per family — `ffmpeg -encoders` only proves
    the *build* has the code, not that the box has the silicon, the driver or
    the permissions on `/dev/dri`.
  - Candidates in order: `{family}_vaapi` for each `/dev/dri/renderD*`, then
    `{family}_nvenc`. VAAPI needs `-vaapi_device` opened *before* the input
    and `format=nv12,hwupload` appended to the filter graph; NVENC takes
    software frames directly. **QSV is deliberately absent**: on Linux, Intel
    hardware is reachable through VAAPI, and a third code path buys nothing.
  - `MEDIA_HW_ENCODE=0` keeps everything on the CPU.

### Extractors

`db/extract.rs` answers "who opens this?" and the executor answers "how do I drive it?" — that split is the whole registry:

| Opener | Kinds | Driven as |
|---|---|---|
| `Image(format)` | Raster, in-process | decode → `raster_pass` |
| `Tool("pdftoppm"\|"mutool")` | Document | `-png -singlefile -f N -l N [-scale-to S]` |
| `Tool("pdftotext")` | Document, for `type=text/plain` | `-enc UTF-8 <in> <out.part>` — the whole document's words, one form feed between pages; `x-doc-pages` rides the answer so a reader can say "pages 1–8 of 40" (`docs/tavla.md`) |
| `Tool("rsvg-convert"\|"resvg")` | Vector | `-w S` (width alone keeps the aspect) |
| `Tool("heif-convert")` | Raw (heic/avif) | decode at native size |
| `Tool("dcraw_emu")` | Raw (camera) | `-w -q 0 -T -Z out.tiff` — `-Z` or libraw writes next to the *original* |
| `Tool("magick")` | fallback for all of the above, and for rasters the in-process decoder can't read (psd, jxr…) | `magick in out` |
| `Ffmpeg` | Video, Audio | frames, sheets, waveforms |
| `None` | Unknown, or the binary isn't installed | `Invalid` at plan time |

Every one writes an **intermediate** (`<out>.part.png`, or `.tiff` for dcraw)
that then goes through the *same* `raster_pass` as an ordinary image — crop,
resize to `max`, encode to the requested type. One extra decode+encode versus
a bespoke pipeline per kind buys exactly one place where size, crop and format
are decided, where the alternative is five implementations of `max` that
drift. The intermediate is always deleted, and its name can't be mistaken for
a final artifact (those are bare hashes), so a crash mid-extraction leaves
something `cache_sweep` reaps.

- **Capabilities are probed once**, at boot (`extract::probe_capabilities()`
  forces the scan so `plan()` only ever reads memory). It's a `PATH` scan, not
  a `--version` spawn per candidate (`dcraw_emu` prints its usage and exits
  non-zero), and a missing binary → `Invalid("No converter for
  'application/pdf' on this server.")` at request time, never a recorded
  error: install a tool, restart, gain a kind, zero code.
- **Sizing a render** is `-scale-to`/`-w` from `render_side(max)`: the larger
  axis of an absolute bound, or `√area`. Overshooting is safe because the
  raster pass fits exactly afterwards and never upscales; undershooting would
  not be. **DPI never appears**: poppler's `-scale-to` fits the page in a
  pixel box directly, the same semantics as `max`.
- Audio waveforms are ffmpeg's `showwavespic=s={w}x{h}`, sized 5:2 from the
  bound (`waveform_size`; the gallery's widest tile,
  `web/common/utils/media.js`'s `AR_MAX`) — the shape of the thing being drawn
  — then held to the bound by the raster pass like everything else.
- **Storyboard sprites**: a scrub-preview grid, one webp tiling a frame every
  N seconds with `N` from the duration (`plan::sprite_interval`, ~100 tiles
  per media, never sampling faster than 10/s), so every request converges on
  one canonical sprite key per media.

## Transforms

Grammar (all optional `Version` fields; serde `deny_unknown_fields` keeps the grammar closed). Every field serializes to and parses from a *string*, because both paths into a `Version` — query strings and version keys — are string-valued:

| Param | Example | Class | Internal repr |
|---|---|---|---|
| `crop` | `crop=800x600+10+20` (WxH+X+Y) | transform | `Crop{w,h,x,y}: u32` |
| `cut` | `cut=1.5-30`, `cut=-30`, `cut=10-` (seconds) | transform | `Cut{start: u64, end: Option<u64>}`, ms (floats would forfeit `Eq`/`Hash`, which `Version` derives); `end: None` is "to the end" |
| `ss` | `ss=5`, `ss=50%` | transform | `Ss::Ms(u64) \| Ss::Percent(u8)` |
| `fps` | `fps=24` | **bound** | `u32` |
| `c_a=none` | silence | format equality | literal string, no new field |
| `page` | `page=2` (zero-based) | transform | `u32`; `page=0` normalizes away, `page ≥ pages` is `Invalid` |
| `sprite` | `sprite=160` (tile width) | transform | `u32`; 10×10 scrub-preview grid, interval derived from duration |
| `strict` | `strict=1` | flag on `type` | `bool`; exactly the `type` asked for: a strict ask takes a stand-in only of that type, and the original only when it *is* that type — the librarian's jpeg ask |

One value is *not* a constraint: **`type=auto`** is resolved from the request's `Accept` in `media_get` and never reaches a `Version`, because a key that means "whatever that client wanted" isn't a key.

Almost no frontend work: `store.js` query helpers are generic
`encodeURIComponent` passthroughs (`+` and `%` in values survive) and
`Details.svelte` exposes a free-form query box; a bare `+` in a query string
decodes to a space, so `Crop` accepts spaces as offset separators. The one
exception is a poster URL, which has to match the pre-warmed key — a poster
the frontend doesn't ask for is a poster nobody sees, and a mismatched key
means two frame grabs per video. Every media key the frontend spells out is a
pre-warmed one or a ladder value, in `Media.svelte`, `UserImg.svelte`, a
chat's band (`apps/tavla/lib/media.js`) and both copies of the chunk markdown
embeds; the gallery's ask is per kind, in one
pure place (`web/common/utils/media.js`'s `poster_q`) — the plain rung, or the
video's `500_2&ss=1` — and the video's policy pre-warms that rung back.

`Version::transform()` is the single comparison point and *destructures* `Version` to build its tuple, so adding a field is a compile error until it has been classified as a transform or a bound; `is_empty()` does the same.

- **`crop` re-tightens `max`**: after clamping the crop, `max` is tightened
  against the *cropped* dims — a `max=2000x` on an 800px crop is a no-op and
  must not fork the key.
- **Video `max` is kept, not stripped**: on a 720p source with matching codecs
  `max=1280x720` collapses to `ServeOriginal`, on a 4k source it's a real `-vf
  scale`. Old cached video keys stay valid; new requests produce new keys once
  — lazy, no migration step.
- **Copy-cut** (`cut=…&c_v=copy`): `-ss/-t -c copy`, near-free trimming
  snapped to keyframes (a 3s copy-cut of the smoke-test clip yields 3.1s — the
  whole caveat in one number). Plain `cut` stays a frame-accurate transcode,
  and the cheap variant must be *asked for*, because "fast but 4 seconds
  early" is only acceptable when it's not a surprise; `build()` propagates it
  to the audio side (`c_a=copy`). Wart to accept: `c_v=copy` survives in the
  key when `cut` is present, and such artifacts are reused only by exact key
  match — `find_satisfying` refuses them, because family comparison can't
  reason about `copy`.
- **Poster default becomes `ss=1`** — frame 0 of real-world video is routinely
  black. `ss=0` normalizes away, and `ss` is clamped to `duration − 100ms`
  because seeking onto the very last frame is a coin flip.
- **`page=0` and `ss=0` behave the same way**, for the same reason: the pdf
  poster is the first page, a *transform-free* key, so an anonymous viewer
  isn't gated out of the thing we pre-warmed for them.

## Bounded resources

The serving endpoint is public (`media_get` does no ownership check — media URLs are shareable by design) and it queues compute, which is an unmetered public API for CPU and disk unless bounded deliberately:

| Surface | Bound |
|---|---|
| Quality request space | Finite by quantization → **public may trigger builds**, bounded per media by the ladders; the common ones are pre-warmed anyway. |
| Transform request space | Unbounded by nature → **creating** a transform-bearing version needs an authenticated non-`public` user (403 on the `Queue` branch of `media_get`); **serving** an already-built one stays public, since the owner built it by previewing it. Exempt: versions the media's *own* policy wants (`DB::wants` → `protected_keys`) — the `ss=1` poster is a transform we requested, and 403-ing a viewer who arrived before the pre-warm finished is worse than making them wait. |
| Versions per media | `plan::VERSIONS_CAP` = 64, enforced in `DB::record_version`, the single place a finished conversion lands. Past the cap, evict the entry with the lowest `count` (tie: largest bytes), never a default key or the just-inserted one; its cache file goes back to the task loop to delete off the runtime. Protected keys resolve *through the planner*, because a stored default (`c_v=h264&…`) and the fully-specified key it builds aren't the same string. The same call runs `DB::evict_cache_to_budget` — a cache-dir-wide byte budget (`MEDIA_CACHE_MAX_BYTES`, `0` = off) evicting least-recently-hit versions across every record, debounced by `EVICT_DEBOUNCE_SECS`. |
| `VersionInfo.count` | Bumped in `resolve_key`, the one path every artifact hit passes through, under the *media's own* write lock (the DB-level lock stays read-only). Eviction needs real usage data more than elegance. |
| Image decode | `image::Limits` on every decode (1 GiB alloc, 32k per side; `convert::load_limited`) + a source ceiling (`plan::MAX_SOURCE_PIXELS` = 250MP → `Invalid` at *plan* time, not deep in a worker). The ceiling is checked where the plan would *build*, after the artifact search, so serving the original or an already-built version costs no decode. A 60000×60000 PNG bomb was a process-OOM for every route in the binary. |
| WebP dimension | libwebp aborts past 16383 px a side (`plan::WEBP_MAX_DIMENSION`) — a legal panorama used to take the conversion thread down, every boot, to the same end. `normalize` fits every `image/webp` target inside it (the fitted `max` is the key, idempotent like every other step); `save_webp_lossy` downscales as a backstop for a source the planner couldn't measure. |
| Blob orphans | A blob in the fanout no record holds (`by_hash`) is an orphan — a crash between a land and its add. `def::orphan_sweep` runs with the boot sweeps, before the conversion service: counted at once, collected past `MEDIA_HISTORY_WINDOW_SECS` (GC's grace ≥ the history window), nothing removed from an empty index, counts on a `media_orphans` vreji row. `ingest::have` answers from the index, so an orphan is asked for again and gets its record back on the next run. |
| Decode concurrency | A still's slot price is its source pixels: ⌈pixels / 16 MP⌉ (`task::SLOT_PIXELS`), at least 1, at most `cpus` — so `cpus` slots bound the aggregate decode peak at ~cpus × 128 MB (8 bytes a pixel for the RGBA decode plus the webp encoder's copy; 2 GB on a 16-core box). A 12 MP photo costs one slot, a 48 MP one three, the 250 MP ceiling every slot on a 16-core box; unprobed stills cost one until the probe sweep sizes them. Video/audio keep their `cpus / 4` share. |
| External tools | `db/tool.rs`: every spawn gets `nice -n 10` (a rebuild storm must not starve the web server), stdin `/dev/null` + ffmpeg `-nostdin`, stdout/stderr captured (64 KiB prefix each, the rest drained and discarded, so a corrupt source's per-frame error output can't buy unbounded RAM), and a **wall-clock kill**: `60s + 6×duration` capped at 1h for transcodes, `60s + duration` for remuxes (a faststart rewrite of a multi-GB file still moves real bytes), 60s for thumbnails, 15s for ffprobe. |
| Recorded errors | Cleared at boot (see error lifecycle) — bounded single retry, no permanent poison. |
| Failed probes | Re-probed at boot when the recorded kind contradicts the mime (a transient ffprobe failure must not permanently downgrade a video to "serve raw"). |
| Render size | Scalable sources clamp `max` **down** to the ladder's top (4000), with or without a probe: `max=100000_2` on a 2 KB svg would be a ten-gigapixel render, and the `image::Limits` on the *intermediate* would only catch it after poppler or rsvg had allocated it. |
| Extraction | Every extractor is a `db/tool.rs` spawn: nice, no stdin, captured stderr, 60s for one page/frame/render, `60s + 6×duration` for the ones that decode a whole media (waveform, storyboard sheet). Missing binary → `Invalid` at plan time, so an absent tool costs zero spawns. |
| Held connections | A cold build predicted past `plan::LONG_BUILD_SECS` (30) is queued and answered `202 Accepted` + `Retry-After`; the route's own timeout is 600s and the concurrency limit is 100, so a rebuild storm used to hold every slot waiting on ffmpeg. |
| Download tasks | With `MEDIA_XACCEL`, a resolved file is handed to nginx's `sendfile()`, so a slow client on a 2 GB video costs an nginx connection instead of a Rust task streaming 64 KiB at a time. |

Quota note: hard-linked versions record `size = 0` (correct — a hard link is not new bytes) while a cross-volume *copy* records its real size, so version *count*, not size, is the meaningful per-media abuse metric on a single volume.

## Defaults, retuned

| Criteria | Value | Reasoning |
|---|---|---|
| `image` | `type=image/webp&max=2000_2` | Bare `/kurji/{id}` is a *viewing* link (the gallery passes its own query): 2000 is the ladder value at full-screen viewing, and small/webp uploads collapse to original. A legacy 1600_2 quantizes to 2000 anyway — store the canonical. |
| `video` | `type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k` | Matches what phones upload: h264/aac-mp4 collapses to original, iPhone MOV remuxes, ProRes/VP9 transcodes under a ceiling. The `b_v=2M` ceiling tightens away on a 1.5Mbps phone clip but bites a 50Mbps camera file — one default that is both passthrough and compressor, decided per-file; bitrate–resolution pairing completes it. SVT-AV1 stays available on request, but as a *default* it's the priciest encode for the worst hw-decode support. |
| `audio` | `c_a=aac&b_a=256k` | The fallback for an audio container no browser decodes (midi, amr, ape, …): a web-safe aac/mp4 version. 256k not 128k: re-encoding a 256k m4a down is quality loss + CPU for marginal bytes — audio is small. The longest-match lookup below picks a container's own line over this one. |
| `audio/mpeg`, `audio/wav`(+`x-wav`), `audio/flac`(+`x-flac`), `audio/ogg`, `audio/opus`, `audio/m4a`, `audio/mp4` | `""` (serve original) | Browsers decode these containers as-is, so the original **is** the viewing answer — the mp3 line's own precedent, one line per container. An mp3 (no lossy→lossy aac for zero gain), and a wav/flac/ogg a browser plays as itself instead of an aac transcode of itself. Both spellings of the sniffed ones are named because a criteria matches the string the record carries: `infer` gives `audio/x-wav`, `attic::mime_of_name` the canonical `audio/wav`. Depends on the longest-match lookup below to beat the `audio` fallback. |
| `application/pdf` | *(none)* | Browsers render pdfs natively, so bare `/kurji/{id}` serving the original **is** the right viewing experience; only the gallery poster is built (pre-warm below). |

**Lookup**: `default_version` picks the **longest matching criteria** (`TaskCriteria::specificity`) — with both the family `audio` and a container's own line present, a `HashMap` + `find_map` winner would be nondeterministic. `initial_versions` needs no such fix: it unions every matching entry rather than choosing one.

**Policy is code, not data.** `default_version`/`initial_versions` used to
live in the spine's config table, which froze the initializing binary's
defaults into every box forever — with no endpoint or UI to change them that
wasn't configuration but drift: the frontend's `IMAGE_LADDER` ships in the
same binary, and the savefile copy was the one thing that could (and did)
disagree. They're `lazy_static`s in `db/mod.rs` now and the spine drops stale
rows at the next load. A retune converges existing libraries on their next
page (`socket::prewarm_page` queues only what's missing, background, once per
record), and old artifacts stay valid: the ½-floor serves legacy `1600_2`
artifacts for new `2000_2` bounds instead of stampede-rebuilding. Residual,
named: `allow_public_post` and the public-claim grants `public_sources` still
ride the `Data` blob with the records (`docs/persistence.md`, law 4); the
spine's config table is where the setting goes when kurji gets the same pass.

**The pre-warm note.** `initial_versions` mirrors the defaults so a viewer never eats the full original; its key set is what "pre-warmed" means.

- An image gets the four poster rungs — `125_2`, `500_2`, `1000_2`, `2000_2`.
  `500_2` is every picture's tile (the key `poster_q` asks), `125_2` a counted
  cell's own box, `1000_2` the middle rung a DPR-2 grid cell actually picks
  (without it the browser's only honest choice ≥ its need was the 2000²
  artifact, 4× the pixels, for every cell on every phone) and `2000_2` the
  stage's key, also the bare URL's default.
- A video gets `500_2&ss=1` (the gallery's own rung for a video — a tile is
  not a stage, and `ss=1` keeps it from being a plain, routinely-black frame
  0), `125_2&ss=1` (a counted cell's), `1000_2&ss=1` (the stage's poster) and
  the video default. The plain `500_2` is deliberately absent: nothing asks
  for it.
- `audio` gets the waveform the gallery asks every media for
  (`type=image/webp&max=500_2`), and **its own default** — read through
  `default_version_of` (`DEFAULT_VERSION`'s longest-criteria rule) rather than
  restated here, so the two can't drift: a container a browser decodes says
  `""` (the original, nothing to build) and queues only the waveform, while
  one no browser decodes says the aac/mp4 version, built at the door so a first
  listen is never cold. `application/pdf` has no viewing default of its own and
  still appears in the gallery, which asks **every** media for
  `type=image/webp&max=500_2` — so that exact key is pre-warmed: a pdf's
  first page. Matching the gallery's key rather than inventing a poster size
  is the entire reason those uploads become first-class gallery items with
  **zero frontend change** (a pdf and an mp3 used to render as a broken
  `<img>` with a retry button). Neither has a *thumb* — `attic::thumb_version`
  answers `None` for both, so the thumb door's own `125` is deliberately
  absent from their entries.
- The poster rungs are exactly the four in `IMAGE_LADDER`
  (`web/common/utils/media.js`); the `250` between them is the attic thumb
  door's on-demand rung, deliberately never pre-warmed, and no poster ask
  names it. heic and camera raws need no entry of their own — their mime
  starts with `image`, so the image entry already covers them.
- Normalization makes pre-warm free when the upload already qualifies — no
  task is even queued.

**Pre-warm is demand-driven.** A birth, a boot, a promotion and the whole-home
ingest mint **zero** conversions on their own. `socket::prewarm_page` is the
door: the gallery's paged view calls it with the ids of the page it just
answered, a mount's fault-in is the same signal from another surface, and
`media_post` queues a dropped record's own policy rungs as the file lands (the
same pass, background priority, only what is missing) so a fresh drop's tile
paints from a pre-warmed rung. The **facts door** is a caller too: `GET
/facts/mine` is the room's snapshot (`docs/room.md` §2), one row per cell the
field draws, and a row the counter doesn't hold is the thumb door's own client
— so the page queues the small rung for the ids it is about to render
(`attic::prewarm_thumbs`, the door's key, the pre-warm's lane). It is the
*page's* pre-warm, never a sweep: a page of a hundred rows queues a hundred
rungs, and one whose rungs are all built takes no write lock at all. There is
no `tick_all` — a boot clears recorded failures and heals bad probes, and the
next page's own pre-warm re-queues what is genuinely missing.

## Performance

- **Weighted concurrency**: `task_weight` prices a raster/thumbnail at 1, a
  video/audio encode at `max(1, cpus/4)` and a sprite sheet as a video encode
  whatever its output type; the service spawns the first unstarted task whose
  weight fits the free budget (anything goes when nothing runs, so a heavy
  task can't starve forever on a small machine) and passes the weight to
  ffmpeg as `-threads {weight}` — a task's thread budget *is* its slot count.
- **Streaming buffer**: `ReaderStream::with_capacity(file, 64 KiB)` in both
  `media_get` paths (full + range); the 8KB default is syscall churn on
  video-range workloads.
- **Honest cache headers**: `public, max-age=31536000, immutable` only for
  resolved final artifacts, `no-cache` when we're standing in for one, read
  off `resolve_default_read`'s answer (a `Serve` is final; a `StandIn` or a
  `NeedsBuild` is not). A stand-in that is a lesser rung (`plan::standin`)
  carries **`x-upgrade-eta`** with the predicted seconds and is never
  offloaded to nginx (the redirect would drop the header); the client HEADs
  the URL and upgrades in place.
- **Fewer artifacts per media, for free**: the frontend's `srcset` candidates
  and the chunk markdown embeds name exactly the pre-warmed keys and ladder
  values, so a note with a picture in it no longer queues three off-ladder
  image builds and a spare vp9 encode.

### A cold derive's four seconds

*(measured 2026-09-22)* FEEL-2 named the felt cost — a freshly dropped
record's picture takes 3.5–4 s between arriving and the poster key having
anything to serve — and the pictures wave closed the *ask* half without asking
where the seconds go. They are the **codec**, and the multiplier is the dev
profile: `[profile.dev]` carries no `opt-level` for the decode chain, so every
pixel loop a derive runs is compiled unoptimized (`Cargo.toml` states the
headline beside the override: a 12 MP photo's first rung **4.6 s**, 2.9 s of
it inside the JPEG decoder, and the upload's own probe decode **5.6 s**).

The instrument is this crate's own test plumbing: two `#[ignore]`d harnesses beside the code they measure — `profile_a_cold_derive` (the drop door's own steps, then each pre-warm rung through `transcode`) and `profile_a_fresh_drop` (a photo landed the way `media_post` does, then the tile's key asked at the real door against a live `conversion_service`) — run with `--ignored
--nocapture`. They fall back to a deterministic drawn JPEG (`test_env::profile_photo`, 12 MP), so the shape reproduces anywhere; the numbers below come from real one-photo files.

One 4032×3024 phone JPEG (1.3 MB), before and after the dev-profile change:

| where | before | after |
|---|---|---|
| the 500² rung's decode | 2.95 s | **35 ms** |
| its resample to 500² | 1.46 s | 1.06 s |
| its lossy-WebP encode | 0.14 s | **17 ms** |
| **the whole 500² rung** | **4.58 s** | **1.14 s** |
| the door's answer to `?type=image/webp&max=500_2` | **4.39 s** | **1.61 s** |
| the drop's probe (hash + the phash's decode) | 4.84 s | 1.27 s |

A 6000×4000 / 20.9 MB one: the rung 10.81 s → 2.75 s, the probe 12.59 s → 3.04 s. And none of it is the *inherent* cost of a 20 MB photo: with the **whole dev profile** at `opt-level = 1` (measured with `CARGO_PROFILE_DEV_OPT_LEVEL=1`), the 12 MP rung is **0.11 s** (decode 46 ms, resample 18 ms, encode 24 ms), the door answers in 0.26 s and the probe is 0.42 s.

**What changed.** The decode chain carries the dev-profile override `smuni` already has (`Cargo.toml`): `image`, `image-webp`, `zune-jpeg`, `zune-core`, `png`, `fast_image_resize` — and `libwebp-sys`, the C encoder, whose `cc` build reads the *profile's* opt-level and so was compiled `-O0`. No key, rung, `normalize`/`gate`, fan-out order, priority merge or door wait moved.

**What it does not reach, measured.** The 1.06 s resample and the 1.23 s phash
are not the dependencies' code: `fast_image_resize`'s resampling and `image`'s
`to_luma8`/`imageops::resize` are generic over the pixel type, so their
kernels are **monomorphized into kurji itself** — still `opt-level = 0` by
design, the crate people step through. The remaining lever is a dev-profile
decision, not a planner one; named for the owner, not taken. Still open: a
drop decodes its source once per rung, where the probe's decode is thrown
away.

## Serving endgame

The edges: who pushes the bytes, which format the client gets, and what a cold build says while it runs.

- **X-Accel-Redirect** ✅. `media_get` still does all the deciding — resolve,
  plan, authorize, wait on a build — then names the file in an
  `X-Accel-Redirect` header and returns an empty body; nginx `sendfile()`s it
  with native range handling. Off unless `MEDIA_XACCEL` names the internal
  location prefix (`/_media/`), because naming a location nginx doesn't
  declare turns every download into a 404 that nothing in the binary can
  detect — opt-in on both sides.
  - **Two internal locations**, `original/` and `cache/`
    (`sites/media.internal`, rendered by `scripts/nginx.nu` from
    `config/routes.toml` with the aliases already pointed at the right folders
    — in dev at the lane's own home, `<home>/kurji` and `<home>/cache/kurji`,
    elsewhere at `nginx render <flavor> --media-dir <path> --media-cache-dir
    <path>`): originals and artifacts are two
    folders, and putting them on two volumes is the supported storage tiering, so one alias could never cover both.
  - **`/_media/` is spelled in two places and checked in neither**: the renderer hardcodes the prefix, the service takes whatever `MEDIA_XACCEL` says, and pointing the knob elsewhere 404s every download with nothing in either log. What holds it today is that no shipped config sets it (`config/kurji/dev.toml` carries the value commented out, spelled `/_media/`) and
    `slepau/talebox/tests/it/config_audit.rs`'s `the_shipped_configs_only_offload_under_media` fails if one ever does with a different value; the real fix is the renderer reading the prefix from where the service reads it (`docs/kurji.md`, open questions).
  - **The content type stays ours to decide.** Artifacts are bare hashes and
    originals bare proquints — no extensions — so nginx would type every file
    `application/octet-stream`; it keeps an upstream `Content-Type` and
    `Cache-Control` across the redirect (and replaces our `Content-Length: 0`
    with the file's own), so both are still ours, and the row's own type beats
    a sniff of the first bytes.
  - The hand-rolled range code **stays** as the un-offloaded path: it serves
    `type=auto`, and everything at all on a box without the nginx side.
- **`type=auto`** ✅ — the output format is the client's to choose, resolved in
  `media_get` *before* anything is keyed on it, so the planner and the cache
  only ever see a real mime type. `extract::negotiate_raster` honours `q`
  values and most-specific-range-wins (`image/webp;q=0, image/*` means "any
  image but webp") and offers **only what we can encode** (`OFFERED`, asserted
  against `raster_format`): browsers put `image/avif` first, and offering it
  would turn a negotiation into a 400. Ties go to our own order (webp → jpeg →
  png), and a client that accepts none of them gets jpeg rather than a 406 — a
  406 for an `<img>` is a broken image with extra steps. Answers carry
  **`Vary: Accept`** (the one URL whose content isn't addressed by its own
  query), and therefore `type=auto` is **never offloaded to nginx**: nginx
  drops `Vary` across an internal redirect.
- **Long-build UX** ✅ — `plan::build_eta` predicts a cold build's cost from
  the probe (`STILL_SECS` for anything that decodes one still, `×0.5` of the
  duration for a video encode, `×0.1` for a whole-media sample, `×0.01` for
  audio); past `LONG_BUILD_SECS` (30) the `Queue` branch queues the task and
  answers **`202 Accepted` + `Retry-After` + `Cache-Control: no-store`**
  instead of holding the connection toward the route's 600s timeout. It
  decides one bit, so being wrong by 2× changes nothing — being *shaped* wrong
  (pricing a 2-hour transcode like a thumbnail) would; a remux isn't
  distinguished from a transcode, since it still rewrites every byte for
  faststart. The frontend can't read a status code off an `<img>`, so on
  `error` it **HEADs the same URL** (`retry_after`/`upgrade_eta` in
  `web/common/utils/network.ts`) and retries on a 202, bounded. A poster of a
  two-hour film is still inline — one keyframe seek — which is why pre-warmed
  keys never see this path.
- **Probe → frontend** ✅ — the probe was already on the wire (`meta.probe`);
  the UI finally reads it (`web/common/utils/media.js`, dependency-free and
  unit-tested). **Kind-aware rendering**: `<video>` with its poster, `<audio>`
  with the waveform above it and the family's own player
  (`@comps/Player.svelte`) as its transport, `<object>` for a pdf (browsers
  render those natively — which is why the service has no viewing default for
  one), `<img>`
  otherwise; a *request* for an image is always an `<img>`, which is how
  posters, pages and waveforms all land in the same grid. **Real `srcset`**:
  `max=500_2` is an *area* bound, so the width an artifact comes out at
  depends on the source's aspect — `fit_width` mirrors `plan::target_dims` to
  get the `w` descriptors right. Candidates are **only the pre-warmed sizes**
  (`IMAGE_LADDER`), so a retina grid cell costs no extra build, and never with
  a transform in the query; the detail stage's bare URL carries the same
  `srcset` plus a `sizes` mirroring its layout, so a laptop stage takes the
  1000 rung instead of eating 2000² unconditionally. **Duration badges** ride
  posters, and `Details.svelte` lists measured facts — only what exists for
  the kind, since a document has pages and no pixel size and a raw has
  neither.
- **The player is ours** ✅ — `Player.svelte` (the owner's ruling, 2026-09-28:
  the browser's injected bar is not ours to style, and beside the strip it read
  as a second tracker for the same video). The element stays the engine —
  decode, poster, `preload="none"`, `<track>`, volume, the media keys a system
  sends it — and the chrome is one row drawn in the house's ink:
  play/pause, **the strip (the only timeline)**, the clock
  (`utils/media.js::time_readout`), mute, volume, full screen. A press on the
  picture plays it, the keys are the player's own (Space/K, ←/→ five seconds,
  Home/End, M, F — consumed, so the lightbox's album walk stays off them), and
  **a refusal is said**: a rejected `play()` and a door with no full screen both
  get a sentence over the picture (`fullscreen_of` is the one place the two
  platform roads are told apart — our own wrapper on a desk, so the chrome we
  drew goes with the picture; `webkitEnterFullscreen` on the video where
  Apple's player takes over). A coarse pointer gets a 44px row and no volume
  slider (the hardware has it). **`<audio>` is the same player now** — the
  adopted follow-on: the tile's waveform is its backdrop and
  `@comps/Player.svelte` (the family's one audio player) is its transport,
  `preload="none"` still, so a large body nobody asked for is never fetched.
- **Scrub previews** ✅ — `Scrub.svelte` reads the storyboard sheet. The
  **sheet describes its own geometry** (`naturalWidth/10`), so the only thing
  the UI has to agree with the executor about is the 10×10 grid; the interval
  mirrors `plan::sprite_interval`. Loading the hidden `<img>` is what *builds*
  the sheet, which is why it lives on the owner's detail view: minting a
  sprite is a transform, and 202s are the normal answer for a cold one.
  **The strip is the video, painted** (the owner's eye, 2026-09-28: a flat
  slab of the view's own colour said nothing, and an 18px line with a click
  handler on it was brittle to use): the sheet is *read*, not only hovered —
  drawn at one pixel per tile and read back, so a tile is one colour, and
  `utils/media.js::timeline_of` turns that read into the strip's own ribbon
  (a CSS gradient left to right, in the sheet's row-major order) plus the
  fractions where consecutive tiles differ enough to be **a new picture**
  (`CUT_DIFF`) — a hairline for every cut, a scrim over what is still to come,
  and a head on the video's own clock. Seeking is a **drag, and only the lift
  seeks** (the owner's ruling, 2026-09-28): while the hand is down the head and
  the scrim *preview* where it would drop and the tile under it is the frame
  there — the video moves once, exactly, on `pointerup`, while a cancelled
  touch (the room's own scroll) or a capture lost off-window only ends the
  drag; ←/→ five seconds and Home/End act at once from a keyboard, because a
  key press has no lift. The strip fills the player's own row
  (`Player.svelte`), which is a finger tall on a coarse pointer. A fine
  pointer gets the frame under the hand; a finger gets the same readout while
  it drags, which is the only hover a phone has.
- **Cover art instead of a waveform** ✅ — `Probe.has_cover` is recorded at
  probe time (the disposition scan was already there) and `audio_poster`
  extracts `-map 0:v:0` when it's set, falling back to the drawn waveform if
  that picture won't decode. The artifact key is unchanged — *which* picture
  an `image/webp` of an mp3 is, is a property of the source, not of the
  request — so the planner never learns about this. Legacy probes carry
  `has_cover: false` and keep their waveform until something re-probes them.
- **Remote cache node** — config, not code: immutable content-hashed URLs make
  any dumb HTTP cache (a cheap VPS running nginx `proxy_cache`, Bunny, …) a
  drop-in "mini-PoP" for WAN viewers, provided a node in front forwards `Vary`
  for `type=auto` or simply doesn't cache it. (Cloudflare's free-plan ToS has
  historically restricted proxying video; use Bunny or your own node. Same-box
  `proxy_cache` is pointless — the files are already local.)
- **Decode-source selection** — still deferred, deliberately (§Deliberate
  non-goals).

## Owed — the stage's one codestream (2026-10-26, for later)

Not built. Written down because the measurements cost a day and the reasoning
is not obvious from the code. Nothing here changes the grid: the poster rungs,
`poster_q`, `prewarm_thumbs` and the whole WebP ladder stay exactly as they
are.

**The idea.** One derived *lossy progressive* JPEG XL artifact per media, at
the ladder's top bound (`4000`), whose **prefixes are valid smaller images** —
the property no WebP artifact has. A 500px box reads the first ~30 % of it, a
2000px box reads most of it, a zoom escalation reads only the delta, and no
byte is ever fetched twice. The rung ladder survives as the fallback for every
client that can't decode JXL, and as the grid's own road forever.

**Measured 2026-10-26** (this box; Firefox 158 and Chromium 156 both decode
JXL by default, fresh profile, no flags; `cjxl` 0.12). A 4000×2661 photograph:

| encode | bytes | SSIM distortion (lower = better) |
|---|---|---|
| JXL `-d 1` | 1 464 824 | 0.0115 |
| JXL `-d 2` | 875 926 | 0.0169 |
| WebP q80 (`WEBP_QUALITY`) | 853 988 | 0.0189 |
| WebP q90 | 1 460 590 | 0.0129 |

- **JXL is not a bandwidth win.** At matched distortion the two codecs are a
  wash (JXL `-d 1` ≡ WebP q90 to within 0.3 %; at q80's distortion JXL is ~9 %
  *smaller*). Anyone comparing `-d 1` against q80 and concluding JXL is 1.7×
  bigger is comparing two different quality points — don't.
- **The prefix works, and only with `-p`.** Trickling a `-d 1 -p` codestream
  (1.55 MB) at 64 KiB/250 ms into a 500px box: 8.5 % → a complete soft picture,
  29.7 % → visually sharp, 76 % → indistinguishable. A plain codestream stays
  **blank** until 31 % and then shows everything at once. Progressive is
  mandatory, not a tuning knob. A 1600px box needed 97.5 % — the ramp pays for
  small boxes, not large ones.
- **Nothing stops a `<img>` at the prefix.** Same run, tile sharp since 29.7 %:
  the server wrote 1 545 240/1 545 240 bytes and logged `complete`. The controls
  prove the server *can* see an abort (removing the element or navigating away
  → `BrokenPipeError` at 38 %), so the tail is optional **only if we drive the
  fetch ourselves**. This is the whole reason the feature is not "just point
  the stage at a JXL".
- **One fetch, honest zoom.** Resizing the box 500 → 1000px after load: exactly
  one `GET`, and the same bytes re-render sharper. That is the viewer's real
  prize (`Details.svelte` currently paints fit-resolution pixels at up to 8×).
- **Never the grid.** The full codestream is 21× the 500px WebP tile it would
  replace; a 400-cell screen would pay 400 tails nobody needs. Tiles keep
  `poster_q`'s small rung.

**What to build, in order.**

1. *First, and independently:* the zoom rung. `web/common/utils/media.js`'s
   `IMAGE_LADDER` gains `4000`, the stage's `stage_q` (`Media.svelte`) asks
   `max=4000_2` instead of `2000_2`, and `Details.svelte`'s `sizes` follows
   `zoom.scale` instead of being the fit box forever. Server-side this needs
   nothing: `DIM_LADDER` already tops at 4000 and `clamp_render` already caps
   renders there. This is the fallback road, so it is not wasted work.
2. *The artifact:* a new output format next to `image/webp` in the family
   allowlist and `default_version["image"]`, derived by spawning `cjxl -p -d 2`
   through `db::tool`'s bounded wrapper (a new timeout row beside `THUMBNAIL`;
   `niced`, stdin-less, killed on deadline — the ffmpeg road, not a new crate).
   Keyed explicitly (`type=image/jxl&max=4000_2`), **never** by `Accept`
   negotiation: nginx caches these artifacts, and a cache entry that doesn't
   vary on `Accept` would hand a JXL to Safari. If `cjxl` is absent — a release
   box without `libjxl` — the artifact simply never offers itself and the
   ladder answers as today. Never an error.
3. *The index:* at derive time, record `{125, 250, 500, 1000, 2000, 4000} →
   byte length` — the smallest prefix whose decode is sharp at that width,
   found by decoding prefixes until it is. Sidecar to the artifact (the planner
   must never need it; only the serving edge does). Seconds, once per media.
4. *The range road:* the artifact route answers `Range: bytes=0-N` for those
   indexed prefixes with a `206` — a file read, no re-encode. Note this is also
   the fix for a known wart: `/artifact` advertises `Accept-Ranges` and parses
   nothing.
5. *The client:* probe JXL once (a 1×1 data URI through `new Image()`), cache
   the answer; capable → ask the codestream for `0-<index[width]>`, decode the
   prefix from a blob URL, and escalate on zoom (the HTTP cache makes the
   escalation a delta). Blob URL rather than WebCodecs `ImageDecoder`: the
   latter exists only in Chromium and would need a second road anyway. Not
   capable → `srcset`/`sizes`, untouched.

**What it wins, honestly:** for the stage, up to six derives, six blobs and six
keys per media collapse to one artifact plus one index; `srcset`/`sizes`/DPR
guessing leaves that path entirely; and a zoom never stalls on a network fetch.
It does **not** win bytes.

**When not to do it:** if the ladder's artifact count never hurts and the stage
only ever runs on a LAN, step 1 is the whole user-visible win (honest pixels on
zoom) and steps 2–5 buy tidiness. Revisit when the ladder grows, or when a thin
link makes the stage's bytes matter.

## Deliberate non-goals (adaptations evaluated and rejected)

Big-platform streaming architecture optimizes the same two bottlenecks we have — transcode CPU and uplink bytes — so each idea got weighed, not dismissed:

- **HLS/DASH + adaptive bitrate.** Range requests (+ `faststart`) already give
  seek/resume, content-hashed URLs give immutability, and the page cache gives
  single-box serving. What's left — ABR — needs a rendition ladder (×N storage
  or JIT), playlist endpoints and hls.js on every non-Safari client, to serve
  1–2 renditions to a handful of viewers. An HLS artifact would be a version
  whose output is a segment directory: planner unchanged, executor and
  `filename_out`/`cache_sweep` grow directory support. Revisit if live
  streaming or hostile-network ABR become goals.
- **Per-session transcode (Jellyfin model).** Sessions solve
  seek-into-unbuilt-content at the cost of session state, seek-restart
  complexity and *mandatory* hardware acceleration (nothing amortizes). Our
  builds are durable artifacts and pre-warm makes cold waits rare; the
  residual gap is a UX problem with a UX fix (`202 + Retry-After`), not an
  architecture problem.
- **P2P segment sharing (PeerTube).** Solves "no edge PoPs" at high
  concurrent-viewer counts; at our concurrency it's WebRTC + tracker
  infrastructure for negative gain.
- **Live ingest (Owncast: RTMP→HLS).** A different product with a different
  pipeline; nothing in the planner transfers. Don't half-build it.
- **Object storage / erasure coding / MinIO.** Filesystem + two folders is the
  right scale, and the tiering seam already exists (`<home>/kurji` originals
  on HDD, `<home>/cache/kurji` artifacts on SSD — see Gotchas for the hard-link
  caveat).
- **Decode-source selection.** When downscaling rasters, decode dominates, and
  transcoding *from* an existing mid-size artifact (dims ≥ target, pixels ≤
  source/4, no transforms in its key) is ~10× less decode on 50MP originals.
  With pre-warm, thumbnails are built once per media — the win is real but
  rare, and generation-loss chains need guardrails.

## Gotchas (hard-won, keep current)

- **EXIF**: probe dims are display-space; originals served raw rely on the
  browser applying EXIF; converted versions bake it. Never apply it twice in
  the executor.
- **`-t` not `-to`** with input `-ss` — timestamps rebase after input seeking;
  `-to` produces silently wrong durations.
- **Bitrates**: requests say `2M`/`128k` (SI, 1000-based; ffmpeg treats `k/M`
  as SI, `Ki/Mi` as 1024), ffprobe says `2000000` — compare parsed. Keys store
  the canonical *integer* form, so 1.5Mbps is `1500k`, never `1.5M`; the
  ladder constant has to agree or quantization stops being idempotent.
- **Encoder vs codec names**: requests may carry either (`libx264`, `h264`),
  ffprobe reports codec names — always compare via `codec_family()`. Keys
  canonicalize to the *family* name, so encoder-name keys keep satisfying
  requests via the family compare and migration is lazy; `c_a=none`/`c_v=copy`
  intentionally fall through family mapping.
- **Remux legality**: mp4 ⊇ {h264,hevc,av1,vp9}×{aac,mp3,opus}; webm ⊇
  {vp8,vp9,av1}×{opus,vorbis}. With `c_a=none`, ignore the audio side. These
  two are also the whole **video allowlist**: anything else — `video/quicktime`,
  `video/x-matroska`, `video/avi`, … — is refused 400, a caller-visible change
  no in-repo caller asks for.
- **Attached pictures**: cover art is a video stream with
  `disposition.attached_pic=1` — skip when probing, or every mp3 "has video".
- **Even dims**: yuv420 encoders reject odd w/h — `even()` after
  `target_dims`, and crop w/h floored to even for video.
- **`ss=50%` leaks canonicality**: resolved via duration when probed, kept as
  `%` when not, so the same frame can exist under two keys for legacy media.
  Accepted — the executor resolves the percentage again in `seek_ms`, so the
  *output* is right either way.
- **A no-op bound is not a bound.** Normalize drops constraints the source
  already satisfies *before* `build()` runs, so an oversized explicit `max`
  doesn't outrank bitrate–resolution pairing.
- **`+` in a URL query is a space.** `crop=800x600+10+20` only survives intact
  when percent-encoded; `Crop::from_str` therefore treats spaces as offset
  separators. Don't "clean that up".
- **fps has its own floor, stricter than the pixel floor**: ½ on pixels means
  one dimension ladder step (4× pixels), while ½ on fps would mean *two* fps
  steps. The fps check is strictly-greater-than-half for that reason.
- **`Version` derives `Eq`/`Hash`** — no floats in it, ever. `Cut`/`Ss` store
  milliseconds as integers; `Probe` may hold floats (only `PartialEq`).
- **`serde(flatten)` breaks `deny_unknown_fields`** — transforms stay flat
  fields on `Version`; the single-point comparison is the
  `Version::transform()` tuple, enforced by tests.
- **`VersionString` ordering** is alphabetical by an explicit sort in
  `From<&Version> for VersionString` (`db/version.rs`), not by serde_json's
  Map flavour: `preserve_order` unifies in from a sibling crate (tavla) and
  would otherwise fork equivalent keys. New fields sort automatically.
- **Hard links need one volume** for `<home>/kurji`/`<home>/cache/kurji`;
  `link_or_copy` falls back to copy. Splitting the folders across volumes *is*
  the supported storage tiering (HDD originals, SSD cache) — but then "links"
  are copies, so `link_or_copy` reports which one happened and `finish()`
  records the real size instead of `0`.
- **`.part` everywhere**: uploads and conversions; boot reaps stragglers;
  `cache_sweep` only trusts final names, and version keys are normalized at
  queue time so `filename_out` is stable. **One exception, by name**: the
  sliced ingest door's `ingest_<64 hex>.part` and its `.off` sidecar are the
  resume point of an upload somebody expects to pick up after a reboot, so the
  reaper keeps them until the history window (`def::is_resumable_slice`
  matches that shape exactly — a batch spool is `ingest_<hash>_<id>.part` and
  is reaped as before).
- **`blobs::land` keeps its temp when the store already holds the bytes** —
  the door settles it (`blobs::settle`) under the same guard as its record, so
  a last-owner delete in between can't leave a record at nothing. Sniff and
  probe from `Landed::own()`, never from the store's copy.
- **libwebp's 16383 px ceiling is an abort, not an error**: the `webp` crate
  panics past it. The planner fits webp targets (`fit_webp`) and the encoder
  downscales as a backstop; never hand libwebp a raw decode.
- **Cache headers are safe**: responses cache for a year, but version URLs are
  content-hashed (`hash(id:version)`) — any param change is a new URL.
- **ffmpeg default stream selection** (best-v + best-a) is intentional — `-map
  0` would drag `tmcd`/`gpmd` data streams into mp4 muxing failures.
- **`nice` wrapper means the spawned binary is `nice`, not `ffmpeg`** — error
  text still says "ffmpeg failed", stderr passes through; availability is
  probed once per process (`HAS_NICE`), and a box without coreutils loses the
  nicing, not the feature.
- **A timeout needs the pipes drained on threads.** Polling `try_wait` while
  ffmpeg fills a 64KB stderr pipe deadlocks both sides, making the "timeout"
  the only thing that ever ends a long transcode; `tool::run` spawns a reader
  thread per pipe before it polls.
- **`-threads` is an output option here** (after `-i`): it sizes the
  *encoder's* thread pool, which is what the concurrency weight pays for; as
  an input option it would size the decoder instead.
- **`image::load` applies no limits** — decoding must go through `ImageReader` +
  `Limits` (`load_limited`), including the probe-less thumbnail-shrink
  fallback, or the bomb protection has a second door.
- **Cache headers depend on *why* a path was chosen**, not just on the path:
  the same original file is `immutable` when it satisfies the request and
  `no-cache` when it stands in for a version still being built.
- **Eviction runs under `db.read()` + `media.write()`**, the same lock order
  as `version_path`/`resolve_key`; any new writer has to keep that order,
  since std locks aren't reentrant and the reverse order would deadlock on
  boot.
- **`ImageFormat::from_mime_type` over-promises**: it maps `image/avif` to a
  format whose codec isn't in our feature set, so it answered "yes I can" and
  failed inside a worker (a *recorded* error for a request that should have
  been a 400). `extract::raster_format` is an explicit allowlist for exactly
  that reason — add a format there only after checking the crate can both
  decode *and* encode it with the features we build (the `image` line in
  `slepau/kurji/Cargo.toml`, `default-features = false`).
- **A raster whose dims can't be measured is a `Raw`, not a failure** — the
  tool-attempt end of the detection chain, and how DNG/NEF/ARW (all
  tiff-magic) get routed to libraw. Consequence: a genuinely corrupt png lands
  there too and fails in ImageMagick instead of the image crate. Accepted —
  both are recorded errors, cleared at the next boot.
- **`agrees_with`, not `!=`, decides a contradictory probe.** `Raw` recorded
  against an `image/*` mime is legitimate, and treating it as a contradiction
  would re-probe every such file on every boot, forever, to the same answer.
- **`page` is zero-based in a key and one-based in every pdf tool**: `page=0`
  normalizes away (so the pre-warmed poster carries no transform and stays
  public), and `pdftoppm` gets `-f {page+1} -l {page+1}`.
- **`pdftoppm -singlefile` appends the extension itself**, so it takes the
  intermediate's path *minus* `.png` as its prefix — give it the full filename
  and you get `x.part.png.png`.
- **`dcraw_emu` writes next to the *input*** unless `-Z <file>` says
  otherwise, which would put a stray tiff in `<home>/kurji`: junk no record
  owns and nothing ever adopts.
- **Extraction intermediates are `<out>.part.<ext>`** — deleted on both paths,
  and named so a crash mid-extraction leaves something `cache_sweep` reaps and
  nothing that looks like a final artifact (those are bare hashes).
- **A scalable source's substitution floor comes from the request**, not the
  source: `bound_pixels` caps the bound at the source's own pixels, which for
  a vector or a document is meaningless (and for a raw, unknown), so a 125px
  page image would otherwise have satisfied every larger request forever.
- **Hardware encoding is probed by encoding.** `ffmpeg -encoders` lists what
  the build supports, which says nothing about the silicon, the driver, or
  whether the service user can open `/dev/dri/renderD128`. **VAAPI needs the
  device before `-i` and `hwupload` last** — `-vaapi_device` is an input-side
  option and the graph has to end `…,format=nv12,hwupload`; get the order
  wrong and it either can't find a device or tries to run `scale` on hardware
  frames.
- **A waveform is 5:2, not square.** `max` is still honoured, but the *drawn*
  shape has an aspect of its own; a square waveform is just a fat waveform.
- **A sprite sheet is an image output that costs a video encode** — task
  weight keys off `sprite`, not the output type, or ten scrub-preview requests
  would each take one slot and oversubscribe the box.
- **Unsatisfiable versions answer 400** via a local mapping in `media_get`;
  `DbError::Custom` is 500 everywhere else in the workspace, and changing that
  globally would touch auth/chunk/zarci.
- **nginx keeps `Content-Type` and `Cache-Control` across an X-Accel redirect
  but drops `Vary`** (known headers with nginx's `redirect` flag unset are
  skipped, which is also why our `Content-Length: 0` becomes the file's real
  length). Consequence: `type=auto`, the only response that depends on a
  request header, must not be offloaded.
- **A cache filename is a bare hash, so nginx can't type it.** The row's own
  type answers where the resolve read one
  (`the_rows_own_type_beats_a_sniff_of_the_first_bytes`); the 64-byte sniff
  survives as the fallback for legacy rows and the streaming path. Skipping
  both serves every artifact as `application/octet-stream`, and
  downloading-instead-of-showing is worse than a stat's worth of work.
- **Proquint ids contain `_`, not `-`**, and the X-Accel URI builder validates
  the filename before naming it — an allowlist of `[A-Za-z0-9-]` silently
  disabled the whole feature, which is why that fallback is a `None` and not a
  panic.
- **`type=auto` must never offer a format we can't encode** — browsers put
  `image/avif` first in `Accept` and `raster_format` says no, so negotiating
  to it would answer 400 for a request that was trying to be helpful.
  `OFFERED` is asserted against `raster_format` by a test for that reason.
- **An `<img>` can't read a status code**, so a `202` looks exactly like a 404
  to it; the retry path HEADs the same URL to find out which it was, and that
  HEAD re-queues the task harmlessly because `queue` merges by reference.
- **A storyboard sheet's own pixel size is the tile geometry** — `naturalWidth
  / 10`. Deriving tile height from the source aspect instead would mean
  re-deriving ffmpeg's `scale=160:-1` rounding in JavaScript, for the same
  answer with two ways to be wrong.
- **A `srcset` over an *area* bound needs the aspect ratio.** `max=500_2` is
  500² *pixels*, so a 2:1 image comes out 707 wide, not 500 — and a `w`
  descriptor that lies makes the browser pick the wrong candidate on purpose.
  That's the whole reason this lives where the probe is.
- **`srcset` candidates have to be pre-warmed keys**, and the pre-warm has to
  contain what browsers actually pick: `IMAGE_LADDER` is `[125, 500, 1000,
  2000]` and the image entry builds all four, where the original `[500, 2000]`
  set made every DPR-2 grid cell pick 2000² (a 480-CSS-px cell needs ~960
  device px; the 500 rung tops out around 600w). Don't "optimize" the rung
  back out of the pre-warm: on retina it is the highest-volume key in the
  system.
- **The chunk markdown embeds exist twice** — `chunk/src/format.rs` and
  `web/common/utils/formatting.js` (server render vs. editor preview). Any
  media key in one belongs in the other, and both should name ladder values
  and stored defaults verbatim: an off-ladder bound just quantizes up (so the
  `w` descriptor lies), and an off-default codec/bitrate is a second full
  transcode of every embedded video. Pinned by
  `embedded_media_uses_canonical_keys`.
