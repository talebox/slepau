import { test } from "node:test"
import assert from "node:assert/strict"
import {
	BUCKETS,
	KIND_GLYPH,
	KIND_HUE,
	KIND_SAT,
	SHELF_HUE,
	SLOTS,
	TYPE_HUE,
	axis_ticks,
	chip_ids,
	clock_gaps,
	count_line,
	frac_at,
	head_of,
	head_parts,
	head_text,
	has_span,
	matching,
	month_word,
	ns_of,
	pin,
	resolve_rows,
	sentence_of,
	settling_line,
	settling_note,
	slab_bar,
	strips_cold,
	strips_from,
	t_at,
	tail_of,
	vocabulary_of,
	when_line,
} from "./rail.js"
import { offer, q_key, sweep } from "./engine.js"
import {
	KIND_FACETS,
	UNREADABLE_LINE,
	empty_membership,
	filter_key,
	filter_label,
	date_filter_of,
	make_filter,
	near_word,
	set_date_filter,
	toggle_filter,
	with_min,
	with_near_cut,
} from "./views.js"
import { line_of } from "./correlation.js"

// ── a hand-built snap, engine.test.js's idiom ────────────────────────────
// Five records: gabab 400 · fabab 300 · dabab/habab 200 · babab 100.

const R = (id, over = {}) => ({
	id,
	b3: `b3_${id}`,
	name: `${id}.bin`,
	kind: "image",
	size: 1,
	created: 0,
	counted: false,
	...over,
})
const FACTS = [
	R("babab", {
		created: 100,
		taken: { ts: 1000 },
		name: "IMG_dog_park.jpg",
		arrival: { how: "ingest", batch: "b1" },
	}),
	R("dabab", {
		created: 200,
		taken: { ts: 2000 },
		name: "beach.jpg",
		arrival: { how: "drop", batch: "d1" },
	}),
	R("fabab", {
		created: 300,
		kind: "video",
		name: "clip.mp4",
		arrival: { how: "ingest", batch: "b1" },
		counted: true,
	}),
	R("gabab", { created: 400, taken: { ts: 4000 }, kind: "document", name: "invoice.pdf" }),
	R("habab", { created: 200, taken: { ts: 5000 }, name: "cat nap.jpg" }),
]
const MARKS = [
	["label", "dog", [["babab", 1, true], ["dabab", 0.8], ["fabab", 0.6], ["gabab", 0.3], ["habab", 0.01]]],
	["label", "finances/receipts", [["gabab", 0.7]]],
	["person", "anna", [["dabab", 1, true], ["habab", 0.5]]],
	["person", "mum", [["babab", 0.9]]],
	["event", "xmas", [["fabab", 0.7]]],
	["shelf", "keep", [["babab", 1], ["dabab", 1], ["gabab", 1]]],
	["shelf", "tuck", [["fabab", 0.9]]],
	["shelf", "system", [["habab", 0.95]]],
	// A mark for a record this owner's facts don't hold — never painted.
	["label", "ghost", [["zzzzz", 1]]],
]
const PLACES = [
	{ id: "babab", paths: ["hosts/anna/Pictures/2019"], mtime: 1111 },
	{ id: "dabab", paths: ["hosts/anna/Pictures/2019", "hosts/bob/backup/pics"], mtime: 2222 },
	{ id: "fabab", paths: ["hosts/bob/videos"], mtime: 3333 },
	{ id: "habab", paths: ["hosts/anna/Downloads"], mtime: 5555 },
]

const snap_of = ({ places = null, sets = [] } = {}) => ({
	facts: new Map(FACTS.map((r) => [r.id, r])),
	marks: new Map(
		MARKS.map(([kind, word, rows]) => [
			`${kind}:${word}`,
			{ kind, word, marks: new Map(rows.map(([id, s, told]) => [id, { s, told: !!told }])) },
		]),
	),
	colours: new Map(),
	places: places ? new Map(places.map((p) => [p.id, { paths: p.paths, mtime: p.mtime }])) : null,
	sets: new Map(sets),
})

const NOW = 606800
const Q = (over = {}) => ({
	membership: empty_membership(),
	q: "",
	clock: "taken",
	order: "newest",
	layout: { shape: "flat", name: "given" },
	now: NOW,
	...over,
})
const M = (over) => ({ ...empty_membership(), ...over })

/** One shaped rail off the real engine — the shape under test is the
 * one the drawer actually renders. */
const rail_of = (snap, question, sel) =>
	strips_from(
		snap ? sweep(snap, question) : null,
		snap ? offer(snap) : undefined,
		question,
		sel,
		snap,
	)
const strip_of = (strips, key) => strips.find((s) => s.key === key)
const chip_at = (strips, key, label) =>
	strip_of(strips, key).chips.find((c) => c.label === label)

// ── FEEL-3: the strips' memo ────────────────────────────────────────────
// The strips are a fold of (sweep, offer, question, sel, snap) and are
// memoized on exactly those. A memo that answered a changed question or a
// changed selection with the old strips would be a wrong drawer, so each
// row below is held against `strips_cold`, the fold's own pure body.

test("the strips are memoized on their own parts, and a cold fold is the same fold", () => {
	const snap = snap_of({ places: PLACES })
	const sw = sweep(snap, Q())
	const ofr = offer(snap)
	const warm = strips_from(sw, ofr, Q(), {}, snap)
	assert.equal(strips_from(sw, ofr, { ...Q() }, {}, snap), warm, "the same parts are one array")
	assert.deepEqual(warm, strips_cold(sw, ofr, Q(), {}, snap), "and a cold fold agrees, slot for slot")
	const picked = strips_from(sw, ofr, Q(), { kind: filter_key(make_filter("kind", "image")) }, snap)
	assert.notEqual(picked, warm, "another chip picked is another fold")
	assert.deepEqual(
		picked,
		strips_cold(sw, ofr, Q(), { kind: filter_key(make_filter("kind", "image")) }, snap),
	)
})

test("a changed question is never served the old strips, even over one sweep", () => {
	const snap = snap_of({ places: PLACES })
	const sw = sweep(snap, Q())
	const ofr = offer(snap)
	const kind_q = Q({ membership: M({ all_of: [make_filter("kind", "image")] }) })
	const chosen = (strips) => strip_of(strips, "kind").chips.filter((c) => c.chosen).map((c) => c.label)
	const blank = strips_from(sw, ofr, Q(), {}, snap)
	const with_kind = strips_from(sw, ofr, kind_q, {}, snap)
	assert.deepEqual(chosen(blank), [], "the blank question has nothing chosen")
	assert.notDeepEqual(chosen(with_kind), chosen(blank), "the question is part of what the strips are")
	assert.deepEqual(with_kind, strips_cold(sw, ofr, kind_q, {}, snap))
})

// ── the chip tables: play's exact values, pinned ─────────────────────────

test("the kind chips wear play's exact hues, saturations and glyphs", () => {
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
	assert.deepEqual(Object.keys(KIND_GLYPH).sort(), [...KIND_FACETS].sort(), "a glyph per kind")
})

