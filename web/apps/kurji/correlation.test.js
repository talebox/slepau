import { test } from "node:test"
import assert from "node:assert/strict"
import {
	ASKING,
	BUCKET,
	CELLS,
	LIFT_FLOOR,
	TICK_MAX,
	bar_of,
	cell_of,
	cut_of,
	distribution,
	is_lifted,
	line_of,
} from "./correlation.js"

// ── the axis: 0 … 1 in cells of 0.05 ─────────────────────────────────────

test("the buckets span 0…1, and a boundary belongs to the cell above", () => {
	assert.equal(BUCKET, 0.05)
	assert.equal(CELLS, 20)
	assert.equal(cell_of(0), 0, "the axis' own zero is its own cell")
	assert.equal(cell_of(0.049), 0)
	assert.equal(cell_of(0.05), 1, "exactly on a boundary is the upper bucket")
	assert.equal(cell_of(0.95), 19)
	assert.equal(cell_of(0.999), 19)
	assert.equal(cell_of(1), 19, "a cosine of exactly 1 is in the last cell, never off the end")
	assert.equal(cell_of(2), 19, "and a model that answers above 1 is clamped, not dropped")
	assert.equal(cell_of(-0.4), 0, "a negative cosine never arrives; it must not index backwards")
})

test("the distribution counts each bucket, hits in the map's own order", () => {
	const scores = new Map([
		["a", 0.62],
		["b", 0.58],
		["c", 0.05],
		["d", 0.0],
	])
	const cells = distribution(scores)
	assert.equal(cells.length, 20)
	assert.deepEqual(cells[0].hits.map((h) => h.id), ["d"], "0.0 sits in the zero cell")
	assert.deepEqual(cells[1].hits.map((h) => h.id), ["c"])
	assert.deepEqual(cells[12].hits.map((h) => h.id), ["a"], "0.62 ∈ [0.60, 0.65)")
	assert.deepEqual(cells[11].hits.map((h) => h.id), ["b"], "0.58 ∈ [0.55, 0.60)")
	for (const i of [2, 3, 9, 13, 19]) assert.deepEqual(cells[i].hits, [])
	assert.deepEqual(cells[19], { i: 19, lo: 19 * BUCKET, hi: 1, hits: [] }, "the last cell closes at 1")
})

test("an empty map is an empty bar, not a hole", () => {
	const bar = bar_of(new Map())
	assert.equal(bar.cells.length, 20)
	assert.equal(bar.hits, 0)
	assert.equal(bar.kept, 0)
	assert.equal(bar.max, 0)
	for (const c of bar.cells) assert.deepEqual([c.n, c.kept, c.ticks], [0, 0, null])
	assert.equal(bar_of(undefined).hits, 0, "no set at all reads the same")
})

test("a single hit is one tick, one cell, the whole height", () => {
	const bar = bar_of(new Map([["only", 0.31]]))
	assert.deepEqual([bar.hits, bar.kept, bar.max], [1, 1, 1])
	assert.equal(bar.cells[6].n, 1)
	assert.deepEqual(bar.cells[6].ticks, [{ id: "only", score: 0.31, lifted: false, kept: true }])
	assert.equal(bar.cells[5].ticks, null, "an empty cell draws no ticks")
})

// ── the cut: inclusive at its own value ──────────────────────────────────

test("the cut is inclusive at its own value, and exclusive under it", () => {
	const scores = new Map([
		["a", 0.3],
		["b", 0.35],
		["c", 0.5],
	])
	assert.equal(cut_of(scores, 0.35).kept, 2, "the record whose score is the cut is in")
	assert.equal(cut_of(scores, 0.36).kept, 1)
	assert.equal(cut_of(scores, 0.3).kept, 3)
	assert.equal(cut_of(scores, 0.5).kept, 1)
	assert.equal(cut_of(scores, 0.51).kept, 0)
	// The empty cut keeps everything the set holds — no score is 0, so a
	// cut at 0 is the whole corpus of the word.
	assert.equal(cut_of(scores, 0).kept, 3)
	assert.equal(cut_of(scores, 1).kept, 0)
	assert.equal(cut_of(new Map([["one", 1]]), 1).kept, 1, "a perfect cosine survives its own cut")
})

