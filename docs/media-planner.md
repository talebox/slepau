# Media conversion planner

How `media` decides what to serve and what to build: a constraint-based
planner replacing per-field ad-hoc normalization — plus transforms
(crop/cut/ss/fps), quantized request space, abuse and resource bounds,
retuned defaults, and a path to many more source file types.

Status:

- **Phases 1–4 implemented** (probe, planner, executor rewrite, atomic
  writes, retuned defaults, pre-warm; bounded external tools, weighted
  concurrency, decode limits, boot self-healing, honest cache headers;
  transforms, quantization, per-media cap + eviction, family-canonical
  codec keys, transform gating).
- Phases 5–6 sketched (extractor registry, serving endgame).

Sections tagged *(P4)* below are **as built** unless they say otherwise.

## Design principles

1. **Requests are constraints, files are artifacts.** A `Version` is not a
   command ("make a 500px webp") but a set of constraints on acceptable
   output. Every file — the original *and* each cached version — is an
   artifact that may satisfy them.
2. **Normalize before keying.** The request is tightened against measured
   reality (the probe) *before* the cache key is computed, so equivalent
   requests converge on one artifact.
3. **One pure decision point.** `plan()` sees metadata only, does no IO, and
   is exhaustively unit-testable. The executor obeys plans; it doesn't decide.
4. **Cheapest artifact wins.** Cost order: original (free) → existing
   artifact (free) → hard link (≈free, once) → remux (seconds) → transcode
   (minutes).
5. **Self-healing.** Plans made with missing/stale probes are re-made with a
   fresh probe at execution time; legacy media converge over time.
6. **Bounded by construction.** The reachable artifact space per media is
   finite (quantization) or gated (transforms); every external tool runs
   under limits. A public endpoint must not be an unmetered compute API.
7. **Data-driven defaults.** Defaults are chosen so what people actually
   upload collapses to `ServeOriginal`/`Remux`; only unusual uploads cost CPU.
8. **Pre-warm the common, JIT the rest, cache every build.** Uploads build
   the defaults; anything else is built on first request and kept, so the
   second viewer is always free. In streaming-server taxonomy this is the
   hybrid between YouTube (pre-transcode everything: storage for CPU) and
   Jellyfin (per-session JIT: CPU for storage) — with the difference that
   our JIT output is a durable artifact, not a session, which is why
   hardware acceleration is an optimization here rather than a requirement.

## Background: what this replaced

The pre-planner pipeline (`version_mapping()` + blind `do_convert`):

- `FileMeta` had no dimensions/codecs/duration, so no-op requests
  (`max=4000x` on a 1000px image) triggered a full decode + lossy re-encode —
  strictly worse output for strictly more CPU.
- `resize_max` **upscaled** when bounds exceeded the source.
- Matching codecs were never detected: already-AV1 uploads were re-encoded
  to AV1 for minutes.
- Container-only changes (mov→mp4, same codecs) transcoded instead of
  remuxing.
- A crash mid-ffmpeg left a corrupt cache file that was served as `Ready`
  (only `exists()` was checked).
- Unknown types (pdf, svg, audio, raw…) couldn't be previewed at all.

All of the above are fixed in phases 1–2; they remain here as the test list
for "never regress into".

## The constraint model

Constraints split into **three classes**, and the class determines the
satisfaction rule:

| Class | Fields | Satisfaction rule |
|---|---|---|
| Format equality | `type`, `c_v`, `c_a` | Artifact must match (codec compared by *family*: `libx264` ≡ `h264`). `c_a=none` means "no audio stream" — satisfied by silence. |
| Upper bounds | `max`, `b_v`, `b_a`, `fps` | Artifact must be ≤ the bound. Smaller artifacts qualify (down to a floor, see below). |
| Content transforms | `crop`, `cut`, `ss`, `page` (P5), `sprite` (P5) | Change the *identity* of the content. Must match **exactly** — an uncropped artifact never satisfies a crop request, no matter its quality. |

Getting each new parameter on the correct side of this line is the design
work; everything else follows mechanically. Note `fps` is a **bound**, not a
transform: a 24fps artifact satisfies `fps=30` (the user asked for "at most",
and content identity is preserved).

Resolution rule:

> Find the cheapest artifact whose transform chain matches exactly and whose
> quality satisfies the bounds. If none exists, build the tightest version
> that does.

One deliberate semantic: **`max` is a size class, not an exact size.**
Because bounds are quantized to a ladder (below), the served artifact may be
up to one ladder step larger than literally asked — never larger than the
source. Browsers downscale perfectly; the payoff is that the entire size
request space collapses onto ~6 artifacts per media.

## Pillar 1 — Probe: give the DB eyes *(as built)*

`FileMeta.probe: Option<Probe>` (`db/probe.rs`), captured once:

```rust
pub struct Probe {
    width: Option<u32>, height: Option<u32>, // display space (EXIF applied)
    duration: Option<f32>,                   // seconds, from ffprobe format
    c_v: Option<String>, c_a: Option<String>,// ffprobe codec names ("h264")
    b_v: Option<u64>, b_a: Option<u64>,      // bits/second, per stream
    fps: Option<f32>,   // parsed from avg_frame_rate "30000/1001" (P4)
    has_audio: bool,
    kind: SourceKind,   // Raster | Vector | Video | Audio | Document | Unknown
    // P5: pages: Option<u32>
}
```

`avg_frame_rate` is a rational, and `"0/0"` means *no rate*, not zero —
`parse_rate` returns `None` for a zero numerator or denominator, so a cover-art
stream can't donate a bogus frame rate.

- **Display-space dims**: EXIF orientation (5–8 swaps w/h) is resolved once
  at probe time; every downstream comparison — max-tightening, crop
  clamping, floor math — is orientation-free forever.
- **Acquisition** (all landed): eager at upload (`media_post` spawns the
  probe off-runtime), a paced background sweep at boot for legacy media
  (100ms between files), a fresh re-probe inside `do_convert`, and every
  *built artifact* is probed in `finish()` — which is what turns
  `media.versions` into a searchable artifact index.