test("the shelf is a traffic light and a vocab chip tells its type", () => {
	assert.deepEqual(SHELF_HUE, { keep: 150, tuck: 45, system: 0 })
	assert.deepEqual(TYPE_HUE, { label: 265, person: 330, event: 190 })
})

// ── the offer ────────────────────────────────────────────────────────────

const vocab = [
	{ filter: { type: "label", value: "finances/receipts" }, count: 61 },
	{ filter: { type: "label", value: "camera" }, count: 2093 },
	{ filter: { type: "person", value: "rosa" }, count: 3 },
	{ filter: { type: "person", value: "mum" }, count: 40 },
	{ filter: { type: "event", value: "lake trip" }, count: 14 },
]

test("the vocabulary is ordered by the corpus's own count, and nothing live", () => {
	assert.deepEqual(
		vocabulary_of(vocab, "label").map((r) => r.name),
		["camera", "finances/receipts"],
	)
	assert.deepEqual(
		vocabulary_of(vocab, "person").map((r) => r.name),
		["mum", "rosa"],
	)
	assert.deepEqual(vocabulary_of(vocab, "shelf"), [], "a type the offer never carries")
})

// Rule 4: nothing may jump under a reaching finger. A chosen chip that
// fell out of the top-N and vanished would take its neighbours' slots
// with it, so it is pinned back in.
test("a chosen chip that would fall off the strip is pinned back in", () => {
	const rows = [{ name: "a" }, { name: "b" }, { name: "c" }, { name: "d" }]
	assert.deepEqual(
		pin(rows, (r) => r.name === "d", 2).map((r) => r.name),
		["d", "a"],
		"the one that would have vanished, and the slots still full",
	)
	assert.deepEqual(
		pin(rows, () => false, 2).map((r) => r.name),
		["a", "b"],
	)
	assert.deepEqual(
		pin(rows, (r) => r.name === "a", 2).map((r) => r.name),
		["a", "b"],
		"a chosen chip already on the strip keeps the slot it was tapped in",
	)
	assert.equal(pin(rows, () => true, 1).length, 4, "every chosen one stays tappable")
})

test("typing searches the whole vocabulary, case-folded, as a substring", () => {
	const rows = vocabulary_of(vocab, "label")
	assert.deepEqual(
		matching(rows, "RECEI").map((r) => r.name),
		["finances/receipts"],
	)
	assert.deepEqual(matching(rows, "  ").length, 0, "an empty ask offers nothing")
})

test("a namespaced label keeps its word and gives up its shelf", () => {
	assert.equal(ns_of("finances/receipts"), "finances/")
	assert.equal(tail_of("finances/receipts"), "receipts")
	assert.equal(ns_of("camera"), "")
	assert.equal(tail_of("camera"), "camera")
})

// ── chip_ids: the hover paint's own join ─────────────────────────────────

test("a scored chip's paint is its marks at the likely floor, inclusive", () => {
	const ids = chip_ids(snap_of(), make_filter("label", "dog"))
	assert.deepEqual([...ids].sort(), ["babab", "dabab", "fabab"], "0.6 is in, 0.3 is not")
})

test("a tuned chip paints at its own detent", () => {
	const snap = snap_of()
	assert.equal(chip_ids(snap, with_min(make_filter("label", "dog"), "certain")).size, 2)
	assert.equal(chip_ids(snap, with_min(make_filter("label", "dog"), "maybe")).size, 5)
})

test("a mark for a record the facts don't hold paints nothing", () => {
	assert.equal(chip_ids(snap_of(), make_filter("label", "ghost")).size, 0)
})

test("a word the librarian never said is an empty set, not a crash", () => {
	assert.equal(chip_ids(snap_of(), make_filter("person", "nobody")).size, 0)
})

test("kind and arrival paint from the record's own facts", () => {
	const snap = snap_of()
	assert.deepEqual(
		[...chip_ids(snap, make_filter("kind", "image"))].sort(),
		["babab", "dabab", "habab"],
	)
	assert.deepEqual([...chip_ids(snap, make_filter("kind", "video"))], ["fabab"])
	assert.deepEqual([...chip_ids(snap, make_filter("arrival", "drop"))], ["dabab"])
})

test("the counter chip paints drops and flagged records; the attic the rest", () => {
	const snap = snap_of()
	assert.deepEqual(
		[...chip_ids(snap, make_filter("counted", true))].sort(),
		["dabab", "fabab"],
		"an arrival drop OR the counted flag",
	)
	assert.deepEqual(
		[...chip_ids(snap, make_filter("counted", false))].sort(),
		["babab", "gabab", "habab"],
	)
})

test("what has no honest local set paints nothing at all — never an empty claim", () => {
	const snap = snap_of()
	assert.equal(chip_ids(snap, make_filter("text", "dog")), null, "text needs the librarian")
	assert.equal(chip_ids(snap, make_filter("machine", "anna")), null, "a machine needs the tree")
	assert.equal(chip_ids(null, make_filter("kind", "image")), null)
	assert.equal(chip_ids(snap, undefined), null)
})

// ── resolve_rows: the readout's join ─────────────────────────────────────

test("the resolve readout is null until the tree answers", () => {
	assert.equal(resolve_rows(snap_of(), "dog"), null)
	// a walk that stopped short is not a smaller tree — the readout waits
	// for the whole of it, however many rows landed (`docs/room.md` §2)
	const half = {
		...snap_of({ places: PLACES }),
		sources: {
			facts: { state: "landed", why: "" },
			places: { state: "partial", why: "429 slow down" },
			marks: { state: "landed", why: "" },
		},
	}
	assert.equal(resolve_rows(half, "dog"), null)
})

test("a word resolves to the folders its members live in, biggest first", () => {
	const rows = resolve_rows(snap_of({ places: PLACES }), "dog")
	// dog ≥ likely: babab, dabab, fabab — dabab carries two addresses and
	// counts in both, the way the tree gives it a cell in both.
	assert.deepEqual(rows, [
		{ path: "hosts/anna/Pictures/2019", n: 2 },
		{ path: "hosts/bob/backup/pics", n: 1 },
		{ path: "hosts/bob/videos", n: 1 },
	])
})

test("a below-floor member names no folder, and an unknown word names none", () => {
	const snap = snap_of({ places: PLACES })
	assert.deepEqual(
		resolve_rows(snap, "finances/receipts"),
		[],
		"gabab carries it but the tree holds no entry for gabab",
	)
	assert.deepEqual(resolve_rows(snap, "never-said"), [])
})

// ── strips_from: the whole drawer, shaped ────────────────────────────────

test("no sweep still shapes every strip, every slot, all of it saying …", () => {
	const strips = strips_from(null, undefined, Q())
	assert.deepEqual(
		strips.map((s) => s.key),
		["words", "people", "places", "shelf", "when", "kind", "arrival", "machine"],
	)
	assert.equal(strip_of(strips, "kind").chips.length, 8)
	assert.equal(strip_of(strips, "shelf").chips.length, 3)
	assert.equal(strip_of(strips, "when").chips.length, 4)
	assert.equal(strip_of(strips, "arrival").chips.length, 4, "arrival + the counter's two faces")
	assert.equal(strip_of(strips, "machine").chips.length, SLOTS.machine, "blank slots, not a hole")
	for (const c of strip_of(strips, "kind").chips) {
		assert.equal(c.n, null)
		assert.equal(c.settling, true, "… — the honest still-asking")
	}
	for (const c of strip_of(strips, "machine").chips) assert.equal(c.label, "…")
})

