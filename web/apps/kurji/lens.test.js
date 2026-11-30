import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import {
	ASK_LEAD,
	ASK_MARGIN,
	AUTO_RETRY_CAP,
	CELL_ROWS,
	KIND_GLYPH,
	KIND_HUE,
	KIND_SAT,
	RING_GOLD,
	RING_WORD,
	SHELF_HUE,
	TINT_BROWSE,
	TINT_BUILD,
	as_of,
	auto_retry,
	band_range,
	best_shelf,
	cell_paint,
	cell_sizes,
	cell_style,
	clock_ts,
	date_css,
	eager_band,
	ext_word,
	window_of,
	window_step,
	WINDOW_GRACE,
	WINDOW_STEP,
	flow_step,
	flow_window,
	FLOW_STEP,
	fact_label,
	fact_title,
	fmt_when,
	kind_css,
	media_of,
	on_counter,
	poster_cell,
	people_of,
	span_of,
	str_css,
	strip_tile,
	tile_wait,
	tree_of,
	waits_for_bytes,
	word_conf_css,
	zoomable,
} from "./lens.js"
import * as lens from "./lens.js"
import * as play from "../play/corpus.js"
import * as rail from "./rail.js"
import { POSTER_Q, VIDEO_POSTER_Q, poster_rung } from "../../common/utils/media.js"
import { person_hues } from "./anchors.js"
import { filter_key, make_filter } from "./views.js"

// ── the fixture: a hand snapshot, `snapshot.js`'s shape ───────────────────

const fact = (id, over = {}) => ({
	id,
	b3: "ab".repeat(32),
	name: `${id}.bin`,
	kind: "other",
	size: 1024,
	created: 100,
	counted: false,
	...over,
})

const mark = (kind, word, rows) => [
	`${kind}:${word}`,
	{ kind, word, marks: new Map(rows.map(([id, s, told]) => [id, { s, told: !!told }])) },
]

const snap_of = (over = {}) => ({
	facts: new Map(
		[
			// On the counter, dated, Rosa's — the photo everything rings on.
			fact("pic", {
				kind: "image",
				name: "beach.jpg",
				taken: { ts: 5000, confidence: "capture" },
				arrival: { how: "drop", batch: "b1" },
				counted: true,
			}),
			// Ingested paperwork, undated on taken, tucked away.
			fact("doc", { kind: "document", name: "taxes.pdf", created: 200, arrival: { how: "ingest" } }),
			// The attic's: no arrival stamp, not counted, nobody named it.
			fact("clip", { kind: "video", name: "clip.mp4", created: 300 }),
		].map((f) => [f.id, f]),
	),
	marks: new Map([
		mark("person", "rosa", [["pic", 1, true]]),
		// A guessed face is not a told one — the dot must not read it.
		mark("person", "mum", [
			["doc", 1, true],
			["pic", 0.7, false],
		]),
		mark("label", "receipts", [
			["pic", 1, true],
			["doc", 0.7, false],
		]),
		mark("shelf", "tuck", [["doc", 0.9, false]]),
	]),
	colours: new Map([["pic", { anchor: "camera", purity: 0.5 }]]),
	places: null,
	sets: new Map(),
	...over,
})

const hues = person_hues(["rosa", "mum"]) // mum 0, rosa 180
const ctx_of = (over = {}) => ({ clock: "taken", span: { lo: 100, hi: 300 }, hues, ...over })

// ── the tables have one home, and both readers import it ────────────────

test("a kind's colour and glyph are the same wherever they are read", () => {
	// `lens.js` owns the tables; `rail.js` re-exports them for the drawer's
	// chips and `play/corpus.js` for the play room's slabs — the same
	// objects, not three copies that happen to agree today.
	for (const table of ["KIND_HUE", "KIND_SAT", "KIND_GLYPH"]) {
		assert.equal(rail[table], lens[table], `rail.js's ${table} is not the lens's`)
		assert.equal(play[table], lens[table], `play/corpus.js's ${table} is not the lens's`)
	}
	assert.equal(rail.SHELF_HUE, SHELF_HUE, "the shelf's traffic light, same wherever read")
	assert.deepEqual(Object.keys(KIND_GLYPH), Object.keys(KIND_HUE), "a glyph per kind")
	assert.equal(kind_css("image"), `hsl(${KIND_HUE.image} ${KIND_SAT.image}% 55%)`)
	assert.equal(kind_css("hologram"), kind_css("other"), "an unknown kind reads as other")
})

test("the shelf's two tints", () => {
	assert.equal(TINT_BROWSE, 0.4)
	assert.equal(TINT_BUILD, 0.85)
})

// An `other` tile never wears the `❔` — it says the extension (the name
// a person calls the file by), or nothing at all and keeps its hue.
test("ext_word: the extension lowercased, or nothing to say", () => {
	assert.equal(ext_word("cargo.LOCK"), "lock")
	assert.equal(ext_word("archive.tar.gz"), "gz", "the last leg is the word")
	assert.equal(ext_word("Makefile"), "", "no extension, no claim")
	assert.equal(ext_word("ends.with.dot."), "")
	assert.equal(ext_word(undefined), "")
	assert.equal(ext_word("x.veryverylongext"), "", "longer than an extension is a name")
})

test("a nameless record says so — the room never prints `undefined`", () => {
	const named = fact("a", { name: "lake.jpg", size: 2048 })
	const bare = fact("b", { name: "", size: 118 })
	const pretty = (n) => `${n} bytes`

	assert.equal(fact_label(named), "lake.jpg")
	assert.equal(fact_label(bare), "not named yet")
	assert.equal(fact_label(undefined), "not named yet", "even a missing row")

	assert.equal(fact_title(named, pretty), "lake.jpg\n2048 bytes")
	assert.equal(
		fact_title(bare, pretty),
		`not named yet\n118 bytes\n${"ab".repeat(32).slice(0, 8)}`,
		"the hash's head is the one handle a nameless record answers to",
	)
	assert.equal(fact_title(undefined, pretty), "")

	for (const t of [fact_title(named, pretty), fact_title(bare, pretty)])
		assert.ok(!t.includes("undefined"), t)
})

// ── the ramps, endpoint by endpoint ───────────────────────────────────────

test("the date ramp runs blue to warm over the visible span", () => {
	assert.equal(date_css(100, { lo: 100, hi: 300 }), "hsl(220 65% 55%)")
	assert.equal(date_css(300, { lo: 100, hi: 300 }), "hsl(25 65% 55%)")
	assert.equal(date_css(100, { lo: 100, hi: 100 }), "hsl(123 65% 55%)", "one day sits mid-ramp")
	assert.equal(date_css(200, undefined), undefined, "no span, no ramp")
	assert.equal(date_css(undefined, { lo: 0, hi: 1 }), undefined)
})

test("the strength ramp is one hue rising out of the background", () => {
	assert.equal(str_css(0), "hsl(168 10% 26%)")
	assert.equal(str_css(0.5), "hsl(155 41% 42%)")
	assert.equal(str_css(1), "hsl(142 72% 58%)")
})

