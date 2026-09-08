import { test } from "node:test"
import assert from "node:assert/strict"
import {
	empty_membership,
	is_blank_membership,
	add_filter,
	remove_filter,
	add_folder,
	remove_folder,
	make_filter,
	filter_label,
	layout_wire,
	shape_of,
	group_of,
	count_label,
	inventory_line,
	edge_line,
	refusal_sentence,
	fence_refusals,
	debounce_trailing,
	by_date_sections,
	flat_sections,
	sections_of,
	FRESH_NAME,
	is_fresh_untouched,
} from "./views.js"

// ── membership editing ────────────────────────────────────────────────────

test("a totally empty membership is blank — the timeline starter's own shape", () => {
	assert.equal(is_blank_membership(empty_membership()), true)
})

test("a membership naming only a folder is not blank", () => {
	const m = add_folder(empty_membership(), "hosts/laptop/research")
	assert.equal(is_blank_membership(m), false)
})

test("adding a filter to a group leaves the other groups untouched", () => {
	const m = add_filter(empty_membership(), "all_of", make_filter("kind", "image"))
	assert.deepEqual(m.all_of, [{ type: "kind", value: "image" }])
	assert.deepEqual(m.any_of, [])
	assert.deepEqual(m.none_of, [])
})

test("removing a filter takes only that index, in that group", () => {
	let m = empty_membership()
	m = add_filter(m, "none_of", make_filter("label", "spam"))
	m = add_filter(m, "none_of", make_filter("label", "junk"))
	m = remove_filter(m, "none_of", 0)
	assert.deepEqual(m.none_of, [{ type: "label", value: "junk" }])
})

test("a folder is added once, and removed by path", () => {
	let m = add_folder(empty_membership(), "quantum")
	m = add_folder(m, "quantum")
	assert.deepEqual(m.folders, ["quantum"], "no duplicate")
	m = remove_folder(m, "quantum")
	assert.deepEqual(m.folders, [])
})

test("add_filter never mutates the membership it was given", () => {
	const before = empty_membership()
	add_filter(before, "all_of", make_filter("kind", "image"))
	assert.deepEqual(before, empty_membership(), "the caller's object is untouched")
})

// ── the wire shapes the server's Filter/Layout enums expect ──────────────

test("make_filter wraps a date range as {from, to}, both optional", () => {
	assert.deepEqual(make_filter("date_range", { from: 100 }), {
		type: "date_range",
		value: { from: 100, to: null },
	})
	assert.deepEqual(make_filter("date_range", {}), {
		type: "date_range",
		value: { from: null, to: null },
	})
})

test("make_filter wraps everything else as a bare value", () => {
	assert.deepEqual(make_filter("person", "rosa"), { type: "person", value: "rosa" })
	assert.deepEqual(make_filter("arrival", "drop"), { type: "arrival", value: "drop" })
})

test("filter_label speaks the corpus's own vocabulary, never the wire's", () => {
	assert.equal(filter_label(make_filter("kind", "image")), "Kind: image")
	assert.equal(filter_label(make_filter("arrival", "drop")), "Added by hand")
	assert.equal(filter_label(make_filter("arrival", "ingest")), "Ingested")
	assert.equal(filter_label(make_filter("person", "rosa")), 'Person "rosa"')
	assert.equal(filter_label(make_filter("date_range", { from: null, to: null })), "Any date")
})

test("layout_wire's flat shapes are a bare kebab word; group-by carries the label", () => {
	assert.deepEqual(layout_wire("by-date"), { shape: "by-date", name: "given" })
	assert.deepEqual(layout_wire("group-by", "wedding"), {
		shape: { "group-by": "wedding" },
		name: "given",
	})
})

test("shape_of and group_of round-trip layout_wire's own output", () => {
	const l = layout_wire("group-by", "wedding")
	assert.equal(shape_of(l), "group-by")
	assert.equal(group_of(l), "wedding")
	assert.equal(shape_of(layout_wire("flat")), "flat")
	assert.equal(group_of(layout_wire("flat")), "")
})

// ── honesty: never a null rendered as a zero ──────────────────────────────

test("count_label never renders a null count as zero", () => {
	assert.equal(count_label(null), "Can't count this one yet — it needs the librarian, and it isn't answering.")
	assert.equal(count_label(0), "0 things")
	assert.equal(count_label(1), "1 thing")
	assert.equal(count_label(212), "212 things")
})

test("edge_line is the doc's own example, verbatim in shape", () => {
	assert.equal(edge_line({ in: 212, close: 9 }), "212 in, 9 more look close.")
	assert.equal(edge_line({ in: 212, close: 0 }), "212 in.")
	assert.equal(edge_line({ in: null }), "Can't tell what's close yet.")
	assert.equal(edge_line(null), "Can't tell what's close yet.")
})

test("inventory_line speaks the corpus's own words for kind and arrival", () => {
	assert.equal(inventory_line(make_filter("kind", "image"), 212), "212 images")
	assert.equal(inventory_line(make_filter("arrival", "drop"), 9), "9 added by hand")
})