test("a chosen chip shows its scoped count; its neighbour says what a tap would add", () => {
	const membership = toggle_filter(empty_membership(), make_filter("kind", "image"))
	const strips = rail_of(snap_of(), Q({ membership }))
	const image = chip_at(strips, "kind", `${KIND_GLYPH.image} images`)
	const video = chip_at(strips, "kind", `${KIND_GLYPH.video} videos`)
	assert.deepEqual([image.chosen, image.n, image.plus], [true, 3, false])
	assert.deepEqual([video.chosen, video.n, video.plus], [false, 1, true], "+1, a widening")
})

test("kind labels carry their glyphs; counted chips speak the counter's words", () => {
	const strips = rail_of(snap_of(), Q())
	assert.ok(chip_at(strips, "kind", "🖼️ images"))
	assert.ok(chip_at(strips, "kind", "📄 documents"))
	const arrival = strip_of(strips, "arrival")
	assert.deepEqual(
		arrival.chips.map((c) => c.label),
		["added by hand", "ingested", "on the counter", "in the attic"],
	)
	const counter = arrival.chips[2]
	assert.deepEqual([counter.filter.type, counter.filter.value, counter.n], ["counted", true, 2])
})

test("idle, the vocab row offers events; typing searches every word", () => {
	const idle = rail_of(snap_of(), Q())
	assert.deepEqual(
		strip_of(idle, "words").chips.map((c) => c.label),
		["xmas"],
	)
	const typed = rail_of(snap_of(), Q({ q: "do" }))
	assert.deepEqual(
		strip_of(typed, "words").chips.map((c) => c.label),
		["dog"],
		"a substring of the box's own words",
	)
})

test("a typed tail is a token the moment it exists, with its own row", () => {
	const strips = rail_of(snap_of(), Q({ q: "dog" }))
	const words = strip_of(strips, "words")
	assert.deepEqual(words.terms, [], "the tail is not a pill yet")
	assert.equal(words.correlation.key, q_key("dog"))
	assert.equal(words.correlation.live, true)
	assert.equal(words.correlation.mode, "words", "a typed word starts as the librarian's words")
	assert.equal(words.correlation.settling, false, "literal-first is never settling")
	// dog's literal claim covers the name AND the record's own mark-words —
	// every record the word "dog" marks answers at 1.0 until the set lands.
	assert.deepEqual(words.correlation.detents, [
		{ name: "certain", n: 5, plus: false },
		{ name: "likely", n: 0, plus: true },
		{ name: "maybe", n: 0, plus: true },
	])
	// The bar is greyed under `words` and asks nothing: nothing has been
	// landed for the word's near clause, so it draws no cells of hits.
	assert.equal(words.correlation.bar.hits, 0)
	assert.deepEqual(words.correlation.line, { n: 5, of: 5 })
})

test("a tail equal to a chosen pill is one condition, answering under the pill's key", () => {
	const membership = toggle_filter(empty_membership(), make_filter("text", "dog"))
	const strips = rail_of(snap_of(), Q({ membership, q: "dog" }))
	const words = strip_of(strips, "words")
	assert.equal(words.terms.length, 1)
	assert.equal(words.correlation.key, filter_key(make_filter("text", "dog")), "the pill's row")
	assert.equal(words.correlation.live, false)
	assert.equal(words.terms[0].mode, "words")
})

test("a chosen text pill says … while its word-set settles", () => {
	const membership = toggle_filter(empty_membership(), make_filter("text", "sunset"))
	const strips = rail_of(snap_of(), Q({ membership }))
	assert.equal(strip_of(strips, "words").correlation.settling, true)
	assert.equal(strip_of(strips, "words").correlation.mode, "words")
})

test("a bar word is a near clause, and its row carries the cut the person dragged", () => {
	const near = with_near_cut(near_word("dog"), 0.5)
	const membership = toggle_filter(empty_membership(), near)
	const set = new Map([
		["babab", 0.71],
		["dabab", 0.71],
		["habab", 0.4],
		["gabab", 0.2],
	])
	const snap = snap_of({ sets: [[filter_key(near), set]] })
	const words = strip_of(rail_of(snap, Q({ membership })), "words")
	assert.equal(words.terms.length, 1)
	assert.equal(words.terms[0].mode, "bar")
	assert.equal(words.terms[0].label, "dog", "a bar pill is the word, not the wire")
	assert.equal(words.correlation.mode, "bar")
	assert.equal(words.correlation.cut, 0.5)
	assert.equal(words.correlation.settling, false)
	assert.deepEqual([words.correlation.bar.hits, words.correlation.bar.kept], [4, 2])
	assert.equal(words.correlation.bar.fielded, true, "the sweep's own field is folded")
	assert.equal(
		words.correlation.bar.kept_in,
		2,
		"the word is the whole question: the field is its own cut, so everything kept is in",
	)
	assert.equal(
		words.correlation.in_question,
		null,
		"and the line says no second population — it would be the same number twice",
	)
	assert.deepEqual(words.correlation.line, { n: 2, of: 4 }, "the cut includes two of four")
	assert.deepEqual(
		words.correlation.bar.cells.filter((c) => c.n).map((c) => [c.i, c.n, c.kept]),
		[
			[8, 1, 0],
			[16, 1, 0],
			[28, 2, 2],
		],
	)
	// The two families land on their own kind: babab's name carries "dog"
	// (IMG_dog_park.jpg) so 0.71 is read as the lift, 0.6 + 0.4·cos — a
	// pure cosine at the same score cannot be told from it without the
	// raw flag the door does not yet send. dabab carries no such name and
	// is drawn as a plain cosine.
	assert.deepEqual(words.correlation.bar.cells[28].ticks, [
		{ id: "babab", score: 0.71, lifted: true, in: true, kept: true },
		{ id: "dabab", score: 0.71, lifted: false, in: true, kept: true },
	])
})

test("the bar's shape is the word's own, and the rest of the question folds over it", () => {
	const near = with_near_cut(near_word("dog"), 0.5)
	const membership = toggle_filter(
		toggle_filter(empty_membership(), near),
		make_filter("person", "anna"),
	)
	const set = new Map([
		["babab", 0.71],
		["dabab", 0.71],
		["habab", 0.4],
		["gabab", 0.2],
	])
	const snap = snap_of({ sets: [[filter_key(near), set]] })
	const words = strip_of(rail_of(snap, Q({ membership })), "words")
	const bar = words.correlation.bar
	// anna is dabab and habab (`MARKS`), but habab's 0.5 mark sits under the
	// sweep's own floor: the question is dabab alone, and the cut keeps
	// babab and dabab — one kept hit is in the question and one is not,
	// while the shape stays the word's own four hits.
	assert.equal(bar.fielded, true)
	assert.deepEqual([bar.hits, bar.hits_in, bar.kept, bar.kept_in], [4, 1, 2, 1])
	assert.equal(words.correlation.in_question, 1)
	assert.equal(line_of(words.correlation), "2 of 4 kept, 1 in the question")
	assert.deepEqual(
		bar.cells.filter((c) => c.n).map((c) => [c.i, c.n, c.inn]),
		[
			[8, 1, 0],
			[16, 1, 0],
			[28, 2, 1],
		],
		"the word's own shape, with the field counted inside each cell",
	)
	assert.deepEqual(
		bar.cells[28].ticks.map((h) => [h.id, h.in]),
		[
			["babab", false],
			["dabab", true],
		],
		"the lifted hit is the one the question drops",
	)
})

