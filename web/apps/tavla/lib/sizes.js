/**
 * The shape a picture was last seen in, so the box it is about to fill can
 * be reserved before its bytes arrive.
 *
 * A chat is a column: a picture that lands where a 0 px tile stood pushes
 * everything under it down. **The box owns a record's shape** — `HEAD` answers
 * `x-media-width`/`-height` off the record's probe, and `lib/kinds.js` carries
 * it (`dims_of`), so a record is reserved before its bytes on any device. This
 * file is the **fallback**: the shape this device last saw those bytes in
 * (`naturalWidth`/`naturalHeight` on the picture's `load`), kept under its own
 * key beside the transcript cache (`lib/storage.js` owns `tavla:cache`). It
 * speaks for a picture the box did not answer for — a chart on tavla's own
 * route, a box that is down — and by the url such a picture is drawn under. It
 * is **never the truth**: a wrong or missing entry costs a jump, and the bytes
 * themselves still decide the box they fill.
 *
 * One JSON blob under `tavla:sizes`, stamped with the shape that wrote it:
 *
 *   { v: SHAPE, sizes: { <key>: { w, h, at } } }
 *
 * `<key>` is a record's proquint id, or — for a picture with no record — the
 * url it is drawn under (`lib/inline_charts.js`).
 *
 * `w`/`h` are what the element measured, `at` the moment it measured them —
 * the eviction order, oldest first ([`trim`]), because a picture seen long
 * ago is the one least likely to be opened again. The blob is bounded by
 * bytes (`SIZES_BYTES`), far below `lib/storage.js::CACHE_BYTES`: a handful
 * of rounded numbers per picture, not a read.
 *
 * A browser with no storage — a private window, the `node --test` world — is
 * a device that learns nothing and reserves nothing: every entry point below
 * degrades to the empty cache, and none of them throws. A write the store
 * refuses is the same silence, deliberately: at a line per picture, a cache
 * that costs a jump is not worth a console full of warnings (the transcript
 * blob, whose loss is a chat, says its own — `lib/storage.js::save_cache`).
 *
 * Dependency- and DOM-free on purpose (see docs/testing.md), so every rule
 * here is a `node --test` cell.
 */

/** This cache's own key — beside, never inside, the transcript blob
 *  (`lib/storage.js`'s `tavla:cache`): losing a chat is not losing a shape. */
const KEY = "tavla:sizes"

/** The shape this build reads and writes. A blob that does not carry it — an
 *  older build's, or anything else under the key — is a miss, never a
 *  misreading. */
export const SHAPE = 1

/** How many bytes of blob this cache may hold. A size is `{"w":1024,"h":768,
 *  "at":…}` beside a ~30-char id, so a few hundred pictures fit — more than a
 *  session opens twice, and small beside the transcript blob's
 *  `lib/storage.js::CACHE_BYTES`. */
export const SIZES_BYTES = 20_000

const encoder = new TextEncoder()
const byte_len = (s) => encoder.encode(s).length

/**
 * Read a stored blob: the sizes this shape holds, and only those. Junk — not
 * JSON, another shape, an entry that is not a positive pair of finite numbers
 * — is dropped rather than trusted: a size this device cannot vouch for is
 * the absence of one.
 */
export function decode(raw) {
	try {
		const blob = JSON.parse(raw)
		if (!blob || typeof blob !== "object" || blob.v !== SHAPE) return {}
		const sizes = {}
		for (const [id, e] of Object.entries(blob.sizes ?? {})) {
			if (!id || !e || typeof e !== "object") continue
			if (!Number.isFinite(e.w) || !Number.isFinite(e.h) || e.w <= 0 || e.h <= 0) continue
			sizes[id] = {
				w: Math.round(e.w),
				h: Math.round(e.h),
				at: Number.isFinite(e.at) ? e.at : 0,
			}
		}
		return sizes
	} catch {
		return {}
	}
}