- **Kind detection** is a fallback chain: mime → content sniff (currently
  `<svg`; P5 generalizes to magic bytes + tool attempt).
- **Failed probes are recorded as an empty `Probe`** so boots don't retry
  forever. Trap: empty means `kind: Unknown`, which normalizes every
  constraint away → such media serve raw originals. Boot therefore *forgets*
  a probe whose recorded kind contradicts the mime type (`heal()` in
  `db/def.rs`, on load) and the sweep re-probes it — a transient ffprobe
  failure must not permanently downgrade a video. Sniffed kinds that the
  mime can't know about (svg served as `text/plain`) are not contradictions
  and survive.
- Persisted with `#[serde(default)]`: old savefiles load, missing probe →
  conservative legacy path, heals at first conversion.

## Pillar 2 — The planner *(as built through P4)*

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

`normalize` returns `Result<Version, DbError>` *(P4)*: transform clamping is the
one normalization step that can find a request unsatisfiable (a crop outside the
frame, a cut past the end), and `plan` turns that straight into `Invalid`.

(No `Link` variant: linking is an *executor* discovery — at build time a
fresh probe may reveal the transcode is a no-op, and the executor hard-links
instead. The planner can't know that in advance; pretending otherwise put a
phantom state in the enum.)

### Stage A — normalize

An ordered pipeline; order matters and is part of the contract:

1. **Canonicalize** — codec requests collapse to the *family* name that
   describes the output (`libx264`, `x264` → `h264`) *(P4 — phase 2 shipped
   the opposite direction, aliases → encoder name `libx264`; flipped because
   constraints describe artifacts, not tools, and naming families frees the
   executor to pick encoders — the hardware-acceleration enabler, see the
   executor section; old encoder-named keys keep satisfying requests via
   family comparison, so migration is lazy)*; `c_v/c_a=copy` → dropped
   ("whatever the source has" is always satisfied — exception: kept
   alongside `cut`, see copy-cut); *(P4)* bitrates reparsed and reformatted
   to one canonical SI string (`2000k` ≡ `2M`; note `1_500_000` canonicalizes
   to `1500k`, not `1.5M` — `format_bitrate` prefers the exact integer form).
   Runs *before* the probe check, so probe-less legacy media get canonical
   keys too.
2. **Type equality** — `type` equal to the source's mime → dropped.
3. **Kind gate** — strip fields meaningless for the source kind (table
   below). Prevents junk constraints from forking the key space.