test("in words mode the bar keeps its last landed picture, greyed and inert", () => {
	const near = near_word("dog")
	const said = make_filter("text", "dog")
	const snap = snap_of({ sets: [[filter_key(near), new Map([["babab", 0.4]])]] })
	const words = strip_of(
		rail_of(snap, Q({ membership: toggle_filter(empty_membership(), said) })),
		"words",
	)
	assert.equal(words.correlation.mode, "words")
	assert.equal(words.correlation.cut, 0.1, "the seed's own cut, where a fresh bar starts")
	assert.equal(words.correlation.bar.hits, 1, "the cached picture, drawn greyed")
	assert.equal(words.correlation.bar.kept, 1)
	// The line still speaks for `words`: the librarian's own set, scoped.
	assert.equal(words.correlation.line.of, 5, "of the corpus, every chip's grammar")
})

test("the tuning row follows the chip the person picked, and falls back to the last one", () => {
	let membership = toggle_filter(empty_membership(), make_filter("label", "dog"))
	membership = toggle_filter(membership, make_filter("label", "finances/receipts"))
	const last = rail_of(snap_of(), Q({ membership }))
	assert.equal(strip_of(last, "places").tuning.word, "finances/receipts")
	const picked = rail_of(snap_of(), Q({ membership }), {
		label: filter_key(make_filter("label", "dog")),
	})
	assert.equal(strip_of(picked, "places").tuning.word, "dog")
	// The detents come off the sweep cumulative and land differenced:
	// dog scoped to everything-but-labels = all five records.
	assert.deepEqual(strip_of(picked, "places").tuning.detents, [
		{ name: "certain", n: 2, plus: false },
		{ name: "likely", n: 1, plus: true },
		{ name: "maybe", n: 2, plus: true },
	])
})

test("nothing scored in a dimension means no tuning row at all", () => {
	const membership = toggle_filter(empty_membership(), make_filter("kind", "image"))
	const strips = rail_of(snap_of(), Q({ membership }))
	assert.equal(strip_of(strips, "places").tuning, undefined)
	assert.equal(strip_of(strips, "shelf").tuning, undefined)
})

test("the When presets carry the question's clock and no number", () => {
	const strips = rail_of(snap_of(), Q({ clock: "created" }))
	for (const c of strip_of(strips, "when").chips) {
		assert.equal(c.filter.value.clock, "created")
		assert.equal(c.bare, true, "play's presets had no counts")
	}
	assert.deepEqual(
		strip_of(strips, "when").chips.map((c) => c.filter.value.within),
		["7d", "30d", "90d", "365d"],
	)
})

test("a chosen window lights its preset", () => {
	const membership = set_date_filter(empty_membership(), { within: "30d", clock: "taken" })
	const strips = rail_of(snap_of(), Q({ membership }))
	assert.deepEqual(
		strip_of(strips, "when").chips.map((c) => c.chosen),
		[false, true, false, false],
	)
})

test("each strip says its own legend", () => {
	const blank = rail_of(snap_of(), Q())
	assert.equal(strip_of(blank, "words").legend, "say it and the rest follows")
	assert.equal(strip_of(blank, "people").legend, "2 named")
	assert.equal(strip_of(blank, "places").legend, "3 words", "ghost words count too")
	assert.equal(strip_of(blank, "when").legend, "any time")
	assert.equal(strip_of(blank, "kind").legend, "anything")
	const asked = rail_of(
		snap_of(),
		Q({
			membership: M({
				all_of: [make_filter("label", "dog"), make_filter("kind", "image")],
			}),
		}),
	)
	assert.equal(strip_of(asked, "words").legend, "how close, not just whether")
	assert.equal(strip_of(asked, "kind").legend, "any of")
	// `any_of` is one group owned by one dimension, so a second dimension's
	// words AND — and the strip says which, rather than letting a person read
	// an empty grid as a bug (`music 1 of these` never did).
	const taken = rail_of(
		snap_of(),
		Q({
			membership: M({
				any_of: [make_filter("kind", "image"), make_filter("kind", "video")],
				all_of: [make_filter("label", "dog"), make_filter("label", "finances/receipts")],
			}),
		}),
	)
	assert.equal(strip_of(taken, "kind").legend, "any of", "the kinds own the one OR")
	assert.equal(strip_of(taken, "places").legend, "all of", "so the place-words AND, said plainly")
	const free = rail_of(
		snap_of(),
		Q({
			membership: M({
				any_of: [make_filter("label", "dog"), make_filter("label", "finances/receipts")],
			}),
		}),
	)
	assert.equal(strip_of(free, "places").legend, "any of", "free, a second place-word widens")
})

test("the When legend reads the window, the dragged range, or any time", () => {
	assert.equal(when_line(undefined, "UTC"), "any time")
	assert.equal(when_line(make_filter("date_range", { within: "90d" }), "UTC"), "last 3 months")
	assert.equal(
		when_line(make_filter("date_range", { from: 1262304000, to: 1893456000 }), "UTC"),
		"Jan '10 – Jan '30",
	)
	assert.equal(
		when_line(make_filter("date_range", { from: 1262304000 }), "UTC"),
		"Jan '10 – …",
		"an open end says so",
	)
	assert.equal(month_word(null, "UTC"), "…")
})

// An endpoint is a moment and not a day anybody wrote (`lens.js::fmt_when`),
// so the legend reads it on the reader's own clock.
test("one dragged endpoint is two months on two clocks", () => {
	const ts = Date.UTC(2026, 10, 1, 2) / 1000 // 02:00 UTC on the 1st
	assert.equal(month_word(ts, "UTC"), "Nov '26")
	assert.equal(month_word(ts, "America/New_York"), "Oct '26")
})

test("the folded bars read the scoped counts, biggest first", () => {
	const strips = rail_of(snap_of(), Q())
	const people = strip_of(strips, "people").bar
	assert.deepEqual(
		people.slabs.map((s) => [s.word, s.n]),
		[
			["anna", 1],
			["mum", 1],
		],
		"the strip's own likely-floored counts — habab's 0.5 anna doesn't reach the floor",
	)
	const places = strip_of(strips, "places").bar
	assert.equal(places.slabs[0].word, "dog")
	assert.equal(places.slabs[0].label, "dog")
	assert.deepEqual(
		places.slabs.find((s) => s.word === "finances/receipts")?.label,
		"receipts",
		"a slab wears the tail, asks colour by the whole word",
	)
})