/** The blob for a set of sizes, trimmed to the budget ([`trim`]). */
export function encode(sizes) {
	return JSON.stringify({ v: SHAPE, sizes: trim(sizes) })
}

/**
 * Keep the blob inside `budget` bytes: the oldest-measured sizes go first,
 * each whole (an entry is one picture's pair). The accounting is the encoded
 * blob's own bytes ([`byte_len`]) — the same reading `lib/storage.js` takes —
 * so the budget is a fact about the string about to be written, never an
 * estimate. A size that does not fit beside what is newer is left out, not
 * truncated.
 */
export function trim(sizes, budget = SIZES_BYTES) {
	const kept = {}
	const by_age = Object.entries(sizes).sort((a, b) => (b[1]?.at ?? 0) - (a[1]?.at ?? 0))
	let used = byte_len(`{"v":${SHAPE},"sizes":{}}`)
	let n = 0
	for (const [id, s] of by_age) {
		const cost = byte_len(`${JSON.stringify(id)}:${JSON.stringify(s)}`) + (n ? 1 : 0)
		if (used + cost > budget) continue
		kept[id] = s
		used += cost
		n++
	}
	return kept
}

/**
 * A picture's size, as the element measured it. `0` is what one with nothing
 * to show reports (`naturalWidth` on a broken or still-empty picture), and
 * that is not a size; neither is a missing id or a reading that is not a
 * finite positive number. A pair already known comes back as the very map it
 * arrived in (`sizes`), so the caller can tell "nothing new" from "write
 * this" — the measure fires every time a picture is drawn.
 */
export function learn(sizes, id, w, h, at = 0) {
	if (!id || !Number.isFinite(w) || !Number.isFinite(h) || w <= 0 || h <= 0) return sizes
	w = Math.round(w)
	h = Math.round(h)
	const had = sizes[id]
	if (had && had.w === w && had.h === h) return sizes
	return { ...sizes, [id]: { w, h, at } }
}

/**
 * **The one shape rule.** A shape is a *pair*: both sides finite and positive,
 * rounded to what a picture measured. Every reading a box is reserved from
 * passes through here — [`recall`] (the device's memory), `lib/kinds.js`'s
 * `dims_of` (the box's own answer for a record), and the three style rules
 * below — so they cannot drift into five verdicts. **A size with `w` and no `h`
 * is not a shape**: half a pair cannot say the height the column has to hold,
 * and a `0` side is what an empty reading reports.
 */
export function sides_of(size) {
	if (!size || !Number.isFinite(size.w) || !Number.isFinite(size.h)) return null
	if (size.w <= 0 || size.h <= 0) return null
	return { w: Math.round(size.w), h: Math.round(size.h) }
}

/** The rough size this device knows for a key, or `null` where it knows
 *  none — the fallback a reservation falls back to, read through the one shape
 *  rule ([`sides_of`]). */
export function recall(sizes, id) {
	return id ? sides_of(sizes[id]) : null
}

/**
 * **The one reservation rule**: what a picture wears before its bytes are
 * here, given a size — the width the box will *fit into*, and
 * `aspect-ratio: auto w / h`, which yields to the real image's own ratio the
 * moment it lands. `auto` is what keeps the guess honest: it is a *fallback*
 * ratio, never an override of the bytes.
 *
 * A definite width alone is **not** that box where the sheet caps a height
 * too: Chromium clamps `max-width` and `max-height` **independently** on the
 * specified-size path (the clamp does not travel through the ratio), so
 * `width: <w>px` + `max-height: 22rem` reserves `min(w, 100%) × min(w/h, cap)`
 * — full width at the cap for a portrait — and the picture then snaps to its
 * fitted box when the bytes land. The fitted width is the one whose *height*
 * also fits: `min(<w>px, cap × w / h)`, the box's own `max-height` (`cap`, a
 * CSS length) carried back through the ratio, with the sheet's
 * `max-width: 100%` clamping what is left. A box with **no** height cap omits
 * `cap` and reserves its own width and the sheet's `max-width` alone, exactly
 * as before (`.md img`).
 *
 * No size is the empty string — today's unreserved picture exactly.
 */
