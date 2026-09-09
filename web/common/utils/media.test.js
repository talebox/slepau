import test from "node:test"
import assert from "node:assert"
import {
	AR_MAX,
	AR_MIN,
	IMAGE_LADDER,
	SPRITE_COLS,
	aspect_of,
	dims_of,
	duration_pretty,
	fit_width,
	kind_of,
	sprite_interval,
	sprite_tiles,
	srcset_for,
	tile_at,
} from "./media.js"

const media = (meta, versions = {}) => ({ id: "babab-babab", meta, versions })
const raster = (w, h) => media({ type: "image/jpeg", probe: { width: w, height: h, kind: "raster" } })

test("kind comes from the probe, and falls back to the mime", () => {
	assert.equal(kind_of(raster(100, 100)), "raster")
	// A camera raw wearing an image mime: only the probe knows
	assert.equal(kind_of(media({ type: "image/tiff", probe: { kind: "raw" } })), "raw")
	// Legacy media (no probe) and failed probes (kind unknown) use the mime
	assert.equal(kind_of(media({ type: "video/mp4" })), "video")
	assert.equal(kind_of(media({ type: "audio/mpeg", probe: { kind: "unknown" } })), "audio")
	assert.equal(kind_of(media({ type: "application/pdf" })), "document")
	assert.equal(kind_of(media({ type: "image/svg+xml" })), "vector")
	assert.equal(kind_of(media({ type: "application/zip" })), "unknown")
	assert.equal(kind_of(undefined), "unknown")
})

test("a tile's shape is the media's own, clamped at the extremes", () => {
	assert.equal(aspect_of(raster(1600, 900)), 16 / 9)
	// Only past the clamp does cover-cropping ever happen
	assert.equal(aspect_of(raster(10000, 1000)), AR_MAX)
	assert.equal(aspect_of(raster(1000, 10000)), AR_MIN)
	// Assigned shapes are themselves the hint: audio is the waveform's strip,
	// cover art and binaries are square cards, an unmeasured page is portrait
	assert.equal(aspect_of(media({ type: "audio/mpeg", probe: { kind: "audio" } })), AR_MAX)
	assert.equal(
		aspect_of(media({ type: "audio/mpeg", probe: { kind: "audio", has_cover: true } })),
		1
	)
	assert.equal(aspect_of(media({ type: "application/zip" })), 1)
	assert.equal(aspect_of(media({ type: "application/pdf" })), AR_MIN)
	// Legacy media (no probe) degrade to a square, never to a broken layout
	assert.equal(aspect_of(media({ type: "image/jpeg" })), 1)
	assert.equal(aspect_of(undefined), 1)
})

test("durations read like a player, not like a number", () => {
	assert.equal(duration_pretty(65), "1:05")
	assert.equal(duration_pretty(3723), "1:02:03")
	assert.equal(duration_pretty(0), undefined)
	assert.equal(duration_pretty(undefined), undefined)
})

test("an area bound is not a width", () => {
	// 500_2 is 500² pixels of area: a square lands at 500, a 2:1 doesn't
	assert.equal(fit_width(1000, 1000, 500), 500)
	assert.equal(fit_width(2000, 1000, 500), 707)
	// Never upscales — the server won't either
	assert.equal(fit_width(300, 300, 500), 300)
	assert.equal(fit_width(0, 10, 500), undefined)
})

test("srcset only offers artifacts that are already pre-warmed", () => {
	const big = raster(4000, 3000)
	const set = srcset_for(big.id, big, { type: "image/webp", max: "500_2" })
	assert.equal(
		set,
		"/kurji/kurji/babab-babab?type=image/webp&max=500_2 577w, " +
			"/kurji/kurji/babab-babab?type=image/webp&max=1000_2 1155w, " +
			"/kurji/kurji/babab-babab?type=image/webp&max=2000_2 2309w"
	)
	// Every step is one the service pre-warms
	IMAGE_LADDER.forEach((step) => assert.ok(set.includes(`max=${step}_2`)))

	// A small source: the bigger step resolves to the same artifact, so there's
	// nothing to choose between
	const small = raster(400, 300)
	assert.equal(srcset_for(small.id, small, { type: "image/webp", max: "500_2" }), undefined)

	// A transform changes *which* picture this is; other sizes are other frames
	assert.equal(
		srcset_for(big.id, big, { type: "image/webp", max: "500_2", ss: "1" }),
		undefined
	)
	// Off-ladder bounds (the Details query box) are left alone
	assert.equal(srcset_for(big.id, big, { type: "image/webp", max: "750_2" }), undefined)
	// Nothing measured, nothing to promise
	assert.equal(srcset_for("x", media({ type: "image/jpeg" }), { type: "image/webp", max: "500_2" }), undefined)
	assert.equal(dims_of(media({ type: "image/jpeg" })), undefined)
})

test("sprite geometry agrees with the sheet the server builds", () => {
	const tiles = SPRITE_COLS * SPRITE_COLS
	// ~100 tiles whatever the length, so one sprite key per media
	for (const duration of [120, 1200, 3600]) {
		assert.ok(Math.abs(sprite_interval(duration) * tiles - duration) < 1)
		assert.equal(sprite_tiles(duration), tiles)
	}
	// Short clips hit the 10/s sampling ceiling instead of asking for 100 frames
	assert.equal(sprite_interval(3), 0.1)
	assert.equal(sprite_tiles(3), 30)
	assert.equal(sprite_interval(0), 1)

	// Tile lookup walks the grid row by row, and never past the end
	assert.deepEqual(tile_at(0, 1000), { index: 0, col: 0, row: 0 })
	assert.deepEqual(tile_at(100, 1000), { index: 10, col: 0, row: 1 })
	assert.deepEqual(tile_at(999, 1000), { index: 99, col: 9, row: 9 })
	assert.deepEqual(tile_at(5000, 1000), { index: 99, col: 9, row: 9 })
	assert.deepEqual(tile_at(-5, 1000), { index: 0, col: 0, row: 0 })
})