4. **Transforms** *(P4)* — clamp to reality:
   - `crop`: intersect with source rect; video crops floored to even w/h
     (yuv420 requires it); full-frame crop → dropped; empty intersection →
     `Invalid`.
   - `cut`: clamp to `[0, duration]`; full-range cut → dropped;
     `start ≥ duration` or `start ≥ end` → `Invalid`.
   - `ss`: `50%` → absolute ms via duration; clamped to `duration − 100ms`.
     Probe-less media keep the `%` form (can't resolve it) — heals at
     convert time; a known canonicality leak, accepted (see Gotchas).
5. **Quantize** *(P4)* — snap bounds up to ladders (next section). Runs
   *before* tightening so tightening's output is final. Also runs on the
   probe-less path — quantization needs no measurements.
6. **Tighten against the (cropped) source** — drop what reality already
   satisfies:
   - `max` ≥ source dims → dropped; when `crop` is present, tighten against
     the *cropped* dims (the crop is the new reality).
   - `b_v`/`b_a` ≥ source bitrate → dropped (re-encoding upward can't add
     quality, only cost).
   - `fps` ≥ source fps → dropped *(P4)*.
   - `c_v`/`c_a` whose family equals the source's → dropped.
   - No audio stream → `c_a`, `b_a`, `c_a=none` all dropped (silent sources
     converge with explicit-silence requests).

Empty result → `ServeOriginal`. That single rule is what serves originals
for oversized requests, matching codecs, and no-op bounds — none of those
are special cases.

Per-kind gate (step 3):

| Source kind | Keeps | Strips |
|---|---|---|
| Raster | `type(image/*)`, `max`, `crop` | codecs, bitrates, `cut`, `ss`, `fps` |
| Vector | `type`, `max` (**never tightened** — no intrinsic resolution; `max=4000x` on an SVG is a real render size) | codecs, bitrates, transforms (P5 revisits) |
| Video → video | `type`, `max` *(P4 — previously stripped)*, codecs, bitrates, `crop`, `cut`, `fps`, `c_a=none` | `ss` |
| Video → image (thumbnail) | `type`, `max`, `crop`, `ss` | codecs, bitrates, `cut`, `fps` |
| Audio | `type`, `c_a`, `b_a`, `cut` *(P4)* | video fields, `max`, `crop`, `ss`, `fps` |
| Document / Unknown | `type` only (P5 gives Document `page`, `max`) | everything else |

`type` survives the Document/Unknown row so `build()` can say *why* a request is
impossible (`"No extractor for 'application/pdf' yet."`) instead of silently
serving the original for `type=image/webp`. Constraints that *do* get stripped
collapse to `ServeOriginal`, which is the right answer for them.

The probe-less legacy path applies the same table keyed on mime alone and
skips clamping; convert-time re-planning fixes any resulting mistake (at
worst one redundant link + version entry — harmless, reaped on delete).

### Quantization: what makes the cache actually finite *(P4)*

Normalization alone does **not** collapse the request space — it only merges
*no-op-equivalent* requests. `max=1x`…`max=1599x` are 1599 distinct, real
keys; `b_v` is a free-form string; and `media_get` is public and queues work.
Without quantization the "finite cache" property claimed by this design is
false, and anonymous traffic can mint unbounded CPU and disk.

Ladders (round **up** to the next value; step 5 of normalize):

- **Dimensions** (each `Absolute` axis, and the side of `Area(n²)`):
  `{125, 250, 500, 1000, 2000, 4000}`. Below 125 → 125 (overshoot on tiny
  thumbs is cheap). Above 4000 → left as-is: tightening almost always
  drops it against the source, and >4k artifacts are rare enough that
  per-value keys are fine.
- **Bitrates**: `{64k, 96k, 128k, 192k, 256k, 384k, 512k, 768k, 1M, 1500k,
  2M, 3M, 4M, 6M, 8M, 12M, 16M}`. An unparseable bitrate string passes
  through untouched rather than being dropped — dropping it would silently
  *unbound* the request instead of failing visibly at encode time.
- **fps**: `{5, 10, 15, 24, 30, 60}`.

Why these dimension anchors: the frontend's real queries are `500_2`
(gallery grid) and `1000_2` (video poster) — the ladder must contain them
exactly, because they are the highest-volume requests in the system and the
gallery multiplies its choice by N items per page. A power-of-two ladder
anchored elsewhere (e.g. 400/800/1600) would silently bump every gallery
thumbnail to 800_2 — 2.6× the bytes on the hottest path. Doubling steps keep
the ladder at 6 values; overshoot is bounded at one step (≤4× pixels, ≤2×
linear) and only ever *up in quality*, never above the source.

Why round up and not down: `max` is a display hint. Rounding down degrades
what the user sees; rounding up costs bytes but browsers downscale
invisibly. Up preserves intent.

Quantizing before tightening keeps normalize idempotent: ladder values map
to themselves, and tightening either keeps a ladder value or drops it.

Transforms **cannot be quantized** — `crop=800x600+10+20` and `+11+20` are
legitimately different content. Their key space stays unbounded, which is
why they're policy-gated instead (see "Bounded resources").

### Stage B — search the artifact index

1. **Exact key hit** — `versions[key]`: done (or replay its recorded error —
   see error lifecycle).
2. **Satisfying artifact** (`find_satisfying`) — scan `versions` for the
   *largest* artifact (by pixels) that satisfies:
   - transforms equal **exactly** — compared as one tuple
     (`Version::transform()`), not field-by-field, so adding a transform
     field without wiring its comparison is a compile-visible change rather
     than a silent cache-poisoning bug *(P4)*;
   - type equal (unconstrained = the source's type);
   - dims within `max`, bitrates within bounds, codec families equal;
   - `fps` *(P4)*: the bound is the request's cap, or the *source's* rate when
     unconstrained; the artifact's rate is its measured fps, falling back to
     the cap in its key. Must be ≤ the bound and **strictly more than half**
     of it — fps ladder steps are ~1.5–2× apart, so "more than half" admits
     exactly one step of slack (a 15fps artifact answers `fps=24`, but not an
     unconstrained request on a 30fps source);
   - **substitution floor**: artifact pixels ≥ ½ of the bound's pixels.
     `max` unconstrained means the bound is the source's own pixel count, so
     a thumbnail can't answer a full-size request.
3. Neither → **build** (`Remux` when only the container differs and the
   codec pair is legal in the target container; else `Transcode` with
   container/codec defaults filled in so the key is fully specified).

*(P4)* "Only the container differs" now also requires **no `max`, no `fps` and
no transform**: those all change actual frames, which a stream copy cannot do.
For the same reason a `c_v=copy` request carrying `max`/`fps`/`crop` is
`Invalid` — there's no filter graph to hang them off.

The floor, and why ½ (changed from the implemented ¼ in P4): `max` is an
upper bound, so a 21px avatar *technically* satisfies an 800px request — the
floor is what keeps "satisfies" aligned with "acceptable to look at". With a
doubling ladder, adjacent steps differ by exactly 4× pixels, so a ¼ floor
lets a `1000_2` artifact answer a `2000_2` request — a permanent, visible
half-resolution substitution that prevents the right artifact from ever
being built. At ½, cross-step substitution is impossible and the floor's
remaining job is exactly what it should be: admitting *near-miss* artifacts,
e.g. a legacy `1600_2` default (2.56MP) serving the new `2000_2` default
(4MP bound → 2MP floor) so migrations don't stampede-rebuild.

Choosing the **largest** qualifying artifact maximizes quality under the
bound; with quantization, most hits are exact-key anyway and this tiebreak
mostly serves migration and transform-variant cases.

*(P4)* `build()` also **pairs bitrate with resolution**: a video transcode
carrying a `b_v` ceiling but no `max` gets the matching size class filled
into the fully-specified version (`≤1M → 1000`, `≤6M → 2000`, `≤16M →
4000`, square `Absolute` bounds — the same pairing a rendition ladder
encodes). 2Mbps spread over 4k is visible starvation; 1080p-class at the
same bits is sharp. This lives in `build()`, not normalize, deliberately:
it only applies when a transcode is *already* happening — a 4k source
whose bitrate passes the ceiling still collapses to `ServeOriginal`
untouched — and an explicit `max` in the request always wins. The paired
bound is itself tightened against the source, so a 1080p source under a 2M
ceiling gets no `max` in its key at all.

One consequence worth knowing: a `max` the source *already satisfies* is not a
constraint (normalize drops it in step 6), so it doesn't outrank the pairing.
`b_v=2M&max=4000_2` on a 3840×2160 source still lands at the 2000 size class —
the request asked for "no more than 4k", which the source was already inside.

### Error lifecycle

- **Planner `Invalid` is never cached** — it's a deterministic function of
  metadata; caching it would just be a bug with persistence. Immediate 400.
- **Executor failures are recorded** on the version entry and replayed on
  request (protects against retry-hammering a crashing conversion).
- **Recorded errors are cleared at boot** — a disk-full or OOM yesterday must
  not poison a version forever. Cost: one retry per broken file per boot,
  bounded and acceptable. (This also mirrors the P5 capability rule:
  "converter unavailable" is an `Invalid`, not a recorded error, so
  installing a tool later Just Works.) Implemented by *dropping* the failed
  version entry rather than nulling its error string: a failed entry has no
  file, so "no artifact, no entry" keeps the index honest and the request
  re-plans from scratch.

### Properties pinned by tests

- **Idempotent**: `normalize(normalize(x)) == normalize(x)` — including
  quantization and transforms, and on the probe-less path.
- **Canonical & finite**: equivalent requests produce one key; the entire
  quality-constraint space per media is enumerable (ladder × ladder × codec
  families × types).
- **Never-worse**: no upscaling, no lossy re-encode when the original
  qualifies, no bitrate above source, no fps above source.
- **Transform-exact**: artifacts differing in any transform field never
  substitute for each other (one test per field, plus the tuple test).
- **Total**: every request maps to exactly one plan.
- **Round-trip**: every field survives `Version → VersionString → Version`
  unchanged, so a key always describes its artifact exactly.

## Pillar 3 — The executor *(as built through P4)*

`do_convert` re-probes, writes the probe back if the DB lacked it, re-plans
against fresh metadata, then executes:

- **ServeOriginal / ServeExisting** → `link_or_copy`: hard link (same
  volume: zero bytes, immune to deletion-order problems), copy as cross-fs
  fallback. Linked versions record `meta.size = 0` so user quota (original +
  versions) doesn't double-count. If a `ServeExisting` source file
  vanished, *(P4)* re-plan against an **empty** version index — which
  re-enters `build()` by construction, so executor and planner produce
  byte-identical fully-specified versions. Anything else and the artifact's
  key would lie about its contents.
- **Remux** → `ffmpeg -y -nostdin -i in -c copy -f <muxer>
  [-movflags +faststart] out.part`.
  *(P4)* `c_a=none` adds `-an` — and remux legality must then ignore the
  source's *audio* codec entirely (a vp9+aac source → webm with `c_a=none`
  is a legal remux; requiring aac-in-webm compatibility for a stream being
  deleted would force a pointless transcode).
- **Transcode** → one ffmpeg pass, one filter graph *(P4, as built)*:

  ```
  ffmpeg -y -nostdin  [-ss {ss|cut.start}]  -i in  -threads {weight}
    [-vf "fps={fps},crop={w}:{h}:{x}:{y},scale={tw}:{th}"]
    [-t {cut.end - cut.start}]  [-an | -c:a {c_a} -b:a {b_a}]
    [-c:v {c_v} -preset …] [-b:v {b_v}]  -f {muxer}
    [-movflags +faststart]  out.part
  && rename out.part → out
  ```

  - `-ss` **before** `-i` + re-encode = keyframe-seek then decode forward:
    fast *and* frame-accurate. Use `-t` (duration), never `-to`: input
    seeking rebases timestamps, and `-to` silently becomes wrong.
  - Filter order `fps → crop → scale`: drop frames before doing per-frame
    work; identical output, strictly less CPU.
  - **Scale dims are computed in Rust** (`target_dims` + `even`), not with
    ffmpeg's `force_original_aspect_ratio`. This is a design point, not
    taste: the planner must be able to predict an artifact's exact dims to
    reason about reuse (`artifact_satisfies`), so the dimension math lives
    in exactly one place both sides share. When `crop` is present, scale
    from the cropped dims.
  - Thumbnails (`type=image/*` from video) are the same single pass:
    `-ss … -frames:v 1 -vf … -f image2` — the old "ffmpeg grabs a frame,
    image crate re-opens and resizes" double decode is gone (a probe-less
    fallback shrink survives for legacy media).
  - Raster order: EXIF orientation bake → crop → resize → encode. Probe dims
    are display-space, so this order means no other code thinks about
    orientation, ever.
  - ffmpeg's default stream selection (best video + best audio) is
    intentional — it drops data streams (`tmcd`, GoPro `gpmd`) that would
    abort mp4 muxing under `-map 0`.
  - Fast presets (`veryfast` / svt-av1 `8`): background conversions optimize
    server responsiveness, not archival compression. The preset is chosen
    from the *encoder* name, after family → encoder mapping.
  - Audio-only sources get the same `-ss`/`-t` treatment for `cut` *(P4)*.