test("a word's confidence draws at the strength of the guess", () => {
	assert.equal(word_conf_css(0), "hsl(265 18% 30%)")
	assert.equal(word_conf_css(0.5), "hsl(265 40% 43%)")
	assert.equal(word_conf_css(1), "hsl(265 62% 56%)")
})

// ── the clocks ────────────────────────────────────────────────────────────

test("a clock reads its own field, and says nothing when it has none", () => {
	const f = fact("a", { taken: { ts: 5000 }, created: 1000 })
	assert.equal(clock_ts(f, "taken"), 5000)
	assert.equal(clock_ts(f, "created"), 1000)
	assert.equal(clock_ts(fact("a"), "taken"), undefined, "undated is undated")
	assert.equal(clock_ts(undefined, "taken"), undefined)
})

test("mtime is the tree's word, absent until the walk lands", () => {
	const f = fact("a", { taken: { ts: 5000 } })
	assert.equal(clock_ts(f, "mtime", null), undefined, "no places, no fallback to another clock")
	const places = new Map([["a", { paths: ["hosts/pc/x/a.bin"], mtime: 777 }]])
	assert.equal(clock_ts(f, "mtime", places), 777)
	assert.equal(clock_ts(fact("b"), "mtime", places), undefined, "the walk never named it")
})

test("the tree's word is read only when the whole walk landed", () => {
	const places = new Map([["a", { paths: ["hosts/pc/x/a.bin"], mtime: 777 }]])
	const snap = { ...snap_of(), places, sources: { marks: { state: "landed", why: "" }, facts: { state: "landed", why: "" }, places: { state: "partial", why: "429 slow down" } } }
	assert.equal(tree_of(snap), null, "half a walk is not a smaller clock")
	assert.equal(tree_of({ ...snap, sources: { ...snap.sources, places: { state: "landed", why: "" } } }), places)
})

test("the span is the rendered slice's, not the corpus's", () => {
	const snap = snap_of()
	assert.deepEqual(span_of(snap, ["pic", "doc"], "taken"), { lo: 5000, hi: 5000 })
	assert.deepEqual(span_of(snap, ["pic", "doc", "clip"], "created"), { lo: 100, hi: 300 })
	assert.equal(span_of(snap, ["doc", "clip"], "taken"), undefined, "nothing dated, no ramp")
	assert.equal(span_of(snap, [], "taken"), undefined)
})

test("the caption speaks month and year, or the honest no date", () => {
	assert.equal(fmt_when(5000, null, "UTC"), "Jan '70")
	assert.equal(fmt_when(1755000000, null, "UTC"), "Aug '25")
	assert.equal(fmt_when(undefined, null, "UTC"), "no date")
})

// The kind decides the clock, the way `librarian.js::taken_label` reads it: a
// moment is the maker's own instant and reads in the reader's zone, while every
// recorded wall clock — a day somebody picked (noon UTC), a camera's word — is
// read where it was written. 02:00 UTC on 1 Nov is still 31 Oct in New York.
test("the caption reads a moment in the reader's zone and a wall clock as written", () => {
	const ts = Date.UTC(2026, 10, 1, 2) / 1000
	assert.equal(fmt_when(ts, { ts, confidence: "told" }, "UTC"), "Nov '26")
	assert.equal(fmt_when(ts, { ts, confidence: "told" }, "America/New_York"), "Oct '26")

	const day = { ts: Date.UTC(2026, 10, 15, 12) / 1000, confidence: "told" }
	assert.equal(fmt_when(day.ts, day, "UTC"), "Nov '26")
	assert.equal(fmt_when(day.ts, day, "America/New_York"), "Nov '26", "a day stays as written")

	const exif = { ts, confidence: "exif" }
	assert.equal(fmt_when(ts, exif, "America/New_York"), "Nov '26", "so does the camera's word")
	assert.equal(fmt_when(ts, exif, "UTC"), "Nov '26")
})

// ── the facts a cell reads ────────────────────────────────────────────────

test("the counter is an arrival by hand or a counted flag", () => {
	assert.ok(on_counter({ arrival: { how: "drop" } }))
	assert.ok(on_counter({ counted: true }))
	assert.ok(!on_counter({ arrival: { how: "ingest" } }))
	assert.ok(!on_counter({}))
	assert.ok(!on_counter(undefined))
})