test("the machine strip holds blank slots until the tree answers, then the machines", () => {
	const early = rail_of(snap_of(), Q())
	assert.equal(strip_of(early, "machine").chips.every((c) => c.blank), true)
	const landed = rail_of(snap_of({ places: PLACES }), Q())
	assert.deepEqual(
		strip_of(landed, "machine").chips.map((c) => c.label),
		["anna", "bob"],
	)
	assert.equal(
		strip_of(landed, "machine").chips[0].n,
		3,
		"babab, dabab, habab live under hosts/anna",
	)
})

test("places holds the question's folders, in and out, as removable rows", () => {
	const membership = {
		...empty_membership(),
		folders: ["hosts/anna/Pictures"],
		folders_out: ["hosts/bob/backup"],
	}
	const strips = rail_of(snap_of({ places: PLACES }), Q({ membership }))
	assert.deepEqual(strip_of(strips, "places").folders, ["hosts/anna/Pictures"])
	assert.deepEqual(strip_of(strips, "places").folders_out, ["hosts/bob/backup"])
})

// ── the folded strip ─────────────────────────────────────────────────────

test("a bar's slabs are the biggest first, and the tail is what they aren't saying", () => {
	const bar = slab_bar(
		[
			{ key: "a", label: "camera", n: 100 },
			{ key: "b", label: "finances/receipts", n: 60 },
			{ key: "c", label: "code", n: 10 },
			{ key: "d", label: "nothing", n: 0 },
			{ key: "e", label: "unasked", n: null },
		],
		2,
	)
	assert.deepEqual(
		bar.slabs.map((s) => s.label),
		["camera", "receipts"],
		"the word, never the shelf it hangs on",
	)
	assert.deepEqual(
		bar.slabs.map((s) => s.word),
		["camera", "finances/receipts"],
		"but a colour is asked for by the whole word, shelf and all",
	)
	assert.deepEqual([bar.rest, bar.total, bar.words], [10, 170, 3])
})

test("a bar of nothing is empty rather than a row of zero-width slabs", () => {
	assert.deepEqual(slab_bar([{ key: "a", label: "x", n: 0 }]), {
		slabs: [],
		rest: 0,
		total: 0,
		words: 0,
	})
})

test("a partial facts walk blanks every chip and the folded bars", () => {
	const snap = snap_of({ places: PLACES })
	const half = {
		...snap,
		sources: {
			facts: { state: "partial", why: "429 slow down" },
			places: { state: "landed", why: "" },
			marks: { state: "landed", why: "" },
		},
	}
	const sw = sweep(half, Q())
	assert.deepEqual(sw.settling, ["facts"], "the library itself is half pulled")
	const strips = strips_from(sw, offer(half), Q(), {}, half)
	const kind = strips.find((s) => s.key === "kind")
	assert.deepEqual(
		kind.chips.map((c) => c.n),
		kind.chips.map(() => null),
		"no chip prints a number counted over half a library",
	)
	const people = strips.find((s) => s.key === "people")
	assert.deepEqual(people.bar.slabs, [], "and no folded bar stands behind a share it can't count")
	// A chosen filter's detent row is a number like any other: it waits too.
	const chosen = strips.find((s) => s.key === "kind")
	assert.deepEqual(chosen.chips.map((c) => c.settling), chosen.chips.map(() => true))
	const dog = Q({ membership: toggle_filter(empty_membership(), make_filter("label", "dog")) })
	const tuned = strips_from(sweep(half, dog), offer(half), dog, {}, half).find((s) => s.key === "places")
	assert.equal(tuned.tuning.settling, true, "a tuning row's numbers wait with the library")
})

test("a sweep settling anywhere prints no strip's number anywhere", () => {
	const snap = snap_of() // the tree hasn't answered
	const q = Q({ clock: "mtime" }) // so the date dimension settles
	const sw = sweep(snap, q)
	assert.deepEqual(sw.settling, ["date_range"], "the mtime clock waits on the tree")
	const strips = strips_from(sw, offer(snap), q, {}, snap)
	// Every strip is scoped all-but-its-own-dimension, so the kind strip's
	// count rides a date clause that settles: it excludes nothing yet, and
	// the count can only fall when the tree lands. That is an upper bound,
	// and the owner's ruling is blunt — no number derived from a settling
	// sweep prints anything but `…` — so the strip keeps its slots and its
	// numbers wait for the sweep.
	const kind = strip_of(strips, "kind")
	assert.deepEqual(
		kind.chips.map((c) => c.n),
		kind.chips.map(() => null),
		"a strip in another dimension prints no number while any dimension waits",
	)
	assert.deepEqual(kind.chips.map((c) => c.plus), kind.chips.map(() => false))
	assert.deepEqual(kind.chips.map((c) => c.settling), kind.chips.map(() => true))
	// the folded bars are shares of the same sweep: no numbers behind them
	assert.deepEqual(strip_of(strips, "people").bar.slabs, [])
	assert.deepEqual(strip_of(strips, "places").bar.slabs, [])
	// and a chosen pill's detent row is a number like any other
	const dog = Q({
		clock: "mtime",
		membership: toggle_filter(empty_membership(), make_filter("label", "dog")),
	})
	const tuned = strip_of(strips_from(sweep(snap, dog), offer(snap), dog, {}, snap), "places").tuning
	assert.equal(tuned.settling, true, "a tuning row waits with the sweep")
	assert.deepEqual(tuned.detents.map((d) => d.n), [null, null, null])
})

test("a group with an entry that isn't a filter is a shape, never a crash", () => {
	const m = { all_of: ["dog", null], none_of: [null], folders: null }
	const snap = snap_of({ places: PLACES })
	assert.doesNotThrow(() => sentence_of(m, filter_label))
	assert.doesNotThrow(() => date_filter_of(m))
	assert.equal(date_filter_of(m), undefined)
	assert.doesNotThrow(() => strips_from(sweep(snap, Q({ membership: m })), offer(snap), Q({ membership: m }), {}, snap))
	assert.doesNotThrow(() => head_of({ name: "library" }, Q({ membership: m }), 1))
})

test("a sweep in the wrong shape reads as a wait, never a crash or a zero", () => {
	const snap = snap_of()
	const q = Q()
	assert.doesNotThrow(() => strips_from({}, offer(snap), q, {}, snap))
	const strips = strips_from({}, offer(snap), q, {}, snap)
	for (const s of strips)
		for (const c of s.chips ?? []) {
			if (c.bare) continue // the When presets and blank slots carry no number
			assert.equal(c.n, null, `${s.key} chip reads …`)
			assert.equal(c.settling, true)
		}
	assert.equal(count_line({ sweep: {}, snap, offer: null, blank: false }), "…")
	assert.equal(count_line({ sweep: { settling: 5, spread: 5 }, snap, offer: null, blank: false }), "…")
	assert.equal(count_line({ sweep: {}, snap, offer: null, blank: true }), "…")
	assert.equal(count_line({ sweep: { settling: 5 }, snap, offer: null, blank: true }), "…")
	assert.doesNotThrow(() => offer(null))
	assert.deepEqual(offer(null), { vocabulary: [], machines: [], people: [] })
})

