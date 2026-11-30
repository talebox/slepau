/**
 * Reading a media item's probe.
 *
 * kurji measures every upload once (dimensions, duration, codecs,
 * page count, kind) and ships the result in `meta.probe`, so the UI can stop
 * guessing from the mime type: a real `srcset`, honest duration badges, and the
 * right element for the file.
 *
 * Dependency- and DOM-free on purpose (see docs/testing.md), so it's testable
 * under plain `node --test`.
 */

/**
 * The image widths a `srcset` may offer, and the rungs a poster ask may name:
 * the dense tile's `125_2`, the gallery's own `500_2`, the retina grid's
 * `1000_2`, and the image default's `2000_2`.
 *
 * All four are **pre-warmed** — the image policy's own rungs
 * (`slepau/kurji/src/db/mod.rs`'s `INITIAL_VERSIONS`: the dense tile's
 * `125_2` first, the `500_2` a gallery cell asks, the `1000_2` a retina
 * srcset pick lands on, and `2000_2`, the bare URL's default). A `srcset`
 * built from exactly these therefore offers no candidate that is a cold
 * derive: every rung a browser can pick is one the page's own pre-warm
 * (`socket::prewarm_page`) already queues. Offering steps *outside* this set
 * would quietly mint extra ones, the opposite of what the ladder is for.
 *
 * Every value is one of the planner's own ladder values
 * (`plan::DIM_LADDER`) — a subset, not a second ladder. The `250` between
 * `125` and `500` is deliberately absent: it is the *attic* thumb door's own
 * rung, built on demand behind that door's `202 + Retry-After`, and no
 * poster ask names it — so no candidate a browser can pick is cold.
 *
 * 125 earned its place on the counted tile: the field's cells are 34–46px
 * (`Field.svelte`'s `cell_px`, ≈68–92px at the screen's density), so asking
 * `500_2` was 30–50× the pixels they paint — dozens of tiles deep, held
 * decoded for as long as the grid was on screen. 1000 earned its place by
 * traffic: a DPR-2 grid cell needs more pixels than the 500 rung has, so
 * without a middle candidate the browser's only honest pick was the 2000²
 * artifact — 4× the pixels — for every cell on every phone. Media that
 * predate a rung get it on their page's next view.
 *
 * 4000 is the **stage's zoom rung** and the one candidate here that is cold:
 * the poster paths pre-warm nothing near it. It is only ever picked when the
 * box asks for more than the 2000 candidate has pixels — a wide stage on a
 * DPR-2 screen, or any zoom (`Details.svelte`'s `sizes` follows the zoom) —
 * and that is a cold build behind the stage's own `deriving…` /`202 + Retry-After`
 * road, exactly like the 250 the attic door builds on demand. Without it the
 * viewer paints the rung fit chose, upscaled, at any magnification.
 */
export const IMAGE_LADDER = [125, 500, 1000, 2000, 4000]

/** Tile width of the storyboard sheets the scrub preview reads. */
export const SPRITE_TILE = 160
/** Sheets are SPRITE_COLS², mirroring `plan::SPRITE_COLS`. */
export const SPRITE_COLS = 10

export const probe_of = (media) => media?.meta?.probe ?? undefined

/**
 * Which family this media belongs to. Mirrors `SourceKind::from_mime` for a
 * record with no probe — the probe is authoritative when it's there.
 *
 * **The raw leg is the box's, prefixes and all** (`probe.rs:49`): it answers
 * `Raw` for `extract::is_heif` — `image/heif*`, `image/heic*`, and the one
 * exact `image/avif` (`extract.rs:188`) — and for `image/x-canon-cr2`. A heif
 * still or a camera raw read as `raster` wears another reader's family here:
 * the page's facts call it a picture the in-process decoder can open, and
 * `Media.svelte`'s stage hands it a raster's `srcset` a probed raw never gets.
 * `media.test.js` parses that Rust out and holds this leg to it: a spelling
 * either file changes alone is red.
 */
export function kind_of(media) {
	const probed = probe_of(media)?.kind
	if (probed && probed !== "unknown") return probed
	const type = media?.meta?.type ?? ""
	if (type === "application/pdf") return "document"
	if (type === "image/svg+xml") return "vector"
	if (type === "image/x-canon-cr2") return "raw"
	if (type.startsWith("image/heif") || type.startsWith("image/heic") || type === "image/avif")
		return "raw"
	if (type.startsWith("image")) return "raster"
	if (type.startsWith("video")) return "video"
	if (type.startsWith("audio")) return "audio"
	return "unknown"
}

