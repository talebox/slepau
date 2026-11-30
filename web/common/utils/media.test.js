import test from "node:test"
import assert from "node:assert"
import { readFileSync } from "node:fs"
import { rust_const } from "./rust_source.js"
import {
	AR_MAX,
	AR_MIN,
	IMAGE_LADDER,
	POSTER_Q,
	SPRITE_COLS,
	VIDEO_POSTER_Q,
	VIDEO_STAGE_Q,
	aspect_of,
	dims_of,
	duration_pretty,
	fit_width,
	fullscreen_of,
	kind_of,
	landed,
	played_pretty,
	poster_need,
	poster_at,
	poster_q,
	poster_q_box,
	poster_rung,
	poster_url,
	same_cover,
	scrub_note,
	sprite_interval,
	sprite_tiles,
	srcset_for,
	tile_at,
	timeline_of,
	time_readout,
} from "./media.js"

const media = (meta, versions = {}) => ({ id: "babab-babab", meta, versions })
const raster = (w, h) => media({ type: "image/jpeg", probe: { width: w, height: h, kind: "raster" } })

test("kind comes from the probe, and falls back to the mime", () => {
	assert.equal(kind_of(raster(100, 100)), "raster")
	// A camera raw wearing an image mime: only the probe knows
	assert.equal(kind_of(media({ type: "image/tiff", probe: { kind: "raw" } })), "raw")
	// Un-probed media and failed probes (kind unknown) use the mime
	assert.equal(kind_of(media({ type: "video/mp4" })), "video")
	assert.equal(kind_of(media({ type: "audio/mpeg", probe: { kind: "unknown" } })), "audio")
	assert.equal(kind_of(media({ type: "application/pdf" })), "document")
	assert.equal(kind_of(media({ type: "image/svg+xml" })), "vector")
	assert.equal(kind_of(media({ type: "application/zip" })), "unknown")
	assert.equal(kind_of(undefined), "unknown")
})

/** A Rust function's body, by name — from its `{` to its own closing line. */
const rust_fn = (source, name) => {
	const at = source.indexOf(`fn ${name}(`)
	assert.ok(at > 0, `the Rust still has \`fn ${name}\``)
	const open = source.indexOf("{", at)
	const close = source.indexOf("\n}", open)
	assert.ok(open > 0 && close > open, `\`fn ${name}\` has a body a cell can read`)
	return source.slice(open, close)
}

/**
 * **A probe-less heif or camera raw is `raw`, exactly as the box answers it**
 * (`slepau/kurji/src/db/probe.rs:49`): `SourceKind::from_mime` returns `Raw`
 * for `extract::is_heif(mime)` and for `image/x-canon-cr2`. Both are read out
 * of the Rust — `is_heif`'s own *forms* (`starts_with`/`==`, because that
 * predicate is not a list a page could re-spell) and the one mime `from_mime`
 * names beside it — and the page's `kind_of` is driven from them: a spelling
 * either file changes alone is red here, with the box's word and the page's in
 * the sentence.
 *
 * A prefix is covered with its `-sequence` spelling, and the one equality is
 * held *exact*: `image/avif-sequence` is a heif still on neither side.
 */
test("a probe-less heif or camera raw is raw, as the box's from_mime answers", () => {
	const rust = (file) =>
		readFileSync(new URL(`../../../slepau/kurji/src/db/${file}`, import.meta.url), "utf8")
	const heif = rust_fn(rust("extract.rs"), "is_heif")
	const prefixes = [...heif.matchAll(/starts_with\("([^"]+)"\)/g)].map((m) => m[1])
	const exact = [...heif.matchAll(/mime == "([^"]+)"/g)].map((m) => m[1])
	const besides = /is_heif\(mime\)\s*\|\|\s*mime == "([^"]+)"/.exec(rust("probe.rs"))?.[1]
	assert.ok(prefixes.length && exact.length && besides, `is_heif is \`${heif.trim()}\``)
	const box_raw = (type) =>
		prefixes.some((p) => type.startsWith(p)) || exact.includes(type) || type === besides

	for (const type of [
		...prefixes.map((p) => `${p}-sequence`),
		...exact,
		besides,
		"image/avif-sequence",
		"image/jpeg",
		"image/tiff",
		"image/webp",
	])
		assert.equal(
			kind_of(media({ type })),
			box_raw(type) ? "raw" : "raster",
			`${type}: the box says ${box_raw(type) ? "Raw" : "Raster"}`,
		)
})