// K4 of the audit: the shelf's strip asked the image door for everything,
// because a bare `{id}` has no `meta` and no `grid` — so `as_of` fell
// through to "image" and a record with no picture (the dev box's
// `fopuz_bopom_tinuf_junod`, `meta.type: ""`) 400'd on every visit. The
// decision is pure here so a shelf can hold it; the strip's own call shape
// is pinned in `views.test.js`.
test("a recording's cell asks its own poster even off the counter", () => {
	// The owner's report (2026-11-23): an imported album was a wall of glyphs
	// while every one of its posters was built. A sound has no attic thumb
	// (`attic::thumb_version` answers `None` for audio), but the policy
	// pre-warms its waveform-or-cover for *every* audio row (`prewarm_page`),
	// so its cell belongs to the poster wing whatever its arrival was.
	const dropped = fact("drop", { kind: "audio", arrival: { how: "drop" } })
	const counted = fact("counted", { kind: "audio", counted: true })
	const ingested = fact("ingest", { kind: "audio", arrival: { how: "ingest" } })
	assert.equal(on_counter(ingested), false, "an import is not on the counter")
	for (const f of [dropped, counted, ingested]) {
		assert.equal(poster_cell(f), true, `${f.id}: the poster wing`)
	}

	// Every other kind off the counter keeps its own wing: the machines' thumb
	// door for image/video (`Thumb`), or a glyph — never a poster ask the box
	// did not pre-warm for it.
	for (const kind of ["image", "video", "document", "other"])
		assert.equal(poster_cell(fact(kind, { kind, arrival: { how: "ingest" } })), false, kind)
	for (const kind of ["image", "video", "document"])
		assert.equal(poster_cell(fact(`${kind}-drop`, { kind, arrival: { how: "drop" } })), true, kind)

	// One rule for every wall layout: the field's cells, the room's flow and
	// the tree's minis all read it (a component's props cannot be held by a
	// pure test, so the call shape is read back — the same mirror discipline
	// as the field's `poster_q_box` cell below).
	for (const file of ["Field.svelte", "Room.svelte", "TreeBox.svelte"]) {
		const src = readFileSync(new URL(`./${file}`, import.meta.url), "utf8")
		assert.match(src, /poster_cell/, `${file} asks the one predicate`)
	}
	const field = readFileSync(new URL("./Field.svelte", import.meta.url), "utf8")
	assert.match(field, /\{#if poster_cell\(fact\) && MEDIA_KINDS\.includes\(fact\.kind\)\}/)
})

test("which tile a record draws: a picture keeps its poster, a record with none draws its own", () => {
	const q = { type: "image/webp", max: "500_2" }; // POSTER_Q, parsed
	const bare = { id: "odd" };
	assert.equal(as_of(bare, q), "image", "a bare {id} cannot be anything else — it has no meta to stand on")
	assert.equal(as_of(bare, q, true), "image", "not even in grid: an id alone is not a claim we hold bytes")
	const odd = media_of(fact("odd", { kind: "other", name: "screens_40b2f92d.txt" }))
	assert.equal(as_of(odd, q, true), "binary", "the member's own tile — and no request to the image door")
	const pic = media_of(fact("pic", { kind: "image", name: "beach.jpg" }))
	assert.equal(as_of(pic, q, true), "image", "a picture keeps the poster key the box pre-warmed")
	assert.equal(as_of(media_of(fact("clip", { kind: "video" })), q, true), "image")
	assert.equal(as_of(media_of(fact("doc", { kind: "document" })), q, true), "image")
})

// **Only a picture zooms.** The stage's zoom, its pan and its "click the
// black beside the picture" dismissal read the first `<img>` in the stage —
// which for an audio record is the waveform under the transport, for a
// document its cover and for an unknown a tile. Those hands belong to what is
// drawn, so the kind is the question `Details.svelte` asks first.
test("a picture zooms; a waveform, a reader and a tile grid do not", () => {
	for (const kind of ["raster", "vector", "video", "raw"]) assert.ok(zoomable(kind), kind)
	for (const kind of ["audio", "document", "unknown", undefined, ""])
		assert.ok(!zoomable(kind), String(kind))
	// The kinds `kind_of` can answer, and nothing it cannot name. **A camera
	// raw is a picture** (owner, 2026-11-02: a `.CR2` and a `.DNG` refused every
	// zoom hand): the probe names it `"raw"`, and what the stage draws for it is
	// the record's own derived raster, so the geometry is a picture's.
	assert.deepEqual(
		["raster", "vector", "video", "raw", "audio", "document", "unknown"].filter(zoomable),
		["raster", "vector", "video", "raw"]
	)
})

test("strip_tile is the shelf's whole ask: the row, its kind's pre-warmed key, and grid", () => {
	const odd = fact("odd", { kind: "other", name: "notes.txt" })
	const tile = strip_tile(odd)
	assert.equal(tile.media, media_of(odd), "the fact row's own record, memoised")
	assert.equal(tile.grid, true, "grid is what lets a record with no picture draw its own tile")
	// The key is `poster_q`'s, per kind — the shelf's strip and the gallery's
	// cells ask it (the field's *dense* tiles scale the rung to their own box
	// instead: `poster_q_box`, pinned in `media.test.js` and by the call shape
	// below). The plain rung costs nothing, and a video gets its own `ss=1`
	// frame rather than a black, unbuilt `500_2`.
	const pic = fact("pic", { kind: "image", name: "beach.jpg" })
	assert.equal(strip_tile(pic).query, POSTER_Q, "a picture: the rung the box pre-warms")
	const clip = fact("clip", { kind: "video", name: "clip.mp4" })
	assert.equal(
		strip_tile(clip).query,
		VIDEO_POSTER_Q,
		"a video: its own poster key — never the plain frame 0",
	)
	assert.equal(
		as_of(tile.media, { type: "image/webp", max: "500_2" }, tile.grid),
		"binary",
		"composed, this is the tile the shelf shows: no impossible poster, no retry that re-asks it",
	)
})

// FEEL-2's own rule, pure: a tile whose picture is still being derived says
// so quietly and *never* wears the retry — the read-side wave's K4 rule,
// which the shelf learned and the room lives by here. The order of the two
// middle branches is the policy: a build the door has admitted to outranks
// an error the client hit meanwhile (a cut request, a fetch that missed).
test("a slow answer is not a failure: the tile's wait is a wait, not a retry", () => {
	assert.equal(tile_wait({ loaded: true }), "none", "a tile that is up says nothing")
	assert.equal(tile_wait({}), "quiet", "a wait still short of `SLOW_MS` is just a tile")
	assert.equal(tile_wait({ slow: true }), "deriving", "a wait that outlasted the clock says so")
	assert.equal(tile_wait({ building: true }), "deriving", "the door's own `202` + Retry-After is a derive in progress")
	assert.equal(
		tile_wait({ building: true, error: true }),
		"deriving",
		"a healthy derive outranks a client-side miss — `Couldn't load — retry` is never spoken over a build",
	)
	assert.equal(tile_wait({ error: true }), "refused", "only a real refusal offers the retry")
})

// The bug §4.3 of `.tmp/media-viewer-audit.md` names: refusals were per-kind.
// `tile_wait` answered `"none"` whenever `loaded`, and `Media.svelte` called
// every non-image "loaded" before a byte arrived — so an audio's `error` was
// set and rendered nowhere, and a person pressed play on a refused body and
// heard silence. The latch the tile got wrong may never swallow the words.
test("a refusal is said by every kind, whatever the tile's own latch believes", () => {
	assert.equal(
		tile_wait({ loaded: true, error: true }),
		"refused",
		"a sound's (or a video's) refusal is a refusal, not `none` — the placeholder is its only road",
	)
	assert.equal(
		tile_wait({ loaded: true, building: true, error: true }),
		"deriving",
		"and a build the door admitted to still outranks it",
	)
	assert.equal(tile_wait({ loaded: true }), "none", "nothing was refused: the tile says nothing")
})

// Which kinds wait for bytes of their own — the other half of the same fix.
// A picture's raster is the one fetch a tile makes before it can draw; a
// sound's face is drawn from the peaks door's numbers (a face that has not
// landed is a hairline, not a wait) and a video's body is the shell's one
// element, asked when a hand presses play.
test("only a picture fetches bytes of its own; a sound and a video are their transport", () => {
	assert.deepEqual(
		["image"].map(waits_for_bytes),
		[true],
		"a raster lands, and until it does the tile is a placeholder",
	)
	assert.deepEqual(
		["video", "audio", "document", "binary"].map(waits_for_bytes),
		[false, false, false, false],
		"a player holds its own bytes (`preload=\"none\"`), a sound's face is drawn rather than fetched, a document's button is its state, a card has nothing behind it",
	)
})

// The retry cap: only the automatic road is a budget. A person's ask is not —
// a record refused twenty times while its build was broken must still open the
// moment the build lands.
test("the automatic retry budget is one number with one meaning, and a hand's ask is not it", () => {
	assert.equal(AUTO_RETRY_CAP, 20, "the number `on_error` has always used")
	assert.equal(auto_retry(0), true, "a fresh tile has its whole budget")
	assert.equal(auto_retry(AUTO_RETRY_CAP - 1), true, "the last ask is still the road's")
	assert.equal(auto_retry(AUTO_RETRY_CAP), false, "and the cap is where the polling loop would start")
	assert.equal(auto_retry(1e9), false, "a stale count stays capped")
	assert.equal(auto_retry(undefined), true, "a tile that never asked has asked nothing")
})

test("the ask margin is one screen above and below — three screens of pictures, at most", () => {
	assert.equal(ASK_MARGIN, "100% 0px", "the room's own number (docs/room.md §1): one screen each way")
	// …and the component hands it to the observer: a picture the hand is about to
	// reach is worth fetching now (owner, 2026-11-02: *bring back the optimistic
	// fetch for scrolling*), and the band stays bounded because a browse slice
	// can hold 240 tiles. The measurement that argued the band away (mush #63:
	// a scrolling pane clipped the expanded root, 0 latched off screen) is why
	// this is *optimism* and not the count — in a pose where the field is not
	// itself the scroller the observer gets the window and the band is the whole
	// point. A component's props cannot be held by a pure test, so the observance
	// is read back — the same mirror discipline as `Field.svelte`'s rung above.
	const near = readFileSync(new URL("./Near.svelte", import.meta.url), "utf8")
	assert.match(near, /new IntersectionObserver\(/, "the ask is the cell's own observation")
	assert.match(near, /rootMargin: ASK_MARGIN/, "and the band is the room's number, not a literal")
	assert.match(near, /import \{ ASK_MARGIN \} from "\.\/lens\.js"/, "one band, one import")
})

test("the ask's band is one screen each way, cut to the content — never the slice", () => {
	// The band a host lays over its own scroller: `[scroll, scroll + view]`
	// widened by `ASK_LEAD` screens each way. At the top there is nothing above
	// to ask for, so it is the screen and the one below it — two, not three.
	assert.equal(ASK_LEAD, 1, "one screen of lead, the number `ASK_MARGIN` always meant")
	assert.deepEqual(eager_band(0, 900, 6314), { from: 0, to: 1800 })
	// One screen down: a screen of lead above, the screen, a screen below.
	assert.deepEqual(eager_band(900, 900, 6314), { from: 0, to: 2700 })
	// In the middle it is exactly three screens of cells — a browse slice can
	// hold 240 tiles, so the band may never be the answer to "how many asks".
	const mid = eager_band(2700, 900, 6314)
	assert.deepEqual(mid, { from: 1800, to: 4500 })
	assert.equal(mid.to - mid.from, 3 * 900, "bounded: three screens, whatever the slice")
	// The last screen: the content's end is the cut, not a lead past it.
	assert.deepEqual(eager_band(5414, 900, 6314), { from: 4514, to: 6314 })
	// A pane nobody has measured yet is not a band the library fits in.
	assert.deepEqual(eager_band(0, 0, 0), { from: 0, to: 0 })
	// A caller may say another lead (0 is a cold screen: the visible box only).
	assert.deepEqual(eager_band(2000, 500, 100000, 0), { from: 2000, to: 2500 })
})

test("the band names cells by two binary searches — O(log cells) a frame, not a walk", () => {
	// The host's half of the rule, held on fakes: `kids` in layout order, tops
	// never decreasing, boxes in viewport px and a `base` that lands them in the
	// scroller's own pixels.
	let reads = 0
	const rows = (n, h, shift = 0) =>
		Array.from({ length: n }, (_, i) => ({
			getBoundingClientRect: () => {
				reads++
				return { top: shift + i * h, bottom: shift + i * h + h }
			},
		}))
	assert.deepEqual(band_range(rows(10, 100), { from: 0, to: 300 }), [0, 3])
	assert.deepEqual(band_range(rows(10, 100), { from: 250, to: 650 }), [2, 7])
	// A band that falls between two rows (or past the end) is empty, not a guess.
	assert.deepEqual(band_range(rows(10, 100), { from: 1000, to: 2000 }), [10, 10])
	assert.deepEqual(band_range([], { from: 0, to: 900 }), [0, 0])
	// `base` is the scroller's origin: a pane scrolled 1,000px down hands
	// `rect.top - scrollTop` = -1,000, and the same rows land 1,000px lower.
	assert.deepEqual(band_range(rows(10, 100, -1000), { from: 250, to: 650 }, -1000), [2, 7])
	// The cost is the point: a 240-cell flow costs a handful of box reads a
	// frame, so the band is never a pass over the slice.
	reads = 0
	band_range(rows(240, 100), { from: 5000, to: 7700 })
	assert.ok(reads <= 2 * Math.ceil(Math.log2(240)) + 2, `read ${reads} boxes of 240`)
})

test("in a scrolling pane the host carries the band, and the observer keeps what it can see", () => {
	// The measurement `ASK_MARGIN` cannot answer (mush #63: a pane clips the
	// observer's expanded root), so the flow and the field each lay the band
	// over their own scroller — and `Near` takes it as a second road to the
	// same latch, the observer's own being the first.
	for (const file of ["Room.svelte", "Field.svelte"]) {
		const src = readFileSync(new URL(`./${file}`, import.meta.url), "utf8")
		assert.match(
			src,
			/eager_band\(scroller\.scrollTop, scroller\.clientHeight, scroller\.scrollHeight\)/,
			`${file} lays the band from its own scroller's numbers`
		)
		assert.match(src, /band_range\(/, `${file} names the cells the band covers`)
		assert.match(
			src,
			/eager=\{i >= eager\.lo && i < eager\.hi\}/,
			`${file} hands the band to the cell, as the cell's own comparison`
		)
	}
	const near = readFileSync(new URL("./Near.svelte", import.meta.url), "utf8")
	assert.match(near, /export let eager = false/, "the host's word is a prop, not a second observer")
	assert.match(near, /\$: eager && ask\(\)/, "and it opens the same latch the observer opens")
	assert.match(near, /if \(near\) return;\n\t\tnear = true;/, "one ask, two roads")
})

test("a dot is a told name, never a guess, and the first name holds still", () => {
	const snap = snap_of()
	assert.deepEqual(people_of(snap, "pic"), ["rosa"], "mum's 0.7 guess is not a dot")
	assert.deepEqual(people_of(snap, "doc"), ["mum"])
	assert.deepEqual(people_of(snap, "clip"), [])
})

test("the best shelf mark wins, and silence means keep", () => {
	const snap = snap_of()
	assert.equal(best_shelf(snap, "doc"), "tuck")
	assert.equal(best_shelf(snap, "pic"), "keep", "the server's own complement rule")
})

// ── every lens, against the hand snapshot ─────────────────────────────────

test("no lens, or a record the snap doesn't hold, paints nothing", () => {
	const snap = snap_of()
	assert.deepEqual(cell_paint(snap, "pic", null, ctx_of()), {})
	assert.deepEqual(cell_paint(snap, "ghost", { type: "kind" }, ctx_of()), {})
	assert.equal(cell_style(snap, "pic", null, ctx_of()), "")
})

test("date: the ramp with a caption; undated dims and says so", () => {
	const snap = snap_of()
	const span = { lo: 5000, hi: 6000 }
	assert.deepEqual(cell_paint(snap, "pic", { type: "date" }, ctx_of({ span })), {
		css: "hsl(220 65% 55%)",
		a: 0.85,
		cap: "Jan '70",
	})
	assert.deepEqual(cell_paint(snap, "doc", { type: "date" }, ctx_of({ span })), {
		dim: 1,
		cap: "no date",
	})
	// Another clock reads another field: created dates everything here — and a
	// ts four minutes after the epoch is only January on the reader's clock, so
	// the cell hands the zone in rather than trusting the machine's.
	const created = cell_paint(
		snap,
		"doc",
		{ type: "date" },
		ctx_of({ clock: "created", span: { lo: 100, hi: 300 }, zone: "UTC" }),
	)
	assert.equal(created.cap, "Jan '70")
	assert.ok(created.css)
})

test("blank is the clock's cost drawn on the grid", () => {
	const snap = snap_of()
	assert.deepEqual(cell_paint(snap, "doc", { type: "blank" }, ctx_of()), {
		css: "hsl(0 0% 55%)",
		a: 0.85,
	})
	assert.deepEqual(cell_paint(snap, "pic", { type: "blank" }, ctx_of()), { dim: 1 })
})

test("kind washes the row's own eight-word answer", () => {
	const snap = snap_of()
	assert.deepEqual(cell_paint(snap, "pic", { type: "kind" }, ctx_of()), {
		css: "hsl(205 72% 55%)",
		a: 0.85,
	})
	assert.equal(cell_paint(snap, "doc", { type: "kind" }, ctx_of()).css, "hsl(34 78% 55%)")
})

test("arrival knows a drop from an ingest, and dims what has neither", () => {
	const snap = snap_of()
	assert.equal(cell_paint(snap, "pic", { type: "arrival" }, ctx_of()).css, "hsl(150 55% 50%)")
	assert.equal(cell_paint(snap, "doc", { type: "arrival" }, ctx_of()).css, "hsl(255 55% 58%)")
	assert.deepEqual(cell_paint(snap, "clip", { type: "arrival" }, ctx_of()), { dim: 1 })
})

test("counted splits the counter from the attic, both painted", () => {
	const snap = snap_of()
	assert.equal(cell_paint(snap, "pic", { type: "counted" }, ctx_of()).css, "hsl(150 55% 50%)")
	assert.equal(cell_paint(snap, "clip", { type: "counted" }, ctx_of()).css, "hsl(220 20% 45%)")
})

test("meaning paints only what the box placed", () => {
	const snap = snap_of()
	assert.deepEqual(cell_paint(snap, "pic", { type: "meaning" }, ctx_of()), {
		css: "hsl(308 39% 55%)",
		a: 0.85,
	})
	assert.deepEqual(cell_paint(snap, "doc", { type: "meaning" }, ctx_of()), {}, "not looked at")
	const odd = snap_of({ colours: new Map([["pic", { anchor: "hologram", purity: 1 }]]) })
	assert.equal(
		cell_paint(odd, "pic", { type: "meaning" }, ctx_of()).css,
		"hsl(0 0% 55%)",
		"an anchor this build doesn't know is grey, never someone else's hue",
	)
})

test("strength reads the sweep's own map, and dims the unranked", () => {
	const snap = snap_of()
	const strength = new Map([["pic", 0.5]])
	assert.deepEqual(cell_paint(snap, "pic", { type: "strength" }, ctx_of({ strength })), {
		css: "hsl(155 41% 42%)",
		a: 0.85,
	})
	assert.deepEqual(cell_paint(snap, "doc", { type: "strength" }, ctx_of({ strength })), { dim: 1 })
	assert.deepEqual(cell_paint(snap, "pic", { type: "strength" }, ctx_of()), { dim: 1 })
})

test("token: a literal hit wears gold, a set score draws as a gradient", () => {
	const snap = snap_of()
	// "beach" is in pic's own name — conf_of answers 1, the gold ring.
	const lit = { type: "token", filter: { type: "text", value: "beach" } }
	assert.deepEqual(cell_paint(snap, "pic", lit, ctx_of()), {
		css: str_css(1),
		a: 0.85,
		ring: RING_GOLD,
	})
	// No claim at all — the set hasn't landed and nothing literal matches.
	assert.deepEqual(cell_paint(snap, "doc", lit, ctx_of()), { dim: 1 })
	// A landed set scores doc at 0.42: the gradient, no ring.
	const scored = snap_of({
		sets: new Map([[filter_key(make_filter("text", "sunset")), new Map([["doc", 0.42]])]]),
	})
	const tok = { type: "token", filter: { type: "text", value: "sunset" } }
	assert.deepEqual(cell_paint(scored, "doc", tok, ctx_of()), { css: str_css(0.42), a: 0.85 })
	// A told label through the same lens: marks answer 1 — gold again.
	const told = { type: "token", filter: { type: "label", value: { name: "receipts" } } }
	assert.equal(cell_paint(snap, "pic", told, ctx_of()).ring, RING_GOLD)
	assert.equal(cell_paint(snap, "doc", told, ctx_of()).css, str_css(0.7))
})

test("person bare: a dot for the first told name, half-dim for the faceless", () => {
	const snap = snap_of()
	assert.deepEqual(cell_paint(snap, "pic", { type: "person" }, ctx_of()), {
		dot: "hsl(180 60% 55%)",
	})
	assert.deepEqual(cell_paint(snap, "doc", { type: "person" }, ctx_of()), { dot: "hsl(0 60% 55%)" })
	assert.deepEqual(cell_paint(snap, "clip", { type: "person" }, ctx_of()), { dim: 0.5 })
})

test("person named: dot and ring on a match, dim on the rest", () => {
	const snap = snap_of()
	assert.deepEqual(cell_paint(snap, "pic", { type: "person", name: "rosa" }, ctx_of()), {
		dot: "hsl(180 60% 55%)",
		ring: "hsl(180 75% 60%)",
	})
	assert.deepEqual(cell_paint(snap, "doc", { type: "person", name: "rosa" }, ctx_of()), { dim: 1 })
	// A guessed face is not a match — pic's mum mark is 0.7, untold.
	assert.deepEqual(cell_paint(snap, "pic", { type: "person", name: "mum" }, ctx_of()), { dim: 1 })
})

test("shelf bare fills with the record's own light; named rings the match", () => {
	const snap = snap_of()
	assert.deepEqual(cell_paint(snap, "doc", { type: "shelf" }, ctx_of()), {
		css: "hsl(45 50% 50%)",
		a: 0.85,
	})
	assert.equal(cell_paint(snap, "pic", { type: "shelf" }, ctx_of()).css, "hsl(150 50% 50%)")
	assert.deepEqual(cell_paint(snap, "doc", { type: "shelf", name: "tuck" }, ctx_of()), {
		ring: "hsl(45 60% 55%)",
	})
	assert.deepEqual(cell_paint(snap, "doc", { type: "shelf", name: "keep" }, ctx_of()), { dim: 1 })
})

test("word: told wears the ring, a guess draws at its strength, silence dims", () => {
	const snap = snap_of()
	const lens = { type: "word", kind: "label", word: "receipts" }
	assert.deepEqual(cell_paint(snap, "pic", lens, ctx_of()), { ring: RING_WORD })
	assert.deepEqual(cell_paint(snap, "doc", lens, ctx_of()), { css: word_conf_css(0.7), a: 0.85 })
	assert.deepEqual(cell_paint(snap, "clip", lens, ctx_of()), { dim: 1 })
	assert.deepEqual(cell_paint(snap, "pic", { type: "word", kind: "label", word: "x" }, ctx_of()), {
		dim: 1,
	})
})

// ── the style string ──────────────────────────────────────────────────────

test("cell_style hands the paint to CSS, in the vars the cell reads", () => {
	const snap = snap_of()
	assert.equal(
		cell_style(snap, "pic", { type: "kind" }, ctx_of()),
		"--lens:hsl(205 72% 55%);--lens-a:0.85;",
	)
	assert.equal(
		cell_style(snap, "pic", { type: "kind" }, ctx_of({ tint: TINT_BROWSE })),
		"--lens:hsl(205 72% 55%);--lens-a:0.4;",
		"browse whispers, build carries",
	)
	assert.equal(cell_style(snap, "clip", { type: "arrival" }, ctx_of()), "--dim:1;")
	assert.equal(cell_style(snap, "clip", { type: "person" }, ctx_of()), "--dim:0.5;")
	assert.equal(
		cell_style(snap, "pic", { type: "person", name: "rosa" }, ctx_of()),
		"--ring:hsl(180 75% 60%);--dot:hsl(180 60% 55%);",
	)
	assert.equal(
		cell_style(snap, "pic", { type: "word", kind: "label", word: "receipts" }, ctx_of()),
		"--ring:hsl(265 70% 62%);",
	)
})

// ── FEEL-3: the flat field's render window ───────────────────────────────
// The rule that a field renders *what is on screen*: the rows the viewport
// covers, one row of grace each way by default, the rest carried as tracks.
// The three parts (the rows above, the window, the rows below) must always
// add up to the whole list, and the window must be cut on row boundaries —
// that is what keeps a windowed grid's height, scroll position and cell rows
// exactly a whole field's. `window_step` is the field's own caller: the same
// cut, but *held* — laid as a band of `WINDOW_GRACE` screens and moved only
// when the viewport comes near its edge, so a scroll does not re-slice the
// grid row by row.

test("the window is the rows the viewport covers, one row of grace each way", () => {
	// 1,000 cells, 10 columns, 50px rows: rows 0…99; a 500px viewport at
	// the top covers rows 0…9, so the window is 0…10 (10's row is the grace).
	const win = window_of({ len: 1000, cols: 10, row_h: 50, top: 0, view: 500, ready: true })
	assert.deepEqual([win.first, win.last], [0, 11])
	assert.deepEqual([win.start, win.end], [0, 110])
	assert.equal(win.rows, 100)
	// and the parts add up: nothing above, 11 rows rendered, 89 rows below
	assert.equal(win.first + (win.last - win.first) + (win.rows - win.last), win.rows)
})

test("a window in the middle holds the visible rows whole, and is cut on rows", () => {
	// scrolled to 1,300px: the viewport covers rows 26…33 (1,300/50 … 1,700/50)
	const win = window_of({ len: 1000, cols: 10, row_h: 50, top: 1300, view: 400, ready: true })
	assert.ok(win.first < 26, "the row above the first visible one is in the window")
	assert.ok(win.last > 34, "and the row below the last visible one's own row too")
	assert.equal(win.start, win.first * 10, "the window starts on a row boundary")
	assert.equal(win.end, win.last * 10, "and ends on one")
	assert.equal(win.start % 10, 0)
	assert.ok(win.first > 0 && win.last < win.rows, "with rows carried on both sides")
})

test("before the pane is measured the window is the list's own head, never a guess", () => {
	const win = window_of({ len: 1000, cols: 10, row_h: 50, top: 0, view: 0, ready: false, head: 400 })
	assert.deepEqual([win.first, win.last, win.start, win.end], [0, 40, 0, 400])
	assert.equal(win.rows - win.last, 60, "the rest is still carried, as tracks")
	// a list shorter than the head is the whole list, not the head
	assert.deepEqual(window_of({ len: 30, cols: 10, row_h: 50, ready: false, head: 400 }), {
		first: 0,
		last: 3,
		rows: 3,
		start: 0,
		end: 30,
	})
})

test("an empty question is no window at all, and a bad viewport is never a crash", () => {
	assert.deepEqual(window_of({ len: 0, cols: 10, row_h: 50, ready: true }), {
		first: 0,
		last: 0,
		rows: 0,
		start: 0,
		end: 0,
	})
	// scrolled past the end, or measured before the layout knows anything
	const past = window_of({ len: 50, cols: 10, row_h: 50, top: 1e9, view: 100, ready: true })
	assert.ok(past.start <= past.end && past.end <= 50)
	const weird = window_of({ len: 50, cols: 0, row_h: 0, top: -20, view: -5, ready: true })
	assert.ok(weird.last <= weird.rows && weird.start <= weird.end)
})

// ── the held band: window_step ─────────────────────────────────────────

test("window_step lays a band of WINDOW_GRACE screens each side, spacers exact", () => {
	// 1,000 cells, 10 columns, 50px rows: rows 0…99. At the top the band is
	// pinned to row 0 and keeps its two screens *below*; mid-list it gets
	// both sides, and every outcome is `window_of`'s cut: rows above +
	// window + rows below === rows, start on a row boundary.
	const top_win = window_step(null, { len: 1000, cols: 10, row_h: 50, top: 0, view: 500, ready: true })
	assert.equal(top_win.first, 0)
	assert.equal(top_win.last, Math.ceil((500 + WINDOW_GRACE * 500) / 50))
	assert.equal(top_win.end, top_win.last * 10)
	const mid = window_step(null, { len: 1000, cols: 10, row_h: 50, top: 2000, view: 500, ready: true })
	assert.ok(mid.first * 50 <= 2000 - WINDOW_GRACE * 500, "two screens above the viewport")
	assert.ok(mid.last * 50 >= 2000 + 500 + WINDOW_GRACE * 500, "and two screens below")
	for (const win of [top_win, mid]) {
		assert.equal(win.first + (win.last - win.first) + (win.rows - win.last), win.rows)
		assert.equal(win.start, win.first * 10, "cut on a row boundary")
		assert.equal(win.end, Math.min(1000, win.last * 10))
		assert.ok(win.first <= win.last && win.last <= win.rows)
	}
})

test("a half-screen scroll does not move the held window; past its edge does, centred", () => {
	const opts = { len: 1_000_000, cols: 24, row_h: 49, view: 930, ready: true }
	const top = 100 * 930
	const laid = window_step(null, { ...opts, top })
	// Half a screen of scrolling: the very same object, so Svelte's each-block
	// never even re-diffs the slice.
	const held = window_step(laid, { ...opts, top: top + 930 / 2 })
	assert.equal(held, laid, "half a screen: nothing to re-slice")
	assert.equal(window_step(held, { ...opts, top: top + 930 / 2 }).first, laid.first)
	// Past the held edge: the band is laid again, re-centred, so the grace is
	// whole on both sides (rounded out to whole rows).
	const moved = window_step(held, { ...opts, top: top + 620 })
	assert.notEqual(moved, held)
	assert.ok(moved.first * 49 <= top + 620 - WINDOW_GRACE * 930, "the grace is whole above")
	assert.ok(moved.last * 49 >= top + 620 + 930 + WINDOW_GRACE * 930, "and below")
})

test("the band moves a half screen at a time, so a full screen is one or two moves", () => {
	const opts = { len: 1_000_000, cols: 24, row_h: 49, view: 930, ready: true }
	const top = 100 * 930
	let win = window_step(null, { ...opts, top })
	const steps = []
	let moves = 0
	for (let px = 1; px <= 20 * 930; px += 1) {
		const next = window_step(win, { ...opts, top: top + px })
		if (next !== win) {
			moves += 1
			steps.push((next.first - win.first) / (930 / 49))
		}
		win = next
	}
	// ~2 a screen: a full screen is one or two moves, and the old rule's
	// ~19-a-screen (one per row) is gone for good.
	assert.ok(moves >= 20 && moves <= 40, `twenty screens moved the window ${moves} times`)
	// Every move is one `WINDOW_STEP`, give or take the row the edge rounds on.
	for (const step of steps)
		assert.ok(
			step >= WINDOW_STEP - 0.1 && step <= WINDOW_STEP + 0.2,
			`a move stepped ${step.toFixed(2)} screens`,
		)
})

test("every window_step outcome keeps the spacers exact, and a shorter list is cut to it", () => {
	const opts = { len: 1000, cols: 10, row_h: 50, view: 500, ready: true }
	let win = window_step(null, { ...opts, top: 0 })
	const seen = new Set()
	for (let px = 0; px <= 6000; px += 7) {
		win = window_step(win, { ...opts, top: px })
		assert.equal(win.first + (win.last - win.first) + (win.rows - win.last), win.rows)
		assert.equal(win.start, win.first * 10)
		assert.equal(win.end, Math.min(1000, win.last * 10))
		assert.ok(win.first <= win.last && win.last <= win.rows)
		seen.add(`${win.first}:${win.last}`)
	}
	assert.ok(seen.size > 1, "and the trace really moved the window")
	// A keystroke that shortens the list under the band: the band is cut to
	// the new rows, and at the top it is laid around the viewport again —
	// with its two screens of slack below, the rest carried as tracks.
	const shrunk = window_step(win, { ...opts, len: 500, top: 0 })
	assert.equal(shrunk.rows, 50)
	assert.deepEqual([shrunk.first, shrunk.last], [0, 30], "a band around the viewport, not the list")
	assert.equal(shrunk.first + (shrunk.last - shrunk.first) + (shrunk.rows - shrunk.last), shrunk.rows)
})

test("an unmeasured pane still gets the list's own head, and holds it", () => {
	const head = { len: 1000, cols: 10, row_h: 50, top: 0, view: 0, ready: false, head: 400 }
	const win = window_step(null, head)
	assert.deepEqual(win, { first: 0, last: 40, rows: 100, start: 0, end: 400 })
	assert.equal(window_step(win, head), win, "nothing to move before the pane is seen")
})

test("a resize under the held band re-lays it instead of growing the DOM", () => {
	const opts = { len: 1_000_000, cols: 24, row_h: 49, view: 930, ready: true }
	const laid = window_step(null, { ...opts, top: 100 * 930 })
	// The same 95 rows at four times the row height would be twenty screens of
	// DOM: a band taller than the rule's own is not a held band, it is laid
	// again for the glass it is really in — the bound is `2 * WINDOW_GRACE + 1`
	// screens of rows, plus the rows the edges round on.
	const tall = window_step(laid, { ...opts, row_h: 196 })
	assert.notEqual(tall, laid)
	assert.ok((tall.last - tall.first) * 196 <= (2 * WINDOW_GRACE + 1) * 930 + 2 * 196)
})

test("the field's counted cell asks the rung its own box lands on", () => {
	// The box the field paints a counted tile in: `cell_px` wide (34–46), the
	// measured `row_px` track tall — so the rule lands on the policy's bottom
	// rung, where the tile used to ask the gallery's `500_2`
	for (const px of [34, 40, 46]) assert.equal(poster_rung(px, px), 125)
	// …and this is the call site that asks it, with the same `sizes` the
	// browser lays the tile out by. A component's props cannot be held by a
	// pure test, so the call shape is read back — the same mirror discipline
	// as `cell_sizes` and `Room.svelte`'s CSS.
	const src = readFileSync(new URL("./Field.svelte", import.meta.url), "utf8")
	assert.match(
		src,
		/<Media\s+media=\{media_of\(fact\)\}\s+query=\{poster_q_box\(media_of\(fact\), cell_px, row_px\)\}\s+sizes="\{cell_px\}px"\s+grid\s*\/>/,
		"the counted tile asks its box's rung, not the gallery's"
	)
	assert.doesNotMatch(
		src,
		/query=\{poster_q\(/,
		"and no field cell asks the gallery's rung outright any more"
	)
})

test("cell_sizes mirrors the flow's own row heights, so the two cannot drift", () => {
	// The numbers are the component's CSS; read it back (the same mirror
	// discipline as IMAGE_LADDER of the service's pre-warms).
	const css = readFileSync(new URL("./Room.svelte", import.meta.url), "utf8")
	const rows = [...css.matchAll(/--row-h:\s*(\d+)px/g)].map((m) => Number(m[1]))
	assert.deepEqual(rows, CELL_ROWS, "the flow's row heights, phone → desktop")
	const at = [...css.matchAll(/min-width:\s*([\d.]+(?:rem|em))/g)].map((m) => m[1])
	assert.deepEqual(at, ["56rem", "92em"], "and the breakpoints they change at")

	// The default (no media query matches) is the phone row, and each row is
	// the width the cell is really painted at: ar × its row height.
	assert.equal(cell_sizes(1), "(min-width: 92em) 270px, (min-width: 56rem) 230px, 170px")
	assert.equal(cell_sizes(1.5), "(min-width: 92em) 405px, (min-width: 56rem) 345px, 255px")
	assert.ok(
		cell_sizes(1.5).endsWith("255px"),
		"a phone is told the phone row, not the `ar × 320px` over-claim K17 named",
	)
})

// The cell's picture arrives inside `Near`'s wrapper, which is a positioned
// layer of its own (`z-index: 1`) — and a mark left at `z-index: auto` paints
// *under* a positioned layer, whatever the DOM order. So the day the wrapper
// got its layer, every cell whose picture had landed started wearing the photo
// bare: the tree's loose rows read as unlit beside the boxes' minis, which hold
// no wrapper (`TreeBox.svelte` paints its `<img>` straight into `.mini`). The
// rule is `Field.svelte`'s own ("over the picture, never instead of it"); both
// numbers live in two files, so read them back — the same mirror discipline as
// `cell_sizes` of Room's row heights.
test("the lens's marks out-rank the layer the picture rides in", () => {
	const field = readFileSync(new URL("./Field.svelte", import.meta.url), "utf8")
	const near = readFileSync(new URL("./Near.svelte", import.meta.url), "utf8")
	const z_of = (src, rule) => {
		const body = new RegExp(`\\${rule}\\s*\\{([^}]*)\\}`).exec(src)?.[1] ?? ""
		return Number(/z-index:\s*(-?\d+)/.exec(body)?.[1] ?? 0)
	}
	const layer = z_of(near, ".near")
	assert.ok(layer > 0, "the wrapper the picture rides in is a positioned layer")
	// Every mark the cell paints over its picture — not just the wash the
	// report named: the person dot and the date caption are the same family.
	for (const mark of [".wash", ".dot", ".when"])
		assert.ok(z_of(field, mark) > layer, `${mark} paints over the picture`)
})

// ── the browse flow's window: the mounted cells stop following the library ──

test("flow_step collapses whole rows into the head, and puts them back on the way up", () => {
	// Four rows of six, the desktop pitch (270px cells + the flow's 4px gap).
	const rows = [
		{ count: 6, top: 0, bottom: 270 },
		{ count: 6, top: 274, bottom: 544 },
		{ count: 6, top: 548, bottom: 818 },
		{ count: 6, top: 822, bottom: 1092 },
	]
	// Two screens below: the first two rows sit wholly above the drop line
	// (`top - 2 × view` = 600), and collapse to a spacer of exactly their
	// height — the next row stays where it was.
	const down = flow_step(flow_window(), { rows, top: 1600, view: 500 })
	assert.equal(down.lo, 12)
	assert.equal(down.head, 548)
	assert.deepEqual(down.blocks, [{ count: 12, px: 548 }])
	assert.equal(down.head + 0, rows[2].top, "row 3 keeps its own y")

	// Scrolled back up, the block mounts again at its measured height.
	const up = flow_step(down, { rows: [], top: 300, view: 500 })
	assert.deepEqual(up, { lo: 0, head: 0, blocks: [] })

	// …but not until the hand is back: between the drop line and the grace
	// line nothing moves (the hysteresis that stops a drop/restore flap).
	const between = flow_step(down, { rows: [], top: 1200, view: 500 })
	assert.deepEqual(between, down)

	// A window that never filled the scroller collapses nothing.
	const short = flow_step(flow_window(), {
		rows: [{ count: 10, top: 0, bottom: 270 }],
		top: 0,
		view: 1000,
	})
	assert.deepEqual(short, { lo: 0, head: 0, blocks: [] })
})

test("a scroll to the end of a 1,085-tile flow mounts a window, not the library", () => {
	// The flow's own shape — six cells a row at the desktop row, 270px boxes
	// with the flow's 4px gap — and the scroll the owner's report describes.
	const PER_ROW = 6
	const PITCH = 274
	const CELL_H = 270
	const VIEW = 1000
	const TOTAL = 1085

	/** The mounted rows, as the component measures them: in scroller-content
	 * px, the first row at the head the window already carries. */
	const rows_of = (win, shown) => {
		const out = []
		for (let i = win.lo; i < shown; i += PER_ROW)
			out.push({
				count: Math.min(PER_ROW, shown - i),
				top: win.head + ((i - win.lo) / PER_ROW) * PITCH,
				bottom: win.head + ((i - win.lo) / PER_ROW) * PITCH + CELL_H,
			})
		return out
	}
	/** A tile's own y in the scroller, when it is mounted at all. */
	const y_of = (win, i) => win.head + Math.floor((i - win.lo) / PER_ROW) * PITCH

	let win = flow_window()
	let shown = FLOW_STEP
	let top = 0
	let worst = 0
	let worst_at = 0
	let last_y = y_of(win, 600)
	let steps = 0
	const end = () => win.head + rows_of(win, shown).length * PITCH
	while (steps++ < 400) {
		// `maybe_grow`: near the bottom, another STEP of the flow is rendered
		if (top + VIEW + 30 > end() && shown < TOTAL)
			shown = Math.min(TOTAL, shown + FLOW_STEP)
		const next = flow_step(win, { rows: rows_of(win, shown), top, view: VIEW })
		// A tile that stays mounted never moves: the spacer is exactly the
		// rows it replaced, so this is an unwindowed flow's scroll position
		if (600 >= win.lo && 600 < shown) {
			assert.equal(y_of(next, 600), last_y, `tile 600 moved at step ${steps}`)
			last_y = y_of(next, 600)
		}
		win = next
		if (shown - win.lo > worst) {
			worst = shown - win.lo
			worst_at = top
		}
		if (shown >= TOTAL && top + VIEW >= end()) break
		top += 500
	}
	assert.ok(worst < TOTAL, `the whole library was mounted at once (${worst})`)
	assert.ok(
		worst <= 3 * FLOW_STEP,
		`the mounted window must not follow the library: ${worst} tiles at scrollTop ${worst_at}`
	)
	assert.ok(worst > 2 * PER_ROW, `and something is mounted: ${worst}`)
	assert.equal(shown, TOTAL, "the growth still reached the end (feel kept)")
	assert.equal(win.lo > 0, true, "and the head of the flow was let go")
})

test("the window's index counts the flow's items — the headers too, not the tiles under them", () => {
	// A date list is not all tiles. `date_items` writes a month header and a
	// day header *into the flow*, each on a line of its own (`Room.svelte`'s
	// `\`.head { width: 100% }\``), and `recycle_flow` measures the flow's own
	// children — so `lo` is an index into **that** list.
	//
	// Which is the unit the owner's report turned on (2026-10-04): the room cut
	// `lo` into `ordered_ids` (media only), so every header the window had
	// dropped made the slice start that many tiles too late — tiles that were
	// never mounted and never missed — while the list rebuilt from that slice
	// grew fresh headers at the seam. A by-date view rearranged itself under
	// the hand: pictures gone, rows re-justified, the scroll jumping.
	const items = [
		{ key: "m:July" }, // a month header, its own row
		{ key: "d:3" }, // …and a day header
		{ key: "a" },
		{ key: "b" },
		{ key: "c" }, // one row of three
		{ key: "d:4" },
		{ key: "d" },
		{ key: "e" },
		{ key: "f" },
		{ key: "g" },
		{ key: "h" },
		{ key: "i" },
	]
	// The rows as the component measures them: a header at its own height,
	// tiles at the flow's pitch (270px boxes, the 4px gap).
	const rows = [
		{ count: 1, top: 0, bottom: 34 },
		{ count: 1, top: 38, bottom: 64 },
		{ count: 3, top: 68, bottom: 238 },
		{ count: 1, top: 242, bottom: 268 },
		{ count: 3, top: 272, bottom: 442 },
		{ count: 3, top: 446, bottom: 616 },
	]
	// Two screens below the drop line: the rows wholly above it collapse, and
	// in items that is the two headers *and* the three tiles they announced.
	const win = flow_step(flow_window(), { rows, top: 1600, view: 500 })
	assert.equal(win.lo, 9, "nine items are above the window")
	assert.equal(win.head, 446, "…standing in as exactly their own height")
	assert.equal(items[win.lo].key, "g", "and the window resumes on an item")

	// The media list is a *shorter* list than the flow, so `lo` is not an index
	// into it: cutting it there drops a tile per header above the window.
	const media = items.filter((i) => !i.key.includes(":")).map((i) => i.key)
	assert.equal(media.length, 9, "nine tiles in this flow")
	assert.deepEqual(media.slice(win.lo), [], "cut into the media list, nothing renders at all")
	assert.deepEqual(
		items.slice(win.lo).map((i) => i.key),
		["g", "h", "i"],
		"cut into the flow's own list — what the rows were measured from — nothing is skipped",
	)
})