/**
 * The poster key the gallery asks a record for — the rung `initial_versions`
 * pre-warms for a raster's own tiles and for the kinds with no viewing
 * default of their own (an audio waveform, a pdf's first page), and the rung
 * a raster's own ladder is anchored on. It is also the rung a *row's* own box
 * lands on: the browse flow's cells are 170–270px (`lens.js`'s `cell_sizes`),
 * so their ask is this key and stays what it was.
 */
export const POSTER_Q = "type=image/webp&max=500_2"

/**
 * The same rung for a **video**, one millisecond in.
 *
 * Frame 0 of real-world video is routinely black, so the record's own policy
 * pre-warms `ss=1` instead (`slepau/kurji/src/db/mod.rs`'s `INITIAL_VERSIONS`)
 * — and the attic's thumb door asks `ss=1` at every size (`attic.rs`'s
 * `thumb_version`). The plain `500_2` is a key nothing builds and a black
 * tile besides, so a video is never asked for it.
 */
export const VIDEO_POSTER_Q = "type=image/webp&max=500_2&ss=1"

/**
 * The poster a video *stage* wears — the player's own still, a rung up the
 * same ladder and pre-warmed too (`Media.svelte`'s `<video poster>`).
 */
export const VIDEO_STAGE_Q = "type=image/webp&max=1000_2&ss=1"

/**
 * The rung a **presented picture** is asked at — a screen's full-bleed image
 * (`docs/vidni.md` §3, §7.3), and the key `cue.js::shown_of` falls back to when
 * a presented record arrives with no poster of its own.
 *
 * Not [`POSTER_Q`]: that is a *cell's* rung, and the boxes `poster_q_box`
 * guards are 34–270 px wide. A picture on a television is the whole room —
 * 1600×1000 at the desk size and larger on a wall — so the 500 rung is upscaled
 * ~3× and reads soft (the owner, 2026-11-25: *presenting an image on a screen
 * loads only its low resolution version?* yes — `screen.js::truth_of` handed a
 * presented record the facts door's own poster key, whatever the screen).
 *
 * `max=N_2` is an **area** bound, so this is the box, not a width: 2000² covers
 * a 1600×1000 room at dpr 1 with room to spare (it needs 1265), and 4000 is the
 * zoom rung above it — the one rung of this ladder the poster paths do *not*
 * pre-warm. `2000_2` is warm for a raster by the record's own policy
 * (`slepau/kurji/src/db/mod.rs`'s `INITIAL_VERSIONS`, image: 125/500/1000/2000),
 * so a screen asking it is never a cold derive behind a `202`.
 */
export const PICTURE_STAGE_Q = "type=image/webp&max=2000_2"

/**
 * Which poster key this record's picture lives at — **pure**, and the one
 * place the kind→key rule is spelled, so a gallery's cells, the field's
 * tiles and the lightbox cannot drift apart again.
 *
 * A record we can't inspect (a bare `{id}`: an album's embed, a note's
 * inline media) gets the video's key. `ss` is a video-only transform — the
 * planner strips it as meaningless for every other source kind
 * (`plan::gate`), so that one ask still lands on the plain rung the box
 * pre-warms whatever the record turns out to be, while a video can never
 * come up as a plain, black frame 0.
 */
export function poster_q(media) {
	const kind = kind_of(media)
	return kind === "video" || kind === "unknown" ? VIDEO_POSTER_Q : POSTER_Q
}

/**
 * The biggest rung *no larger* than `px` — the bottom one when `px` sits below
 * it. The client's mirror of `plan::rung_at_most`: a *cell's* ask snaps down,
 * because the rungs are a step apart in pixels and a box rounded up pays that
 * step for pixels it cannot paint ([`poster_rung`], and `attic.js`'s
 * `thumb_max` over `THUMB_RUNGS` — one rule, two rung lists). The
 * display-bound caller keeps the other bias: the planner's `quantize` rounds
 * up, and [`poster_q`] names the gallery's rung outright.
 */
export const rung_at_most = (px, rungs) => {
	let rung = rungs[0]
	for (const r of rungs) if (r <= px) rung = r
	return rung
}