// `GET /lanli/vocabulary`'s own rows (`docs/kurji.md`, "Where views are
// born": "3 people named, 14 events guessed, 61 things that look like
// invoices") are already `{filter, count}` — the exact shape
// `inventory_line` renders, so the builder's wire is additive: no new
// rendering path for a vocabulary row.
test("inventory_line renders the vocabulary door's own label/person/event rows", () => {
	assert.equal(inventory_line(make_filter("person", "rosa"), 3), '3 — Person "rosa"')
	assert.equal(inventory_line(make_filter("event", "lake trip"), 14), '14 — Event "lake trip"')
	assert.equal(inventory_line(make_filter("label", "invoices"), 61), '61 — Label "invoices"')
})

test("refusal_sentence keeps the sentence and drops only the wire's status code", () => {
	assert.equal(
		refusal_sentence("400 A date range filter can't be made true by a drop — try Added by hand instead."),
		"A date range filter can't be made true by a drop — try Added by hand instead.",
	)
	assert.equal(refusal_sentence("Couldn't reach /kurji/views/x/fence: offline"), "Couldn't reach /kurji/views/x/fence: offline")
})

test("fence_refusals reads the fence door's own 200-with-refusals shape", () => {
	assert.deepEqual(
		fence_refusals({
			view: {},
			added: ["a"],
			refused: [{ id: "b", why: "A date range filter can't be made true by an undated file." }],
			out: [],
		}),
		["A date range filter can't be made true by an undated file."],
	)
	assert.deepEqual(fence_refusals({ added: ["a"], refused: [] }), [])
	assert.deepEqual(fence_refusals(undefined), [])
})

// ── the debounce every stacking filter needs ──────────────────────────────

test("debounce_trailing fires the first call immediately", () => {
	let calls = 0
	const d = debounce_trailing(() => calls++, 20)
	d()
	assert.equal(calls, 1)
})

test("debounce_trailing folds a burst into one trailing call", async () => {
	const seen = []
	const d = debounce_trailing((v) => seen.push(v), 20)
	d(1)
	d(2)
	d(3)
	assert.deepEqual(seen, [1], "the burst hasn't settled yet")
	await new Promise((r) => setTimeout(r, 40))
	assert.deepEqual(seen, [1, 3], "only the last of the burst, not every keystroke")
})

test("debounce_trailing.cancel drops a pending trailing call", async () => {
	const seen = []
	const d = debounce_trailing((v) => seen.push(v), 20)
	d(1)
	d(2)
	d.cancel()
	await new Promise((r) => setTimeout(r, 40))
	assert.deepEqual(seen, [1], "the cancelled trailing call never fires")
})

// ── the built view's grouping ──────────────────────────────────────────────

test("flat_sections is just the members, keyed by id", () => {
	assert.deepEqual(flat_sections([{ id: "a" }, { id: "b" }]), [
		{ key: "a", media: { id: "a" } },
		{ key: "b", media: { id: "b" } },
	])
})

test("by_date_sections groups dated members under month headers and tails the undated", () => {
	const jan = { id: "a", taken: { ts: Date.UTC(2024, 0, 15) / 1000 } }
	const feb = { id: "b", taken: { ts: Date.UTC(2024, 1, 2) / 1000 } }
	const none = { id: "c" }
	const out = by_date_sections([jan, feb, none])
	const months = out.filter((o) => o.month).map((o) => o.month)
	assert.equal(months.length, 3, "a header per distinct month plus the undated tail")
	assert.equal(months.at(-1), "Undated")
	assert.deepEqual(
		out.filter((o) => o.media).map((o) => o.media.id),
		["a", "b", "c"],
	)
})

// ── the abandoned-draft courtesy ──────────────────────────────────────────

test("a freshly-minted, never-touched view is fresh-untouched", () => {
	assert.equal(
		is_fresh_untouched({ name: FRESH_NAME, membership: empty_membership(), layout: layout_wire("flat") }),
		true,
	)
})

test("renaming, filtering or reshaping a fresh view un-marks it", () => {
	assert.equal(
		is_fresh_untouched({ name: "wedding", membership: empty_membership(), layout: layout_wire("flat") }),
		false,
		"renamed",
	)
	assert.equal(
		is_fresh_untouched({
			name: FRESH_NAME,
			membership: add_filter(empty_membership(), "all_of", make_filter("kind", "image")),
			layout: layout_wire("flat"),
		}),
		false,
		"a filter added",
	)
	assert.equal(
		is_fresh_untouched({ name: FRESH_NAME, membership: empty_membership(), layout: layout_wire("by-date") }),
		false,
		"reshaped",
	)
})

test("sections_of routes by-date to sectioning and everything else to flat", () => {
	const jan = { id: "a", taken: { ts: Date.UTC(2024, 0, 15) / 1000 } }
	assert.equal(sections_of(layout_wire("flat"), [jan]).length, 1, "no header")
	assert.equal(sections_of(layout_wire("by-date"), [jan]).length, 2, "one header, one cell")
})