// ── the When strip's shape ───────────────────────────────────────────────

const hist = { clock: "taken", from: 1_000_000, to: 2_000_000, buckets: [1, 2, 3] }

test("a histogram with no span draws nothing rather than everything in 1970", () => {
	assert.equal(has_span(hist), true)
	assert.equal(has_span({ from: 0, to: 0, buckets: [] }), false)
	assert.equal(has_span(undefined), false)
	assert.equal(t_at(undefined, 0.5), undefined)
})

test("the strip maps a fraction to a moment and back", () => {
	assert.equal(t_at(hist, 0), 1_000_000)
	assert.equal(t_at(hist, 1), 2_000_000)
	assert.equal(t_at(hist, 0.5), 1_500_000)
	assert.equal(t_at(hist, 5), 2_000_000, "clamped")
	assert.equal(frac_at(hist, 1_500_000), 0.5)
	assert.equal(frac_at(hist, undefined), undefined)
})

test("year marks only where a span is long enough for them to say anything", () => {
	assert.deepEqual(axis_ticks(hist), [], "eleven days is not four years")
	const decades = { from: 0, to: 20 * 365 * 24 * 3600, buckets: [1] }
	assert.deepEqual(
		axis_ticks(decades, 4, "UTC").map((t) => t.year),
		[1972, 1977, 1982, 1987],
	)
})

// A tick is an instant, so its year is the reader's: 21:00 UTC on New Year's
// Eve is already the 1st at +14. (Kiritimati's own history is why the year is
// this one — it sat at -10:40 until 1995, and the tz table knows it.)
test("a year mark is the reader's year, not UTC's", () => {
	const at = Date.UTC(2027, 0, 1) / 1000 - 3 * 3600
	const years = 4 * 365.25 * 24 * 3600 // long enough to keep its marks, and a tick lands on `at`
	const near = { from: at - years / 8, to: at + (years * 7) / 8, buckets: [1] }
	assert.equal(axis_ticks(near, 4, "UTC")[0].year, 2026)
	assert.equal(axis_ticks(near, 4, "Pacific/Kiritimati")[0].year, 2027)
})

test("each clock says what it costs, and … rather than zero when it can't be read", () => {
	assert.deepEqual(
		clock_gaps({ taken: 3922, created: 0, mtime: 12 }).map((c) => [c.key, c.blank]),
		[
			["taken", 3922],
			["created", 0],
			["mtime", 12],
		],
	)
	assert.deepEqual(
		clock_gaps({ taken: 2, created: 0, mtime: null }).map((c) => c.blank),
		[2, 0, null],
		"the tree hasn't answered — the mtime clock can't claim zero blanks",
	)
	assert.deepEqual(
		clock_gaps(undefined).map((c) => c.blank),
		[null, null, null],
	)
})

// ── the sentence ─────────────────────────────────────────────────────────

test("the sentence is the question in the person's own words", () => {
	assert.equal(sentence_of(empty_membership(), filter_label), "everything")
	let m = toggle_filter(empty_membership(), make_filter("label", "dog"))
	m = toggle_filter(m, make_filter("label", "cat"))
	m = toggle_filter(m, make_filter("kind", "image"))
	m = set_date_filter(m, { within: "30d" })
	assert.equal(
		sentence_of(m, filter_label),
		'Kind: image · taken in the last 30 days · Label "dog" or Label "cat"',
	)
})

test("what a question leaves out is said too", () => {
	const m = {
		...empty_membership(),
		none_of: [make_filter("label", "spam")],
		folders: ["hosts/laptop/research"],
	}
	assert.equal(sentence_of(m, filter_label), 'not Label "spam" · hosts/laptop/research')
})

test("the slot counts are fixed, so a strip never grows under a finger", () => {
	assert.deepEqual(Object.keys(SLOTS).sort(), ["machine", "people", "places", "words"])
	assert.equal(BUCKETS, 48, "the histogram is always 48 bars")
})

// FEEL-8 — a vocabulary row hands its box twice what the box shows, so the
// word that is below the fold is scrollable-to instead of gone. The box's
// own height and scrolling are CSS (`Rail.svelte`'s `.row.vocab` etc.); the
// numbers here are the strip's half of the rule, and the pixel lane holds
// the boxes.
test("a vocabulary row hands two boxes' worth, and the box shows one", () => {
	// 6.4em of 1.85em rows + 0.3em gaps: three rows of two, six chips
	assert.equal(SLOTS.words, 12, "six in the box, six to scroll to")
	assert.equal(SLOTS.people, 12)
	// 10.7em: five rows of two, ten chips
	assert.equal(SLOTS.places, 20, "ten in the box, ten to scroll to")
	const rows = Array.from({ length: 50 }, (_, i) => ({ name: `w${i}` }))
	assert.equal(pin(rows, () => false, SLOTS.words).length, SLOTS.words)
	assert.equal(pin(rows, () => false, SLOTS.places).length, SLOTS.places)
})

// ── the count line: the rail's head, and the phone's field bar ───────────
// `Room.svelte`'s small-screen field pose wears this same line, so the two
// screens can't drift into two different counts of one question.

test("no snapshot yet is a `…`, never a count", () => {
	assert.equal(count_line({ sweep: null, snap: null, offer: null, blank: true }), "…")
})

test("the blank question says what the corpus is, in the inventory's own words", () => {
	const snap = snap_of({ places: PLACES })
	const line = count_line({ sweep: sweep(snap, Q()), snap, offer: offer(snap), blank: true })
	assert.equal(
		line,
		"5 things · 5 about “dog” · 2 with anna · 1 about “finances/receipts”",
		"the three biggest vocabulary rows, the same words `inventory_line` speaks",
	)
})

test("a narrowed question says what it kept, of what, and what it left out", () => {
	const snap = snap_of({ places: PLACES })
	const q = Q({ membership: toggle_filter(empty_membership(), make_filter("label", "dog")) })
	const line = count_line({ sweep: sweep(snap, q), snap, offer: offer(snap), blank: false })
	// dog: 1 + 0.8 + 0.6 = 3 members at the 0.01 floor, 2 places between them,
	// 1 of them a drop (`added by hand`), 1 with no date on the taken clock
	assert.equal(line, "3 of 5 · 2 places · 1 added by hand · 1 undated")
})

test("a place count the tree can't answer is a `…`, not a zero", () => {
	const snap = snap_of()
	const line = count_line({ sweep: sweep(snap, Q()), snap, offer: offer(snap), blank: false })
	assert.match(line, /· … places ·/, `the places count says it can't read rather than 0: ${line}`)
})

test("a settling dimension is a `…` on both heads, and takes every clause with it", () => {
	const snap = snap_of()
	// The mtime clock with no tree on hand dates nothing: the total is a
	// superset, so it is a `…` — and so is every clause counted off the
	// same sweep (the shelf's cards say the same).
	const settling = Q({ clock: "mtime" })
	const line = count_line({ sweep: sweep(snap, settling), snap, offer: offer(snap), blank: false })
	assert.equal(
		line,
		"… of … · … places · … added by hand · … undated",
		`no number may come from a settling sweep: ${line}`,
	)
	assert.equal(
		count_line({ sweep: sweep(snap, settling), snap, offer: offer(snap), blank: true }),
		"… things · … about “dog” · … with anna · … about “finances/receipts”",
		"and the blank question's own count and inventory wait too",
	)
})