export function reserve_style(size, cap = null) {
	const shape = sides_of(size)
	if (!shape) return ""
	const { w, h } = shape
	const width = cap ? `min(${w}px, calc(${cap} * ${w} / ${h}))` : `${w}px`
	return `width: ${width}; aspect-ratio: auto ${w} / ${h}`
}

/**
 * **The ratio alone**, for a box the sheet already gives a width to: a chart's
 * plate (`index.scss`, `svg.chart` is `width: 100%`), a ledger tile
 * (`.pictures img` is `width: 100%` in its grid cell). Pinning the record's
 * own px width there would overflow the cell it stands in — this holds only
 * the height a picture is about to take. No size is the empty string, exactly
 * as [`reserve_style`].
 */
export function ratio_style(size) {
	const shape = sides_of(size)
	if (!shape) return ""
	return `aspect-ratio: auto ${shape.w} / ${shape.h}`
}

/**
 * **The width alone**, for a box whose shape the sheet already owns: an album
 * tile's crop is its *cell's* `aspect-ratio` (`MediaBand.svelte`), so the
 * picture in it asks the layout for one thing only — **how wide the album
 * wants to be**.
 *
 * That width is what a reserved album tile is *for*. A band is shrink-to-fit
 * (`.msg`'s `align-items`, `index.scss`) and a collage's tracks are `1fr`, so
 * the album is as wide as its pictures ask — and a picture that asks for
 * nothing is an album that is not drawn at all until its bytes arrive, every
 * tile's `aspect-ratio` height still to come. The record's own answer (or
 * this device's memory of it) is that ask. A width, and no height and no
 * ratio: the cell keeps the width (`max-width: 100%`), so the bytes land in
 * the box the answer named and move nothing. The shape is the one the other
 * rules read ([`sides_of`]) — a reading with no `h` is not a shape here
 * either, because an album tile is reserved from an answered pair or from
 * nothing at all. No shape is the empty string, exactly as [`reserve_style`].
 */
export function width_style(size) {
	const shape = sides_of(size)
	if (!shape) return ""
	return `width: ${shape.w}px`
}

/** The device's storage, or `null` where the browser will not give one. */
const storage = () => {
	try {
		return globalThis.localStorage ?? null
	} catch {
		return null
	}
}

/** The sizes this device's blob holds, or none. A store that is absent or
 *  refuses to answer is a device that reserves nothing. */
export function load_sizes(store = storage()) {
	try {
		return decode(store?.getItem(KEY))
	} catch {
		return {}
	}
}

/** Write the blob, trimmed. A refused write is a cache this device will not
 *  have, not a failure worth a line per picture. */
export function save_sizes(sizes, store = storage()) {
	try {
		store?.setItem(KEY, encode(sizes))
	} catch {}
}

/** The blob read once, then the map in hand — one read per session, the same
 *  shape `lib/kinds.js` keeps its answers in. */
let live = null
const known = () => (live ??= load_sizes())

/** The size this session knows for a record, blob first, then memory. */
export const size_of = (id) => recall(known(), id)

/** Learn a record's size from the bytes that landed, and keep it. No store
 *  is a device that learns nothing — the reading is dropped, not held where
 *  it can never be written back. */
export function remember(id, w, h) {
	const store = storage()
	if (!store) return
	const before = known()
	const next = learn(before, id, w, h, Date.now())
	if (next === before) return
	live = next
	save_sizes(next, store)
}

/** Drop the blob and what this session learned (`lib/storage.js`'s
 *  `forget_cache` for this cache's own key). */
export function forget_sizes(store = storage()) {
	live = null
	try {
		store?.removeItem(KEY)
	} catch {}
}