- **Atomicity**: everything writes `name.part`, then renames. A crash never
  leaves a servable-looking corpse; boot reaps `.part` leftovers; ffmpeg
  failures delete their partial before recording the error.
- **mp4 outputs get `-movflags +faststart`**: the moov atom moves to
  the front, so playback starts before the download finishes. Without it,
  browsers must range-probe the file tail first (extra RTTs) and non-range
  clients must fetch everything. Costs one rewrite pass per remux/transcode
  — seconds, once, cached forever. This is the cheap 90% of what HLS
  chunking would buy us (see non-goals).
- **Encoder selection is an executor decision** *(P4 keys + `encoder_for`,
  P5 hardware)*: version keys name codec *families* (`c_v=h264`);
  `plan::encoder_for` maps family → encoder (`h264` → `libx264`, `copy` and
  unknown names pass through). A boot-time capability probe (one
  `ffmpeg -init_hw_device` attempt per API) unlocks
  `h264_vaapi`/`h264_qsv`/`h264_nvenc` when the box has them; fallback is
  `libx264`. Same artifact contract, several× the encode throughput — the
  Jellyfin lesson, minus the per-session part. Hardware encoders trade
  quality-per-bit for speed, which is the right trade for capped-bitrate
  viewing copies (and exactly the wrong one for archival — originals are
  never touched anyway).

## Transforms *(P4, as built)*

Grammar (all optional `Version` fields; serde `deny_unknown_fields` keeps
the grammar closed). Every field serializes to and parses from a *string*,
because both paths into a `Version` — query strings and version keys — are
string-valued:

| Param | Example | Class | Internal repr |
|---|---|---|---|
| `crop` | `crop=800x600+10+20` (WxH+X+Y) | transform | `Crop{w,h,x,y}: u32` |
| `cut` | `cut=1.5-30`, `cut=-30`, `cut=10-` (seconds) | transform | `Cut{start: u64, end: Option<u64>}`, ms (floats would forfeit `Eq`/`Hash`, which `Version` derives); `end: None` is "to the end" |
| `ss` | `ss=5`, `ss=50%` | transform | `Ss::Ms(u64) \| Ss::Percent(u8)` |
| `fps` | `fps=24` | **bound** | `u32` |
| `c_a=none` | silence | format equality | literal string, no new field |
| `page` | `page=2` | transform | P5, documents |
| `sprite` | `sprite=160` (tile width) | transform | P5, scrub-preview grid; interval derived from duration |

