# kurji — the media conversion planner

How `kurji` decides what to serve and what to build: a constraint-based
planner replacing per-field ad-hoc normalization — plus transforms
(crop/cut/ss/fps/page/sprite), quantized request space, abuse and resource
bounds, retuned defaults, an extractor registry that turns pdfs, svgs,
raws and audio into previewable images, and a serving edge that offloads bytes
to nginx, negotiates formats and tells slow builds to come back later.

Status:

- **Phases 1–6 implemented** (probe, planner, executor rewrite, atomic
  writes, retuned defaults, pre-warm; bounded external tools, weighted
  concurrency, decode limits, boot self-healing, honest cache headers;
  transforms, quantization, per-media cap + eviction, family-canonical
  codec keys, transform gating; extractor registry + capability checks,
  document/vector/raw/waveform sources, storyboard sprites, hardware
  encoders; X-Accel offload, `type=auto` negotiation, `202 + Retry-After`,
  probe-driven frontend, scrub previews, cover art).
- Deferred on purpose: decode-source selection (see §Deliberate non-goals).
- **2026-09-07** — the robustness pass (`docs/robustness_2026-09-06.md`
  §3.6): boot self-healing grew the blob store's half — an orphan sweep
  keyed on the record index, counted at once and collected past the
  history window, with a vreji row (`media_orphans`); the doors settle
  their upload temps under the index lock so a record born after its
  bytes' last tenant left still has them (MEDIA-1b), and `have` answers
  from the index so a crashed ingest heals on the next run; a delete
  mid-conversion answers its waiters with a 410 and the finished artifact
  goes at once (MEDIA-5); webp targets are fitted to libwebp's 16383 px
  ceiling at plan time, with the encoder's own backstop (MEDIA-6).
- **2026-09-08** — `docs/kurji.md`'s seam 1: pre-warm retired from
  `DB::add` and boot (an upload or an ingest now mints zero conversions on
  its own) and became purely demand-driven through the paged view's own
  pre-warm, called by the gallery's paged view and, later, a mount's
  fault-in. (Spelled `DB::prewarm` until 2026-09-09; it is
  `socket::prewarm_page` now — same signal, off the global write lock.) The
  `curated`/`kept` tier this section's "gallery" language assumed also
  retired from the record — `DB::on_the_counter` is the read now — with no
  change to what gets built or when a version is servable. The per-media
  `VERSIONS_CAP` eviction is joined by an off-by-default global cache byte
  budget (`MEDIA_CACHE_MAX_BYTES`, `DB::evict_cache_to_budget`), evicting
  least-recently-hit across every record.