test("the bar's kept count and its ticks count the same thing", () => {
	const bar = bar_of(new Map([["a", 0.7], ["b", 0.4], ["c", 0.2]]), { cut: 0.4 })
	assert.equal(bar.kept, 2)
	assert.deepEqual(
		bar.cells
			.flatMap((c) => c.ticks ?? [])
			.filter((h) => h.kept)
			.map((h) => h.id)
			.sort(),
		["a", "b"],
	)
	assert.equal(bar.cells[14].kept, 1, "0.70's cell: one of its hits is in")
	assert.equal(bar.cells[13].kept, 0)
})

// ── the two families ─────────────────────────────────────────────────────

test("a name-literal hit is lifted from the floor, and recognised by the name", () => {
	assert.equal(LIFT_FLOOR, 0.6)
	assert.equal(is_lifted(0.6, "guitar", "guitar.jpg"), true, "0.6 + 0.4·0 is still at the floor")
	assert.equal(is_lifted(0.64, "guitar", "IMG_Guitar_park.JPG"), true, "folded, both sides")
	assert.equal(is_lifted(0.64, "guitar", "taverna.jpg"), false, "the same score without the name")
	assert.equal(is_lifted(0.59, "guitar", "guitar.jpg"), false, "below the floor is not the lift")
	assert.equal(is_lifted(0.9, "guitar", ""), false, "a record with no name is no literal")
})

test("a detected literal is kept at any cut — the door keeps it whatever the cosine", () => {
	const names = new Map([
		["a", "guitar.jpg"],
		["b", "taverna.jpg"],
		["c", "guitar_live.jpg"],
	])
	const bar = bar_of(new Map([["a", 0.61], ["b", 0.95], ["c", 0.3]]), {
		cut: 0.9,
		word: "guitar",
		name_of: (id) => names.get(id),
	})
	assert.equal(bar.kept, 2, "the name hit and the strong cosine; not the weak name hit")
	assert.deepEqual(bar.cells[12].ticks[0], { id: "a", score: 0.61, lifted: true, kept: true })
	assert.equal(bar.cells[6].ticks[0].lifted, false, "0.3 with the word in the name: undetectably weak")
	assert.equal(bar.cells[6].ticks[0].kept, false, "and the client says so rather than guessing")
})

test("a record the door never answered draws nothing at all", () => {
	// lanli returns a row only when it has a vector and a positive score
	// (near.rs:660). A record with no vector is absent from the map; the
	// bar is the map, so it cannot invent a dash at 0 for it.
	const bar = bar_of(new Map([["a", 0.5]]), { word: "guitar", name_of: () => "guitar.jpg" })
	assert.equal(bar.hits, 1)
	assert.equal(bar.cells[0].n, 0, "no invented zero-cell dash")
})

// ── ticks stop at scale ──────────────────────────────────────────────────

test("a bucket at TICK_MAX draws ticks; one more and it is density alone", () => {
	const at = new Map(Array.from({ length: TICK_MAX }, (_, i) => [`id${i}`, 0.5]))
	const over = new Map(Array.from({ length: TICK_MAX + 1 }, (_, i) => [`id${i}`, 0.5]))
	const bar_at = bar_of(at)
	const bar_over = bar_of(over)
	assert.equal(TICK_MAX, 8)
	assert.equal(bar_at.cells[10].ticks.length, 8)
	assert.equal(bar_at.cells[10].n, 8)
	assert.equal(bar_over.cells[10].ticks, null, "nine hits in a cell read as a shape")
	assert.equal(bar_over.cells[10].n, 9, "the density is still counted")
	assert.equal(bar_over.max, 9, "and it is what the colour ramp reads")
})

// ── the row's one line: each count says what it counts ───────────────────
// FEEL-7: `9 of 11` (the bar's kept, of the word's near set) and `6 of 12`
// (the word's own members, of the box) read as the same kind of number when
// they are two populations; the words are the difference.

const BAR_ROW = {
	mode: "bar",
	settling: false,
	bar: { kept: 9, hits: 11 },
	line: { n: 9, of: 11 },
}

const WORDS_ROW = {
	mode: "words",
	settling: false,
	bar: { kept: 0, hits: 0 },
	line: { n: 6, of: 12 },
}

test("the bar's line says kept, of the word's own hits", () => {
	assert.equal(line_of(BAR_ROW), "9 of 11 kept")
	assert.equal(line_of({ ...BAR_ROW, bar: { kept: 1100, hits: 1100 } }), "1,100 of 1,100 kept")
})

