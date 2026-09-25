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
 * The image widths a `srcset` may offer: the gallery's own `500_2`, the
 * retina grid's `1000_2`, and the image default's `2000_2`.
 *
 * All three are **pre-warmed** — the image policy's own rungs
 * (`slepau/kurji/src/db/mod.rs`'s `INITIAL_VERSIONS`: the tile's `500_2`
 * first, the `1000_2` a retina srcset pick lands on, and `2000_2`, the bare
 * URL's default). A `srcset` built from exactly these therefore offers no
 * candidate that is a cold derive: every rung a browser can pick is one the
 * page's own pre-warm (`socket::prewarm_page`) already queues. Offering
 * steps *outside* this set would quietly mint extra ones, the opposite of
 * what the ladder is for.
 *
 * 1000 earned its place by traffic: a DPR-2 grid cell needs more pixels than
 * the 500 rung has, so without a middle candidate the browser's only honest
 * pick was the 2000² artifact — 4× the pixels — for every cell on every
 * phone. Media that predate the rung get it on their page's next view.
 */
export const IMAGE_LADDER = [500, 1000, 2000]

/** Tile width of the storyboard sheets the scrub preview reads. */
export const SPRITE_TILE = 160
/** Sheets are SPRITE_COLS², mirroring `plan::SPRITE_COLS`. */
export const SPRITE_COLS = 10

export const probe_of = (media) => media?.meta?.probe ?? undefined

/**
 * Which family this media belongs to. Mirrors `SourceKind::from_mime` for media
 * that predate probing — the probe is authoritative when it's there.
 */
export function kind_of(media) {
	const probed = probe_of(media)?.kind
	if (probed && probed !== "unknown") return probed
	const type = media?.meta?.type ?? ""
	if (type === "application/pdf") return "document"
	if (type === "image/svg+xml") return "vector"
	if (type.startsWith("image")) return "raster"
	if (type.startsWith("video")) return "video"
	if (type.startsWith("audio")) return "audio"
	return "unknown"
}

/**
 * The poster key the gallery asks a record for — the rung `initial_versions`
 * pre-warms for a raster's own tiles and for the kinds with no viewing
 * default of their own (an audio waveform, a pdf's first page), and the rung
 * a raster's own ladder is anchored on.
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

/** The URL a record's poster lives at, from the record (or its id alone). */
export const poster_url = (media) => `/kurji/kurji/${media?.id}?${poster_q(media)}`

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

/** `1:05`, `1:02:03` — the shape a player uses, not "3723 s". */
export function duration_pretty(seconds) {
	if (!(seconds > 0)) return undefined
	const total = Math.round(seconds)
	const s = total % 60
	const m = Math.floor(total / 60) % 60
	const h = Math.floor(total / 3600)
	const pad = (v) => String(v).padStart(2, "0")
	return h ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`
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
 * Why the scrub strip has no previews to show — `""` while it has them.
 * The strip used to drop out of the DOM without a word whenever one of
 * these held (`Scrub.svelte`), which reads as "there never was a timeline"
 * (K17, `docs/ui/audit_kurji.md`). Pure, so `media.test.js` holds it.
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