test("a partial facts pull is not `of N` the whole library", () => {
	const snap = snap_of({ places: PLACES })
	const half = {
		...snap,
		sources: {
			facts: { state: "partial", why: "Couldn't finish loading the library. 429 slow down" },
			places: { state: "landed", why: "" },
			marks: { state: "landed", why: "" },
		},
	}
	const out = sweep(half, Q())
	assert.deepEqual(out.settling, ["facts"], "the question's numbers are a superset")
	const line = count_line({ sweep: out, snap: half, offer: offer(half), blank: false })
	assert.match(line, /^… of … · … places/, `the denominator says it can't count the whole library: ${line}`)
	assert.equal(out.why.facts, "Couldn't finish loading the library. 429 slow down")
})

test("a failed marks read reads as `…` in the strips and the inventory, never a zero", () => {
	const snap = snap_of({ places: PLACES })
	const dry = {
		...snap,
		marks: new Map(),
		colours: new Map(),
		sources: {
			facts: { state: "landed", why: "" },
			places: { state: "landed", why: "" },
			marks: { state: "failed", why: "Couldn't read the librarian's words. 502 bad gateway" },
		},
	}
	const sw = sweep(dry, Q({ membership: M({ all_of: [make_filter("shelf", "keep")] }) }))
	assert.deepEqual(sw.settling, ["shelf"], "a marks-judged clause is unanswerable")
	assert.equal(sw.why.shelf, "Couldn't read the librarian's words. 502 bad gateway")
	const line = count_line({
		sweep: sweep(dry, Q()),
		snap: dry,
		offer: offer(dry),
		blank: true,
	})
	assert.equal(
		line,
		"5 things · … about the librarian's words",
		"an empty vocabulary is never drawn as 'no words'",
	)
	const strips = strips_from(sweep(dry, Q()), offer(dry), Q(), {}, dry)
	const people = strips.find((s) => s.key === "people")
	assert.equal(people.legend, "… named", "the legend doesn't claim nobody is named")
	const shelf = strips.find((s) => s.key === "shelf")
	assert.deepEqual(
		shelf.chips.map((c) => c.n),
		[null, null, null],
		"every shelf chip reads `…`, never a confident 0",
	)
})

test("a view that keeps records out says how many, never `everything` over a short count", () => {
	const v = { name: "library" }
	assert.equal(head_of(v, Q(), 29, false, 1), "everything · 29 · 1 kept out")
	assert.equal(
		head_of(v, Q({ q: "guitar" }), 29, true, 1),
		"library · narrowed — not saved · 29 · 1 kept out",
		"a drifting view says both things at once",
	)
	assert.equal(head_of(v, Q(), 29), "everything · 29", "no fence, no clause")
	// The count line wears the same clause, on both its faces: the build
	// head has no `head_of` beside it, and the held number must still say
	// what the view itself left out.
	const snap = snap_of({ places: PLACES })
	assert.equal(
		count_line({ sweep: sweep(snap, Q(), ["gabab"]), snap, offer: offer(snap), blank: true }),
		"4 things · 1 kept out · 5 about “dog” · 2 with anna · 1 about “finances/receipts”",
	)
	const dog = Q({ membership: toggle_filter(empty_membership(), make_filter("label", "dog")) })
	assert.equal(
		count_line({ sweep: sweep(snap, dog, ["dabab"]), snap, offer: offer(snap), blank: false }),
		"2 of 5 · 1 kept out · 2 places · 1 undated",
	)
})

// ── the head line: one rule for the room and the phone's field bar ───────
// `head_of` is the room's quiet line (`Room.svelte`), and **the rule K1 of
// `docs/ui/plan.md` §Owed was about**: a question that has drifted from
// its record says so rather than showing its count as if it were saved.
// `dirty` is the persistence loop's own comparison, so the line and the
// PATCH can never disagree about what is saved.

test("the `+` scratch is silent while blank, and never claims to be saved", () => {
	assert.equal(head_of(null, Q(), 0), "", "nothing asked yet, nothing said")
	const narrowed = Q({
		membership: toggle_filter(empty_membership(), make_filter("kind", "image")),
	})
	assert.equal(
		head_of(null, narrowed, 7),
		"Kind: image · 7",
		"there is no record to save it to — naming is the mint, and the rail's field says name it to keep it",
	)
	assert.equal(head_of(null, Q({ q: "guitar" }), 2), "everything · “guitar” · 2")
})

test("a saved view at rest says its sentence and its count", () => {
	assert.equal(head_of({ name: "library" }, Q(), 12), "everything · 12")
	const narrowed = Q({
		membership: toggle_filter(empty_membership(), make_filter("kind", "image")),
	})
	assert.equal(head_of({ name: "library" }, narrowed, 3), "Kind: image · 3")
})

test("a saved view whose question has drifted says so — the home view included", () => {
	const v = { name: "library" }
	const narrowed = Q({
		membership: toggle_filter(empty_membership(), make_filter("kind", "image")),
	})
	// The record is the home view's own: a membership edit in the 800 ms
	// before the PATCH lands, or one whose PATCH failed.
	assert.equal(head_of(v, narrowed, 3, true), "library · narrowed — not saved · 3")
	// The typed tail never persists for any view (`asked_shape` ignores q),
	// so a view wearing one is transient by construction.
	assert.equal(head_of(v, Q({ q: "guitar" }), 2, true), "library · narrowed — not saved · 2")
	// A rename rides the record: the line wears whatever the view is called
	// now, never a hardcoded word.
	assert.equal(head_of({ name: "all of it" }, narrowed, 3, true), "all of it · narrowed — not saved · 3")
})

test("a settling sweep's count is a `…` on the head line, never a number", () => {
	const v = { name: "library" }
	assert.equal(head_of(v, Q(), null), "everything · …")
	assert.equal(
		head_of(v, Q({ q: "guitar" }), null, true, 1),
		"library · narrowed — not saved · … · 1 kept out",
	)
	assert.equal(head_of(null, Q({ q: "guitar" }), null), "everything · “guitar” · …", "the `+` scratch too")
})