test("the words line says in the words, of the box — a different population", () => {
	assert.equal(line_of(WORDS_ROW), "6 of 12 in the words")
	// the same two numbers never read as the same thing in both modes
	assert.notEqual(line_of(WORDS_ROW), line_of({ ...BAR_ROW, bar: { kept: 6, hits: 12 } }))
})

test("the wait is said in words, and a missing count is the same wait", () => {
	assert.equal(ASKING, "… asking")
	assert.equal(line_of({ ...WORDS_ROW, settling: true }), ASKING)
	assert.equal(line_of({ ...BAR_ROW, settling: true }), ASKING)
	// no snapshot: the box has no size to divide by yet — still asking, not 0
	assert.equal(line_of({ ...WORDS_ROW, line: { n: 6, of: null } }), ASKING)
	assert.equal(line_of({ ...WORDS_ROW, line: null }), ASKING)
})

test("no word in hand is the strip's own hint, never a count", () => {
	assert.equal(line_of(undefined, { idle: "type a word to see it land" }), "type a word to see it land")
	assert.equal(line_of(null), "")
})

// ── FEEL-3: the bar's memo ───────────────────────────────────────────────
// The cut is what a drag moves, and a drag used to re-bucket every hit and
// re-fold every name each frame. The analysis (the cells and each hit's
// `lifted`) is therefore per `(scores, word, reader)` and the bar is per
// `(scores, cut, word, reader)`. What the memo must never do is answer a
// different cut or a different word with the old bar — the pairs below
// differ in exactly one part, and the second of each pair is a cold map.

test("a memoized bar is the cold bar, and the cut is part of what it reads", () => {
	const scores = new Map([
		["a", 0.7],
		["b", 0.4],
		["c", 0.2],
	])
	const names = new Map([["a", "guitar_take.jpg"]])
	const reader = (id) => names.get(id)
	const hot = bar_of(scores, { cut: 0.4, word: "guitar", name_of: reader })
	assert.equal(
		bar_of(scores, { cut: 0.4, word: "guitar", name_of: reader }),
		hot,
		"the same scores, cut, word and reader are one bar",
	)
	assert.deepEqual(
		hot,
		bar_of(new Map(scores), { cut: 0.4, word: "guitar", name_of: reader }),
		"and a cold map agrees, cell for cell",
	)
	assert.equal(hot.kept, 2, "a's lift and b's cosine; c is under the cut")
	const tight = bar_of(scores, { cut: 0.9, word: "guitar", name_of: reader })
	assert.notEqual(tight, hot, "a new cut is a new bar, never the old one")
	assert.equal(tight.kept, 1, "at 0.9 only the lifted hit survives")
	assert.deepEqual(tight, bar_of(new Map(scores), { cut: 0.9, word: "guitar", name_of: reader }))
})

test("the analysis belongs to its word: another word re-reads the names", () => {
	const scores = new Map([["a", 0.7]])
	const names = new Map([["a", "guitar_take.jpg"]])
	const reader = (id) => names.get(id)
	const as_guitar = bar_of(scores, { cut: 0, word: "guitar", name_of: reader })
	const as_taverna = bar_of(scores, { cut: 0, word: "taverna", name_of: reader })
	assert.equal(as_guitar.cells[14].ticks[0].lifted, true, "the name carries `guitar`")
	assert.equal(as_taverna.cells[14].ticks[0].lifted, false, "and not `taverna`")
})

test("the analysis belongs to its reader: a new name-reader is a new bar", () => {
	const scores = new Map([["a", 0.7]])
	const as_guitar = bar_of(scores, { cut: 0, word: "guitar", name_of: () => "guitar_take.jpg" })
	const as_nothing = bar_of(scores, { cut: 0, word: "guitar", name_of: () => "taverna.jpg" })
	assert.equal(as_guitar.cells[14].ticks[0].lifted, true)
	assert.equal(as_nothing.cells[14].ticks[0].lifted, false, "the reader's own names rule")
})

test("a cut under a finger is shown before the count it makes", () => {
	assert.equal(line_of(BAR_ROW, { drag: 0.42 }), "0.42 · 9 of 11 kept")
	// at rest there is no number at all — the count is the only readout
	assert.equal(line_of(BAR_ROW, { drag: null }), "9 of 11 kept")
})
