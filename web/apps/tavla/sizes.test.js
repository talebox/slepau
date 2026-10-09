/**
 * The learned size cache (`lib/sizes.js`): one JSON blob under `tavla:sizes`,
 * bounded by bytes and evicting the oldest first. It is the memory that lets
 * a picture's box be reserved before its bytes are here, and it is never the
 * truth — a wrong entry costs a jump. No DOM: the only browser thing it
 * touches is `localStorage`, injected here as a plain `Map`-shaped store.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import {
	SIZES_BYTES,
	SHAPE,
	decode,
	forget_sizes,
	learn,
	load_sizes,
	ratio_style,
	recall,
	remember,
	reserve_style,
	save_sizes,
	size_of,
	trim,
	width_style,
} from "./lib/sizes.js"
import { dims_of } from "./lib/kinds.js"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const band = read("./MediaBand.svelte")
const assistant = read("./AssistantMessage.svelte")
const inline = read("./lib/inline_sizes.js")

// ── the rule a reservation is built from ──────────────────────────────
test("a learned size is a width and a ratio, and no size is no box", () => {
	assert.equal(
		reserve_style({ w: 800, h: 600 }),
		"width: 800px; aspect-ratio: auto 800 / 600",
		"a box with no height cap reserves its own width, the sheet's max-width alone"
	)
	assert.equal(reserve_style({ w: 800.4, h: 600.6 }), "width: 800px; aspect-ratio: auto 800 / 601")
	// A box that caps its height (the one-picture tile, `MediaBand.svelte`'s
	// `max-height: 22rem`) reserves the width the *fitted* picture takes: the
	// cap carried back through the ratio, because a definite width clamped by
	// `max-width` cannot pull its height back — the two clamps are independent.
	assert.equal(
		reserve_style({ w: 1125, h: 2436 }, "22rem"),
		"width: min(1125px, calc(22rem * 1125 / 2436)); aspect-ratio: auto 1125 / 2436",
		"a taller-than-cap portrait reserves the width whose height fits the cap"
	)
	assert.equal(
		reserve_style({ w: 1000, h: 300 }, "22rem"),
		"width: min(1000px, calc(22rem * 1000 / 300)); aspect-ratio: auto 1000 / 300",
		"one shorter than the cap keeps its own width — the min keeps it"
	)
	// No size, or one nobody can use: today's unreserved picture exactly.
	assert.equal(reserve_style(null), "")
	assert.equal(reserve_style(null, "22rem"), "")
	assert.equal(reserve_style({ w: 0, h: 600 }), "")
	assert.equal(reserve_style({ w: 800, h: NaN }, "22rem"), "")
	assert.equal(reserve_style({ w: 800, h: Infinity }), "")
})

test("the tile's own height cap is the sheet's own", () => {
	// The reservation names the cap it carries back (`reserve_style(size,
	// TILE_CAP)`); the sheet clamps the same box to it. A cap moved in one is
	// moved in the other, or this cell fails.
	const cap = /const TILE_CAP = "([^"]+)"/.exec(band)?.[1]
	assert.equal(cap, "22rem", "the tile names its height cap")
	assert.match(band, /reserve_style\(size, TILE_CAP\)/, "and hands it to the rule")
	assert.ok(band.includes(`max-height: ${cap}`), "and the sheet clamps the box to it")
})

test("the ratio alone is what a box with a width already reserves from", () => {
	// A chart's plate and a ledger tile are `width: 100%` in the sheet; pinning
	// the record's own px width there would overflow the cell it stands in.
	assert.equal(ratio_style({ w: 800, h: 480 }), "aspect-ratio: auto 800 / 480")
	assert.equal(ratio_style({ w: 800.4, h: 600.6 }), "aspect-ratio: auto 800 / 601")
	assert.equal(ratio_style(null), "")
	assert.equal(ratio_style({ w: 0, h: 480 }), "")
})

test("an album tile asks for a width and nothing else", () => {
	// The crop is the cell's own `aspect-ratio` (`MediaBand.svelte`), so the
	// tile asks the layout for one thing: how wide the album wants to be. A
	// height or a ratio here would fight the crop, and a band that is
	// shrink-to-fit has nothing else to size its `1fr` tracks from.
	assert.equal(width_style({ w: 6000, h: 4000 }), "width: 6000px")
	assert.equal(width_style({ w: 480.4, h: 480 }), "width: 480px")
	assert.equal(width_style(null), "")
	assert.equal(width_style({ w: 0, h: 480 }), "")
	assert.equal(width_style({ w: NaN, h: 480 }), "")
})

// ── one shape rule, one verdict ────────────────────────────────────────
test("one shape rule: a shape is a pair, and every reading agrees", () => {
	// The five places that used to decide "is this a shape" — the three style
	// rules, `recall`, and `lib/kinds.js::dims_of` — now read it through one
	// (`lib/sizes.js::sides_of`). A size with `w` and no `h` is no shape
	// anywhere: half a pair cannot say the height the column has to hold.
	const shapes = [
		[{ w: 800, h: 480 }, true],
		[{ w: 800.4, h: 600.6 }, true],
		[{ w: 800 }, false],
		[{ w: 0, h: 4 }, false],
		[{ w: 800, h: 0 }, false],
		[{ w: NaN, h: 4 }, false],
		[{ w: Infinity, h: 4 }, false],
		[null, false],
	]
	for (const [shape, ok] of shapes) {
		assert.deepEqual(
			[
				reserve_style(shape) !== "",
				ratio_style(shape) !== "",
				width_style(shape) !== "",
				recall({ s: shape }, "s") !== null,
			],
			[ok, ok, ok, ok],
			`${JSON.stringify(shape)} reads one way through every rule`
		)
	}
	// `dims_of` is that same rule over the box's own answer.
	assert.deepEqual(dims_of({ type: "image/png", w: 800, h: 480 }), { w: 800, h: 480 })
	assert.equal(dims_of({ type: "image/png", w: 800 }), null, "no `h` is no shape")
	assert.equal(dims_of({ type: "image/png", w: 0, h: 4 }), null)
	assert.equal(dims_of({ failed: true, w: 800, h: 480 }), null)
})

test("a size is learned from the bytes, and nothing else is", () => {
	const none = {}
	// `naturalWidth` is 0 on a picture with nothing to show; a non-finite or
	// missing reading is no size either, and nothing is written for them.
	assert.equal(learn(none, "a", 0, 600), none)
	assert.equal(learn(none, "a", 800, 0), none)
	assert.equal(learn(none, "a", NaN, 600), none)
	assert.equal(learn(none, "a", Infinity, 600), none)
	assert.equal(learn(none, "a", 800, -1), none)
	assert.equal(learn(none, "", 800, 600), none, "no id, nothing to key it by")
	// Rounded: what an element measured, not sub-pixel noise.
	const one = learn(none, "a", 800.4, 600.6, 7)
	assert.deepEqual(one, { a: { w: 800, h: 601, at: 7 } })
	// The measure fires on every draw; the same shape is not a new write.
	assert.equal(learn(one, "a", 800, 601, 9), one)
	const other = learn(one, "a", 400, 300, 9)
	assert.deepEqual(recall(other, "a"), { w: 400, h: 300 })
	assert.deepEqual(recall(one, "a"), { w: 800, h: 601 }, "and the map it grew from is untouched")
})

test("a record nobody measured reserves nothing", () => {
	assert.equal(recall({}, "a"), null)
	assert.equal(recall({ a: { w: 0, h: 0 } }, "a"), null)
	assert.deepEqual(recall({ a: { w: 800, h: 600 } }, "a"), { w: 800, h: 600 })
	assert.equal(recall({ a: { w: 800, h: 600 } }, ""), null)
})

// ── the blob: its own shape, its own bound ─────────────────────────────
test("a blob of another shape, or of junk, is nothing", () => {
	assert.deepEqual(decode(null), {})
	assert.deepEqual(decode("not json"), {})
	assert.deepEqual(decode(JSON.stringify({ v: 99, sizes: { a: { w: 1, h: 1 } } })), {})
	assert.deepEqual(decode(JSON.stringify({ v: SHAPE, sizes: "nope" })), {})
	// Entries that are not a positive pair of finite numbers are dropped; the
	// good ones beside them stay.
	const raw = JSON.stringify({
		v: SHAPE,
		sizes: {
			good: { w: 800, h: 600, at: 5 },
			zero: { w: 0, h: 600 },
			negative: { w: 800, h: -1 },
			text: "nope",
			nan: { w: "x", h: 600 },
			infinite: { w: Infinity, h: 600 },
			no_time: { w: 40, h: 30 },
		},
	})
	assert.deepEqual(decode(raw), {
		good: { w: 800, h: 600, at: 5 },
		no_time: { w: 40, h: 30, at: 0 },
	})
})

test("the blob stays inside its own budget, oldest first", () => {
	const sizes = {}
	for (let i = 1; i <= 40; i++) sizes[`id-${i}`] = { w: 1000, h: 1000, at: i }
	const kept = trim(sizes, 400)
	const bytes = new TextEncoder().encode(JSON.stringify({ v: SHAPE, sizes: kept })).length
	assert.ok(bytes <= 400, `trimmed to ${bytes} bytes`)
	assert.ok(kept["id-40"], "the newest is kept")
	assert.ok(!kept["id-1"], "the oldest went first")
	const oldest_kept = Math.min(...Object.values(kept).map((s) => s.at))
	const newest_dropped = Math.max(
		...Object.keys(sizes)
			.filter((id) => !kept[id])
			.map((id) => sizes[id].at)
	)
	assert.ok(oldest_kept > newest_dropped, "everything kept is newer than everything dropped")
	// A hold that is smaller than one entry keeps nothing rather than cutting it.
	assert.deepEqual(trim(sizes, 1), {})
	assert.ok(SIZES_BYTES > 400 && SIZES_BYTES < 100_000)
})

// ── the device's store, and the device without one ─────────────────────
test("a device without storage learns nothing, reserves nothing, and never throws", () => {
	delete globalThis.localStorage
	forget_sizes()
	assert.doesNotThrow(() => remember("a", 800, 600))
	assert.equal(size_of("a"), null, "nothing held where it could never be written back")
	assert.deepEqual(load_sizes(), {})
	assert.doesNotThrow(() => save_sizes({ a: { w: 1, h: 1, at: 0 } }))
	assert.doesNotThrow(() => forget_sizes())
})

test("a store is written its own key, and a repeated measure is not rewritten", () => {
	const entries = new Map()
	let writes = 0
	globalThis.localStorage = {
		getItem: (k) => (entries.has(k) ? entries.get(k) : null),
		setItem: (k, v) => {
			writes++
			entries.set(k, String(v))
		},
		removeItem: (k) => void entries.delete(k),
	}
	try {
		forget_sizes()
		remember("hobab_dabab", 800, 600)
		assert.equal(size_of("hobab_dabab")?.w, 800, "this session knows it at once")
		assert.equal(writes, 1, "and it is written once")
		assert.equal(entries.has("tavla:sizes"), true, "under this cache's own key")
		assert.equal(entries.has("tavla:cache"), false, "not inside the transcript blob's")
		assert.deepEqual(load_sizes(globalThis.localStorage).hobab_dabab, {
			w: 800,
			h: 600,
			at: load_sizes(globalThis.localStorage).hobab_dabab.at,
		})
		remember("hobab_dabab", 800, 600)
		assert.equal(writes, 1, "the same shape from a later draw is not a write")
		// A store that refuses a write is not a throw.
		assert.doesNotThrow(() =>
			save_sizes({ x: { w: 1, h: 1, at: 0 } }, { setItem: () => { throw new Error("quota") } })
		)
		forget_sizes()
		assert.equal(entries.has("tavla:sizes"), false, "dropped, key and all")
		assert.equal(size_of("hobab_dabab"), null)
	} finally {
		delete globalThis.localStorage
	}
})

// ── the picture that is the message ────────────────────────────────────
test("the one picture wears the reserved shape until its bytes land", () => {
	assert.match(
		band,
		/const size = dims_of\(known\(file\)\) \?\? size_of\(file\.id\)/,
		"the band asks the box for the record's own shape, the cache for the rest"
	)
	assert.match(band, /style=\{collage\.top\.reserve\}/)
	assert.match(
		band,
		/remember\(file\.id, e\.currentTarget\.naturalWidth, e\.currentTarget\.naturalHeight\)/,
		"the bytes that landed are what teaches it"
	)
	assert.match(band, /on:load=\{landed\(collage\.top\.file\)\}/)
})

// ── the album's tiles, which are not the same box ───────────────────────
test("every tile of an album asks for a width, not only the one picture", () => {
	// An album is a `width: 100%` grid inside a *shrink-to-fit* band: its `1fr`
	// tracks are sized from what their pictures ask for, so a tile that asks
	// for nothing leaves the whole album 0 wide until the bytes arrive — and
	// every tile's `aspect-ratio` height with it.
	assert.match(band, /width: here \? "" : width_style\(size\)/, "built once, worn by each tile")
	assert.match(band, /style=\{collage\.top\.width\}/, "the wide tile on top")
	assert.match(band, /style=\{tile\.width\}/, "and every tile under it")
	assert.match(band, /max-width: 100%/, "the cell keeps the width the answer asked for")
})

// ── the pictures in her words ──────────────────────────────────────────
test("the pictures in her words are walked like the charts", () => {
	assert.match(assistant, /use:inline_sizes/, "the same block the charts are inlined in")
	assert.match(inline, /record_id\(img\.getAttribute\("src"\) \?\? ""\)/, "only a record's shape")
	assert.match(
		inline,
		/dims_of\(get\(kinds\.kinds\$\)\[id\]\) \?\? size_of\(id\)/,
		"the box's own answer first, the device's memory behind it"
	)
	assert.match(
		inline,
		/remember\(id, img\.naturalWidth, img\.naturalHeight\)/,
		"and taught by the bytes that land"
	)
})