- **2026-09-08** — `docs/kurji.md`'s seam 2: views stand up
  (`slepau/kurji/src/db/views.rs`) — `View { membership, layout, fence }`,
  one JSON config key on the spine (`K_VIEWS`), an op-log entry
  (`Op::ViewSet`/`Op::ViewDel`) per birth/edit/death. `DB::on_the_counter`
  now routes its `Arrival(Drop)` half through the same `Filter::matches_local`
  the general resolver uses, rather than a second copy of the match —
  `media.counted`'s `||` stays as the hand-fact bridge until seam 3's fence
  can carry a promotion as a told `fence.in_` instead. `DB::resolve_membership`
  judges kind/date/arrival/batch/folder locally and detours label/person/
  event/text through an injectable `AskLanli` — the production one
  (`db::views::lanli_resolve`) calls `POST {lanli}/resolve` with the asker's own
  forwarded cookie, and answers `Err` (never a silent subset) when lanli
  is unconfigured or down. New doors: `GET/POST /kurji/views`,
  `GET/PATCH/DELETE /kurji/views/{id}`, socket `views` (the list) and
  `views/{id}/paged` (members, `CursorQuery`'s cursor shape unchanged).
  Pre-warm still only follows a page actually rendered — a view's paged
  read pre-warms exactly the ids it answers, same discipline as the
  gallery's own paging.
- **2026-09-08** — `docs/kurji.md`'s seam 3: the fence gets its two
  verbs. `DB::fence_view` (`POST /kurji/views/{id}/fence
  {in: [id], out: [id]}`) — a drag-out always appends to `fence.out`,
  unconditionally, for every filter kind; a drop-in runs the
  write-semantics table per filter in the view's membership, writes
  the told it needs through lanli's `POST /correct` **as the person**
  (their own forwarded token), and only then joins `fence.in_`. Every
  id gets its own outcome (`FenceInResult { added, refused }`); one
  id's refusal never blocks another's. `DB::resolve_view` — the door every
  renderer (the REST doors, the socket's `views/{id}/paged`) calls —
  answers `DB::resolve_membership` minus `fence.out` and never folds
  `fence.in_` on top *(2026-09-22: the question is the whole rule, and
  `fence.in_` is the record of a told, not an exemption — `docs/kurji.md`,
  "The fence")*, so a drag-out survives a re-sweep by construction.
  `DB::view_edge`
  (`GET /kurji/views/{id}/edge` → `{in, close, near}`) is the honesty
  line, a pull surface computed fresh each call: a date range's near
  band is real days past either bound; a label/event/person's near
  band is a plain text hit through lanli's own `Text` filter that the
  exact match doesn't already cover (one extra `ask_lanli`, no new
  lanli door); kind/arrival/batch and free text carry no band at all.
  `media.counted`'s `||` in `DB::on_the_counter` was **not** retired —
  it's read as a bare `Media` predicate in call sites with no owner or
  `DB` in scope (`MediaStats`, `Entry::of`, `breakdown`'s per-record
  scan, and a pinned pre-tier savefile test), and turning it into a
  fence lookup needs both everywhere. Instead `DB::put_on_the_counter`
  shows every flip in the owner's "added by hand" view — through the
  question, not a fence *(2026-09-22: the flip writes no fence,
  `put_on_the_counter_moves_no_fence_and_the_question_reads_it`)* — and
  the boot pass that upgrades an old box's stored starter, beside
  `taken::backfill`, is `DB::reconcile_starters`
  (`DB::migrate_hand_promotions` until the two starter migrations became
  one, 2026-09-25) — so a view-based renderer agrees with the legacy
  gallery predicate from day one, on an old box included, without needing
  the person to ever open their views UI.
  Carried finding, fixed alongside: the phash (`db::probe`) was
  raster-only — a HEIC or camera raw never got one, since the probe
  pass never shells out to the external converter those kinds need.
  `probe::learn_phash_from_render` now computes one off a record's
  *first rendered display raster* (the conversion path,
  `db/task/mod.rs`'s completion hook) for exactly that gap — a no-op
  once a record already has one, or for a kind the probe pass already
  covers.
- **2026-09-08** — phase 7 wave D4: the counter's honest word, a view
  ping, and the wall audit. `MediaPatch` gained `counted: Option<bool>`
  (`docs/kurji.md`: "curated now means: in somebody's view") alongside
  the retired `tier: Option<TierKind>` spelling — `counted` wins when a
  body sends both; the web should send `counted` from here on, `tier`
  stays for an app already out there. `PATCH/DELETE /kurji/views/{id}`
  and `POST /kurji/views/{id}/fence` now broadcast `views` (scoped to
  the owner), so a rename, a delete or a fence edit reaches a second
  tab or the mount without a re-ask. `GET /kurji/views/{id}` grew an
  `after` cursor and a `members` field (up to 200 resolved ids past it,
  `more: true` past the page) — the same honest-absent rule as `count`
  — so tavla's HTTP-only tool can answer "what's in this view" through
  `DB::resolve_view` without a second door mirroring the socket's
  `views/{id}/paged`. Audited every path that can set `Media::shared`
  or open a record to a logged-out read (`DB::patch`'s wall, the
  op-log's `Op::MediaPatch` replay, `db::spine`'s boot ladder, ingest's
  two doors, `media_post`'s dedup, the librarian's hand): the wall
  (`DB::patch`, keyed on `DB::on_the_counter`) is the only place
  `shared` is ever set from a live door, and every other candidate
  either can't reach an off-counter record or already refuses. The one
  other way an attic record opens to the public — a claim from a
  publicly-declared referrer (`DB::public_readable`'s grant half) —
  predates the tier system entirely (`101cef66`, before `ff00f9d3`'s
  type-level wall existed) and is deliberate, separate, and already
  pinned (`public_claims_grant_reads_and_die_with_their_claims`,
  `a_public_claim_opens_a_kept_record_to_the_logged_out`): not a
  regression the tier's retirement introduced, and out of this wave's
  scope to close (it's chunk's note-sharing UX, not kurji's wall).
- **2026-09-08** — `docs/kurji.md`'s seam 5: the service `media` is now
  `kurji`. The crate is `slepau/kurji`, the door is `/kurji/*` — a clean
  cut, no `/media/*` alias and no deprecation window, since everything on
  a box updates together — and the env prefix is `KURJI_`
  (`MEDIA_DB_PATH` → `KURJI_DB_PATH`, `MEDIA_MEDIA_FOLDER` →
  `KURJI_MEDIA_FOLDER`).

  **The values did not move then.** `KURJI_DB_PATH` still pointed at
  `node/media.db.json`, and the folders were still `node/media` and
  `node/media_cache`, on purpose: `common::utils::pool_dataset` derives a
  box's pool dataset name from the DB file's *filename*, so renaming the
  file would boot a fresh empty spine and orphan every sealed head the box
  already has — a blank gallery, which is data loss, not a rename. Same
  reason `MEDIA_FOLDER`/`CACHE_FOLDER` keep their base names and the vreji
  rows stay `media_*`; `slepau/talebox/tests/it/config_audit.rs` pins it.
  The throwaway lanes were the exception, honestly: `scripts/stack.nu`
  derives `DB_PATH` from the service name, so a stack/e2e/drill/fed box
  really did carry a `kurji` dataset — and its home is wiped at the start
  of every run, so there is nothing there to orphan. Moving real data at
  rest was its own migration seam, and nobody had asked for it.
  *(Superseded 2026-09-11, below.)*
- **2026-09-11** — the dataset follows the service. `POOL_DATASET` is
  `kurji`, and `KURJI_DB_PATH`/`KURJI_CACHE_PATH`/`KURJI_DB_BACKUP_FOLDER`
  are `kurji.*`; D4 named the dataset outright, so the file name was free
  to move, and the clean-install rule means there are no heads under
  `media` to orphan. The serving folders and the vreji rows keep their
  names, and `DATASET_ALIASES` still reads the retired spelling.
  `slepau/talebox/tests/it/config_audit.rs` pins the dataset as `kurji`.

- **2026-09-09** — the hardening pass (`docs/kurji.md`,
  "Hardening (2026-09-09)"). Nothing
  the planner *decides* moved; what moved is where the deciding happens and
  what it costs. The serving path is read-only now: a bare `/kurji/{id}` and
  a keyed version both resolve under the DB's **read** guard
  (`resolve_default_read` / `resolve_version_read`, `ReadResolved`), and the
  write guard is taken only to queue a build that doesn't exist yet — the
  hit's redb write transaction is off the request path entirely (P2/P3).
  The cache-budget pass stopped being an O(corpus × planner) scan per
  finished conversion: a running conversion-byte total short-circuits it,
  and a box that really is over budget scans at most once per
  `EVICT_DEBOUNCE_SECS` (P1; what it evicts, and never evicts, is
  unchanged). A completion no longer decodes or fsyncs on the async loop —
  the phash a raw/heic learns from its first render runs on the blocking
  pool that just wrote the file, and a batch of completions shares one
  `persist_barrier` (P4). The conversion reads its source **once**: the
  record's own blake3 and size are reused instead of re-hashing the file,
  and the probe's decode is handed straight to the raster pass instead of
  each doing its own (P6). Artifacts fsync before they are named, and the
  directory that holds the new name is fsynced too (R2/D3), so power loss
  can no longer pin a truncated artifact under an immutable URL. The boot
  reaper spares the sliced door's `ingest_<hex>.part`/`.off` pair, which
  *is* the resume point of a multi-gigabyte upload (R9).

Sections tagged *(P4)* / *(P5)* / *(P6)* below are **as built** unless they say
otherwise.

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
| Content transforms | `crop`, `cut`, `ss`, `page`, `sprite` | Change the *identity* of the content. Must match **exactly** — an uncropped artifact never satisfies a crop request, no matter its quality. |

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

`FileMeta.probe: Option<Box<Probe>>` (`db/probe.rs`), captured once:

```rust
pub struct Probe {
    width: Option<u32>, height: Option<u32>, // display space (EXIF applied)
    duration: Option<f32>,                   // seconds, from ffprobe format
    c_v: Option<String>, c_a: Option<String>,// ffprobe codec names ("h264")
    b_v: Option<u64>, b_a: Option<u64>,      // bits/second, per stream
    fps: Option<f32>,   // parsed from avg_frame_rate "30000/1001" (P4)
    pages: Option<u32>, // documents, from pdfinfo (P5)
    has_audio: bool,
    kind: SourceKind,   // Raster | Raw | Vector | Video | Audio | Document | Unknown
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
- **Kind detection** is a fallback chain: mime → content sniff (`<svg`) →
  *(P5)* tool attempt — a "raster" whose dimensions can't even be measured is
  recorded as `Raw` for an external decoder, which is exactly how a DNG, NEF or
  ARW wearing a tiff header gets found (`infer` sees the same tiff magic in
  all three). `Raw` covers heic/avif too, and carries **no dimensions**: there
  is no cheap way to measure one, and nothing downstream needs it (see the
  substitution floor).
- **Documents** record only `pages` *(P5, via `pdfinfo`)*. A page has no
  intrinsic pixel size, so recording dimensions for one would invite
  tightening a render bound against a number in points.
- **Failed probes are recorded as an empty `Probe`** so boots don't retry
  forever. Trap: empty means `kind: Unknown`, which normalizes every
  constraint away → such media serve raw originals. Boot therefore *forgets*
  a probe whose recorded kind contradicts the mime type (`heal()` in
  `db/def.rs`, on load) and the sweep re-probes it — a transient ffprobe
  failure must not permanently downgrade a video. "Contradicts" is
  `SourceKind::agrees_with`: sniffed kinds the mime *can't* know about are not
  contradictions and survive — svg served as `text/plain`, and *(P5)* `Raw`
  recorded for an `image/*` mime, which would otherwise be re-probed to the
  same answer on every single boot.
- Persisted with `#[serde(default)]`: old savefiles load, missing probe →
  conservative legacy path, heals at first conversion.
- **`phash` (2026-09-08, `docs/lanli.md` media ask #5)**: a 64-bit dHash
  of the display-space raster, decoded in-process. Keyed off the
  content hash like everything else here (`Probe` lives on `FileMeta`,
  which is per-`b3`), so it's computed once and never recomputed for
  the same bytes. Gated by a `phash_read` flag, same shape as
  `date_read`/`tags_read`: an old record gets one re-sweep visit and is
  never retried forever. Carried to lanli as `FactsRow.phash`.
  Originally computed only for `SourceKind::Raster` at probe time — a
  raw or heic's picture lives behind an external converter the probe
  pass never shells out to, so most of a phone library (HEIC) and every
  camera raw went without one, starving lanli's near-dup seam. Fixed
  2026-09-08 (`docs/kurji.md` seam 3's carried finding):
  `probe::learn_phash_from_render` computes it off the record's first
  *rendered* display raster instead — the conversion path
  (`db/task/mod.rs`'s completion hook) calls it the moment a build
  produces an `image/*` output for a `Raw`-kind record with no phash
  yet. The probe-time path is untouched for what it already covers.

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
   keys too. *(P5)* `page=0` drops out here as well — it's what a plain render
   does anyway, which is also what keeps the pre-warmed pdf poster public (a
   key with no transform isn't gated).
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
   - `page` *(P5)*: `≥ pages` → `Invalid`. Unknown page count (no `pdfinfo`)
     means no clamp — the tool complains instead.
5. **Quantize** *(P4)* — snap bounds up to ladders (next section). Runs
   *before* tightening so tightening's output is final. Also runs on the
   probe-less path — quantization needs no measurements.
6. **Tighten against the (cropped) source** — drop what reality already
   satisfies:
   - `max` ≥ source dims → dropped; when `crop` is present, tighten against
     the *cropped* dims (the crop is the new reality). *(P5)* **Scalable**
     sources (vector, document) have no dims to tighten against — `max` *is*
     the render size — so instead it's clamped **down** to the top of the
     dimension ladder (4000). That clamp is a resource bound, not a
     canonicalization, so it also applies on the probe-less path: `max=100000x`
     on an svg is a ten-gigapixel decode bomb, not a request.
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
| Raster, Raw *(P5)* | `type(image/*)`, `max`, `crop` | codecs, bitrates, `cut`, `ss`, `fps`, `page`, `sprite` |
| Vector | `type`, `max` (**never tightened** — no intrinsic resolution; `max=4000x` on an SVG is a real render size) | codecs, bitrates, all transforms |
| Video → video | `type`, `max` *(P4 — previously stripped)*, codecs, bitrates, `crop`, `cut`, `fps`, `c_a=none` | `ss`, `page`, `sprite` |
| Video → image (thumbnail) | `type`, `max`, `crop`, `ss` | codecs, bitrates, `cut`, `fps`, `page` |
| Video → image with `sprite` *(P5)* | `type`, `sprite` | everything else — the tile width *is* the scale and the sheet always covers the whole media |
| Audio → audio | `type`, `c_a`, `b_a`, `cut` *(P4)* | video fields, `max`, `crop`, `ss`, `fps`, `page`, `sprite` |
| Audio → image (waveform) *(P5)* | `type`, `max` | everything else — a waveform is a picture of the *whole* track, so no seek and no trim |
| Document *(P5)* | `type`, `max`, `page` — and for `type=text/plain`, `type` alone: `page`/`max` are meaningless for a whole-document read and are stripped by the gate | codecs, bitrates, `cut`, `ss`, `fps`, `crop`, `sprite` |
| Unknown | `type` only | everything else |

`crop` is stripped for documents on purpose: crop coordinates would mean
different things at different render sizes, and the render size is a *bound*.

`type` survives the Unknown row so `build()` can say *why* a request is
impossible (`"Can't convert from unknown type 'application/zip'."`) instead of
silently serving the original for `type=image/webp`. Constraints that *do* get
stripped collapse to `ServeOriginal`, which is the right answer for them.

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

Why these dimension anchors: the frontend's real queries are `125_2`
(the dense tile's counted cell — `web/common/utils/media.js`'s `poster_q_box`
scales `poster_q`'s rung to the box's own 34–46px, so `125_2` is the field's
own key), `500_2`
(the gallery grid, every kind's poster rung — `web/common/utils/media.js`'s
`poster_q`) and `1000_2` (the video stage's poster) — the ladder must contain
them exactly, because they are the highest-volume requests in the system and
the gallery multiplies its choice by N items per page. The poster path names
them as `IMAGE_LADDER` — a *subset* of this ladder (125/500/1000/2000), with
no `250`: every rung it can name is a policy pre-warm, and the `250` is the
attic thumb door's own, built on demand behind its `202`. A power-of-two ladder
anchored elsewhere (e.g. 400/800/1600) would silently bump every gallery
thumbnail to 800_2 — 2.6× the bytes on the hottest path. Doubling steps keep
the ladder at 6 values; overshoot is bounded at one step (≤4× pixels, ≤2×
linear) and only ever *up in quality*, never above the source.

Why round up and not down: `max` is a display hint. Rounding down degrades
what the user sees; rounding up costs bytes but browsers downscale
invisibly. Up preserves intent.

The callers that want the rung *under* their number ask for it before
the planner sees a key: the attic's thumb door (`attic::thumb_version`,
`?max=`) and, for the dense grid's counted tiles, the client's own
`poster_q_box`/`poster_rung` (`web/common/utils/media.js`, the thumb door's
`thumb_max` shape over the pre-warmed poster rungs). Their surfaces are 40px
rows, 34–46px cells and 170–270px rows. There, up is
the wrong bias — `max=128` would build `250_2`, 4× the pixels the cell
paints — so both snap their ask down with `plan::rung_at_most` and
never above the door's own default (`500_2`, the browse flow's own look, which
is what the thumb door always answered). A door or a cell naming rungs, not the ladder
changing its mind: the keys they mint are `125_2`/`250_2`/`500_2`, which
the rest of the system already shares.

Quantizing before tightening keeps normalize idempotent: ladder values map
to themselves, and tightening either keeps a ladder value or drops it.

Transforms **cannot be quantized** — `crop=800x600+10+20` and `+11+20` are
legitimately different content. Their key space stays unbounded, which is
why they're policy-gated instead (see "Bounded resources"). *(P5)* `sprite`
is a transform for the same reason and gets the same treatment, but its
*sampling interval* is derived from the duration rather than requested — which
makes every `sprite=160` request for one media land on one artifact:
quantization by construction.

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
     a thumbnail can't answer a full-size request. *(P5)* When the source has
     no pixel count to bound with — a scalable render, or a raw whose dims were
     never measured — the floor comes from the **request's own** `max`
     instead. Without that, a 125px page image would satisfy every larger
     request forever and the right artifact would never get built.
3. Neither → **build** (`Remux` when only the container differs and the
   codec pair is legal in the target container; else `Transcode` with
   container/codec defaults filled in so the key is fully specified).

*(P5)* `build()` starts with the **capability check**: no converter for this
kind on this box → `Invalid`, never a recorded error, so installing the binary
makes the request work at the next restart. It also refuses targets it cannot
encode (`type=image/avif` — `ImageFormat::from_mime_type` claims it, the codec
isn't compiled in; `type=image/svg+xml` — nothing rasterizes *to* a vector), and
fills `type=image/webp` in for kinds whose only possible artifact is an image
(document, vector, raw, audio waveform). Finding any of that out inside a worker
would record an error on the version instead of answering 400.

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
  metadata; caching it would just be a bug with persistence. Immediate 400
  *(P5: `media_get` maps an unsatisfiable version to `400 Bad Request` with the
  reason as the body; it used to answer 500, which tells browsers, proxies and
  monitoring that we're broken and the URL is worth retrying)*.
- **Executor failures are recorded** on the version entry and replayed on
  request (protects against retry-hammering a crashing conversion).
- **Recorded errors are cleared at boot** — a disk-full or OOM yesterday must
  not poison a version forever. Cost: one retry per broken file per boot,
  bounded and acceptable. (Same principle as the *(P5)* capability rule:
  "no converter on this server" is an `Invalid`, not a recorded error, so
  installing the tool later Just Works.) Implemented by *dropping* the failed
  version entry rather than nulling its error string: a failed entry has no
  file, so "no artifact, no entry" keeps the index honest and the request
  re-plans from scratch.
- **Deleted mid-build** *(MEDIA-5)*: `DB::del` purges the record's queued
  conversions and answers their waiters (`media_get` says `410 Gone`, "That
  file was deleted while I was converting it."); a build already running
  finishes into nothing, and the task loop removes the artifact it made
  instead of leaving it for the next boot's `cache_sweep`.

### Properties pinned by tests

- **Idempotent**: `normalize(normalize(x)) == normalize(x)` — including
  quantization and transforms, and on the probe-less path.
- **Canonical & finite**: equivalent requests produce one key; the entire
  quality-constraint space per media is enumerable (ladder × ladder × codec
  families × types).
- **Never-worse**: no upscaling, no lossy re-encode when the original
  qualifies, no bitrate above source, no fps above source.
- **Transform-exact**: artifacts differing in any transform field never
  substitute for each other (one test per field — `crop`, `cut`, `ss`, `page`,
  `sprite` — plus the tuple test).
- **Convertible-or-honest** *(P5)*: every kind either has an opener on this box
  or answers `Invalid`; tests that depend on a tool assert against
  `extract::supports`, so the suite is green on a box without poppler and
  meaningful on one with it. Real extractions (pdf page, svg render, waveform,
  sprite sheet) run end to end where the tools exist.
- **Total**: every request maps to exactly one plan.
- **Round-trip**: every field survives `Version → VersionString → Version`
  unchanged, so a key always describes its artifact exactly.

## Pillar 3 — The executor *(as built through P5)*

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
    orientation, ever. *(P5)* That pass (`raster_pass`) is the last stage of
    **every** image build — see the extractor registry.
  - *(P5)* **Storyboard sheet** (`sprite=160`): one filter graph,
    `fps=1/N,scale={tile}:-1,tile=10x10` with `-frames:v 1`, where `N` comes
    from `plan::sprite_interval` so planner and executor agree on what the key
    describes. It returns *instead of* the ordinary graph rather than composing
    with it (the gate has already stripped everything that would try), and it's
    charged a full encode's worth of slots — the output is one image, but
    producing it decodes the whole video.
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
- **Encoder selection is an executor decision** *(P4 keys, P5 hardware — as
  built)*: version keys name codec *families* (`c_v=h264`), and
  `extract::video_encoder` answers which encoder builds one —
  `plan::encoder_for` (`h264` → `libx264`; `copy` and unknown names pass
  through) unless the box proves it can do better. Same artifact contract,
  several× the throughput — the Jellyfin lesson, minus the per-session part.
  Hardware encoders trade quality-per-bit for speed, which is the right trade
  for capped-bitrate viewing copies (and exactly the wrong one for archival —
  originals are never re-encoded anyway).
  - **Probed by doing**: one real 1-frame encode with the exact flags a
    conversion would use, memoized per family. `ffmpeg -encoders` only proves
    the *build* has the code — not that the box has the silicon, the driver, or
    the permissions on `/dev/dri`.
  - Candidates, in order: `{family}_vaapi` for each `/dev/dri/renderD*`, then
    `{family}_nvenc`. VAAPI needs `-vaapi_device` opened *before* the input and
    `format=nv12,hwupload` appended to the filter graph (software filters first,
    then hand the frames to the GPU); NVENC takes software frames directly.
    **QSV is deliberately absent**: on Linux, Intel hardware is reachable
    through VAAPI, and a third code path buys nothing.
  - `MEDIA_HW_ENCODE=0` keeps everything on the CPU.

### Extractors *(P5, as built)*

`db/extract.rs` answers "who opens this?" and the executor answers "how do I
drive it?" — that split is the whole registry:

| Opener | Kinds | Driven as |
|---|---|---|
| `Image(format)` | Raster, in-process | decode → `raster_pass` |
| `Tool("pdftoppm"\|"mutool")` | Document | `-png -singlefile -f N -l N [-scale-to S]` |
| `Tool("pdftotext")` | Document, for `type=text/plain` | `-enc UTF-8 <in> <out.part>` — the whole document's words, one form feed between pages |
| `Tool("rsvg-convert"\|"resvg")` | Vector | `-w S` (width alone keeps the aspect) |
| `Tool("heif-convert")` | Raw (heic/avif) | decode at native size |
| `Tool("dcraw_emu")` | Raw (camera) | `-w -q 0 -T -Z out.tiff` — `-Z` or libraw writes next to the *original* |
| `Tool("magick")` | fallback for all of the above, and for rasters the in-process decoder can't read (psd, jxr…) | `magick in out` |
| `Ffmpeg` | Video, Audio | frames, sheets, waveforms |
| `None` | Unknown, or the binary isn't installed | `Invalid` at plan time |

Every one of them writes an **intermediate** (`<out>.part.png`, or `.tiff` for
dcraw) which then goes through the *same* `raster_pass` as an ordinary image:
crop, resize to `max`, encode to the requested type. That costs one extra
decode+encode versus a bespoke pipeline per kind, and buys exactly one place
where size, crop and format are decided — the alternative is five
implementations of `max` that drift. The intermediate is always deleted, and its
name can't be mistaken for a final artifact (those are bare hashes), so a crash
mid-extraction leaves something `cache_sweep` reaps.

Audio waveforms are ffmpeg's `showwavespic=s={w}x{h}`, sized 5:2 from the bound
(`waveform_size`; the gallery's widest tile, `web/common/utils/media.js`'s
`AR_MAX`) — the shape of the thing being drawn — and then held to the
bound by the raster pass like everything else. Untrusted-input tools (poppler,
libraw, ImageMagick) run under the P3 harness: `nice`, no stdin, captured
stderr, wall-clock kill.

## Transforms *(P4–P5, as built)*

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
| `page` | `page=2` (zero-based) | transform | `u32`; `page=0` normalizes away, `page ≥ pages` is `Invalid` |
| `sprite` | `sprite=160` (tile width) | transform | `u32`; 10×10 scrub-preview grid, interval derived from duration |
| `strict` | `strict=1` | flag on `type` | `bool`; exactly the `type` asked for, so the original never answers in another format — the librarian's jpeg ask |

One value is *not* a constraint: **`type=auto`** *(P6)* is resolved from the
request's `Accept` in `media_get` and never reaches a `Version`, because a key
that means "whatever that client wanted" isn't a key.

Almost no frontend work: `store.js` query helpers are generic
`encodeURIComponent` passthroughs (`+` and `%` in values survive), and
`Details.svelte` already exposes a free-form query box. A hand-typed URL is
forgiven too: a bare `+` in a query string decodes to a space, so `Crop`
accepts spaces as offset separators.

The one exception is `Media.svelte`'s poster URL, which had to gain `&ss=1` to
match the pre-warmed key — a poster the frontend doesn't ask for is a poster
nobody sees, and a mismatched key means two frame grabs per video. Transform
equality is exact by design; that cuts both ways. *(P6)* Every media key the
frontend spells out is now a pre-warmed one or a ladder value, in
`Media.svelte`, `UserImg.svelte` and both copies of the chunk markdown embeds —
see the endgame section. *(2026-09-22)* The gallery's own ask was the straggler:
it asked the plain `500_2` for every kind, which is a key nothing builds for a
video (and a plain, routinely-black frame 0). It is now per kind — the plain
rung, or the video's `500_2&ss=1` — in one pure place (`web/common/utils/
media.js`'s `poster_q`), and the video's policy pre-warms that rung back
(below), so the client's key and the table agree instead of drifting.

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
- **`page=0` and `ss=0` behave the same way** *(P5)*, and for the same reason:
  the pdf poster is the first page, a *transform-free* key, so an anonymous
  viewer isn't gated out of the thing we pre-warmed for them.

## Bounded resources *(P3–P5, as built)*

The serving endpoint is public (`media_get` does no ownership check — media
URLs are shareable by design) and it queues compute. That's an unmetered
public API for CPU and disk unless bounded deliberately:

| Surface | Bound |
|---|---|
| Quality request space | ✅ *(P4)* Finite by quantization → **public may trigger builds** (bounded per media by the ladders; the common ones are pre-warmed anyway). Optional refinement: public-triggered builds queue at priority 0 instead of 10. |
| Transform request space | ✅ *(P4)* Unbounded by nature → **creating** a transform-bearing version requires an authenticated non-`public` user (403 on the `Queue` branch of `media_get`). **Serving** an already-built one stays public — share links keep working because the owner built the artifact by previewing it. Exempt: versions the media's *own* policy wants (`DB::wants` → `protected_keys`), because the `ss=1` poster is a transform we requested, and 403-ing an anonymous viewer who merely arrived before the pre-warm finished is worse than making them wait. |
| Versions per media | ✅ *(P4)* Hard cap (`plan::VERSIONS_CAP` = 64) as backstop, enforced in `DB::record_version` — the single place a finished conversion lands. On insert past the cap, evict the entry with the lowest `count` (tie: largest bytes — free the most disk), never a default key or the just-inserted one; its cache file comes back to the task loop to be deleted off the runtime. Protected keys are resolved *through the planner* (`protected_keys`), because a stored default (`c_v=h264&…`) and the fully-specified key it builds aren't the same string. **2026-09-08**: the same call also runs `DB::evict_cache_to_budget` — a cache-dir-wide byte budget (`MEDIA_CACHE_MAX_BYTES`, `0` = off), evicting least-recently-hit versions across every record, never a protected key, until back under budget. |
| `VersionInfo.count` | ✅ Bumped in `resolve_key` — the one path every artifact hit passes through — under the *media's own* write lock (the DB-level lock stays read-only; `_tick`'s once-per-boot resolution noise is negligible). Eviction needs real usage data more than it needs elegance. |
| Image decode | ✅ `image::Limits` on every decode (1 GiB alloc, 32k per side; `convert::load_limited`) + source ceiling (>250MP raster → `Invalid` at *plan* time — rejected in the pure layer, not deep in a worker). The ceiling is checked where the plan would *build*, after the artifact search, so serving the original or an already-built version still costs no decode. A 60000×60000 PNG bomb was a process-OOM for every route in the binary. |
| WebP dimension | ✅ *(MEDIA-6)* libwebp aborts past 16383 px on a side (`plan::WEBP_MAX_DIMENSION`) — a legal panorama well under the pixel ceiling used to take the conversion thread down and be retried, to the same end, every boot. `normalize` fits every `image/webp` target inside it (the fitted `max` is the key, idempotent like every other step); `save_webp_lossy` downscales as a backstop for a source the planner couldn't measure. |
| Blob orphans | ✅ *(MEDIA-4)* A blob in the fanout no record holds (`by_hash`) is an orphan — a crash between a land and its add. `def::orphan_sweep` runs with the boot sweeps, before the conversion service: counted at once, collected past `MEDIA_HISTORY_WINDOW_SECS` (the anchor's invariant: GC's grace ≥ the history window); an empty index removes nothing (a lost spine, not a store of leftovers); the counts ride a `media_orphans` vreji row. `ingest::have` answers from the index, so an orphan is asked for again and gets its record back on the next run. |
| Decode concurrency | ✅ *(MEDIA-3)* A still's slot price is its source pixels: ⌈pixels / 16 MP⌉ (`task::SLOT_PIXELS`), at least 1, at most `cpus` — so with the budget of `cpus` slots the aggregate decode peak is bounded at ~cpus × 128 MB (8 bytes a pixel: the RGBA decode plus the webp encoder's copy; 2 GB on a 16-core box). A 12 MP phone photo costs one slot, a 48 MP one three, the 250 MP ceiling every slot on a 16-core box (it runs alone). Unprobed stills cost one until the probe sweep sizes them; video/audio keep their `cpus / 4` share. Before this every raster cost one slot: sixteen 2 GB decodes at once. |
| External tools | ✅ `db/tool.rs`: every spawn gets `nice -n 10` (rebuild storms must not starve the web server), stdin `/dev/null` + ffmpeg `-nostdin` (never block on a tty), stdout/stderr captured (a 64 KiB prefix each — the rest is drained and discarded, so a corrupt source's per-frame error output can't buy unbounded RAM), and a **wall-clock kill** — `60s + 6×duration` capped at 1h for transcodes, `60s + duration` for remuxes (a faststart rewrite of a multi-GB camera file still moves real bytes), 60s for thumbnails, 15s for ffprobe. Generous multiples — the point is "never wedged forever", not tight SLAs. Poll `try_wait` + kill; no new dependency. |
| Recorded errors | ✅ Cleared at boot (see error lifecycle) — bounded single retry, no permanent poison. |
| Failed probes | ✅ Re-probed at boot when recorded kind contradicts mime (transient ffprobe failure must not permanently downgrade a video to "serve raw"). |
| Render size | ✅ *(P5)* Scalable sources (vector, document) have no source dims to tighten a bound against, so `max` is clamped **down** to the ladder's top (4000) — with or without a probe. `max=100000_2` on a 2 KB svg would otherwise be a ten-gigapixel render, and the `image::Limits` on the *intermediate* would only catch it after poppler or rsvg had already allocated it. |
| Extraction | ✅ *(P5)* Every extractor is a `db/tool.rs` spawn: nice, no stdin, captured stderr, 60s wall clock for one page/frame/render, `60s + 6×duration` for the ones that decode a whole media (waveform, storyboard sheet). Missing binary → `Invalid` at plan time, so an absent tool costs zero spawns. |
| Held connections | ✅ *(P6)* A cold build predicted past `plan::LONG_BUILD_SECS` gets queued and answered `202 Accepted` + `Retry-After`. The route's own timeout is 600s and the concurrency limit is 100, so a rebuild storm used to be able to hold every slot waiting on ffmpeg. |
| Download tasks | ✅ *(P6, opt-in)* With `MEDIA_XACCEL`, a resolved file is handed to nginx's `sendfile()`; a slow client on a 2 GB video then costs an nginx connection instead of a Rust task streaming 64 KiB at a time. |

Quota note: hard-linked versions record `size = 0` (correct — a hard link is
not new bytes) while a cross-volume *copy* records its real size, which means
version *count*, not size, is the meaningful per-media abuse metric on a
single volume. Hence the cap above.

## Defaults, retuned

| Criteria | Value | Reasoning |
|---|---|---|
| `image` | `type=image/webp&max=2000_2` | Bare `/kurji/{id}` is a *viewing* link (the gallery passes its own query). 2000 is the ladder value at "full-screen viewing"; small/webp uploads collapse to original. (Was 1600_2 in phase 2 — 1600 quantizes to 2000 anyway; store the canonical.) |
| `video` | `type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k` | Matches what phones upload: h264/aac-mp4 collapses to original; iPhone MOV remuxes; ProRes/VP9 transcode under a ceiling. The `b_v=2M` ceiling tightens away on a 1.5Mbps phone clip but bites a 50Mbps camera file — one default that is simultaneously a passthrough and a compressor, decided per-file by data. Bitrate–resolution pairing completes it: bitrate-forced transcodes of 4k sources land at 1080p-class instead of starving 4k at 2M. (`c_v=h264` is the P4 family-canonical form; the phase-2 stored `libx264` normalizes to it.) SVT-AV1 remains available on request; as a *default* it's the priciest encode for the worst hw-decode support. |
| `audio` *(P4)* | `c_a=aac&b_a=256k` | flac/wav/ogg get web-safe versions (Safari can't do ogg); aac ≤256k collapses to original. 256k not 128k: re-encoding a 256k m4a down to 192k is quality loss + CPU for marginal bytes — audio is small, don't chase it. |
| `audio/mpeg` *(P4)* | `""` (serve original) | mp3 plays everywhere; mp3→aac is a lossy→lossy transcode with zero compatibility gain. Depends on the lookup fix below. |
| `application/pdf` *(P5)* | *(none)* | Browsers render pdfs natively, so bare `/kurji/{id}` serving the original **is** the right viewing experience. Only the gallery poster is built (pre-warm below). |

**Lookup fix** ✅ *(P4)*: `default_version` matching used `HashMap` +
`find_map` — with both `audio` and `audio/mpeg` present the winner was
nondeterministic. It now picks the **longest matching criteria**
(`TaskCriteria::specificity`). `initial_versions` needs no such fix: it unions
every matching entry rather than choosing one.

Pre-warm (`initial_versions`) mirrors the defaults so a viewer never eats the
full original: image default **plus the `1000_2` middle rung** (the srcset
candidate a DPR-2 grid cell actually picks — without it the browser's only
honest choice ≥ its need was the 2000² artifact, 4× the pixels, for every cell
on every phone) **and — since 2026-09-25 — the tile's own `500_2`**, the key
every picture's tile asks (`poster_q`; before it, a fresh image's first look
was a cold derive per cell, with a sibling rung standing in meanwhile) **and
— the same day — the dense tile's `125_2`**, the rung a *counted* cell's
own box lands on (`web/common/utils/media.js`'s `poster_q_box`, over the four
pre-warmed poster rungs; `Field.svelte`'s 34–46px cells), where the gallery's
`500_2` was 30–50× the pixels the cell can paint — and, for the field's
*attic* wing, the thumb door's own small rung (`attic::THUMB_SMALL`,
`max=125_2`, and `max=125_2&ss=1` for a video): the key a cell asks, by
content hash, for a picture the counter doesn't hold
(`GET /blob/{b3}/thumb?max=125`). The counted cell's gain is pixels it never
held; the attic cell's was a cold derive the first time anything looked at the
grid, and the rung it built was evictable besides: a key no record's policy
names is the first thing the cache's LRU takes. The poster rungs are exactly
these four (125/500/1000/2000 — the `250` between them is the attic thumb
door's on-demand rung, deliberately not pre-warmed, and no poster ask names
it). Video poster
`type=image/webp&max=1000_2` (+`ss=1` in P4) + video default, and — since
2026-09-22 — the gallery's own rung for a video,
`type=image/webp&max=500_2&ss=1`: a tile is not a stage (500 is the rung the
gallery asks, and the attic door's own video thumb key), and the `ss=1` is what
keeps the tile from being a plain, routinely-black frame 0. Normalization makes
pre-warm free when the upload already qualifies — no task is even queued.

**2026-09-08 — kurji seam 1: pre-warm turned demand-driven.** `DB::add` and
boot's `From<DBData> for DB` no longer call this pass eagerly — a birth, a
boot or an ingest mints **zero** conversions on its own. `socket::prewarm_page` is
the only door (`DB::prewarm` until 2026-09-09, when the hardening plan's P2
took the pass off the global write lock): the gallery's paged socket view
calls it with the ids of the page it just answered (background priority),
and a mount's fault-in is the same signal from the other surface (`docs/kurji.md`, "the scheduling job —
survives, keyed by demand instead"). Every "pre-warmed" reference below still
describes *what* gets built — `initial_versions`' key set is unchanged — just
not *when* anymore.

*(2026-09-22)* — one more caller, because a drop is a demand signal of its
own: `media_post` queues the record's own policy rungs as the file lands
(the same `socket::prewarm_page`, background priority, only what is
missing), so the tile a freshly dropped file becomes paints from a
pre-warmed rung instead of waiting out a cold derive. Birth, boot,
promotion and the whole-home ingest still mint nothing on their own.

*(2026-09-25)* — and the **facts door** is one too: `GET /facts/mine` is the
room's snapshot (`docs/room.md` §2), one row per cell the field draws, and a
row the counter doesn't hold is the thumb door's own client. So the page
queues the small rung for the ids it is about to render
(`attic::prewarm_thumbs` — the door's key, the pre-warm's lane, priority `0`)
instead of leaving each cell to a cold ask. It is the *page's* pre-warm and
never a sweep: a page of a hundred rows queues a hundred rungs, and one whose
rungs are all built takes no write lock at all. The whole-home ingest is
still silent — this is the ask a rendered page already is.

*(P5)* Kinds with no viewing default of their own still appear in the gallery,
which asks **every** media for its poster rung — so `type=image/webp&max=500_2`
is what gets pre-warmed for audio (waveform) and pdf (first page) — and, since
2026-09-25, for a picture's own tiles (its entry above gained the same key) —
and *(2026-09-22)* for a video that same rung's `ss=1` frame, because a video's
plain frame 0 is routinely black: the gallery's ask is per kind
(`poster_q`), and the table pre-warms exactly what it asks. Neither an audio
nor a pdf has a *thumb* — `attic::thumb_version` answers `None` for both (a
waveform and a first page stay glyphs in the attic) — so the thumb door's own
`125` is deliberately absent from their entries and a facts page queues
nothing for them.
Matching the gallery's key rather than inventing a poster size is the entire
reason those uploads become first-class gallery items with **zero frontend
change**: a pdf and an mp3 used to render as a broken `<img>` with a retry
button. For video the pre-warm *is* the frontend's key for the same reason —
the zero-change half was the client's, and the tile was asking a key nothing
built.

heic and camera raws need no new entry at all: their mime starts with `image`, so
the image default already covers them — it just never worked before, because
nothing could decode one.

Policy is code, not data. `default_version`/`initial_versions` used to live
in `DBData` (and then the spine's config table), which froze the initializing
binary's defaults into every box forever — with no endpoint or UI to change
them, that wasn't configuration, it was drift: the frontend's `IMAGE_LADDER`
ships in the same binary as the backend and the savefile copy was the one
thing that could (and did) make them disagree. They're `lazy_static`s in
`db/mod.rs` now; the spine drops its stale rows at the next load. Every
deployment tracks the shipped defaults: a retune converges existing libraries
on their next page (`socket::prewarm_page` queues only what's missing —
background priority, once per record; a birth, a boot and an ingest mint
nothing since 2026-09-08, no `tick_all` since then either). Old cached
artifacts stay valid either way — the ½-floor serves legacy
`1600_2` artifacts for new `2000_2` bounds instead of stampede-rebuilding.
One residual, named (2026-09-07): `allow_public_post` (a setting) and the
public-claim grants `public_sources` (journaled like claims) still ride the
`Data` blob with the records — the shape auth's settings just left
(`docs/persistence.md`, law 4: policy is code, config is a CLI away, data
is neither). Nothing turns the first from a stopped box, and a pool-head
restore carries both along with the records; the spine's config table is
where the setting goes when kurji gets the same pass.

## Performance *(P3–P6, as built)*

1. **Weighted concurrency.** `conversion_service` ran up to the box's CPU
   count blocking tasks — but ffmpeg self-threads, so N videos ≈ N×cpus
   threads of oversubscription. Weight: raster/thumbnail = 1, video/audio =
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
   artifacts; `no-cache` when we're standing in for one. (`immutable`
   also kills revalidation requests on back/forward navigation.) The
   serving door reads that bit off `resolve_default_read`'s answer
   now — a `Serve` is final, a `StandIn` or a `NeedsBuild` is not (the
   hardening plan's P3, which took the bare URL off the global write
   lock). `default_version_path` still returns the flag alongside the
   path for the callers that have no use for the split.
6. **`sendfile()` instead of a streaming task** *(P6, opt-in)*: with
   `MEDIA_XACCEL` set, item 3 stops being the hot path — nginx pushes the
   bytes from the page cache and answers ranges itself. The `ReaderStream`
   path stays, because it's what serves `type=auto` and what serves
   everything on a box without the nginx side.
7. **Fewer artifacts per media, for free** *(P6)*: the frontend's `srcset`
   candidates and the chunk markdown embeds are now exactly the pre-warmed
   keys and ladder values. A note with a picture in it used to queue three
   off-ladder image builds and (for video) a whole extra vp9 encode; both
   are now cache hits on something pre-warm already made.

### A cold derive's four seconds *(measured 2026-09-22)*

FEEL-2 (`docs/ui/audit_feel.md`) named the felt cost — a freshly dropped
record's picture takes 3.5–4 s between arriving and the poster key having
anything to serve — and the pictures wave closed the *ask* half without
asking where the seconds go. They are the **codec**, and the multiplier is
the dev profile: `[profile.dev]` carries no `opt-level`, so every pixel
loop a derive runs is compiled unoptimized.

The instrument is this crate's own test plumbing: two `#[ignore]`d
harnesses beside the code they measure. They fall back to a deterministic
drawn JPEG (`PROFILE_MP`, 12 MP), so the shape reproduces anywhere; the
numbers below come from real one-photo files:

```sh
magick -size 4032x3024 plasma:fractal -blur 0x1 -quality 88 photo-12mp.jpg
magick -size 6000x4000 plasma:fractal -attenuate 0.35 +noise Gaussian \
  -quality 95 photo-24mp-noisy.jpg

PROFILE_PHOTO=/path/photo.jpg \
  cargo test -p kurji --lib profile_a_cold_derive -- --ignored --nocapture
PROFILE_PHOTO=/path/photo.jpg \
  cargo test -p kurji --lib profile_a_fresh_drop -- --ignored --nocapture
```

`profile_a_cold_derive` times the drop door's own steps (the hash, then
the probe whose decode yields the phash) and builds each pre-warm rung
through `transcode`, the call the conversion service makes.
`profile_a_fresh_drop` lands a photo the way `media_post` does — blob,
hash+meta, probe, add, the drop's own `socket::prewarm_page` — then asks
the tile's key at the *real* door (`ends::media_get`) against a live
`conversion_service`, printing the service's own clock off a local
logger.

One 4032×3024 phone JPEG (1.3 MB), before and after the dev-profile
change below:

| where | before | after |
|---|---|---|
| the 500² rung's decode | 2.95 s | **35 ms** |
| its resample to 500² | 1.46 s | 1.06 s |
| its lossy-WebP encode | 0.14 s | **17 ms** |
| **the whole 500² rung** | **4.58 s** | **1.14 s** |
| the door's answer to `?type=image/webp&max=500_2` | **4.39 s** | **1.61 s** |
| the drop's probe (hash + the phash's decode) | 4.84 s | 1.27 s |

A 6000×4000 / 20.9 MB one: the 500² rung 10.81 s → 2.75 s, the probe
12.59 s → 3.04 s. And none of it is the *inherent* cost of a 20 MB photo:
with the **whole dev profile** at `opt-level = 1` (measured with
`CARGO_PROFILE_DEV_OPT_LEVEL=1`), the 12 MP rung is **0.11 s** (decode
46 ms, resample 18 ms, encode 24 ms), the door answers in 0.26 s and the
probe is 0.42 s.

**What changed.** The decode chain carries the dev-profile override
`smuni` already has (`Cargo.toml`): `image`, `image-webp`, `zune-jpeg`,
`zune-core`, `png`, `fast_image_resize` — and `libwebp-sys`, the C
encoder, whose `cc` build reads the *profile's* opt-level and so was
compiled `-O0`. Nothing about a key, a rung, `normalize`/`gate`, the
fan-out's order, the priority merge or the door's held connection moved;
the rung identity tests are untouched.

**What it does not reach, measured.** The 1.06 s resample and the 1.23 s
phash are not the dependencies' code: `fast_image_resize`'s resampling
and `image`'s `to_luma8`/`imageops::resize` are generic over the pixel
type, so their kernels are **monomorphized into kurji itself** — still
`opt-level = 0` by design, the crate people step through. The remaining
lever is therefore a dev-profile decision, not a planner one (the
whole-profile `opt-level = 1` measurement above is what it would buy);
named for the owner, not taken.

Two smaller things were named here, both rather than implied. An image's
pre-warm queued `2000_2` and `1000_2` while the *tile* asks `500_2`
(`web/common/utils/media.js`'s `poster_q`), so a fresh image's first look
always paid a cold `NeedsBuild` — the video's policy gained its tile rung
on 2026-09-22 (see "Defaults, retuned") and the image's followed on
2026-09-25, so the `srcset` bullet under Gotchas and the table agree now.
The thumb door's own `125_2` — the rung an off-counter cell asks — joined
the same day, first in the entry, beside the facts door's own pre-warm
(`attic::prewarm_thumbs`), so an attic cell is warm before the grid mounts
too. And a drop decodes its source once per rung, where the probe's decode
is thrown away — still open.

## File types: extractor registry + capability check *(P5, as built)*

The planner's *structure* didn't change: it grew a capability check ("is this
constraint meaningful for this kind; can this kind produce that target; does this
box even have the tool?" — else strip / `Invalid`) and the executor grew a
registry. Everything below is one `Transcode` to `image/webp`; the kinds differ
only in which arm opens the file.

| Kind | Tools | Probe adds | Produces | Kind rules |
|---|---|---|---|---|
| Raster | `image` crate (`magick` for psd/jxr/…) | dims | raster types (allowlisted) | as before |
| Raw/Heic | `heif-convert` (heic/avif), `dcraw_emu` (camera), `magick` | — (dims aren't measured) | raster | iPhone/camera files first-class; the image default finally works on them |
| Vector (svg) | `rsvg-convert`/`resvg` | — | raster at any size | `max` never tightened, clamped at 4000; `type=image/svg+xml` collapses (equality) or is `Invalid` (can't rasterize *to* a vector) |
| Video | ffmpeg | full | video, frames, **storyboard sheets** | as before + `sprite` |
| Audio | ffmpeg | full | audio; `type=image/*` → **waveform** (`showwavespic`) | near-free gallery posters |
| Document (pdf) | `pdftoppm`/`mutool` (`pdftotext` for words) | page count | page images (`page=N`, `-scale-to` from `max`); `type=text/plain` → the whole document's text, one artifact | **no viewing default** — browsers render pdfs natively; only the first-page poster is pre-warmed. The text version is what chat reads (docs/tavla.md, P6): a text target strips `page`/`max`, and `x-doc-pages` rides the response so the reader can say `pages 1-8 of 40` |
| Unknown | — | — | nothing | original served; version requests `Invalid` |

- **Capabilities are probed once**, at boot (`extract::probe_capabilities()`
  forces the scan so `plan()` only ever reads memory). It's a `PATH` scan, not a
  `--version` spawn per candidate — `dcraw_emu` prints its usage and exits
  non-zero, and "is the binary there" is the actual question. Missing binary →
  `Invalid("No converter for 'application/pdf' on this server.")` at request
  time, never a recorded error: install a tool, restart, gain a kind, zero code.
- **Sizing a render** is `-scale-to`/`-w` from `render_side(max)`: the larger
  axis of an absolute bound, or `√area`. Overshooting is safe because the raster
  pass fits exactly afterwards and never upscales; undershooting would not be.
- **DPI never appears.** Poppler's `-scale-to` fits the page in a pixel box
  directly, which is the same semantics as `max` — computing a DPI from a page
  size in points would be two conversions where zero are needed, and would have
  meant recording page dimensions in the probe just to undo them.
- One deliberate cost: **every extractor writes an intermediate** that the
  shared raster pass then crops/resizes/encodes (see Pillar 3). One extra
  decode+encode per build, in exchange for one implementation of `max`.

**Storyboard sprites** (the YouTube trick worth copying): a scrub-preview grid,
one webp tiling a frame every N seconds (`fps=1/N,scale=160:-1,tile=10x10`). In
planner vocabulary it's just another video-source transform (`sprite=160`, tile
width) whose interval N is **derived from the duration** (`sprite_interval`, ~100
tiles per media, never sampling faster than 10/s), so every request converges on
one canonical sprite key per media — quantization by construction, without
putting a quantized interval in the key. It could share a decode with the default
transcode via `-filter_complex split`; a separate task is fine at our scale. The
seek-bar hover UI is the P6 half.

## Serving endgame *(P6, as built)*

The planner is untouched by this phase. Everything here is about the *edges* —
who pushes the bytes, which format the client gets, what a cold build says while
it runs, and what the frontend does with facts it has had all along.

- **X-Accel-Redirect** ✅. `media_get` still does all the deciding — resolve,
  plan, authorize, wait on a build — then names the file in an
  `X-Accel-Redirect` header and returns an empty body; nginx `sendfile()`s it
  with native range handling. Off unless `MEDIA_XACCEL` names the internal
  location prefix (`/_media/`), because naming a location nginx doesn't declare
  turns every download into a 404 and nothing in the binary can detect that.
  - **Two internal locations**, `original/` and `cache/` (`sites/media.internal`,
    rendered by `scripts/nginx.nu` from `config/routes.toml` with the aliases
    already pointed at the right folders — in dev at `config/kurji/dev.toml`'s
    `MEDIA_FOLDER`/`CACHE_FOLDER`, elsewhere at `nginx render <flavor>
    --media-dir <path> --media-cache-dir <path>`): originals and artifacts are
    two folders, and putting them on two volumes is the supported storage
    tiering, so one alias could never cover both.
  - **`/_media/` is spelled in two places and checked in neither** (2026-09-09,
    the hardening plan's S9). The renderer hardcodes the prefix; the service
    takes whatever `MEDIA_XACCEL` says; nothing cross-checks them. Point the
    knob at anything else and every download 404s, with nothing in either
    log — the same failure the opt-in exists to avoid, one config line
    further along. What holds it today is that no shipped config sets it
    (`config/kurji/dev.toml` carries the value commented out, spelled
    `/_media/`) and `slepau/talebox/tests/it/config_audit.rs`'s
    `the_shipped_configs_only_offload_under_media` fails if one ever does
    with a different value. The real fix is for the renderer to read the
    prefix from where the service reads it; it is parked, not forgotten.
  - **The content type stays ours to decide.** Artifacts are bare hashes and
    originals bare proquints — no extensions — so nginx would type every file
    `application/octet-stream`. nginx keeps an upstream `Content-Type` and
    `Cache-Control` across the redirect (and replaces our `Content-Length: 0`
    with the file's own), so both are still ours.
    - **The sniff itself is gone from the offload path** (2026-09-09, the
      hardening plan's P15): the row already knows what the file is
      (`VersionInfo.meta._type`), so an offloaded answer names the type off
      the row and never opens, fstats or reads 64 bytes of a file it isn't
      going to push. The 64-byte sniff survives as the fallback under the
      streaming path, for legacy rows written before types were kept
      (`the_rows_own_type_beats_a_sniff_of_the_first_bytes`).
  - The hand-rolled range code **stays** as the un-offloaded path: it's what
    serves `type=auto`, and what serves everything at all on a box without the
    nginx side.
- **`type=auto`** ✅ — the output format is the client's to choose, resolved in
  `media_get` *before* anything is keyed on it, so the planner and the cache only
  ever see a real mime type. `extract::negotiate_raster` honours `q` values and
  most-specific-range-wins (`image/webp;q=0, image/*` means "any image but
  webp"), and offers **only what we can encode**: browsers put `image/avif`
  first, and offering it would turn a negotiation into a 400. Ties go to our own
  order (webp → jpeg → png); a client that accepts none of them gets jpeg rather
  than a 406, because a 406 for an `<img>` is a broken image with extra steps.
  - Answers carry **`Vary: Accept`** — this is the one URL in the system whose
    content isn't addressed by its own query.
  - And therefore `type=auto` is **never offloaded to nginx**: nginx drops `Vary`
    across an internal redirect (verified against 1.30) while keeping
    `Content-Type` and `Cache-Control`. `auto` is thumbnails; sendfile buys
    nothing there.
- **Long-build UX** ✅ — `plan::build_eta` predicts a cold build's cost from the
  probe (`STILL_SECS` for anything that decodes one still, `×0.5` of the duration
  for a video encode, `×0.1` for a whole-media sample, `×0.01` for audio); past
  `LONG_BUILD_SECS` (30) the `Queue` branch queues the task and answers
  **`202 Accepted` + `Retry-After` + `Cache-Control: no-store`** instead of
  holding the connection toward the route's 600s timeout. Pure and unit-tested,
  because it decides one bit and being wrong by 2× changes nothing — being
  *shaped* wrong (pricing a 2-hour transcode like a thumbnail) would.
  - A remux isn't distinguished from a transcode: it still rewrites every byte
    for faststart, and over-predicting only ever costs a round trip.
  - The frontend can't read a status code off an `<img>`, so on `error` it
    **HEADs the same URL** (`retry_after` in `utils/network`) and auto-retries on
    a 202, bounded at 20 attempts. A poster of a two-hour film is still inline —
    one keyframe seek — which is exactly why pre-warmed keys never see this path.
- **Probe → frontend** ✅ — the probe was already on the wire (`meta.probe`); P6
  is the UI finally reading it (`web/common/utils/media.js`, dependency-free and
  unit-tested):
  - **Kind-aware rendering**: `<video>` with its poster, `<audio>` with the
    waveform behind it, `<object>` for a pdf (browsers render those natively —
    which is why the service has no viewing default for one), `<img>` otherwise.
    A *request* for an image is always an `<img>`, which is how posters, pages
    and waveforms all land in the same grid. Before this, opening an mp3 or a pdf
    in `Details.svelte` rendered a broken `<img>` with a retry button.
  - **Real `srcset`**: `max=500_2` is an *area* bound, so the width an artifact
    comes out at depends on the source's aspect — `fit_width` mirrors
    `plan::target_dims` to get the `w` descriptors right. Candidates are
    **only the pre-warmed sizes** (`IMAGE_LADDER = [125, 500, 1000, 2000]` —
    the dense tile's rung first, then the gallery's), so a
    retina grid cell costs no extra build; and never with a transform in the
    query, because other sizes of another frame is not what `srcset` means.
    The detail stage's bare URL (which resolves to the image default) carries
    the same srcset plus a `sizes` mirroring its layout, so a laptop or phone
    stage takes the 1000 rung instead of eating 2000² unconditionally.
  - **Duration badges** on posters (not next to a player's own controls), and
    measured facts in `Details.svelte` — listing only what exists for the kind,
    since a document has pages and no pixel size and a raw has neither.
- **Scrub previews** ✅ — `Scrub.svelte` reads the P5 storyboard sheet. The
  **sheet describes its own geometry** (`naturalWidth/10`), so the only thing the
  UI has to agree with the executor about is the 10×10 grid; the interval mirrors
  `plan::sprite_interval`. Loading the hidden `<img>` is what *builds* the sheet,
  which is why it lives on the owner's detail view: minting a sprite is a
  transform, and 202s are the normal answer for a cold one.
- **Cover art instead of a waveform** ✅ — `Probe.has_cover` is recorded at probe
  time (the disposition scan was already there; recording it costs nothing) and
  `audio_poster` extracts `-map 0:v:0` when it's set, falling back to the drawn
  waveform if that picture won't decode. The artifact key is unchanged — *which*
  picture an `image/webp` of an mp3 is, is a property of the source, not of the
  request — so the planner never learns about this. Legacy probes carry
  `has_cover: false` and keep their waveform until something re-probes them.
- **Remote cache node** — config, not code, and unchanged by this phase:
  immutable content-hashed URLs make any dumb HTTP cache (a cheap VPS running
  nginx `proxy_cache`, Bunny, …) a drop-in "mini-PoP" for WAN viewers. One
  caveat P6 adds: a node in front must forward `Vary` for `type=auto` to be safe
  there, or just not cache it. (Cloudflare's free-plan ToS has historically
  restricted proxying video; use Bunny or your own node. Same-box `proxy_cache`
  is pointless — the files are already local, X-Accel + the page cache is that
  story.)
- **Decode-source selection** — still deferred, deliberately. When downscaling
  rasters, decode dominates, and transcoding *from* an existing mid-size artifact
  (dims ≥ target, pixels ≤ source/4, no transforms in its key) is ~10× less
  decode on 50MP originals. With pre-warm, thumbnails are built once per media —
  the win is real but rare, and generation-loss chains need guardrails.

Cohesiveness sweep that came with it: the chunk markdown embeds
(`chunk/src/format.rs` **and** its `web/common/utils/formatting.js` mirror — same
substitution, two languages) asked for keys the service doesn't pre-warm: an
`?type=image/webp` poster with no `max`/`ss`, a `b_a=90k` video default that
quantizes to `96k` instead of the stored `128k`, a `video/webm` source listed
*first* (a vp9 encode of every embedded video, for browsers that all play h264),
and `srcset` widths of `480/800/1200` that all quantize up — so each descriptor
lied about the artifact the browser would get. All now name ladder values and the
stored defaults verbatim, pinned by a test. `UserImg.svelte` had the same
problem, plus a `srcset` missing the service prefix entirely.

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
- **`VersionString` ordering** is alphabetical by an explicit sort in
  `From<&Version> for VersionString` (`db/version.rs`), not by serde_json's
  Map flavour: `preserve_order` unifies in from a sibling crate (tavla) and
  would otherwise fork equivalent keys. New fields sort automatically.
- **Hard links need one volume** for `MEDIA_FOLDER`/`CACHE_FOLDER` (true in
  dev/prod layouts); `link_or_copy` falls back to copy. Splitting the two
  folders across volumes *is* the supported storage-tiering story (HDD
  originals, SSD cache) — but then "links" are copies, so `link_or_copy`
  reports which one happened and `finish()` records the real size instead of
  `0` (a copy that counted as zero bytes would undercount quotas).
- **`.part` everywhere**: uploads and conversions; boot reaps stragglers;
  `cache_sweep` only trusts final names, and version keys are normalized at
  queue time so `filename_out` is stable. **One exception, by name**: the
  sliced ingest door's `ingest_<64 hex>.part` and its `.off` sidecar are
  the resume point of an upload somebody expects to pick up after a reboot,
  so the reaper keeps them until the history window instead of `since`
  (`def::is_resumable_slice` matches that shape exactly — a batch spool is
  `ingest_<hash>_<id>.part`, two segments, and is reaped as before).
- **`blobs::land` keeps its temp when the store already holds the bytes**
  — the door settles it (`blobs::settle`) under the same guard as its
  record, so a last-owner delete in between can't leave a record at
  nothing (MEDIA-1b). A door that lands and forgets to settle leaves a
  `.part` for the next boot's `clean_parts`; sniff and probe from
  `Landed::own()`, never from the store's copy.
- **libwebp's 16383 px ceiling is an abort, not an error**: the `webp`
  crate panics past it. The planner fits webp targets (`fit_webp`) and the
  encoder downscales as a backstop; never hand libwebp a raw decode.
- **Cache headers are safe**: responses cache for a year, but version URLs
  are content-hashed (`hash(id:version)`) — any param change is a new URL.
- **There is no `tick_all`** (the pass went demand-driven on 2026-09-08,
  "Pre-warm turned demand-driven" above): a boot clears recorded failures
  and heals bad probes, and the next page's own pre-warm
  (`socket::prewarm_page`) re-queues what is genuinely missing — the retry
  is the page's ask, bounded by what it requests, and never a sweep of the
  corpus.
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
- **`ImageFormat::from_mime_type` over-promises** *(P5)*: it maps `image/avif`
  to a format whose codec isn't in our feature set, so it answered "yes I can"
  and then failed inside a worker (a *recorded* error for a request that should
  have been a 400). `extract::raster_format` is an explicit allowlist for
  exactly that reason — add a format there only after checking the crate can
  both decode *and* encode it with the features we build (the `image` line in
  `slepau/kurji/Cargo.toml`, `default-features = false`).
- **A raster whose dims can't be measured is a `Raw`, not a failure** *(P5)*.
  That's the tool-attempt end of the detection chain and it's how DNG/NEF/ARW
  (all tiff-magic) get routed to libraw. Consequence: a genuinely corrupt png
  also lands there and fails in ImageMagick instead of in the image crate.
  Accepted — both are recorded errors, cleared at the next boot.
- **`agrees_with`, not `!=`, decides a contradictory probe** *(P5)*. `Raw`
  recorded against an `image/*` mime is legitimate, and treating it as a
  contradiction would re-probe every such file on every boot, forever, to the
  same answer.
- **`page` is zero-based in a key and one-based in every pdf tool.** `page=0`
  normalizes away (so the pre-warmed poster carries no transform and stays
  public), and `pdftoppm` gets `-f {page+1} -l {page+1}`.
- **`pdftoppm -singlefile` appends the extension itself**, so it takes the
  intermediate's path *minus* `.png` as its prefix. Give it the full filename
  and you get `x.part.png.png`.
- **`dcraw_emu` writes next to the *input*** unless `-Z <file>` says otherwise
  — which would put a stray tiff in `MEDIA_FOLDER`, junk that no record owns
  and nothing ever adopts.
- **Extraction intermediates are `<out>.part.<ext>`** — deleted on both paths,
  and named so that a crash mid-extraction leaves something `cache_sweep`
  reaps and nothing that looks like a final artifact (those are bare hashes).
- **A scalable source's substitution floor comes from the request**, not the
  source *(P5)*. `bound_pixels` caps the bound at the source's own pixels,
  which for a vector or a document is meaningless (and for a raw, unknown) — so
  a 125px page image would have satisfied every larger request forever, and the
  artifact actually asked for would never have been built.
- **Hardware encoding is probed by encoding.** `ffmpeg -encoders` lists what
  the build supports, which says nothing about the silicon, the driver, or
  whether the service user can open `/dev/dri/renderD128`. One 64×64 frame
  through the real flag set is the only honest test — and it's memoized per
  codec family, because hardware doesn't appear mid-process.
- **VAAPI needs the device before `-i` and `hwupload` last.** `-vaapi_device`
  is an input-side option, and the graph has to end
  `…,format=nv12,hwupload` — software filters run on the CPU, then the frames
  go to the GPU. Get the order wrong and it either can't find a device or tries
  to run `scale` on hardware frames.
- **A waveform is 5:2, not square.** `max` is still honoured (the raster pass
  fits it), but the *drawn* shape has an aspect of its own; a square waveform
  is just a fat waveform.
- **A sprite sheet is an image output that costs a video encode.** Task weight
  keys off `sprite`, not off the output type, or ten scrub-preview requests
  would each take one slot and oversubscribe the box.
- **Unsatisfiable versions answer 400** *(P5)*, via a local mapping in
  `media_get` — `DbError::Custom` is 500 everywhere else in the workspace, and
  changing that globally would touch auth/chunk/zarci. A "no converter for this
  file" 500 makes browsers, proxies and uptime monitors think the service is
  broken.
- **nginx keeps `Content-Type` and `Cache-Control` across an X-Accel redirect
  but drops `Vary`** *(P6, measured on 1.30)*. Known headers with nginx's
  `redirect` flag unset are skipped, which is also why our `Content-Length: 0`
  correctly becomes the file's real length. Consequence: `type=auto` — the only
  response that depends on a request header — must not be offloaded.
- **A cache filename is a bare hash, so nginx can't type it** *(P6)*. Keep the
  64-byte sniff in `media_get` even on the X-Accel path: skipping it would serve
  every artifact as `application/octet-stream`, and downloading-instead-of-showing
  is a much worse bug than a stat's worth of work.
- **Proquint ids contain `_`, not `-`** *(P6)*. The X-Accel URI builder validates
  the filename before naming it, and an allowlist of `[A-Za-z0-9-]` silently
  disabled the whole feature (it fell back to streaming, which is exactly why
  that fallback is a `None` and not a panic).
- **`type=auto` must never offer a format we can't encode** *(P6)*. Browsers put
  `image/avif` first in `Accept`, and `raster_format` says no — negotiating to it
  would answer 400 for a request that was trying to be helpful. `OFFERED` is
  asserted against `raster_format` by a test for that reason.
- **An `<img>` can't read a status code** *(P6)*, so a `202` looks exactly like a
  404 to it. The retry path HEADs the same URL to find out which it was; that
  HEAD re-queues the task, which is harmless because `queue` merges by reference.
- **A storyboard sheet's own pixel size is the tile geometry** *(P6)* —
  `naturalWidth / 10`. Deriving tile height from the source aspect instead would
  mean re-deriving ffmpeg's `scale=160:-1` rounding in JavaScript, for the same
  answer with two ways to be wrong.
- **A `srcset` over an *area* bound needs the aspect ratio** *(P6)*. `max=500_2`
  is 500² *pixels*, so a 2:1 image comes out 707 wide, not 500 — and a `w`
  descriptor that lies makes the browser pick the wrong candidate on purpose.
  That's the whole reason this lives where the probe is.
- **`srcset` candidates have to be pre-warmed keys**, and the pre-warm has to
  contain what browsers actually pick *(P6, retuned)*. `IMAGE_LADDER` is
  `[125, 500, 1000, 2000]` and `INITIAL_VERSIONS` builds all four for images —
  the tile's own 500 since 2026-09-25 and the dense counted tile's 125 the
  same day (`poster_q_box`, the field's 34–46px cells), where the original
  `[500, 2000]` set made every
  DPR-2 grid cell pick 2000² (a 480-CSS-px cell needs ~960 device px; the 500
  rung tops out around 600w), 4× the pixels on the hottest path. Existing
  libraries converge on their next view — the page's own pre-warm
  (`prewarm_page`) finds the new rung missing and queues it once, background,
  with a sibling standing in until it lands (pre-warm is demand-driven; no boot
  pass since 2026-09-08). Don't "optimize" the rung back out of the pre-warm:
  on retina it is the highest-volume key in the system.
- **The chunk markdown embeds exist twice** — `chunk/src/format.rs` and
  `web/common/utils/formatting.js` (server render vs. editor preview). Any media
  key in one belongs in the other, and both should name ladder values and stored
  defaults verbatim: an off-ladder bound just quantizes up (so the `w` descriptor
  lies), and an off-default codec/bitrate is a second full transcode of every
  embedded video. Pinned by `embedded_media_uses_canonical_keys`.
