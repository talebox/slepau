import { test } from "node:test"
import assert from "node:assert/strict"
import { KIND_HUE, cell_paint, cell_style, clock_ts, date_css, facet_of, span_of } from "./lens.js"

const media = (over = {}) => ({ id: "a", name: "x", created: 1000, meta: {}, ...over })

// ── the eight kinds, off the same ladder the box walks ───────────────────

test("the probe wins, then the mime, then the name", () => {
	assert.equal(facet_of(media({ meta: { probe: { kind: "raw" } } })), "image", "a raw is a picture")
	assert.equal(facet_of(media({ meta: { probe: { kind: "vector" } } })), "image")
	assert.equal(facet_of(media({ meta: { probe: { kind: "document" } } })), "document")
	assert.equal(facet_of(media({ meta: { type: "application/pdf" } })), "document")
	assert.equal(facet_of(media({ meta: { type: "application/zip" } })), "archive")
	assert.equal(facet_of(media({ meta: { type: "text/plain" } })), "text")
	assert.equal(facet_of(media({ name: "main.rs" })), "code")
	assert.equal(facet_of(media({ name: "notes.md" })), "text")
	assert.equal(facet_of(media({ name: "backup.tar.gz" })), "archive")
	assert.equal(facet_of(media({ name: "clip.mp4" })), "video")
})

// Item 4's whole complaint: text, archive and code used to collapse into
// "other files", which on any machine with a checkout on it is the
// biggest, blindest pile in the box.
test("what nothing can place is other, never unclassified", () => {
	assert.equal(facet_of(media({ name: "thing" })), "other")
	assert.equal(facet_of(media({ meta: { type: "application/octet-stream" } })), "other")
	assert.equal(Object.keys(KIND_HUE).length, 8)
})

// ── the clocks ───────────────────────────────────────────────────────────

test("a clock reads its own field, and says nothing when it has none", () => {
	const m = media({ taken: { ts: 5000 }, created: 1000 })
	assert.equal(clock_ts(m, "taken"), 5000)
	assert.equal(clock_ts(m, "created"), 1000)
	assert.equal(clock_ts(media(), "taken"), undefined, "undated is undated")
})

// The machine's word is not on the record, so this build can never read
// it here — and a lens that quietly fell back to another clock would be
// answering a question nobody asked.
test("mtime is the machine's word and the record doesn't carry it", () => {
	assert.equal(clock_ts(media({ taken: { ts: 5000 } }), "mtime"), undefined)
})

test("the ramp spans what appears, not the corpus", () => {
	const page = [media({ taken: { ts: 100 } }), media({ taken: { ts: 300 } }), media()]
	assert.deepEqual(span_of(page, "taken"), { lo: 100, hi: 300 })
	assert.equal(span_of([media()], "taken"), undefined, "nothing dated, no ramp")
	assert.equal(date_css(200, undefined), undefined)
	assert.match(date_css(100, { lo: 100, hi: 300 }), /^hsl\(220 /)
	assert.match(date_css(300, { lo: 100, hi: 300 }), /^hsl\(25 /)
})

// ── the paint ────────────────────────────────────────────────────────────

test("a lens paints only what the box actually said", () => {
	const m = media({ taken: { ts: 200 } })
	const span = { lo: 100, hi: 300 }
	assert.ok(cell_paint(m, "date", { clock: "taken", span }).css)
	assert.deepEqual(
		cell_paint(media(), "date", { clock: "taken", span }),
		{ dim: true },
		"an undated cell has no place on the ramp, and says so",
	)
	assert.deepEqual(cell_paint(m, undefined, {}), {}, "no lens, no paint")
})

// Item 10, applied to the whole rail: degrade honestly. A record the box
// hasn't looked at gets **no tint**, never a plausible one.
test("the meaning lens paints nothing where the box hasn't looked", () => {
	const m = media()
	assert.deepEqual(cell_paint(m, "meaning", { colours: new Map() }), {})
	const seen = new Map([["a", { anchor: "music", purity: 0.9 }]])
	assert.match(cell_paint(m, "meaning", { colours: seen }).css, /^hsl\(128 /)
	const unknown = new Map([["a", { anchor: "hologram", purity: 0.9 }]])
	assert.equal(
		cell_paint(m, "meaning", { colours: unknown }).css,
		"hsl(0 0% 55%)",
		"an anchor this build doesn't know is grey, never someone else's hue",
	)
})

test("the blank lens is item 2's cost, drawn on the grid", () => {
	assert.ok(cell_paint(media(), "blank", { clock: "taken" }).css, "no taken date: lit")
	assert.deepEqual(cell_paint(media({ taken: { ts: 5 } }), "blank", { clock: "taken" }), {
		dim: true,
	})
})

test("the arrival lens knows a drop from an ingest, and says nothing for neither", () => {
	assert.ok(cell_paint(media({ arrival: { how: "drop" } }), "arrival", {}).css)
	assert.ok(cell_paint(media({ arrival: { how: "ingest" } }), "arrival", {}).css)
	assert.deepEqual(cell_paint(media(), "arrival", {}), { dim: true })
})

test("cell_style hands the wash to CSS, or dims, or says nothing at all", () => {
	assert.match(cell_style(media({ name: "a.png" }), "kind", {}), /--lens:hsl\(205 /)
	assert.equal(cell_style(media(), "arrival", {}), "--dim:1;")
	assert.equal(cell_style(media(), undefined, {}), "")
})

// ── a chip is a lens before it's a filter (item 7) ───────────────────────

test("a chip lights what it would bring and takes the rest down", () => {
	const ids = new Set(["a"])
	assert.deepEqual(cell_paint(media(), "chip", { ids, tint: "var(--links)" }), {
		css: "var(--links)",
	})
	assert.deepEqual(cell_paint(media({ id: "b" }), "chip", { ids }), { dim: true })
})

// An empty set drawn as a paint reads as "none of these"; a list the box
// couldn't get is *absent*, and absent must paint nothing and say
// nothing at all.
test("a chip with nothing to say paints nothing, never an empty set", () => {
	assert.deepEqual(cell_paint(media(), "chip", {}), {})
	assert.deepEqual(cell_paint(media(), "chip", { ids: undefined }), {})
	assert.equal(cell_style(media(), "chip", {}), "", "not even a dim")
	assert.deepEqual(
		cell_paint(media(), "chip", { ids: new Set() }),
		{ dim: true },
		"an answered empty set is a real answer, and takes everything down",
	)
})
