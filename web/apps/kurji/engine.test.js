import { test } from "node:test"
import assert from "node:assert/strict"
import { conf_of, offer, offer_cold, q_key, question_key, sweep, sweep_cold } from "./engine.js"
import {
	apply_fence,
	empty_membership,
	filter_key,
	filter_sig,
	make_filter,
	near_word,
	toggle_filter,
	UNREADABLE_LINE,
	widens,
	with_min,
	with_near_cut,
} from "./views.js"

// ── a hand-built snap: five records, one librarian ────────────────────────
// Created seconds pick the newest order on purpose: gabab 400 · fabab 300 ·
// dabab/habab tied at 200 (id ascending breaks it, the server's own
// tie — a stable sort over an id-ascending set) · babab 100.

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
	["label", "cat", [["habab", 0.9]]],
	["label", "invoice", [["gabab", 0.7]]],
	["person", "anna", [["dabab", 1, true], ["habab", 0.5]]],
	["event", "xmas", [["fabab", 0.7]]],
	["shelf", "keep", [["babab", 1], ["dabab", 1], ["gabab", 1]]],
	["shelf", "tuck", [["fabab", 0.9]]],
	["shelf", "system", [["habab", 0.95]]],
]
const PLACES = [
	{ id: "babab", paths: ["hosts/anna/Pictures/2019"], mtime: 1111 },
	{ id: "dabab", paths: ["hosts/anna/Pictures/2019", "hosts/bob/backup/pics"], mtime: 2222 },
	{ id: "fabab", paths: ["hosts/bob/videos"], mtime: 3333 },
	// gabab is loose — no tree entry names it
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
const ids_of = (snap, q) => sweep(snap, q).ids
const row = (out, dim, word) => out.strips.get(dim).get(word)

// ── the grammar, against the server's own shapes ──────────────────────────
// (parity fixtures: `views.test.js`'s blank/folders/choice cases, resolved)

test("a blank membership is everything owned, newest first — created desc, ties id-asc", () => {
	const out = sweep(snap_of(), Q())
	// The server's newest: a stable created-desc sort over an id-ascending
	// set (`MediaVec::sort`, view.rs ~250) — dabab and habab tie at 200
	// and keep id order.
	assert.deepEqual(out.ids, ["gabab", "fabab", "dabab", "habab", "babab"])
	assert.equal(out.total, 5)
	assert.deepEqual(out.settling, [])
	assert.equal(out.strength, null)
})

test("kind narrows; its own strip is scoped to everything but kind", () => {
	const out = sweep(snap_of(), Q({ membership: M({ all_of: [make_filter("kind", "image")] }) }))
	assert.deepEqual(out.ids, ["dabab", "habab", "babab"])
	// "Everything but me": the kind strip prices against the membership
	// with the kind dimension removed (`view_counts`'s scoped, ~3151).
	assert.deepEqual(row(out, "kind", "image"), { count: 3, add: 0 })
	assert.deepEqual(row(out, "kind", "video"), { count: 1, add: 1 })
	assert.deepEqual(row(out, "kind", "document"), { count: 1, add: 1 })
	assert.deepEqual(row(out, "kind", "audio"), { count: 0, add: 0 })
})

test("arrival, batch and the counter chip read the arrival stamp", () => {
	const snap = snap_of()
	assert.deepEqual(ids_of(snap, Q({ membership: M({ all_of: [make_filter("arrival", "drop")] }) })), ["dabab"])
	assert.deepEqual(ids_of(snap, Q({ membership: M({ all_of: [make_filter("batch", "b1")] }) })), ["fabab", "babab"])
	// counted = on the counter: arrival drop OR the counted flag
	// (`DB::on_the_counter`); false is everything off it.
	assert.deepEqual(ids_of(snap, Q({ membership: M({ all_of: [make_filter("counted", true)] }) })), ["fabab", "dabab"])
	assert.deepEqual(ids_of(snap, Q({ membership: M({ all_of: [make_filter("counted", false)] }) })), ["gabab", "habab", "babab"])
	const out = sweep(snap, Q())
	assert.deepEqual(row(out, "counted", "true"), { count: 2, add: 0 })
	assert.deepEqual(row(out, "counted", "false"), { count: 3, add: 0 })
	assert.deepEqual(row(out, "arrival", "drop"), { count: 1, add: 0 })
	assert.deepEqual(row(out, "arrival", "ingest"), { count: 2, add: 0 })
})

test("a date range is inclusive on both bounds, and an absent date is in no range", () => {
	const snap = snap_of()
	const dated = (value) =>
		ids_of(snap, Q({ membership: M({ all_of: [make_filter("date_range", value)] }) }))
	assert.deepEqual(dated({ from: 2000, to: 4000 }), ["gabab", "dabab"], "2000 and 4000 both in")
	assert.deepEqual(dated({ from: 2001 }), ["gabab", "habab"], "an open end stays open")
	// fabab has no taken date: not in any range, never invisible — the
	// undated line carries it (`matches_local` ~426).
	assert.equal(dated({ from: 0 }).includes("fabab"), false)
})

test("a date range reads the clock it carries", () => {
	const snap = snap_of()
	const out = ids_of(
		snap,
		Q({ membership: M({ all_of: [make_filter("date_range", { from: 200, to: 300, clock: "created" })] }) }),
	)
	assert.deepEqual(out, ["fabab", "dabab", "habab"])
})

test("within wins over from/to — the same field asked two ways", () => {
	// now − 7d = 2000: taken ≥ 2000 answers; the from/to that would have
	// answered nothing is ignored (`Window::bounds`, views.rs ~573).
	const out = ids_of(
		snap_of(),
		Q({
			membership: M({
				all_of: [make_filter("date_range", { within: "7d", from: 0, to: 1 })],
			}),
		}),
	)
	assert.deepEqual(out, ["gabab", "dabab", "habab"])
})

test("the mtime clock is the tree's word: it answers with places, settles without", () => {
	const filter = make_filter("date_range", { from: 2000, to: 4000, clock: "mtime" })
	const landed = sweep(snap_of({ places: PLACES }), Q({ membership: M({ all_of: [filter] }) }))
	assert.deepEqual(landed.ids, ["fabab", "dabab"], "gabab is loose — no entry, no mtime")
	assert.deepEqual(landed.settling, [])
	const early = sweep(snap_of(), Q({ membership: M({ all_of: [filter] }) }))
	assert.equal(early.total, 5, "settling excludes nothing")
	assert.deepEqual(early.settling, ["date_range"])
})

// ── floors: certain .80 · likely .60 · maybe .01, inclusive ───────────────

test("a scored filter floors at its detent, inclusive, and told is 1.0", () => {
	const snap = snap_of()
	const dog = make_filter("label", "dog")
	// bare = likely: 0.6 itself clears (`answered`'s `score >= floor`).
	assert.deepEqual(ids_of(snap, Q({ membership: M({ all_of: [dog] }) })), ["fabab", "dabab", "babab"])
	// certain: 0.8 itself clears; the told 1.0 is never buried.
	assert.deepEqual(
		ids_of(snap, Q({ membership: M({ all_of: [with_min(dog, "certain")] }) })),
		["dabab", "babab"],
	)
	// maybe: everything it wondered about, 0.01 included.
	assert.equal(sweep(snap, Q({ membership: M({ all_of: [with_min(dog, "maybe")] }) })).total, 5)
})

test("a chosen pill's detent row is cumulative and scoped to everything but its dimension", () => {
	const out = sweep(snap_of(), Q({ membership: M({ all_of: [make_filter("label", "dog")] }) }))
	assert.deepEqual(out.detents.get(filter_key(make_filter("label", "dog"))), [2, 3, 5])
})

// ── the choice: any_of OR, and what a tap would add ───────────────────────

test("same-dimension chips are a choice, and add is what a tap would let in", () => {
	// Built with views.js's own editing, so the grammar the rail writes is
	// the grammar the engine resolves (`views.test.js`'s choice cases).
	let m = toggle_filter(empty_membership(), make_filter("label", "dog"))
	m = toggle_filter(m, make_filter("label", "cat"))
	assert.equal(m.any_of.length, 2, "the pair moved into any_of")
	const out = sweep(snap_of(), Q({ membership: m }))
	assert.deepEqual(out.ids, ["fabab", "dabab", "habab", "babab"], "dog ∪ cat")
	// The label strip holds every other label still: invoice would add
	// gabab, which nothing else lets in — count 1, add 1, hand-checked.
	assert.deepEqual(row(out, "label", "dog"), { count: 3, add: 0 })
	assert.deepEqual(row(out, "label", "cat"), { count: 1, add: 0 })
	assert.deepEqual(row(out, "label", "invoice"), { count: 1, add: 1 })
	assert.equal(widens(m, make_filter("label", "invoice")), true, "and the + is honest")
})

test("an empty any_of is vacuously true; none_of takes members back out", () => {
	const out = ids_of(
		snap_of(),
		Q({
			membership: M({
				all_of: [make_filter("kind", "image")],
				none_of: [make_filter("label", "cat")],
			}),
		}),
	)
	assert.deepEqual(out, ["dabab", "babab"], "habab is 0.9-cat, out")
})

// ── folders: union on top, folders_out off the end ────────────────────────

test("folders-only is just the folders — never vacuous everything", () => {
	const out = sweep(
		snap_of({ places: PLACES }),
		Q({ membership: M({ folders: ["hosts/anna/Pictures"] }) }),
	)
	assert.deepEqual(out.ids, ["dabab", "babab"])
})

test("a folder unions on top of the groups; folders_out subtracts last", () => {
	const snap = snap_of({ places: PLACES })
	assert.deepEqual(
		ids_of(
			snap,
			Q({
				membership: M({
					all_of: [make_filter("kind", "video")],
					folders: ["hosts/anna/Downloads"],
				}),
			}),
		),
		["fabab", "habab"],
	)
	// Blank plus a subtraction: everything, minus what lives under it.
	assert.deepEqual(
		ids_of(snap, Q({ membership: M({ folders_out: ["hosts/bob"] }) })),
		["gabab", "habab", "babab"],
	)
	// And it trims the folder union too — the readout's ×.
	assert.deepEqual(
		ids_of(
			snap,
			Q({
				membership: M({ folders: ["hosts/anna"], folders_out: ["hosts/anna/Downloads"] }),
			}),
		),
		["dabab", "babab"],
	)
})

test("folders before places settle — they exclude nothing and say so", () => {
	const out = sweep(snap_of(), Q({ membership: M({ folders: ["hosts/anna/Pictures"] }) }))
	assert.equal(out.total, 5)
	assert.deepEqual(out.settling, ["folders"])
})

test("a folder list the box refused settles the sweep and keeps no number", () => {
	const snap = snap_of({ places: PLACES })
	// A non-string entry is a `Membership` the box cannot decode at all:
	// the paths beside it are not a half-answer this side may give.
	const mixed = sweep(
		snap,
		Q({ membership: { all_of: [], any_of: [], none_of: [], folders: ["hosts/anna/Pictures", 5], folders_out: [] } }),
	)
	assert.equal(mixed.total, 5, "settling includes, it never subtracts")
	assert.ok(mixed.settling.includes("folders"))
	assert.equal(mixed.why.folders, UNREADABLE_LINE)
	// The subtractive twin subtracts nothing: the coerced `5` is no path.
	const out = sweep(snap, Q({ membership: { all_of: [], any_of: [], none_of: [], folders: [], folders_out: [5] } }))
	assert.equal(out.total, 5)
	assert.ok(out.settling.includes("folders"))
	assert.equal(out.why.folders, UNREADABLE_LINE)
})

// ── machine: the tree's word ──────────────────────────────────────────────

test("a machine filter is a hosts/<machine>/ prefix once places land", () => {
	const snap = snap_of({ places: PLACES })
	assert.deepEqual(
		ids_of(snap, Q({ membership: M({ all_of: [make_filter("machine", "anna")] }) })),
		["dabab", "habab", "babab"],
	)
	assert.deepEqual(
		ids_of(snap, Q({ membership: M({ all_of: [make_filter("machine", "bob")] }) })),
		["fabab", "dabab"],
	)
	const strips = sweep(snap, Q()).strips
	assert.deepEqual(strips.get("machine").get("anna"), { count: 3, add: 0 })
	assert.deepEqual(strips.get("machine").get("bob"), { count: 2, add: 0 })
})

test("a machine filter before places settles instead of guessing", () => {
	const out = sweep(snap_of(), Q({ membership: M({ all_of: [make_filter("machine", "anna")] }) }))
	assert.equal(out.total, 5)
	assert.deepEqual(out.settling, ["machine"])
	assert.equal(out.strips.get("machine").size, 0, "blank chips until the door answers")
})

// ── settling text, and the tail that gates ────────────────────────────────

test("a chosen text pill excludes nothing until its set lands, and says so", () => {
	const filter = make_filter("text", "sunset")
	const early = sweep(snap_of(), Q({ membership: M({ all_of: [filter] }) }))
	assert.equal(early.total, 5, "never a silent subset — the server's complete:false, locally")
	assert.deepEqual(early.settling, ["text"])
	assert.deepEqual(early.detents.get(filter_key(make_filter("text", "sunset"))), [0, 0, 0], "no literal claim yet")
	const landed = sweep(
		snap_of({ sets: [[filter_key(make_filter("text", "sunset")), new Map([["fabab", 1]])]] }),
		Q({ membership: M({ all_of: [filter] }) }),
	)
	assert.deepEqual(landed.ids, ["fabab"])
	assert.deepEqual(landed.settling, [])
})

test("a settling pill in none_of subtracts nothing yet, then subtracts", () => {
	const q = Q({ membership: M({ none_of: [make_filter("text", "sunset")] }) })
	assert.equal(sweep(snap_of(), q).total, 5)
	const landed = sweep(snap_of({ sets: [[filter_key(make_filter("text", "sunset")), new Map([["fabab", 1]])]] }), q)
	assert.deepEqual(landed.ids, ["gabab", "dabab", "habab", "babab"])
})

test("the live tail gates the grid literal-first, the moment it's typed", () => {
	// docs/room.md §3: typing is a direction — the literal claim answers
	// in-frame, the box's set widens it when it lands. Case-folded, trimmed.
	const early = sweep(snap_of(), Q({ q: " Beach " }))
	assert.deepEqual(early.ids, ["dabab"])
	assert.deepEqual(early.settling, [], "the tail is not a settling dimension — it gates")
	assert.deepEqual(early.detents.get(q_key(" Beach ")), [1, 1, 1], "its own row, under its own key")
	assert.equal(q_key(" Beach "), "q:beach")
	// And it prices every strip: the kind strip is scoped to the question,
	// and the question now includes the tail.
	assert.deepEqual(row(early, "kind", "image"), { count: 1, add: 0 })
	assert.deepEqual(row(early, "kind", "video"), { count: 0, add: 0 })
	const landed = sweep(snap_of({ sets: [[filter_key(make_filter("text", "beach")), new Map([["fabab", 1]])]] }), Q({ q: "beach" }))
	assert.deepEqual(landed.ids, ["fabab", "dabab"], "literal ∪ the landed set")
	assert.deepEqual(landed.detents.get(q_key("beach")), [2, 2, 2])
})

test("the tail's literal claim covers the record's own mark-words", () => {
	// "dog" is marked on all five (down to the 0.01 guess), so the literal
	// substring over mark-words holds them all — literal beats near.
	assert.equal(sweep(snap_of(), Q({ q: "dog" })).total, 5)
})

test("a tail that equals a chosen pill is one condition, answering under both keys", () => {
	const membership = M({ all_of: [make_filter("text", "beach")] })
	const out = sweep(
		snap_of({ sets: [[filter_key(make_filter("text", "beach")), new Map()]] }),
		Q({ membership, q: "beach" }),
	)
	assert.deepEqual(out.ids, ["dabab"], "the literal claim, not a doubled gate")
	assert.deepEqual(out.detents.get(filter_key(make_filter("text", "beach"))), [1, 1, 1])
	assert.deepEqual(out.detents.get(q_key("beach")), [1, 1, 1], "the row under the box stays")
})

// ── the When strip: 48 buckets, an axis that can't move under a drag ──────

test("the histogram is 48 buckets over the all-but-date scope, axis from its own span", () => {
	const snap = snap_of()
	const blank = sweep(snap, Q()).hist
	assert.equal(blank.buckets.length, 48)
	assert.deepEqual([blank.clock, blank.from, blank.to], ["taken", 1000, 5000])
	assert.equal(blank.buckets.reduce((a, b) => a + b, 0), 4, "fabab has no taken date")
	// idx = (ts − from)·48 / (to − from + 1) — `Histogram::of`, ~1984.
	assert.equal(blank.buckets[0], 1)
	assert.equal(blank.buckets[11], 1)
	assert.equal(blank.buckets[35], 1)
	assert.equal(blank.buckets[47], 1, "the max lands in the last bucket")
	// A date filter is left out of its own scope: dragging it cannot move
	// the axis it is being dragged along.
	const dragged = sweep(
		snap,
		Q({ membership: M({ all_of: [make_filter("date_range", { from: 1500, to: 4500 })] }) }),
	)
	assert.deepEqual(dragged.ids, ["gabab", "dabab"], "the grid narrowed")
	assert.deepEqual(
		[dragged.hist.from, dragged.hist.to, dragged.hist.buckets.reduce((a, b) => a + b, 0)],
		[1000, 5000, 4],
		"the strip did not",
	)
})

test("an empty scope has no histogram, and the mtime clock none before places", () => {
	assert.equal(sweep(snap_of(), Q({ clock: "mtime" })).hist, null)
	const none = sweep(snap_of(), Q({ membership: M({ all_of: [make_filter("kind", "audio")] }) }))
	assert.equal(none.hist, null)
})

test("undated is per clock, over the all-but-date scope; mtime is null until places", () => {
	assert.deepEqual(sweep(snap_of(), Q()).undated, { taken: 1, created: 0, mtime: null })
	assert.deepEqual(sweep(snap_of({ places: PLACES }), Q()).undated, {
		taken: 1,
		created: 0,
		mtime: 1,
	})
	const scoped = sweep(snap_of(), Q({ membership: M({ all_of: [make_filter("kind", "video")] }) }))
	assert.deepEqual(scoped.undated, { taken: 1, created: 0, mtime: null })
})

// ── strength and the closest order ────────────────────────────────────────

test("strength is the mean of per-clause bests — answering half the question is worth half", () => {
	const out = sweep(
		snap_of(),
		Q({ membership: M({ any_of: [make_filter("label", "dog"), make_filter("person", "anna")] }) }),
	)
	assert.deepEqual(out.ids, ["fabab", "dabab", "babab"])
	// lanli's rank (`rank_scores`, resolve.rs ~130): a missing clause
	// contributes nothing and still divides.
	assert.ok(Math.abs(out.strength.get("babab") - 0.5) < 1e-9, "told dog alone: 1.0 / 2")
	assert.ok(Math.abs(out.strength.get("dabab") - 0.9) < 1e-9, "(0.8 + 1.0) / 2")
	assert.ok(Math.abs(out.strength.get("fabab") - 0.3) < 1e-9, "0.6 / 2")
})

test("closest re-sorts the newest order stably by strength; unranked keep newest, after", () => {
	const snap = snap_of({ places: PLACES })
	const closest = sweep(
		snap,
		Q({
			membership: M({ any_of: [make_filter("label", "cat")], folders: ["hosts/anna/Pictures"] }),
			order: "closest",
		}),
	)
	// Members: cat (habab) ∪ the folder (babab, dabab). Only habab is
	// ranked (0.9); the folder pair is unranked — absent from strength,
	// sorting as 0 (`rank_by_closest`, ~1478), newest order kept between them.
	assert.deepEqual(closest.ids, ["habab", "dabab", "babab"])
	assert.equal(closest.strength.has("dabab"), false, "unranked is absent, never 0-scored")
})

test("closest with nothing to be close to falls back to newest, strength null", () => {
	const out = sweep(
		snap_of(),
		Q({ membership: M({ all_of: [make_filter("kind", "image")] }), order: "closest" }),
	)
	assert.deepEqual(out.ids, ["dabab", "habab", "babab"])
	assert.equal(out.strength, null)
})

test("a none_of meaning filter joins the rank — meaning_of gathers all three groups", () => {
	// Server parity, pinned on purpose (`meaning_of` ~1052 over
	// `filters_of` ~1056): the gate said no at likely, the rank still
	// reads the 0.01 tail.
	const out = sweep(
		snap_of(),
		Q({
			membership: M({
				all_of: [make_filter("kind", "image")],
				none_of: [make_filter("label", "dog")],
			}),
		}),
	)
	assert.deepEqual(out.ids, ["habab"])
	assert.ok(Math.abs(out.strength.get("habab") - 0.01) < 1e-9)
})

// ── the shelf, the offer, the spread, conf_of ─────────────────────────────

test("shelf gates like every scored filter, and its strip prices the other two", () => {
	const out = sweep(snap_of(), Q({ membership: M({ all_of: [make_filter("shelf", "keep")] }) }))
	assert.deepEqual(out.ids, ["gabab", "dabab", "babab"])
	assert.deepEqual(row(out, "shelf", "keep"), { count: 3, add: 0 })
	assert.deepEqual(row(out, "shelf", "tuck"), { count: 1, add: 1 })
	assert.deepEqual(row(out, "shelf", "system"), { count: 1, add: 1 })
})

test("offer is the snapshot's own vocabulary, machines and people", () => {
	const dry = offer(snap_of())
	assert.deepEqual(
		dry.vocabulary.map((r) => [r.filter.type, r.filter.value, r.count]),
		[
			["label", "dog", 5],
			["person", "anna", 2],
			["label", "cat", 1],
			["label", "invoice", 1],
			["event", "xmas", 1],
		],
		"biggest first, ties by word — shelf words are a strip, not vocabulary",
	)
	assert.deepEqual(dry.machines, [], "blank until places land")
	assert.deepEqual(dry.people, ["anna"])
	assert.deepEqual(offer(snap_of({ places: PLACES })).machines, ["anna", "bob"])
})

test("spread: places null until the tree answers, then distinct top places; loose is the drops", () => {
	assert.deepEqual(sweep(snap_of(), Q()).spread, { places: null, loose: 1, undated: 1 })
	const landed = sweep(snap_of({ places: PLACES }), Q()).spread
	assert.deepEqual(landed, { places: 3, loose: 1, undated: 1 })
})

test("conf_of is the best claim, and undefined is no claim — never zero", () => {
	const snap = snap_of({ sets: [[filter_key(make_filter("text", "sunset")), new Map([["fabab", 0.44]])]] })
	assert.equal(conf_of(snap, "babab", make_filter("label", "dog")), 1)
	assert.equal(conf_of(snap, "gabab", make_filter("label", "dog")), 0.3)
	assert.equal(conf_of(snap, "fabab", make_filter("person", "anna")), undefined)
	assert.equal(conf_of(snap, "dabab", make_filter("text", "beach")), 1, "the literal claim")
	assert.equal(conf_of(snap, "fabab", make_filter("text", "sunset")), 0.44, "the landed set's")
	assert.equal(conf_of(snap_of(), "fabab", make_filter("text", "sunset")), undefined)
	assert.equal(conf_of(snap, "babab", make_filter("kind", "image")), undefined)
})

test("conf_of reads a near clause through its cut, and keeps a name-literal under it", () => {
	const near = (threshold) => ({
		type: "near",
		value: { seed: { type: "word", value: "beach" }, ...(threshold == null ? {} : { threshold }) },
	})
	const snap = snap_of({ sets: [[filter_key(near()), new Map([["dabab", 0.4], ["gabab", 0.3]])]] })
	assert.equal(conf_of(snap, "gabab", near(0.4)), undefined, "below the cut is no claim at all")
	assert.equal(conf_of(snap, "gabab", near(0.3)), 0.3, "the cut is inclusive at its own value")
	assert.equal(conf_of(snap, "dabab", near(0.9)), 0.4, "the name carries \"beach\"")
	assert.equal(conf_of(snap, "gabab", near(0.9)), undefined, "a pure cosine under it is not kept")
})

// ── an unanswerable question answers nothing (docs/room.md §3) ───────────
// The server refuses the whole view when a filter is written in a language
// this build doesn't speak (`Filter::unreadable` → `resolve_membership`
// Errs → `count: null`, `members: null`). Locally the clause used to be
// judged **false** — a confident zero for `all_of`, and worse, a vacuously
// true `none_of` handing back the whole library. Now it settles the whole
// question, vacuous for its group (the honest superset the grid may show),
// with the box's own sentence in `why` — never a number.

const UNREADABLE = { type: "wormhole", value: "later" }
const unreadable_total = (out) => {
	assert.ok(out.settling.includes("wormhole"), `settling: ${out.settling}`)
	assert.equal(out.why.wormhole, UNREADABLE_LINE)
}

test("a filter this build can't read settles the question — never vacuously true", () => {
	const out = sweep(snap_of(), Q({ membership: M({ all_of: [UNREADABLE] }) }))
	unreadable_total(out)
	assert.equal(out.total, 5, "the grid stays the honest superset — a wait is not a failure")
})

test("the same unknown clause in none_of is unanswerable too, never the whole library", () => {
	const out = sweep(snap_of(), Q({ membership: M({ none_of: [UNREADABLE] }) }))
	unreadable_total(out)
	assert.equal(out.total, 5, "nothing is subtracted — but as a superset, not a confident answer")
})

test("an unknown window, clock, kind, detent or seed word is unreadable, one sentence each", () => {
	const cases = [
		["window", make_filter("date_range", { within: "99d" })],
		["clock", make_filter("date_range", { clock: "warped" })],
		["kind", { type: "kind", value: "hologram" }],
		["detent", { type: "label", value: { name: "dog", min: "guessed" } }],
		["seed", { type: "near", value: { seed: { type: "vibe", value: "dog" } } }],
	]
	for (const [what, f] of cases) {
		for (const g of ["all_of", "any_of", "none_of"]) {
			const out = sweep(snap_of(), Q({ membership: M({ [g]: [f] }) }))
			assert.ok(out.settling.length, `${what} in ${g} settles`)
			assert.equal(Object.values(out.why)[0], UNREADABLE_LINE, `${what} in ${g} says the box's own words`)
			assert.equal(out.total, 5, `${what} in ${g} answers nothing`)
		}
	}
})

test("a text filter with a refused set says the box's sentence, not a wait", () => {
	const filter = make_filter("text", "sunset")
	const snap = {
		...snap_of(),
		sets: new Map([[filter_key(filter), { refused: "429 slow down" }]]),
	}
	const out = sweep(snap, Q({ membership: M({ all_of: [filter] }) }))
	assert.deepEqual(out.settling, ["text"])
	assert.equal(out.why.text, "429 slow down", "a refusal is not 'still asking'")
	const waiting = sweep(snap_of(), Q({ membership: M({ all_of: [filter] }) }))
	assert.deepEqual(waiting.settling, ["text"])
	assert.equal(waiting.why.text, undefined, "an ask still out has no sentence")
})

// ── guards: a shape the wire never had never crashes a room ─────────────
// One normalization door decides what a filter, a membership and a fence
// payload is (`docs/room.md` §3) — a group that isn't a list is an empty
// group, a filter in a shape the wire never had is unreadable, and a
// fence that isn't an id set subtracts nothing.

test("the sweep survives a question in any shape", () => {
	const snap = snap_of({ places: PLACES })
	const shapes = [
		null,
		undefined,
		{},
		{ membership: { all_of: "dog", none_of: { type: "kind" }, any_of: 7 } },
		{ membership: { all_of: [{ type: "date_range", value: "dog" }, { type: "counted", value: {} }] } },
		{ membership: { folders: "dogs", folders_out: 7 } },
		{ membership: M({ all_of: ["dog", null, 7] }) },
	]
	for (const q of shapes) {
		const out = sweep(snap, q)
		assert.ok(Array.isArray(out.ids))
		assert.equal(out.total, out.ids.length)
	}
	// `{all_of: "dog"}` is an empty group, and `{all_of: ["dog"]}` a
	// clause nobody can read — both are answers, neither is a crash
	assert.equal(sweep(snap, { membership: { all_of: "dog" } }).total, 5)
	assert.equal(sweep(snap, { membership: M({ all_of: ["dog"] }) }).total, 5)
	assert.deepEqual(sweep(snap, { membership: M({ all_of: ["dog"] }) }).settling, ["unknown"])
	// a fence side that isn't a list of ids moves no record
	assert.equal(sweep(snap, Q(), 5).total, 5)
	assert.equal(sweep(snap, Q(), "gabab").total, 5, "a string is not an id set to iterate")
})

test("the sweep carries each read's own state, and why a dimension isn't answering", () => {
	const dry = {
		...snap_of(),
		sources: {
			facts: { state: "partial", why: "429 slow down" },
			places: { state: "failed", why: "502 bad gateway" },
			marks: { state: "failed", why: "503 no librarian" },
		},
	}
	const out = sweep(
		dry,
		Q({ membership: M({ all_of: [make_filter("label", "dog"), make_filter("shelf", "keep")] }) }),
	)
	assert.deepEqual(out.sources, { facts: "partial", places: "failed", marks: "failed" })
	assert.equal(out.why.facts, "429 slow down")
	assert.equal(out.why.label, "503 no librarian", "a marks-judged clause says the marks' own sentence")
	assert.equal(out.why.shelf, "503 no librarian")
	assert.equal(out.why.places, undefined, "nothing asked the tree, so nothing says 502")
	assert.equal(dry.sources.facts.state, "partial", "the sweep never writes a snap")
})

test("an empty snapshot answers an empty room, not a crash", () => {
	const empty = { facts: new Map(), marks: new Map(), colours: new Map(), places: null, sets: new Map() }
	const out = sweep(empty, Q())
	assert.deepEqual([out.ids, out.total, out.hist, out.strength], [[], 0, null, null])
	assert.equal(sweep(empty, Q({ q: "dog" })).total, 0, "a tail over nothing gates nothing")
	assert.deepEqual(offer(empty), { vocabulary: [], machines: [], people: [] })
})

test("the near filter is the set's word alone: settling first, the cosine after", () => {
	const near = { type: "near", value: { seed: { type: "word", value: "dog" } } }
	const early = sweep(snap_of(), Q({ membership: M({ all_of: [near] }) }))
	assert.equal(early.total, 5)
	assert.deepEqual(early.settling, ["near"])
	const key = filter_key(near)
	const landed = sweep(
		snap_of({ sets: [[key, new Map([["babab", 0.71], ["habab", 0.4]])]] }),
		Q({ membership: M({ all_of: [near] }), order: "closest" }),
	)
	// No detent floor cuts a cosine — the cut is the seed's own 0.10
	// (`near.rs:436`), so both are in, and closest reads the cosines as
	// the clause's scores.
	assert.deepEqual(landed.ids, ["babab", "habab"])
	assert.ok(Math.abs(landed.strength.get("habab") - 0.4) < 1e-9)
})

test("a near cut floors the cosines locally, inclusive at its own value", () => {
	const near = (threshold) => ({
		type: "near",
		value: {
			seed: { type: "word", value: "beach" },
			...(threshold == null ? {} : { threshold }),
		},
	})
	const key = filter_key(near())
	const set = new Map([["dabab", 0.4], ["fabab", 0.4], ["gabab", 0.3]])
	const ids = (threshold) =>
		sweep(
			snap_of({ sets: [[key, set]] }),
			Q({ membership: M({ all_of: [near(threshold)] }) }),
		).ids
	// dabab's name carries "beach" — a name-literal is a member whatever
	// its cosine (`near.rs:652`), so it survives every cut below. fabab
	// and gabab are pure cosines and the cut is inclusive at its value.
	assert.deepEqual(ids(0.4), ["fabab", "dabab"])
	assert.deepEqual(ids(0.41), ["dabab"], "the literal alone above 0.4")
	assert.deepEqual(ids(0.3), ["gabab", "fabab", "dabab"])
	assert.deepEqual(ids(0.31), ["fabab", "dabab"], "0.4 ≥ 0.31, 0.3 < 0.31")
})

test("the room's literal claim is wider than the name: a mark-word keeps a hit too", () => {
	// "dog" is in one name and on every record's marks, so the client's
	// literal set (name + mark-words, §2) keeps the weak mark hits even
	// under a cut they can't clear — the deliberate widening, in one test.
	const near = { type: "near", value: { seed: { type: "word", value: "dog" }, threshold: 0.9 } }
	const out = sweep(
		snap_of({ sets: [[filter_key(near), new Map([["habab", 0.2], ["gabab", 0.95]])]] }),
		Q({ membership: M({ all_of: [near] }) }),
	)
	assert.deepEqual(out.ids, ["gabab", "habab"], "habab's mark carries the word; gabab clears the cut")
})

// ── FEEL-3: the question-keyed memo ───────────────────────────────────────
// `sweep` is memoized per snap by `question_key` — the question's own parts.
// A memo that served a changed tail, a changed cut, a changed clock or a new
// snap page would be a *wrong answer*, not a slow path, so every row here is
// held against `sweep_cold`, the memo's own pure body, over questions chosen
// to differ in exactly one part.

const NEAR_SET = [
	filter_key(near_word("sunset")),
	new Map([
		["babab", 0.9],
		["dabab", 0.4],
	]),
]
const near_sunset = (threshold) =>
	threshold == null ? near_word("sunset") : with_near_cut(near_word("sunset"), threshold)

/** A bag of questions that between them read every part of the key: the
 * groups, the folders, the tail, the clock, the order and a near cut. */
const QUESTIONS = () => [
	Q(),
	Q({ q: "beach" }),
	Q({ q: "BEACH" }),
	Q({ clock: "created" }),
	Q({ clock: "mtime" }),
	Q({ order: "closest" }),
	Q({ membership: M({ all_of: [near_sunset()] }) }),
	Q({ membership: M({ all_of: [near_sunset(0.5)] }) }),
	Q({ membership: M({ all_of: [near_sunset(0.5)], any_of: [make_filter("kind", "video")] }) }),
	Q({ membership: M({ all_of: [make_filter("kind", "image")] }) }),
	Q({ membership: M({ folders: ["hosts/anna/Pictures"] }) }),
	Q({ membership: M({ none_of: [make_filter("label", "cat")] }) }),
	// the subtractive folder list, on its own and beside the additive one
	Q({ membership: M({ folders_out: ["hosts/anna/Downloads"] }) }),
	Q({ membership: M({ folders: ["hosts/anna/Pictures"], folders_out: ["hosts/anna/Downloads"] }) }),
	// a date payload, every way the sweep reads one: a rolling window,
	// the range's own bounds, and the clock it is asked against
	Q({ membership: M({ all_of: [make_filter("date_range", { within: "30d" })] }) }),
	Q({ membership: M({ all_of: [make_filter("date_range", { from: 1000, to: 3000 })] }) }),
	Q({ membership: M({ all_of: [make_filter("date_range", { from: 1000, to: 3000, clock: "created" })] }) }),
	Q({ membership: M({ all_of: [make_filter("date_range", { within: "7d", clock: "created" })] }) }),
	// a detent is part of the question (the cut is what the engine floors at)
	Q({ membership: M({ all_of: [make_filter("label", { name: "dog", min: "certain" })] }) }),
	Q({ membership: M({ all_of: [make_filter("label", { name: "dog", min: "maybe" })] }) }),
	// a filter type this build can't read — two of them are two questions
	Q({ membership: M({ all_of: [{ type: "hologram", value: { x: 1 } }] }) }),
	Q({ membership: M({ all_of: [{ type: "hologram", value: { x: 2 } }] }) }),
]

test("the memo answers exactly what a cold sweep answers, question for question", () => {
	const snap = snap_of({ places: PLACES, sets: [NEAR_SET] })
	for (const q of QUESTIONS())
		assert.deepEqual(sweep(snap, q), sweep_cold(snap, q), `cold and memo agree: ${question_key(q)}`)
	// and once warm, the same question is the same object — no re-walk
	for (const q of QUESTIONS()) assert.equal(sweep(snap, { ...q }), sweep(snap, q), question_key(q))
})

test("a changed tail, cut, clock, order or membership is never served the old answer", () => {
	const snap = snap_of({ places: PLACES, sets: [NEAR_SET] })
	const base = Q({ membership: M({ all_of: [near_sunset()] }) })
	const lead = sweep(snap, base)
	const variants = [
		{ ...base, q: "beach" },
		{ ...base, clock: "created" },
		{ ...base, order: "closest" },
		{ ...base, membership: M({ all_of: [near_sunset(0.5)] }) },
		{ ...base, membership: M({ all_of: [near_sunset()], none_of: [make_filter("kind", "image")] }) },
		{ ...base, membership: M({ all_of: [near_sunset()], folders: ["hosts/anna/Pictures"] }) },
	]
	for (const v of variants)
		assert.deepEqual(sweep(snap, v), sweep_cold(snap, v), `cold and memo agree: ${question_key(v)}`)
	// the moved parts really move the answer — the pairs are not the same
	// question wearing two keys
	assert.notDeepEqual(sweep(snap, variants[3]).ids, lead.ids, "a dragged cut is a new answer")
	assert.notDeepEqual(
		sweep(snap, variants[4]).ids,
		lead.ids,
		"a second condition is a new answer",
	)
	// and the first question's own entry is still the object it was
	assert.equal(sweep(snap, base), lead)
})

test("a fence reads the memoized sweep, never writes it: in does nothing, out subtracts", () => {
	const snap = snap_of()
	const out = sweep(snap, Q())
	const before = out.ids.slice()
	// `fence.in` is not an exemption — the union it used to do is gone, and
	// nothing the fence names is added to the answer.
	assert.deepEqual(apply_fence(out.ids, { in: ["gabab"] }), before)
	const out_fence = apply_fence(out.ids, { out: ["gabab"] })
	assert.deepEqual(out_fence, before.filter((id) => id !== "gabab"))
	assert.deepEqual(out.ids, before, "neither fence moved the memo's own answer")
	assert.deepEqual(sweep(snap, Q()).ids, before, "and the room's next read is the same held set")
})

test("the view's exclusion is one of the question's own parts", () => {
	const snap = snap_of()
	const q = Q()
	const held = sweep(snap, q, ["gabab"])
	// the memo's answer is a cold sweep's, exclusion and all
	assert.deepEqual(held, sweep_cold(snap, { ...q, exclude: ["gabab"] }))
	const full = sweep(snap, q)
	assert.deepEqual(held.ids, full.ids.filter((id) => id !== "gabab"))
	assert.equal(held.total, full.total - 1, "one pass, one held set")
	assert.equal(held.excluded, 1, "and the count of what was kept back")
	// a fence is a set: its order is not a new question
	assert.equal(sweep(snap, q, ["habab", "gabab"]), sweep(snap, q, ["gabab", "habab"]))
	assert.notEqual(sweep(snap, q, ["gabab"]), sweep(snap, q, ["habab"]))
	// the exclusion moves the spreads with the ids: one pass over the held set
	const with_places = snap_of({ places: PLACES })
	assert.deepEqual(
		sweep(with_places, q, ["dabab"]).spread,
		sweep_cold(with_places, { ...q, exclude: ["dabab"] }).spread,
	)
})

test("a new snap page is a new room: the old memo never answers for it", () => {
	const snap = snap_of()
	const q = Q()
	const before = sweep(snap, q)
	const grown = { ...snap, facts: new Map([...snap.facts, ["zabab", R("zabab", { created: 500 })]]) }
	const after = sweep(grown, q)
	assert.equal(after.ids[0], "zabab", "the new page is really in the room")
	assert.deepEqual(after, sweep_cold(grown, q))
	assert.notDeepEqual(after.ids, before.ids)
	assert.deepEqual(sweep(snap, q).ids, before.ids, "and the old snap still answers its own room")
})

test("a layout or a grouping the sweep never reads is not a new question", () => {
	const snap = snap_of({ places: PLACES })
	const out = sweep(snap, Q())
	for (const layout of [{ shape: "tree", name: "given" }, { shape: "by-person", name: "ana" }])
		assert.equal(sweep(snap, { ...Q(), layout }), out, "the sweep reads a question, not a shape")
	assert.equal(
		sweep(snap, { ...Q(), group: "ana" }),
		out,
		"a grouping word is the sections' business, not the sweep's",
	)
	assert.equal(sweep(snap, { ...Q(), layout: { shape: "tree" } }), out, "even a shape with no name")
})

test("the wall clock is part of the question only when a window rolls", () => {
	const snap = snap_of()
	// A question that rolls no window does not read the clock: the same
	// question in the next second, and the memo may not turn its working
	// set over once a second (`question_key`'s rule).
	const plain = Q()
	assert.equal(
		question_key({ ...plain, now: NOW }),
		question_key({ ...plain, now: NOW + 1 }),
		"a settled question is not a new question a second later",
	)
	const real = Date.now
	Date.now = () => 1_700_000_000_500
	try {
		const q = { ...Q(), now: undefined }
		const a = sweep(snap, q)
		Date.now = () => 1_700_000_001_500
		assert.equal(sweep(snap, { ...q }), a, "the next second is the same entry")
		assert.deepEqual(a, sweep_cold(snap, { ...q, now: 1_700_000_000 }), "read once, the cold way")
	} finally {
		Date.now = real
	}
	// A rolling window does read it — the bounds roll against `now` — so
	// the reading is in the key and a new second is a new question.
	const windowed = (now) =>
		Q({
			now,
			membership: M({ all_of: [make_filter("date_range", { within: "7d", clock: "created" })] }),
		})
	assert.notEqual(
		question_key(windowed(NOW)),
		question_key(windowed(NOW + 1)),
		"a rolling window is asked against a clock, so the clock is its own part",
	)
	// …and the reading reaches the answer: the window's own edge moves with
	// it (created 100–400 in the fixtures, so the two edges pick different
	// records), while the memo still answers what a cold sweep answers.
	const wide = sweep(snap, windowed(605_000))
	const narrow = sweep(snap, windowed(605_200))
	assert.deepEqual(wide, sweep_cold(snap, windowed(605_000)))
	assert.deepEqual(narrow, sweep_cold(snap, windowed(605_200)))
	assert.notDeepEqual(wide.ids, narrow.ids, "a second can move a rolling window's edge")
})

test("a filter this build can't read is a question of its own, raw payload and all", () => {
	const snap = snap_of()
	const unread = (value) => Q({ membership: M({ all_of: [{ type: "hologram", value }] }) })
	const one = unread({ x: 1 })
	const two = unread({ x: 2 })
	const read = filter_sig(one.membership.all_of[0])
	assert.match(read, /\{"type":"hologram","value":\{"x":1\}\}/, "the raw JSON is the signature")
	assert.notEqual(read, filter_sig(two.membership.all_of[0]), "two unknowns are two signatures")
	assert.notEqual(question_key(one), question_key(two))
	assert.notEqual(sweep(snap, one), sweep(snap, two), "and the memo never serves one for the other")
	// it settles, with the box's own sentence, in its own dimension
	const out = sweep(snap, one)
	assert.deepEqual(out, sweep_cold(snap, one))
	assert.ok(out.settling.includes("hologram"), "the unknown type is its own settling dimension")
	assert.equal(out.why.hologram, UNREADABLE_LINE)
})
test("the offer is one per snap, and it is the cold offer", () => {
	const snap = snap_of({ places: PLACES })
	assert.equal(offer(snap), offer(snap), "one snap, one offer")
	assert.deepEqual(offer(snap), offer_cold(snap))
	assert.deepEqual(offer(snap_of({ places: PLACES })), offer_cold(snap_of({ places: PLACES })))
})