/**
 * What a cell's box needs of a poster: the side of the square with the box's
 * own area, at the screen's density — `max=N_2` is an area bound
 * (`plan::Max::Area`), so a wide box is its area, not its width. Density is
 * clamped at 2, the same clamp `attic.js`'s `thumb_need` makes: past that the
 * rungs cannot tell, and a dense cell already assumes a retina screen.
 */
export const poster_need = (w, h, dpr = 2) =>
	Math.sqrt(Math.max(1, w) * Math.max(1, h)) * Math.min(2, Math.max(1, dpr))

/**
 * The rung a **dense cell's** `w`×`h` box lands on — the same snap-down shape
 * as `attic.js`'s `thumb_max` (`rung_at_most`, shared with it), over the rungs
 * a poster may name ([`IMAGE_LADDER`], so the ask is a key the policy
 * pre-warms). A 34–46px field cell lands on `125`, where a tile used to ask
 * the gallery's `500_2` — 30–50× the pixels its box can paint.
 *
 * The snap is *down*, and the poster rungs have no step between `125` and
 * `500` (the `250` is the attic thumb door's, built on demand behind its
 * `202`): a box needing 126–499 device pixels would land on `125` and paint
 * soft, so only a box at or below the bottom rung may ask this — see
 * [`poster_q_box`], which is the caller and keeps [`poster_q`] for the rest.
 */
export const poster_rung = (w, h, dpr = 2) =>
	rung_at_most(poster_need(w, h, dpr), IMAGE_LADDER)

/**
 * The poster key for a record whose tile is a **dense** `w`×`h` box — the
 * counted cell's ask, where [`poster_q`]'s gallery rung is far above what the
 * box can paint. A box whose need is at or below the bottom poster rung names
 * the rung its box lands on ([`poster_rung`]: the field's 34–46px cells need
 * ≈68–92 device px, so that is exactly them); a bigger box keeps [`poster_q`],
 * whose own `500` is what the browse flow's 170–270px rows land on and ask
 * today — the poster rungs have no `250`, so scaling a mid-size box would
 * name a `125_2` it would paint soft.
 *
 * A video (and a record we can't inspect — [`poster_q`]'s "unknown") keeps
 * its `ss=1` key whatever the box: its still is a frame grab at the rungs its
 * policy pre-warms, and the box-scaled rule is the plain ladder's. So does a
 * **recording**: audio's only policy rung is the gallery's `500_2`
 * (`db::INITIAL_VERSIONS`'s `audio` line — a waveform is drawn from the whole
 * track, so a second rung is a second decode), and snapping a sound down to
 * `125_2` would name a key nothing pre-warms. A sound's cell asks the rung the
 * box builds.
 */
export function poster_q_box(media, w, h, dpr = 2) {
	const q = poster_q(media)
	if (q !== POSTER_Q || kind_of(media) === "audio") return q
	if (poster_need(w, h, dpr) > IMAGE_LADDER[0]) return q
	return `type=image/webp&max=${poster_rung(w, h, dpr)}_2`
}

/**
 * **A record's poster, as the URL an element wears.** A poster *key* — what
 * the facts door answers (`ends.rs::Facts::poster`) and what every ladder
 * function here returns — is not a URL: assigned to a media element's
 * `poster` it resolves against whatever route the page happens to be on, and
 * no cover ever loads (the owner's report, 2026-11-02: *videos showing up
 * without a cover at all*). So the record and the key are joined here, the one
 * place, and every path that hands a sound its poster asks this.
 *
 * A caller that already holds a whole URL — the twins' markup carries one, and
 * so does any composed ask — keeps it; a caller with a key but no record has
 * nothing to join it to, so it gets none. No key at all names the ladder's own
 * ([`poster_q`]), which is what a caller that has only an id can ask for.
 */
export const poster_at = (id, poster = "") => {
	const p = String(poster ?? "").trim()
	if (/^([a-z][\w+.-]*:|\/)/i.test(p)) return p
	if (!id) return ""
	return `/kurji/kurji/${id}?${p || poster_q({ id })}`
}

/** The URL a record's poster lives at, from the record (or its id alone). */
export const poster_url = (media) => poster_at(media?.id, poster_q(media))