test("a sleeve's identity is the URL, and a blank is not a picture", () => {
	// **the owner's rule** (2026-12-06): *"cover doesn't fade in/out if it's the
	// same cover"* — two tracks of one album drawn at the album's own URL are one
	// picture, and the caller keeps its layer
	const night = poster_at("night-1")
	assert.equal(same_cover(night, poster_at("night-1")), true, "the same URL is the same picture")
	assert.equal(same_cover(night, poster_at("night-2")), false, "another record's rung is another fetch")
	assert.equal(same_cover(night, `${night}&ss=1`), false, "a video's later rung is a different picture")
	// **empty is never the same**: two records with no cover are two records
	assert.equal(same_cover("", ""), false)
	assert.equal(same_cover(null, ""), false)
	assert.equal(same_cover(undefined, undefined), false)
	// whitespace is not a URL either
	assert.equal(same_cover("  ", "  "), false)
	assert.equal(same_cover(" /kurji/kurji/a?x ", "/kurji/kurji/a?x"), true, "the URL, trimmed")
});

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
	// Un-probed media degrades to a square, never to a broken layout
	assert.equal(aspect_of(media({ type: "image/jpeg" })), 1)
	assert.equal(aspect_of(undefined), 1)
})

test("durations read like a player, not like a number", () => {
	assert.equal(duration_pretty(65), "1:05")
	assert.equal(duration_pretty(3723), "1:02:03")
	assert.equal(duration_pretty(0), undefined)
	assert.equal(duration_pretty(undefined), undefined)
	// a length nobody knows is no length at all — the same `undefined` says so
	assert.equal(duration_pretty(Infinity), undefined, "a live body has no length to draw, and `NaN:NaN` is not a clock")
	assert.equal(duration_pretty(NaN), undefined)

	// **A played second is the one that has passed** (`played_pretty`): the
	// playhead *and* the player's total floor together, so two faces of one page
	// cannot say two seconds for one sound, and a face never reads ahead of the
	// sound. A bare length, with no playhead beside it, still rounds.
	assert.equal(played_pretty(65.4), "1:05")
	assert.equal(played_pretty(65.9), "1:05", "a second that has not elapsed is a lie")
	assert.equal(played_pretty(59.9), "0:59", "…so the last second is not the next one")
	assert.equal(duration_pretty(65.9), "1:06", "a length with no head beside it is a measurement")
	assert.equal(played_pretty(3723.8), "1:02:03")
	assert.equal(played_pretty("61.7"), "1:01", "the strip's numbers arrive as either kind")
	// …and the same refusals: a thing nobody can read is no clock at all
	assert.equal(played_pretty(0), undefined)
	assert.equal(played_pretty(-4), undefined)
	assert.equal(played_pretty(undefined), undefined)
	assert.equal(played_pretty(Infinity), undefined)
	assert.equal(played_pretty("nope"), undefined)
})

test("an area bound is not a width", () => {
	// 500_2 is 500² pixels of area: a square lands at 500, a 2:1 doesn't
	assert.equal(fit_width(1000, 1000, 500), 500)
	assert.equal(fit_width(2000, 1000, 500), 707)
	// Never upscales — the server won't either
	assert.equal(fit_width(300, 300, 500), 300)
	assert.equal(fit_width(0, 10, 500), undefined)
})

