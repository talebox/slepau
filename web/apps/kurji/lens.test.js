import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import {
	ASK_MARGIN,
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
	best_shelf,
	cell_paint,
	cell_sizes,
	cell_style,
	clock_ts,
	date_css,
	ext_word,
	window_of,
	flow_step,
	flow_window,
	FLOW_STEP,
	fact_label,
	fact_title,
	fmt_when,
	kind_css,
	media_of,
	on_counter,
	people_of,
	span_of,
	str_css,
	strip_tile,
	tile_wait,
	tree_of,
	word_conf_css,
} from "./lens.js"
import { POSTER_Q, VIDEO_POSTER_Q } from "../../common/utils/media.js"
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

// ── the tables, pinned — rail.js keeps twins, the values may never drift ──

test("the kind table is the play room's, exactly", () => {
	assert.deepEqual(KIND_HUE, {
		image: 205,
		video: 282,
		audio: 152,
		document: 34,
		text: 58,
		archive: 18,
		code: 320,
		other: 220,
	})
	assert.deepEqual(KIND_SAT, {
		image: 72,
		video: 62,
		audio: 58,
		document: 78,
		text: 52,
		archive: 48,
		code: 55,
		other: 8,
	})
	assert.deepEqual(Object.keys(KIND_GLYPH), Object.keys(KIND_HUE), "a glyph per kind")
	assert.equal(kind_css("image"), "hsl(205 72% 55%)")
	assert.equal(kind_css("other"), "hsl(220 8% 55%)")
	assert.equal(kind_css("hologram"), "hsl(220 8% 55%)", "an unknown kind reads as other")
})

test("the shelf's traffic light and the two tints", () => {
	assert.deepEqual(SHELF_HUE, { keep: 150, tuck: 45, system: 0 })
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
	assert.equal(fmt_when(5000), "Jan '70")
	assert.equal(fmt_when(1755000000), "Aug '25")
	assert.equal(fmt_when(undefined), "no date")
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

test("strip_tile is the shelf's whole ask: the row, its kind's pre-warmed key, and grid", () => {
	const odd = fact("odd", { kind: "other", name: "notes.txt" })
	const tile = strip_tile(odd)
	assert.equal(tile.media, media_of(odd), "the fact row's own record, memoised")
	assert.equal(tile.grid, true, "grid is what lets a record with no picture draw its own tile")
	// The key is `poster_q`'s, per kind — the same answer the field's tiles
	// and the gallery's cells ask: the plain rung costs nothing, and a video
	// gets its own `ss=1` frame rather than a black, unbuilt `500_2`.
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
	assert.equal(tile_wait({ loaded: true, building: true, error: true }), "none", "a picture that is up says nothing")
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

test("the ask margin is one screen above and below — three screens of pictures, at most", () => {
	assert.equal(ASK_MARGIN, "100% 0px", "the room's own number (docs/room.md §1): one screen each way")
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
	// Another clock reads another field: created dates everything here.
	const created = cell_paint(
		snap,
		"doc",
		{ type: "date" },
		ctx_of({ clock: "created", span: { lo: 100, hi: 300 } }),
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
// covers, one row of grace each way, the rest carried as tracks. The three
// parts (the rows above, the window, the rows below) must always add up to
// the whole list, and the window must be cut on row boundaries — that is
// what keeps a windowed grid's height, scroll position and cell rows
// exactly a whole field's.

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