Almost no frontend work: `store.js` query helpers are generic
`encodeURIComponent` passthroughs (`+` and `%` in values survive), and
`Details.svelte` already exposes a free-form query box. A hand-typed URL is
forgiven too: a bare `+` in a query string decodes to a space, so `Crop`
accepts spaces as offset separators.

The one exception is `Media.svelte`'s poster URL, which had to gain `&ss=1` to
match the pre-warmed key — a poster the frontend doesn't ask for is a poster
nobody sees, and a mismatched key means two frame grabs per video. Transform
equality is exact by design; that cuts both ways.

`Version::transform()` is the single comparison point, and it *destructures*
`Version` to build its tuple — so adding a field is a compile error until it has
been classified as a transform or a bound. `is_empty()` does the same.

Key interactions, each decided deliberately:

- **`crop` re-tightens `max`.** After clamping the crop, `max` is tightened
  against the *cropped* dims — a `max=2000x` on an 800px crop is a no-op and
  must not fork the key.
- **Video `max` flips from stripped to kept.** On a 720p source with
  matching codecs, `max=1280x720` now collapses to `ServeOriginal`; on a 4k
  source it's a real `-vf scale`. Old deployments' cached video keys (built
  with `max` stripped) remain valid artifacts; new requests just produce
  new keys once. One-time, lazy, no migration step.
- **Copy-cut** (`cut=…&c_v=copy`): `-ss/-t -c copy` — near-free trimming of
  long videos, but snapped to keyframes (start can be off by a GOP — asking
  ffmpeg for a 3s copy-cut of the smoke-test clip yields 3.1s, which is the
  whole caveat in one number). Plain `cut` therefore stays a frame-accurate
  transcode, and the
  cheap variant must be *asked for*, because "fast but 4 seconds early" is
  only acceptable when it's not a surprise. `build()` propagates it to the
  audio side (`c_a=copy`): re-encoding the audio of a stream-copy trim would
  defeat the point. Implementation wart to accept: `c_v=copy` (normally
  normalized away) survives in the key when `cut` is present, and such
  artifacts are only reused via exact key match — `find_satisfying` refuses
  them outright, because family comparison can't reason about `copy`.
- **Poster default becomes `ss=1`** — frame 0 of real-world video is
  routinely black. `ss=0` normalizes away (it's what a plain frame grab does
  anyway), and `ss` is clamped to `duration − 100ms` because seeking onto the
  very last frame is a coin flip.

## Bounded resources *(P3–P4, as built)*

The serving endpoint is public (`media_get` does no ownership check — media
URLs are shareable by design) and it queues compute. That's an unmetered
public API for CPU and disk unless bounded deliberately:

| Surface | Bound |
|---|---|
| Quality request space | ✅ *(P4)* Finite by quantization → **public may trigger builds** (bounded per media by the ladders; the common ones are pre-warmed anyway). Optional refinement: public-triggered builds queue at priority 0 instead of 10. |
| Transform request space | ✅ *(P4)* Unbounded by nature → **creating** a transform-bearing version requires an authenticated non-`public` user (403 on the `Queue` branch of `media_get`). **Serving** an already-built one stays public — share links keep working because the owner built the artifact by previewing it. Exempt: versions the media's *own* policy wants (`DB::wants` → `protected_keys`), because the `ss=1` poster is a transform we requested, and 403-ing an anonymous viewer who merely arrived before the pre-warm finished is worse than making them wait. |
| Versions per media | ✅ *(P4)* Hard cap (`plan::VERSIONS_CAP` = 64) as backstop, enforced in `DB::record_version` — the single place a finished conversion lands. On insert past the cap, evict the entry with the lowest `count` (tie: largest bytes — free the most disk), never a default key or the just-inserted one; its cache file comes back to the task loop to be deleted off the runtime. Protected keys are resolved *through the planner* (`protected_keys`), because a stored default (`c_v=h264&…`) and the fully-specified key it builds aren't the same string. |
| `VersionInfo.count` | ✅ Bumped in `resolve_key` — the one path every artifact hit passes through — under the *media's own* write lock (the DB-level lock stays read-only; `_tick`'s once-per-boot resolution noise is negligible). Eviction needs real usage data more than it needs elegance. |
| Image decode | ✅ `image::Limits` on every decode (1 GiB alloc, 32k per side; `convert::load_limited`) + source ceiling (>250MP raster → `Invalid` at *plan* time — rejected in the pure layer, not deep in a worker). The ceiling is checked where the plan would *build*, after the artifact search, so serving the original or an already-built version still costs no decode. A 60000×60000 PNG bomb was a process-OOM for every route in the binary. |
| External tools | ✅ `db/tool.rs`: every spawn gets `nice -n 10` (rebuild storms must not starve the web server), stdin `/dev/null` + ffmpeg `-nostdin` (never block on a tty), stdout/stderr captured, and a **wall-clock kill** — `60s + 6×duration` capped at 1h for transcodes, `60s + duration` for remuxes (a faststart rewrite of a multi-GB camera file still moves real bytes), 60s for thumbnails, 15s for ffprobe. Generous multiples — the point is "never wedged forever", not tight SLAs. Poll `try_wait` + kill; no new dependency. |
| Recorded errors | ✅ Cleared at boot (see error lifecycle) — bounded single retry, no permanent poison. |
| Failed probes | ✅ Re-probed at boot when recorded kind contradicts mime (transient ffprobe failure must not permanently downgrade a video to "serve raw"). |

Quota note: hard-linked versions record `size = 0` (correct — a hard link is
not new bytes) while a cross-volume *copy* records its real size, which means
version *count*, not size, is the meaningful per-media abuse metric on a
single volume. Hence the cap above.

## Defaults, retuned