/**
 * **One picture, one drawing** — are these two sleeves the same picture?
 *
 * The owner's rule for a track change (2026-12-06): *"cover doesn't fade in/out
 * if it's the same cover"*. The identity is the URL the browser would fetch: a
 * record's own poster rung is a different URL per record even when two tracks of
 * one album carry the same art, so a caller that can name the **session's**
 * picture (`@stores/lists::items_of`'s `cover`, the album's own) asks with that,
 * and the room keeps the one drawing it already has.
 *
 * **An empty cover is never the same cover**: two records with no picture are
 * two records, and a blank fading into a blank is still the honest transition —
 * there is no URL here that proves the picture is unchanged. The comparison is
 * the exact string: another rung, or another record, is another fetch, and the
 * caller's existing transition is the right answer.
 */
export const same_cover = (one, two) => {
	const a = String(one ?? "").trim()
	return !!a && a === String(two ?? "").trim()
}

/**
 * Did a warm-up `<img>` land? `decode()` rejects for some content that
 * renders fine (SVG on WebKit), so a settled load wins — but a *broken*
 * image is `complete` too, and `naturalWidth` is the tell every other
 * landed check here uses (`Media`'s own `settled`). A broken landing must
 * stay cold: that is the difference between a picture and a mark — a
 * *named* `<img>` left broken is Firefox's torn-image glyph and the file's
 * name over the tile.
 */
export const landed = (complete, natural_width) => !!complete && natural_width > 0

/** Display-space dimensions (EXIF already applied server-side), or undefined. */
export function dims_of(media) {
	const probe = probe_of(media)
	return probe?.width && probe?.height ? [probe.width, probe.height] : undefined
}

/**
 * Tile shape bounds for the gallery's justified rows. Cropping only ever
 * happens past these — a 10:1 panorama would otherwise eat its whole row and
 * a 9:16 phone clip becomes a needle; the middle of the catalogue keeps its
 * exact shape and is never cropped at all.
 */
export const AR_MIN = 3 / 4
export const AR_MAX = 5 / 2

/**
 * The shape of a media's gallery tile, width over height.
 *
 * Known from the probe before any picture arrives, which is what makes the
 * justified layout deterministic — no reflow on load. Real pictures get their
 * own shape (clamped); kinds without one get an assigned shape, and the shape
 * itself is the hint: audio is a strip (the waveform's own 5:2), cover art and
 * binaries are square cards, an unmeasured page is portrait.
 */
export function aspect_of(media) {
	if (kind_of(media) === "audio") return probe_of(media)?.has_cover ? 1 : AR_MAX
	const [w, h] = dims_of(media) ?? []
	if (!(w > 0 && h > 0)) return kind_of(media) === "document" ? AR_MIN : 1
	return Math.min(AR_MAX, Math.max(AR_MIN, w / h))
}

/** `1:05`, `1:02:03` — the shape a player uses, not "3723 s". A **standalone**
 *  length, with no playhead beside it (a gallery tile, a card, a row's own
 *  length): it **rounds**, because "how long is this" is a measurement. A
 *  length nobody knows — nothing, a `0`, a live body's `Infinity` — is
 *  `undefined`, never a clock: `0:00` reads as "nothing to play" and `NaN:NaN`
 *  as a broken face. A number a *player* reads is never this one: it is
 *  `played_pretty`, below. */