test("srcset offers the pre-warmed rungs, and the stage's zoom rung last", () => {
	const big = raster(4000, 3000)
	const set = srcset_for(big.id, big, { type: "image/webp", max: "500_2" })
	assert.equal(
		set,
		"/kurji/kurji/babab-babab?type=image/webp&max=125_2 144w, " +
			"/kurji/kurji/babab-babab?type=image/webp&max=500_2 577w, " +
				"/kurji/kurji/babab-babab?type=image/webp&max=1000_2 1155w, " +
				"/kurji/kurji/babab-babab?type=image/webp&max=2000_2 2309w, " +
				"/kurji/kurji/babab-babab?type=image/webp&max=4000_2 4000w"
	)
	// Every step is one the service pre-warms — bar `4000`, the stage's zoom
	// rung, which a box only asks for once it is magnified past what the 2000
	// candidate has pixels, and which it waits on (`202 + Retry-After`).
	IMAGE_LADDER.forEach((step) => assert.ok(set.includes(`max=${step}_2`)))

	// A small source: the steps above its own size resolve to the same
	// artifact, so the honest choice below it is the whole ladder — the 125
	// rung is a real build where the 500 one *is* the original webp
	const small = raster(400, 300)
	assert.equal(
		srcset_for(small.id, small, { type: "image/webp", max: "500_2" }),
		"/kurji/kurji/babab-babab?type=image/webp&max=125_2 144w, " +
			"/kurji/kurji/babab-babab?type=image/webp&max=500_2 400w"
	)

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

/** **The sheet's grid is the planner's own** — `SPRITE_COLS` is the number the
 *  whole storyboard geometry hangs off, and `plan::SPRITE_COLS` is its owner.
 *  Read it out of `slepau/kurji/src/db/plan.rs`, not a second 10. */
test("the storyboard grid is plan::SPRITE_COLS, not a page's memory", () => {
	const where = "slepau/kurji/src/db/plan.rs"
	const plan = readFileSync(new URL(`../../../${where}`, import.meta.url), "utf8")
	assert.equal(SPRITE_COLS, rust_const(plan, "SPRITE_COLS", where), "sheets are SPRITE_COLS² tiles")
})

test("the atlas is a timeline: the video's colours, and where it cuts", () => {
	// What `ImageData` hands back over the sheet drawn at one pixel per tile:
	// RGBA bytes, row-major — which is time's own order (`tile_at`)
	const sheet = (rows, cols = SPRITE_COLS) => ({
		width: cols,
		height: rows.length,
		data: new Uint8ClampedArray(rows.flat(2)),
	})
	const RED = [200, 30, 30, 255]
	const BLUE = [20, 40, 200, 255]

	// Four tiles over a 2-wide grid: two of one shot, then a hard cut. One stop
	// per tile, in the middle of its own slice (the browser blends between
	// them, so the strip reads as the video's colours and not as bands), and the
	// two ends reaching the rail's own edges.
	const hard = timeline_of(sheet([[RED, RED], [BLUE, BLUE]]), 2, 4)
	assert.equal(
		hard.ribbon,
		"linear-gradient(90deg, rgb(200, 30, 30) 0%, rgb(200, 30, 30) 12.50%, " +
			"rgb(200, 30, 30) 37.50%, rgb(20, 40, 200) 62.50%, " +
			"rgb(20, 40, 200) 87.50%, rgb(20, 40, 200) 100%)"
	)
	assert.deepEqual(hard.cuts, [0.5])

	// The drift inside one shot is not a scene: a lamp dimming, a face moving,
	// a pan down a corridor
	const drift = timeline_of(sheet([[RED, [188, 36, 36]], [BLUE, [26, 46, 190]]]), 2, 4)
	assert.deepEqual(drift.cuts, [0.5], "only the cut, never the drift")

	// A short clip's sheet has holes at the end. A transparent tile is no colour
	// at all (`sprite_tiles` is the count; this is the belt for a sheet that
	// pads in alpha), the ribbon spans only the frames there are, and a cut is
	// still a cut
	const HOLE = [0, 0, 0, 0]
	const short = timeline_of(sheet([[RED, BLUE], [HOLE, HOLE]]), 2, 4)
	assert.deepEqual(short.cuts, [0.5])
	assert.ok(short.ribbon.startsWith("linear-gradient(90deg, rgb(200, 30, 30) 0%"), short.ribbon)
	assert.ok(short.ribbon.includes("rgb(20, 40, 200) 75.00%"), short.ribbon)
	assert.ok(!short.ribbon.includes("rgb(0, 0, 0)"), short.ribbon)

	// Nothing to read: no sheet, one tile, or a sheet with no pixels — the strip
	// falls back to its plain rail, and the words say why (`scrub_note`)
	assert.deepEqual(timeline_of(undefined), { ribbon: "", cuts: [] })
	assert.deepEqual(timeline_of(sheet([[RED]]), 1, 1), { ribbon: "", cuts: [] })
	assert.deepEqual(timeline_of(sheet([])), { ribbon: "", cuts: [] })
})

test("the player's clock and the two full-screen roads", () => {
	// The clock: what has played, and the whole — and a length nobody knows yet
	// is the clock alone, never a `0:00` that reads as "nothing"
	assert.equal(time_readout(7, 44), "0:07 / 0:44")
	// the pair floors together, so the head and the whole it stands in agree
	assert.equal(time_readout(7.9, 44.9), "0:07 / 0:44")
	assert.equal(time_readout(0, 3965), "0:00 / 1:06:05")
	assert.equal(time_readout(7, 0), "0:07")
	assert.equal(time_readout(7, undefined), "0:07")
	assert.equal(time_readout(undefined, undefined), "0:00")

	// Full screen: a desk's own road first — asked of *our* wrapper, so the
	// chrome we drew goes with the picture — then Safari-on-an-iPhone's, on the
	// video itself, where Apple's player takes over. Neither is a `null` the
	// player has to say out loud rather than a button that does nothing.
	assert.equal(fullscreen_of({ requestFullscreen: () => {} }), "requestFullscreen")
	assert.equal(fullscreen_of({ webkitEnterFullscreen: () => {} }), "webkitEnterFullscreen")
	// The desk road wins when both stand there: it is the one that keeps our chrome
	assert.equal(
		fullscreen_of({ requestFullscreen: () => {}, webkitEnterFullscreen: () => {} }),
		"requestFullscreen"
	)
	assert.equal(fullscreen_of({}), null)
	assert.equal(fullscreen_of(null), null)
	assert.equal(fullscreen_of(undefined), null)
})

test("a dense cell's poster asks the rung its own box lands on", () => {
	// The field's own cells (`Field.svelte`'s `cell_px`): 34–46px, so ≈68–92
	// device pixels at the retina density — the policy's bottom rung, where
	// the tile used to ask `POSTER_Q`'s 500²
	for (const px of [34, 40, 46]) {
		assert.equal(poster_need(px, px), px * 2)
		assert.equal(poster_rung(px, px), 125, `${px}px cell`)
	}
	// Density is clamped at 2, the same clamp the thumb door makes: a DPR-3
	// phone asks what a retina one asks, and an unmeasured box is a cell
	assert.equal(poster_rung(46, 46, 3), poster_rung(46, 46, 2))
	assert.equal(poster_rung(0, 0, 0), 125)

	// The key: a dense box names the rung it lands on …
	const pic = raster(4000, 3000)
	assert.equal(poster_q_box(pic, 46, 46), "type=image/webp&max=125_2")
	assert.equal(poster_q_box(pic, 34, 46, 3), "type=image/webp&max=125_2")
	// … and a box past the bottom rung keeps the gallery's own key — the
	// browse flow's rows ask `poster_q` today, and the poster rungs have no
	// `250` for a mid-size box to land on rather than a soft `125_2`
	assert.equal(poster_q_box(pic, 112, 112), POSTER_Q, "a rail-cell-sized box")
	assert.equal(poster_q_box(pic, 170, 170), POSTER_Q, "a phone row")
	assert.equal(poster_q_box(pic, 270, 270), POSTER_Q, "the desktop row")
	// … and a video's or an unmeasurable record's own key whatever the box
	const clip = media({
		type: "video/mp4",
		probe: { kind: "video", width: 1920, height: 1080, duration: 30 },
	})
	assert.equal(poster_q_box(clip, 46, 46), VIDEO_POSTER_Q, "video untouched")
	assert.equal(poster_q_box({ id: "babab-babab" }, 46, 46), VIDEO_POSTER_Q)
	// … and so does a recording: audio's only policy rung is the gallery's
	// `500_2` (`db::INITIAL_VERSIONS`'s `audio` line), so snapping a dense
	// sound cell down to `125_2` would ask a key nothing pre-warms — the
	// field's counted sound asked a cold rung before this (the owner's
	// library had 17 built against 60 records).
	const song = media({ type: "audio/mpeg", probe: { kind: "audio", duration: 180 } })
	assert.equal(poster_q_box(song, 34, 46), POSTER_Q, "a recording keeps the rung the box builds")
	assert.equal(poster_q_box(song, 46, 46), POSTER_Q)

	// A small ask still gets the climb: the first candidate *is* the ask, and
	// the honest steps above it are the pre-warmed ones — then the stage's zoom
	// rung, which a tile's `sizes` never reaches
	const set = srcset_for(pic.id, pic, { type: "image/webp", max: "125_2" })
	assert.ok(set.startsWith("/kurji/kurji/babab-babab?type=image/webp&max=125_2 144w, "))
	assert.ok(set.includes("max=2000_2 2309w"))
	assert.ok(set.endsWith("max=4000_2 4000w"))
})

/**
 * **One ladder, and the planner's** (`slepau/kurji/src/db/plan.rs::DIM_LADDER`).
 * A poster ask may only name a rung the box builds, so `IMAGE_LADDER` is a
 * *subset* of the planner's ladder (the poster rungs carry no `250`). The rungs
 * are parsed out of the Rust planner rather than re-spelled beside it: a rung
 * either file changes alone is red here, with both ladders in the sentence.
 */
test("the client's rungs are the planner's own, and never a second ladder", () => {
	const plan = readFileSync(new URL("../../../slepau/kurji/src/db/plan.rs", import.meta.url), "utf8")
	const planner = rust_const(plan, "DIM_LADDER", "slepau/kurji/src/db/plan.rs")
	for (const rung of IMAGE_LADDER)
		assert.ok(
			planner.includes(rung),
			`media.js asks for \`max=${rung}_2\`; plan::DIM_LADDER is ${planner.join(", ")} — a rung the box never builds`,
		)
})

test("poster_q asks each kind for a key the box pre-warms", () => {
	const clip = media({
		type: "video/mp4",
		probe: { kind: "video", width: 1920, height: 1080, duration: 30 },
	})
	const pic = raster(4000, 3000)
	const song = media({ type: "audio/mpeg", probe: { kind: "audio", duration: 180 } })
	const pdf = media({
		type: "application/pdf",
		probe: { kind: "document", width: 595, height: 842, pages: 3 },
	})

	// The gallery's rung, for every kind whose still is a plain build — the
	// key `initial_versions` pre-warms for a picture's tile, a waveform and a
	// pdf page
	for (const m of [pic, song, pdf]) assert.equal(poster_q(m), POSTER_Q)

	// A video's still is a frame grab, and frame 0 of real-world video is
	// routinely black: its own `ss=1` key, the one its policy pre-warms
	assert.equal(poster_q(clip), VIDEO_POSTER_Q)
	assert.notEqual(poster_q(clip), POSTER_Q, "never the plain, black frame 0")

	// A record we can't inspect (an album embed, a note's inline media): one
	// ask has to be right whatever it turns out to be — `ss` is a video-only
	// transform, stripped by the planner for every other kind (`plan::gate`)
	assert.equal(poster_q({ id: "babab-babab" }), VIDEO_POSTER_Q)
	assert.equal(poster_url({ id: "babab-babab" }), `/kurji/kurji/babab-babab?${VIDEO_POSTER_Q}`)
	assert.equal(poster_url(clip), `/kurji/kurji/babab-babab?${VIDEO_POSTER_Q}`)
	assert.equal(poster_url(pic), `/kurji/kurji/babab-babab?${POSTER_Q}`)

	// The stage's video poster is a rung up the same ladder, pre-warmed too
	assert.equal(VIDEO_STAGE_Q, "type=image/webp&max=1000_2&ss=1")

	// And no video is ever offered a ladder of plain rungs: `srcset` would
	// pick between cold frame-0 builds next to a `src` that is neither
	assert.equal(
		srcset_for(clip.id, clip, { type: "image/webp", max: "500_2" }),
		undefined,
		"the image ladder is not a video's"
	)
})

/**
 * **A poster key is not a URL** — and that is the owner's report (2026-11-02:
 * *videos showing up without a cover at all everywhere they can be played*).
 * The facts door answers a key (`ends.rs::Facts::poster`), every ladder
 * function here answers a key, and a key assigned to an element's `poster`
 * resolves against the page's own route: the cover never loads. `poster_at` is
 * the one place a record and its key become the URL a player wears.
 */
test("a record and a poster key become the cover's URL, once", () => {
	const id = "babab-babab-babab-babab"
	const FORM = `/kurji/kurji/${id}`

	// a facts answer: the door names the key, the record names the route
	assert.equal(poster_at(id, VIDEO_POSTER_Q), `${FORM}?${VIDEO_POSTER_Q}`)
	// …and a caller that has only an id asks the ladder's own key
	assert.equal(poster_at(id), `${FORM}?${VIDEO_POSTER_Q}`)
	// a whole URL is already one — the twins' markup carries the stage's rung,
	// and a composed ask handed back in must not be joined twice
	assert.equal(poster_at(id, `${FORM}?${VIDEO_STAGE_Q}`), `${FORM}?${VIDEO_STAGE_Q}`)
	assert.equal(
		poster_at(id, `https://box.example${FORM}?${VIDEO_POSTER_Q}`),
		`https://box.example${FORM}?${VIDEO_POSTER_Q}`
	)
	// a key with no record has nothing to join to — the one honest answer is none
	assert.equal(poster_at("", VIDEO_POSTER_Q), "")
	assert.equal(poster_at(""), "")

	// every composed answer is absolute: a relative one *is* the bug above
	for (const p of [poster_at(id), poster_at(id, POSTER_Q), poster_url({ id })])
		assert.ok(p.startsWith(FORM + "?"), p)
})

test("the scrub strip says why it has no previews, and only then", () => {
	// Previews to give: the strip is its normal self
	assert.equal(scrub_note({ duration: 12 }), "")
	assert.equal(scrub_note({ duration: 12, failed: false }), "")

	// A sheet the door wouldn't build: the bar stays, and still seeks
	assert.equal(
		scrub_note({ duration: 12, failed: true }),
		"Scrub previews couldn't be built — the bar still seeks."
	)

	// No known length (the probe hasn't answered, or the record has none):
	// the reason is the sheet's own input, and no false promise of seeking
	const no_length = "No length known yet — nothing to build previews from."
	assert.equal(scrub_note({ duration: 0 }), no_length)
	assert.equal(scrub_note({}), no_length)
	assert.equal(scrub_note(), no_length)
	// …and it outranks a failed sheet, which has nothing to have failed on
	assert.equal(scrub_note({ duration: 0, failed: true }), no_length)
})

test("a broken image is complete, and never a landing", () => {
	// `decode()` rejects for content that renders (SVG on WebKit), so a
	// settled load is the landing…
	assert.equal(landed(true, 46), true)
	// …but a failed fetch is `complete` too: `naturalWidth` is the tell, and
	// a broken base must stay cold, or a *named* <img> wears Firefox's
	// torn-image glyph and the file's name over the tile
	assert.equal(landed(true, 0), false)
	assert.equal(landed(false, 0), false)
	assert.equal(landed(undefined, undefined), false)
})