| Criteria | Value | Reasoning |
|---|---|---|
| `image` | `type=image/webp&max=2000_2` | Bare `/media/{id}` is a *viewing* link (the gallery passes its own query). 2000 is the ladder value at "full-screen viewing"; small/webp uploads collapse to original. (Was 1600_2 in phase 2 — 1600 quantizes to 2000 anyway; store the canonical.) |
| `video` | `type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k` | Matches what phones upload: h264/aac-mp4 collapses to original; iPhone MOV remuxes; ProRes/VP9 transcode under a ceiling. The `b_v=2M` ceiling tightens away on a 1.5Mbps phone clip but bites a 50Mbps camera file — one default that is simultaneously a passthrough and a compressor, decided per-file by data. Bitrate–resolution pairing completes it: bitrate-forced transcodes of 4k sources land at 1080p-class instead of starving 4k at 2M. (`c_v=h264` is the P4 family-canonical form; the phase-2 stored `libx264` normalizes to it.) SVT-AV1 remains available on request; as a *default* it's the priciest encode for the worst hw-decode support. |
| `audio` *(P4)* | `c_a=aac&b_a=256k` | flac/wav/ogg get web-safe versions (Safari can't do ogg); aac ≤256k collapses to original. 256k not 128k: re-encoding a 256k m4a down to 192k is quality loss + CPU for marginal bytes — audio is small, don't chase it. |
| `audio/mpeg` *(P4)* | `""` (serve original) | mp3 plays everywhere; mp3→aac is a lossy→lossy transcode with zero compatibility gain. Depends on the lookup fix below. |

**Lookup fix** ✅ *(P4)*: `default_version` matching used `HashMap` +
`find_map` — with both `audio` and `audio/mpeg` present the winner was
nondeterministic. It now picks the **longest matching criteria**
(`TaskCriteria::specificity`). `initial_versions` needs no such fix: it unions
every matching entry rather than choosing one.

Pre-warm (`initial_versions`) mirrors the defaults so the first viewer never
eats the full original: image default; video poster
`type=image/webp&max=1000_2` (+`ss=1` in P4) + video default; *(P5)* pdf
poster. Normalization makes pre-warm free when the upload already qualifies
— no task is even queued.

Persistence caveat: `default_version`/`initial_versions` live in `DBData`,
so existing deployments keep their saved values; new defaults apply to fresh
DBs or by editing the savefile. Old cached artifacts stay valid either way —
the ½-floor serves legacy `1600_2` artifacts for new `2000_2` bounds instead
of stampede-rebuilding.

## Performance *(P3, as built)*

1. **Weighted concurrency.** `conversion_service` ran up to `num_cpus`
   blocking tasks — but ffmpeg self-threads, so N videos ≈ N×cpus threads of
   oversubscription. Weight: raster/thumbnail = 1, video/audio =
   `max(1, cpus/4)` (`task_weight`). It spawns the first unstarted task whose
   weight fits the free budget (anything goes when nothing is running, so a
   heavy task can't starve forever on a small machine) and tracks in-flight
   weights in a map keyed by `VersionReference`. Weights must be released on
   *every* exit, so the spawned future hands its `_ref` back alongside the
   result instead of relying on the result arms carrying it. The weight is
   passed through to ffmpeg as `-threads {weight}` — the task's thread budget
   *is* its slot count, anything else re-creates the oversubscription being
   fixed.
2. **`nice -n 10`** on every tool spawn (also listed under bounds — it's
   both).
3. **Streaming buffer**: `ReaderStream::with_capacity(file, 64 KiB)` in both
   `media_get` paths (full + range). 8KB default = syscall churn on
   video-range workloads.
4. Encoder presets: already landed (phase 2).
5. **Honest cache headers**: every `media_get` response used to send
   `max-age=31536000` — including the *original served as a fallback* while
   the default version is still building, so a first viewer's browser pinned
   the heavyweight original for a year and never fetched the built default.
   Now `public, max-age=31536000, immutable` only for resolved, final
   artifacts; `no-cache` when we're standing in for one
   (`default_version_path` returns that flag). (`immutable` also kills
   revalidation requests on back/forward navigation.)

## File types: extractor registry + capability check *(P5)*

The planner doesn't change — the executor grows an extractor registry, and
the planner a capability check ("is this constraint meaningful for this
kind; can this kind produce that target?" — else strip / `Invalid`).

| Kind | Tools | Probe adds | Produces | Kind rules |
|---|---|---|---|---|
| Raster | `image` crate | dims | raster types | as built |
| Vector (svg) | `resvg`/`rsvg-convert` | nominal dims | raster at any size | `max` never tightened away; `type=image/svg+xml` collapses |
| Video | ffmpeg | full | video, audio-extract, frames | as built + transforms |
| Audio | ffmpeg | full | audio; `type=image/*` → **waveform** (`showwavespic`) | near-free gallery posters |
| Document (pdf) | `pdftoppm`/`mutool` | page count, page dims | page images (`page=N`, DPI from `max`) | **no viewing default** — browsers render PDFs natively; only the poster (`page=0`) is pre-warmed |
| Raw/Heic | `libraw`, `libheif` | dims | raster | iPhone/camera files first-class |
| Unknown | — | — | nothing | original served; version requests `Invalid` |

- **Capability flags probed at startup**: missing binary →
  `Invalid("converter unavailable")` at request time — never a recorded
  error (see error lifecycle). Install a tool, gain a kind, zero code.
- Detection is the registry's fallback chain: mime → magic bytes → content
  sniff → tool attempt. (SVG-as-`text/plain` already handled; RAWs
  masquerade as `image/tiff`.)
- Untrusted-input tools (poppler/ghostscript especially) run under the same
  P3 harness: nice + timeout + captured stderr. The uniformity is the point:
  a pdf page, a waveform, and a video frame are all `Transcode` to
  `image/webp` — they differ only in which extractor the executor dispatches.

**Storyboard sprites** (P5 — the YouTube trick worth copying): a
scrub-preview grid, one webp tiling a frame every N seconds
(`-vf fps=1/N,scale=160:-1,tile=10x10`). In planner vocabulary it's just
another video-source transform (`sprite=160`, tile width) whose interval N
is **derived from duration in normalize** (≈100 tiles per media), so every
request converges on one canonical sprite key per media — quantization by
construction. Executor arm is ~10 lines; it could share a decode with the
default transcode via `-filter_complex split`, but a separate priority-0
task is fine at our scale. The seek-bar hover UI is the P6 half.

## Serving endgame *(P6, optional)*

- **X-Accel-Redirect**: `media_get` resolves + authorizes, then returns
  `X-Accel-Redirect` to an nginx-`internal` location; nginx `sendfile()`s
  the bytes with native range handling — deletes the hand-rolled range code,
  frees Rust tasks from babysitting long downloads.
- **`type=auto`**: content-negotiate webp/avif via `Accept`.
- **Probe → frontend**: dims/duration in views (real `srcset`, duration
  badges, a smarter `Details.svelte`).
- **Decode-source selection**: when downscaling rasters, decode dominates;
  transcoding *from* an existing mid-size artifact (dims ≥ target, pixels ≤
  source/4, no transforms in its key) is ~10× less decode on 50MP originals.
  Deferred: with pre-warm, thumbnails are built once per media — the win is
  real but rare, and generation-loss chains need guardrails.
- **Remote cache node**: immutable content-hashed URLs make any dumb HTTP
  cache — a cheap VPS running nginx `proxy_cache`, Bunny, … — a drop-in
  "mini-PoP" for WAN viewers: config, not code. (Cloudflare's free-plan ToS
  has historically restricted proxying video; use Bunny or your own node.
  Same-box `proxy_cache` is pointless — the files are already local, X-Accel
  + page cache is that story.)
- **Long-build UX**: when a cold build's ETA is large (weight × duration
  heuristic), answer `202 Accepted` + `Retry-After` instead of holding the
  connection toward the 600s timeout. `Media.svelte` already has retry
  logic and the `tasks` resource already broadcasts queue counts — the
  pieces exist.
- **Scrub previews**: seek-bar hover UI consuming the P5 storyboard sprites.

## Deliberate non-goals (adaptations evaluated and rejected)

Big-platform streaming architecture optimizes the same two bottlenecks we
have — transcode CPU and uplink bytes — so each idea got weighed, not
dismissed. What we skip, and what would change our mind:

- **HLS/DASH + adaptive bitrate.** Chunking's real payoffs are mid-stream
  rendition switching and CDN-shaped caching. We already get seek/resume
  from range requests (+ `faststart`), immutability from content-hashed
  URLs, and single-box serving from the page cache (later `sendfile` via
  X-Accel). What's left — ABR — requires a rendition ladder (×N storage or
  JIT), playlist endpoints, and hls.js on every non-Safari client (ending
  "zero frontend changes") to serve 1–2 renditions to a handful of viewers.
  The architecture doesn't preclude it: an HLS artifact is a version whose
  output is a segment directory — planner unchanged, executor and
  `filename_out`/`cache_sweep` grow directory support. Revisit if live
  streaming or hostile-network ABR become goals.
- **Per-session transcode (Jellyfin model).** Sessions solve
  seek-into-unbuilt-content at the cost of session state, seek-restart
  complexity, and *mandatory* hardware acceleration (nothing amortizes).
  Our builds are durable artifacts and pre-warm makes cold waits rare; the
  residual gap (a cold hit on a long video waits on ffmpeg) is a UX
  problem with a UX fix (`202 + Retry-After`, P6), not an architecture
  problem.
- **P2P segment sharing (PeerTube).** Solves "no edge PoPs" at high
  concurrent-viewer counts; at our concurrency it's WebRTC + tracker
  infrastructure for negative gain.
- **Live ingest (Owncast: RTMP→HLS).** A different product with a
  different pipeline; nothing in the planner transfers. Don't half-build it.
- **Object storage / erasure coding / MinIO.** Filesystem + two folders is
  the right scale, and the tiering seam already exists
  (`MEDIA_FOLDER` originals on HDD, `CACHE_FOLDER` artifacts on SSD — see
  Gotchas for the hard-link caveat).

## Build order

1. ✅ **Probe + SourceKind** — upload probing, boot sweep, artifact probing.
2. ✅ **Planner + executor rewrite** — `plan.rs` (+20 tests), wired into
   `version_path` and `do_convert`; original-serving, never-upscale, no-op
   collapse, remux, hard-link, atomic writes, image/video defaults + pre-warm.
   *Not in it (contrary to earlier drafts): audio defaults, decode-source
   selection.*
3. ✅ **Safety + throughput** — weighted concurrency + `-threads`; `db/tool.rs`
   harness (`nice`, no stdin, captured output, wall-clock kills);
   `image::Limits` + 250MP source ceiling; boot error-clear +
   contradictory-probe re-probe (`heal()`); `ReaderStream` 64KiB; wired
   `VersionInfo.count`; `-movflags +faststart` on mp4-family outputs; honest
   cache headers (`immutable` for artifacts, `no-cache` for
   fallback-while-building); real size recorded when `link_or_copy` had to
   copy.
4. ✅ **Transforms + finite space** — `crop`/`cut`/`ss`/`fps`/`c_a=none` with
   probe `fps`; video `max` kept; quantization ladders (max/bitrate/fps) and
   canonical bitrate spelling; floor ¼ → ½ plus an fps floor; transform tuple
   (destructured, so new fields are a compile error) + tests; one filter graph
   `fps→crop→scale` with `-ss`/`-t`; remux relaxations (`-an`, copy-cut);
   public transform gating; per-media cap + eviction (`record_version`);
   family-canonical codec keys (`libx264` → `h264`) with `encoder_for` in the
   executor; bitrate–resolution pairing in `build()`; defaults `2000_2` +
   `ss=1` poster + audio entries + longest-criteria match; `ServeExisting`
   re-plans through `build()` when its file vanished.
5. **Extractor registry** — Document + Audio-waveform first, then Vector,
   Raw/Heic; capability flags; hardware-encoder probe + family→encoder
   selection (pull-forward friendly — only depends on P4's family keys);
   storyboard sprites.
6. **Endgame** — X-Accel, `type=auto`, probe-to-frontend, decode-source
   selection, remote cache node, `202 + Retry-After` long-build UX, scrub
   previews.

Each phase ships green: `nu -c 'source scripts/source.nu; test media'`,
workspace `check`, `cargo fmt --check`. Web is untouched apart from P4's
one-line poster URL; the real frontend work starts at P6.

## Gotchas (hard-won, keep current)

- **EXIF**: probe dims are display-space; originals served raw rely on the
  browser applying EXIF (it does, for `<img>`); converted versions bake it.
  Never apply it twice in the executor.
- **`-t` not `-to`** with input `-ss` — timestamps rebase after input
  seeking; `-to` produces silently wrong durations.
- **Bitrates**: requests say `2M`/`128k` (SI, 1000-based — ffmpeg treats
  `k/M` as SI; `Ki/Mi` as 1024), ffprobe says `2000000`. Compare parsed.
  Keys store the canonical *integer* form, so 1.5Mbps is `1500k`, never
  `1.5M` — the ladder constant has to agree or quantization stops being
  idempotent.
- **Encoder vs codec names**: requests may carry either (`libx264`,
  `h264`), ffprobe reports codec names — always compare via
  `codec_family()`. Keys canonicalize to the *family* name (P4; phase 2
  shipped encoder-name keys, which keep satisfying requests via the family
  compare — lazy migration). `c_a=none`/`c_v=copy` intentionally fall
  through family mapping.
- **Remux legality**: mp4 ⊇ {h264,hevc,av1,vp9}×{aac,mp3,opus}; webm ⊇
  {vp8,vp9,av1}×{opus,vorbis}. With `c_a=none`, ignore the audio side.
- **Attached pictures**: cover art is a video stream with
  `disposition.attached_pic=1` — skip when probing (else every mp3 "has
  video").
- **Even dims**: yuv420 encoders reject odd w/h — `even()` after
  `target_dims`, and crop w/h floored to even for video.
- **`ss=50%` leaks canonicality**: resolved via duration when probed,
  kept as `%` when not; the same frame can exist under two keys for legacy
  media. Accepted; heals for all post-probe media (the executor resolves the
  percentage again in `seek_ms`, so the *output* is right either way).
- **A no-op bound is not a bound.** Normalize drops constraints the source
  already satisfies *before* `build()` runs, so an oversized explicit `max`
  doesn't outrank bitrate–resolution pairing. Reads as a surprise, is
  actually the whole point of normalizing first.
- **`+` in a URL query is a space.** `crop=800x600+10+20` only survives
  intact when percent-encoded; `Crop::from_str` therefore treats spaces as
  offset separators. Don't "clean that up".
- **fps has its own floor, stricter than the pixel floor.** ½ on pixels means
  one dimension ladder step (4× pixels); ½ on fps would mean *two* fps steps.
  The fps check is strictly-greater-than-half for that reason.
- **`Version` derives `Eq`/`Hash`** — no floats in it, ever. `Cut`/`Ss`
  store milliseconds as integers; `Probe` may hold floats (only
  `PartialEq`).
- **`serde(flatten)` breaks `deny_unknown_fields`** — transforms stay flat
  fields on `Version`; the single-point comparison is the
  `Version::transform()` tuple, enforced by tests.
- **`VersionString` ordering** comes from serde_json's BTreeMap (alphabetical)
  — new fields sort automatically; never enable `preserve_order`.
- **Hard links need one volume** for `MEDIA_FOLDER`/`CACHE_FOLDER` (true in
  dev/prod layouts); `link_or_copy` falls back to copy. Splitting the two
  folders across volumes *is* the supported storage-tiering story (HDD
  originals, SSD cache) — but then "links" are copies, so `link_or_copy`
  reports which one happened and `finish()` records the real size instead of
  `0` (a copy that counted as zero bytes would undercount quotas).
- **`.part` everywhere**: uploads and conversions; boot reaps stragglers;
  `cache_sweep` only trusts final names, and version keys are normalized at
  queue time so `filename_out` is stable.
- **Cache headers are safe**: responses cache for a year, but version URLs
  are content-hashed (`hash(id:version)`) — any param change is a new URL.
- **`tick_all()` runs at every load** and clears the queue — initial
  versions re-queue at boot until built; combined with boot error-clearing
  this is the retry mechanism (bounded: once per boot).
- **ffmpeg default stream selection** (best-v + best-a) is intentional —
  `-map 0` would drag `tmcd`/`gpmd` data streams into mp4 muxing failures.
- **Failed probes record an empty `Probe` (kind Unknown)** — see the boot
  re-probe rule; without it a transient ffprobe failure permanently
  downgrades a video to raw-serving.
- **`nice` wrapper means the spawned binary is `nice`, not `ffmpeg`** —
  error text still says "ffmpeg failed", stderr passes through; fine, but
  don't "fix" the process name check into existence. Availability is probed
  once per process (`HAS_NICE`); a box without coreutils loses the nicing,
  not the feature.
- **A timeout needs the pipes drained on threads.** Polling `try_wait` while
  ffmpeg fills a 64KB stderr pipe deadlocks both sides — the "timeout" would
  then be the only thing that ever ends a long transcode. `tool::run` spawns
  a reader thread per pipe before it starts polling.
- **`-threads` is an output option here** (placed after `-i`): it sizes the
  *encoder's* thread pool, which is what the concurrency weight is paying
  for. As an input option it would size the decoder instead.
- **`image::load` applies no limits** — decoding must go through
  `ImageReader` + `Limits` (`load_limited`), including the probe-less
  thumbnail-shrink fallback, or the bomb protection has a second door.
- **Cache headers now depend on *why* a path was chosen**, not just on the
  path: the same original file is `immutable` when it satisfies the request
  and `no-cache` when it's standing in for a version still being built.
- **A local named `plan` doesn't shadow the `plan::` module path** —
  namespaces differ; it's valid and it's in the code. Read carefully.
- **Eviction runs under `db.read()` + `media.write()`**, the same lock order
  as `version_path`/`resolve_key`. Any new writer has to keep that order;
  std locks aren't reentrant and the reverse order would deadlock on boot.
- **`record_version` returns a path, it doesn't delete.** The task loop is
  async and the DB lock is sync — handing the file back is what keeps the
  `remove_file` outside the guard.