// The split exists so the browse head can pulse the count alone
// (`Room.svelte`'s `.count.pulse`): `said · n · kept_out · crossing`, with
// the `…`, the fence's clause and the box's crossing count their own parts —
// `head_text` spells exactly what `head_of` always did.
test("the head line splits into its parts, so the count can be its own element", () => {
	const v = { name: "library" }
	assert.deepEqual(head_parts(v, Q(), 12), { said: "everything", n: "12", kept_out: "", crossing: "" })
	assert.deepEqual(
		head_parts(v, Q(), null),
		{ said: "everything", n: "…", kept_out: "", crossing: "" },
		"the `…` is the count's own part — that is the one a screen pulses",
	)
	assert.deepEqual(
		head_parts(v, Q(), 29, false, 1),
		{ said: "everything", n: "29", kept_out: " · 1 kept out", crossing: "" },
		"the fence's clause stays beside the count, its own part",
	)
	assert.deepEqual(head_parts(v, Q(), null, true, 1), {
		said: "library · narrowed — not saved",
		n: "…",
		kept_out: " · 1 kept out",
		crossing: "",
	})
	assert.deepEqual(
		head_parts(null, Q({ q: "guitar" }), 2),
		{ said: "everything · “guitar”", n: "2", kept_out: "", crossing: "" },
		"the typed tail rides `said`, never the count",
	)
	assert.deepEqual(
		head_parts(v, Q(), 1111, false, 0, 247),
		{ said: "everything", n: "1,111", kept_out: "", crossing: " · 247 of yours still crossing" },
		"the box's crossing count is its own part, after the fence's clause",
	)
	assert.deepEqual(
		head_parts(null, Q(), 0),
		{ said: "", n: "", kept_out: "", crossing: "" },
		"the blank `+` scratch is blank in every part",
	)

	// The parts, spelled as always: every `head_of` answer round-trips.
	for (const [view, q, n, dirty, excluded, arriving] of [
		[v, Q(), 12, false, 0],
		[v, Q(), null, false, 0],
		[v, Q(), 29, false, 1],
		[v, Q(), null, true, 1],
		[v, Q(), 1111, false, 0, 247],
		[v, Q(), null, false, 0, 247],
		[null, Q({ q: "guitar" }), 2, false, 0],
		[null, Q(), 0, false, 0],
	]) {
		assert.equal(
			head_text(head_parts(view, q, n, dirty, excluded, arriving)),
			head_of(view, q, n, dirty, excluded, arriving),
			`head_of is head_text of head_parts: ${JSON.stringify({ n, dirty, excluded, arriving })}`,
		)
	}
	assert.equal(head_text(head_parts(null, Q(), 0)), "", "and the blank scratch is silent")
})

// ── the box's own crossing count — the head must not under-report ────────
// A record with bytes and no name is a member of no view (`docs/room.md`
// §2): `facts/mine` leaves it out and counts it in `arriving`. The head
// counts the held set, so without this clause it says `everything · 1,111`
// over a box whose own answer is 1,358 — the 247 records still crossing.
// The number is the **snap's** (`snap.arriving`, folded once off page one —
// `snapshot.js`'s `fold_arriving`), never the settling sweep's, so it may
// stand beside a `…`; and an absent page says nothing, never a zero.

const crossing_snap = { ...snap_of({ places: PLACES }), arriving: 247 }

test("the head says how many owned records are still crossing, beside the count", () => {
	const v = { name: "library" }
	assert.equal(
		head_of(v, Q(), 1111, false, 0, 247),
		"everything · 1,111 · 247 of yours still crossing",
		"the box counted 247 crossing — the line says so",
	)
	const narrowed = Q({
		membership: toggle_filter(empty_membership(), make_filter("kind", "image")),
	})
	assert.equal(
		head_of(v, narrowed, 3, false, 0, 247),
		"Kind: image · 3 · 247 of yours still crossing",
		"beside a narrowed count `of yours` says whose records they are — not these three",
	)
	assert.equal(
		head_of(null, Q({ q: "guitar" }), 2, false, 0, 247),
		"everything · “guitar” · 2 · 247 of yours still crossing",
		"the `+` scratch's tailoring wears it too",
	)
})

test("a box that said nothing, or nobody still crossing, adds no clause and no zero", () => {
	const v = { name: "library" }
	assert.equal(head_of(v, Q(), 1111), "everything · 1,111", "no number is not zero — the box never said")
	assert.equal(head_of(v, Q(), 1111, false, 0, undefined), "everything · 1,111")
	assert.equal(head_of(v, Q(), 1111, false, 0, 0), "everything · 1,111", "nobody crossing is no clause")
})

test("the crossing count prints while the sweep settles — it is the box's, not the sweep's", () => {
	const v = { name: "library" }
	assert.equal(
		head_of(v, Q({ clock: "mtime" }), null, false, 0, 247),
		"everything · … · 247 of yours still crossing",
		"the `…` is the settling count; the box's own number is not settling",
	)
})

test("the count line carries the crossing number on both its faces", () => {
	assert.equal(
		count_line({ sweep: sweep(crossing_snap, Q()), snap: crossing_snap, offer: offer(crossing_snap), blank: true }),
		"5 things · 247 of yours still crossing · 5 about “dog” · 2 with anna · 1 about “finances/receipts”",
		"the blank question's own line says it too",
	)
	const dog = Q({ membership: toggle_filter(empty_membership(), make_filter("label", "dog")) })
	assert.equal(
		count_line({ sweep: sweep(crossing_snap, dog), snap: crossing_snap, offer: offer(crossing_snap), blank: false }),
		"3 of 5 · 247 of yours still crossing · 2 places · 1 added by hand · 1 undated",
		"and the narrowed line keeps it beside the count",
	)
	// A settling sweep's `…`s stay `…`s — the box's own number is not one
	// of them, and a tree that hasn't answered cannot take it away.
	const dry = { ...snap_of(), arriving: 247 }
	assert.equal(
		count_line({ sweep: sweep(dry, Q({ clock: "mtime" })), snap: dry, offer: offer(dry), blank: false }),
		"… of … · 247 of yours still crossing · … places · … added by hand · … undated",
	)
})

// ── waiting vs failed must not read alike (docs/room.md §6) ─────────────

test("the settling line says a wait with no sentence, and the box's own sentence when it isn't", () => {
	// A pure wait's carrier is the head's own count: `Room.svelte` pulses the
	// `…` while the sweep settles, so the sentence is empty — words returned
	// to silence, never a prose line over the grid.
	assert.equal(settling_line([]), "")
	assert.equal(settling_line(["text"]), "", "a wait is the pulsing `…`, not a sentence")
	assert.equal(settling_line(["text", "machine"]), "", "one `…` carries every waiting dimension")
	assert.equal(
		settling_line(["marks"]),
		"",
		"K6: the dimension still settles — the count waits, nothing is said",
	)
	assert.equal(
		settling_line(["text"], { text: "429 slow down" }),
		"429 slow down",
		"a refusal is not a wait",
	)
	assert.equal(
		settling_line(["text", "marks"], { marks: UNREADABLE_LINE }),
		UNREADABLE_LINE,
		"waiting beside a failure still says the failure — one sentence, once",
	)
	assert.equal(
		settling_line(["text", "near"], { near: "429 slow down", text: "429 slow down" }),
		"429 slow down",
		"the same sentence twice is said once",
	)
})

test("the build note names what is settling while it waits, and the sentence when it can't", () => {
	assert.equal(settling_note([]), "")
	assert.equal(settling_note(["text", "machine"]), "still settling: words · machines")
	assert.equal(settling_note(["near"]), "still settling: similar")
	assert.equal(
		settling_line(["near"]),
		"",
		"and the room's own line stays wordless while it waits — the `…` pulses",
	)
	assert.equal(settling_note(["facts"], { facts: "429 slow down" }), "429 slow down")
	assert.notEqual(settling_note(["near"]), settling_note(["near"], { near: "429 slow down" }))
})