export function duration_pretty(seconds) {
	const known = Number(seconds)
	if (!(known > 0) || !Number.isFinite(known)) return undefined
	const total = Math.round(known)
	const s = total % 60
	const m = Math.floor(total / 60) % 60
	const h = Math.floor(total / 3600)
	const pad = (v) => String(v).padStart(2, "0")
	return h ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`
}

/** **The played second is the one that has passed** — `m:ss`, **floored**.
 *
 *  The door for any number a player reads *as a player*: the playhead **and**
 *  the total beside it, both floored, so the two can never say a different
 *  second for one sound (`Player.svelte`'s strip, `@comps/SoundPill`, rilti's
 *  bar, `cue.js::clock` on the room's rows — `docs/vidni.md` §7.7's echo).
 *  `duration_pretty` rounds, which is right only where no head stands beside
 *  the number; beside one it lies by up to a second — and with the pill
 *  flooring the total, one sound drew two seconds on two faces of one page.
 *
 *  A second that has not elapsed is a lie, and so is a total rounded past the
 *  head's own reading. Not a number, less than nothing, or a length nobody
 *  knows is `undefined`: the dash or the `0:00` a face says instead is that
 *  face's word, never this door's.
 */
export const played_pretty = (seconds) => duration_pretty(Math.floor(Number(seconds) || 0))

/**
 * **The player's own clock**: what has played, and how long the whole thing is
 * — `0:07 / 0:44` (`Player.svelte`), both halves through `played_pretty`, so
 * the pair floors together. A length nobody knows yet is the clock alone
 * (`0:07`), never a `0:00` that reads as "nothing": the same lie
 * `duration_pretty` refuses. Pure, so `media.test.js` holds it.
 */
export function time_readout(at, duration) {
	const now = played_pretty(at) ?? "0:00"
	const all = played_pretty(duration)
	return all ? `${now} / ${all}` : now
}

/**
 * **How this browser goes full screen with a video** — the one place the
 * platform's two roads are told apart, pure so `media.test.js` holds it.
 *
 * `requestFullscreen()` is the road a desk wants, and it is asked of **our own
 * wrapper** (`Player.svelte`): the chrome we drew goes with the picture.
 * Safari on an iPhone has never had it for an element, and there the video is
 * the one thing that may take the screen — `webkitEnterFullscreen()`, and only
 * on the video itself, where Apple's player takes over and ours stands down.
 * Neither road exists on a door without either: that is a `null` the player
 * has to say out loud rather than a button that does nothing.
 */
export function fullscreen_of(el) {
	if (!el) return null
	if (typeof el.requestFullscreen === "function") return "requestFullscreen"
	if (typeof el.webkitEnterFullscreen === "function") return "webkitEnterFullscreen"
	return null
}

/**
 * The width an artifact built to `max={side}_2` actually has.
 *
 * `max=500_2` is an *area* bound of 500², so a wide image comes out narrower
 * than 500 — mirrors `plan::target_dims`, and getting it right is the whole
 * difference between a real `srcset` and a lie the browser acts on.
 */
export function fit_width(w, h, side) {
	if (!(w > 0 && h > 0 && side > 0)) return undefined
	const scale = Math.min(1, Math.sqrt((side * side) / (w * h)))
	return Math.max(1, Math.round(w * scale))
}

/**
 * A `srcset` over the pre-warmed sizes, or undefined when there's nothing
 * honest to offer.
 *
 * The candidates are the whole ladder from its bottom up, so a dense cell's
 * `125_2` ask is also the first candidate and a browser whose box needs more
 * than `125` has the honest steps above it to pick from (`500_2` is the next
 * one — the poster rungs carry no `250`, see [`IMAGE_LADDER`]).
 *
 * Only for a plain `type=image/webp&max=N_2` request with `N` on the pre-warmed
 * ladder: any transform (`ss`, `crop`, `page`, `sprite`) changes *which* picture
 * this is, and substituting a different size of a different picture is not what
 * `srcset` means. A **video** is out entirely: the ladder is the image kinds'
 * own pre-warm, and a video's still lives at an `ss=1` key (see `poster_q`).
 */
export function srcset_for(id, media, query) {
	const dims = dims_of(media)
	if (!id || !dims) return undefined
	const keys = Object.keys(query ?? {})
	if (keys.some((k) => k !== "type" && k !== "max")) return undefined
	if (query.type !== "image/webp") return undefined
	const side = /^(\d+)_2$/.exec(query.max ?? "")?.[1]
	if (!side || !IMAGE_LADDER.includes(Number(side))) return undefined
	// A video's stills are frame grabs: `ss=1` is a different picture from a
	// plain frame 0, so offering plain rungs would only hand the browser cold,
	// black builds to choose between next to a `src` that is neither.
	if (kind_of(media) === "video") return undefined

	const [w, h] = dims
	const out = []
	const seen = new Set()
	for (const step of IMAGE_LADDER) {
		const width = fit_width(w, h, step)
		if (seen.has(width)) continue
		seen.add(width)
		out.push(`/kurji/kurji/${id}?type=image/webp&max=${step}_2 ${width}w`)
		// The source is the ceiling — bigger bounds resolve to this same artifact
		if (width >= w) break
	}
	return out.length > 1 ? out.join(", ") : undefined
}

/**
 * Seconds between storyboard tiles. Mirrors `plan::sprite_interval`: derived
 * from the duration rather than requested, which is what makes one sprite key
 * per media.
 */
export function sprite_interval(duration) {
	const tiles = SPRITE_COLS * SPRITE_COLS
	const d = duration > 0 ? duration : tiles
	return Math.max(d / tiles, 0.1)
}

/** How many tiles the sheet actually holds (a short clip doesn't fill it). */
export function sprite_tiles(duration) {
	const max = SPRITE_COLS * SPRITE_COLS
	if (!(duration > 0)) return max
	return Math.max(1, Math.min(max, Math.ceil(duration / sprite_interval(duration))))
}

/** Which tile shows the frame at `t` seconds. */
export function tile_at(t, duration) {
	const index = Math.floor(Math.max(t, 0) / sprite_interval(duration))
	const clamped = Math.min(index, sprite_tiles(duration) - 1)
	return { index: clamped, col: clamped % SPRITE_COLS, row: Math.floor(clamped / SPRITE_COLS) }
}

/**
 * The storyboard sheet's URL. Building one needs an account (it's a transform),
 * so this is only ever asked for where an owner is already looking.
 */
export const sprite_url = (id) =>
	id ? `/kurji/kurji/${id}?type=image/webp&sprite=${SPRITE_TILE}` : undefined

/**
 * How far apart two tiles' colours must be, as the mean of the three channels
 * on 0–255, to read as **a change of picture** rather than the drift inside one
 * shot (a pan, a face moving, a lamp dimming). A hard cut is a cliff: 60+.
 */
export const CUT_DIFF = 48

/**
 * The atlas read as a timeline (`Scrub.svelte`): the sheet's own colours, and
 * where the picture changes.
 *
 * `image` is what `ImageData` hands back — RGBA bytes, row-major — over a grid
 * of **one pixel per tile** (drawing the sheet at 10×10 is the browser's own
 * downscale, and that *is* the averaging). `cols` is the grid's width, and
 * `tiles` how many of its cells the clip really fills: a short clip's sheet has
 * holes at the end, and a hole is no colour at all — transparent tiles are
 * dropped, and so is a hole the sheet paints black.
 *
 * So `ribbon` is a CSS `linear-gradient` a strip can wear: the video's own
 * colours, left to right, in the sheet's row-major order — which is time's
 * (`tile_at`). `cuts` are the fractions where consecutive tiles differ enough
 * to be a new scene. Both empty when there is nothing to read; pure, so
 * `media.test.js` holds it.
 */
export function timeline_of(image, cols = SPRITE_COLS, tiles = cols * cols) {
	const data = image?.data
	const cells = Math.max(0, (image?.width ?? 0) * (image?.height ?? 0))
	const count = Math.max(0, Math.min(tiles, cells))
	if (!data || count < 2) return { ribbon: "", cuts: [] }

	const slices = []
	for (let i = 0; i < count; i++) {
		const p = i * 4
		if (data[p + 3] === 0) continue
		slices.push([data[p], data[p + 1], data[p + 2]])
	}
	if (slices.length < 2) return { ribbon: "", cuts: [] }

	const rgb = (c) => `rgb(${c[0]}, ${c[1]}, ${c[2]})`
	// Each slice owns its middle: the browser blends between the stops, so the
	// ribbon reads as the video's colours rather than as ten bands, and the two
	// ends reach the rail's own edges so the ribbon covers the strip.
	const stops = slices.map((c, i) => `${rgb(c)} ${(((i + 0.5) / slices.length) * 100).toFixed(2)}%`)
	const ribbon = `linear-gradient(90deg, ${rgb(slices[0])} 0%, ${stops.join(", ")}, ${rgb(
		slices[slices.length - 1]
	)} 100%)`

	const cuts = []
	for (let i = 1; i < slices.length; i++) {
		const a = slices[i - 1]
		const b = slices[i]
		const d =
			(Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]) + Math.abs(a[2] - b[2])) / 3
		if (d >= CUT_DIFF) cuts.push(i / slices.length)
	}
	return { ribbon, cuts }
}

/**
 * Why the scrub strip has no previews to show — `""` while it has them.
 * The strip used to drop out of the DOM without a word whenever one of
 * these held (`Scrub.svelte`), which reads as "there never was a timeline"
 * (K17, `docs/ui/plan.md` §Owed). Pure, so `media.test.js` holds it.
 *
 * - No known length (`duration` 0: the probe hasn't answered, or the
 *   record has none): there is nothing to build the sheet from, so that is
 *   the reason — the video's own controls are the timeline meanwhile.
 * - `failed`: the sheet couldn't be built (a cold build whose retries ran
 *   out, or a door that refused it). The bar itself still seeks.
 */
export function scrub_note({ duration = 0, failed = false } = {}) {
	if (!(duration > 0)) return "No length known yet — nothing to build previews from."
	if (failed) return "Scrub previews couldn't be built — the bar still seeks."
	return ""
}
