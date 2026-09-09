import { test } from "node:test"
import assert from "node:assert/strict"
import {
	empty_membership,
	is_blank_membership,
	add_filter,
	remove_filter,
	add_folder,
	remove_folder,
	add_folder_out,
	remove_folder_out,
	dimension_of,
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
	filter_name,
	filter_min,
	filter_key,
	same_filter,
	with_min,
	detent_word,
	toggle_filter,
	or_mode,
	widens,
	set_filter_min,
	set_date_filter,
	date_filter_of,
	clock_of,
	can_order_closest,
	chip_number,
	detent_row,
	undated_line,
	counts_gap,
	ids_painted,
	apply_fence,
	SHAPES,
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

// An absent bound is *left off*, never written as an explicit `null`:
// the server skips its own `None`s on the way out
// (`slepau/kurji/src/db/views.rs`'s `FilterWire`), so a client that wrote
// nulls could never compare a filter it sent against the one echoed back.
test("make_filter wraps a date range as {from, to, within, clock}, all optional", () => {
	assert.deepEqual(make_filter("date_range", { from: 100 }), {
		type: "date_range",
		value: { from: 100 },
	})
	assert.deepEqual(make_filter("date_range", {}), { type: "date_range", value: {} })
	assert.deepEqual(make_filter("date_range", { within: "30d", clock: "created" }), {
		type: "date_range",
		value: { within: "30d", clock: "created" },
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
// rendering path for a vocabulary row. The words are a person's, not a
// wire dump: about / with / from.
test("inventory_line renders the vocabulary door's own label/person/event rows", () => {
	assert.equal(inventory_line(make_filter("person", "rosa"), 3), "3 with rosa")
	assert.equal(inventory_line(make_filter("event", "lake trip"), 14), "14 from “lake trip”")
	assert.equal(inventory_line(make_filter("label", "invoices"), 61), "61 about “invoices”")
	// A tuned filter's `{name, min}` still reaches through to the word.
	assert.equal(
		inventory_line(make_filter("label", { name: "invoices", min: "certain" }), 2),
		"2 about “invoices”",
	)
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

// ── item 8: a filter is a score, and the wire only grows when tuned ───────

test("a scored filter's wire is the bare word until someone tunes it", () => {
	assert.deepEqual(make_filter("label", "dog"), { type: "label", value: "dog" })
	assert.deepEqual(make_filter("label", { name: "dog" }), { type: "label", value: "dog" })
	assert.deepEqual(
		make_filter("label", { name: "dog", min: "likely" }),
		{ type: "label", value: "dog" },
		"today's default is today's wire",
	)
	assert.deepEqual(make_filter("label", { name: "dog", min: "maybe" }), {
		type: "label",
		value: { name: "dog", min: "maybe" },
	})
})

// The break this port was asked to fix on its way in: `filter_label` used
// to render a tuned filter's `{name, min}` object straight into the
// string, so a chip read `Label "[object Object]"`.
test("filter_label reaches through a tuned filter's value for the word", () => {
	const tuned = with_min(make_filter("label", "dog"), "maybe")
	assert.equal(filter_label(tuned), 'Label "dog"')
	assert.equal(filter_name(tuned), "dog")
	assert.equal(filter_min(tuned), "maybe")
	assert.equal(detent_word(make_filter("label", "dog")), "likely", "absent is likely")
})

test("with_min at likely writes the bare word back out", () => {
	const tuned = with_min(make_filter("person", "rosa"), "certain")
	assert.deepEqual(tuned.value, { name: "rosa", min: "certain" })
	assert.deepEqual(with_min(tuned, "likely").value, "rosa")
})

test("a filter's key ignores its detent — tuning must not make it a new chip", () => {
	const bare = make_filter("label", "dog")
	assert.equal(filter_key(bare), "label:dog")
	assert.equal(filter_key(with_min(bare, "maybe")), "label:dog")
	assert.equal(same_filter(bare, with_min(bare, "certain")), true)
	assert.equal(same_filter(bare, make_filter("label", "cat")), false)
	assert.equal(same_filter(bare, make_filter("event", "dog")), false, "dimension counts")
})

test("a date range's key carries the window and the clock", () => {
	assert.equal(
		filter_key(make_filter("date_range", { within: "30d", clock: "created" })),
		"date_range:30d:::created",
	)
	assert.notEqual(
		filter_key(make_filter("date_range", { within: "30d", clock: "taken" })),
		filter_key(make_filter("date_range", { within: "30d", clock: "created" })),
	)
})

test("filter_label says the rolling window and the clock it means", () => {
	assert.equal(
		filter_label(make_filter("date_range", { within: "30d" })),
		"taken in the last 30 days",
	)
	assert.equal(
		filter_label(make_filter("date_range", { within: "365d", clock: "mtime" })),
		"changed in the last a year",
	)
	assert.equal(filter_label(make_filter("shelf", "tuck")), "Shelf: tuck")
	assert.equal(filter_label(make_filter("machine", "anna-laptop")), "On anna-laptop")
})

// ── the groups: a choice widens, a condition narrows ─────────────────────

test("the first chip of a dimension is a plain condition", () => {
	const m = toggle_filter(empty_membership(), make_filter("label", "dog"))
	assert.deepEqual(m.all_of, [{ type: "label", value: "dog" }])
	assert.deepEqual(m.any_of, [])
})

test("a second chip of the same dimension takes the pair into any_of — a choice", () => {
	let m = toggle_filter(empty_membership(), make_filter("label", "dog"))
	m = toggle_filter(m, make_filter("label", "cat"))
	assert.deepEqual(m.all_of, [], "the lone one moved with it")
	assert.deepEqual(m.any_of, [
		{ type: "label", value: "dog" },
		{ type: "label", value: "cat" },
	])
	assert.equal(or_mode(m, "label"), true)
	assert.equal(or_mode(m, "kind"), false)
})

// The grammar is three flat groups with one level of nesting, so `any_of`
// is a single OR across everything in it: two dimensions sharing it would
// say "dog or image" where the person meant "dog, and an image".
test("only one dimension can be a choice at a time; the next one ANDs", () => {
	let m = toggle_filter(empty_membership(), make_filter("label", "dog"))
	m = toggle_filter(m, make_filter("label", "cat"))
	m = toggle_filter(m, make_filter("kind", "image"))
	m = toggle_filter(m, make_filter("kind", "video"))
	assert.equal(or_mode(m, "label"), true, "the first one keeps the choice")
	assert.equal(or_mode(m, "kind"), false)
	assert.deepEqual(m.all_of, [
		{ type: "kind", value: "image" },
		{ type: "kind", value: "video" },
	])
})

// Item 9: several typed words are several *conditions*, so one can be
// loosened without retyping another — never a choice.
test("typed words never become a choice", () => {
	let m = toggle_filter(empty_membership(), make_filter("text", "receipts"))
	m = toggle_filter(m, make_filter("text", "iceland"))
	assert.deepEqual(m.any_of, [])
	assert.equal(m.all_of.length, 2)
	assert.equal(or_mode(m, "text"), false)
})

test("tapping a chip that's already in takes it back out", () => {
	const dog = make_filter("label", "dog")
	const m = toggle_filter(toggle_filter(empty_membership(), dog), dog)
	assert.equal(is_blank_membership(m), true)
})

// `add` is what tapping would *let in*, and an AND never lets anything
// in — so the `+` shows exactly where the tap lands in `any_of`.
test("widens is true exactly where the tap would land in any_of", () => {
	let m = empty_membership()
	assert.equal(widens(m, make_filter("label", "dog")), false, "nothing chosen yet")
	m = toggle_filter(m, make_filter("label", "dog"))
	assert.equal(widens(m, make_filter("label", "cat")), true)
	assert.equal(widens(m, make_filter("label", "dog")), false, "already chosen")
	assert.equal(widens(m, make_filter("kind", "image")), false, "another dimension")
	assert.equal(widens(m, make_filter("text", "hi")), false, "words are conditions")
	const dated = set_date_filter(m, { within: "7d" })
	assert.equal(
		widens(dated, make_filter("date_range", { within: "30d" })),
		false,
		"a second window replaces the first, so it never lets anything in",
	)
})

test("a detent lands in place — same group, same index", () => {
	let m = toggle_filter(empty_membership(), make_filter("kind", "image"))
	m = toggle_filter(m, make_filter("label", "dog"))
	m = set_filter_min(m, make_filter("label", "dog"), "maybe")
	assert.deepEqual(m.all_of, [
		{ type: "kind", value: "image" },
		{ type: "label", value: { name: "dog", min: "maybe" } },
	])
	assert.equal(
		set_filter_min(empty_membership(), make_filter("label", "dog"), "maybe").all_of.length,
		0,
		"a chip that isn't in the question isn't tuned into it",
	)
})

// ── the When strip's one edit ────────────────────────────────────────────

test("the date filter is replaced in place, never stacked", () => {
	let m = set_date_filter(empty_membership(), { within: "7d", clock: "taken" })
	m = set_date_filter(m, { within: "30d", clock: "created" })
	assert.equal(m.all_of.length, 1)
	assert.deepEqual(m.all_of[0].value, { within: "30d", clock: "created" })
	assert.equal(clock_of(m), "created")
	assert.equal(date_filter_of(m).index, 0)
	assert.equal(is_blank_membership(set_date_filter(m, undefined)), true)
})

test("clock_of is taken when nothing says otherwise — what it always meant", () => {
	assert.equal(clock_of(empty_membership()), "taken")
	assert.equal(clock_of(set_date_filter(empty_membership(), { within: "7d" })), "taken")
})

// ── item 9: closest is disabled, never silently equal to newest ──────────

test("closest is only on offer when there's something to be close to", () => {
	assert.equal(can_order_closest(empty_membership()), false)
	assert.equal(
		can_order_closest(toggle_filter(empty_membership(), make_filter("kind", "image"))),
		false,
		"a kind is a fact, not a direction",
	)
	assert.equal(
		can_order_closest(toggle_filter(empty_membership(), make_filter("label", "dog"))),
		true,
	)
	assert.equal(
		can_order_closest(toggle_filter(empty_membership(), make_filter("text", "iceland"))),
		true,
	)
})

// ── what a chip's number says ────────────────────────────────────────────

test("a chosen chip shows its own share; one that would widen shows the add, with a +", () => {
	assert.deepEqual(chip_number({ count: 212, add: 0 }, { chosen: true }), {
		n: 212,
		plus: false,
	})
	assert.deepEqual(chip_number({ count: 900, add: 250 }, { widens: true }), {
		n: 250,
		plus: true,
	})
	assert.deepEqual(chip_number({ count: 900, add: 0 }, {}), { n: 900, plus: false })
})

test("a count the box couldn't get is null, never a zero", () => {
	assert.deepEqual(chip_number({ count: null, add: null }, {}), { n: null, plus: false })
	assert.deepEqual(chip_number({ count: 5, add: null }, { widens: true }), {
		n: null,
		plus: true,
	})
})

test("the three detents are differenced into what each one adds", () => {
	assert.deepEqual(detent_row([100, 350, 400]), [
		{ name: "certain", n: 100, plus: false },
		{ name: "likely", n: 250, plus: true },
		{ name: "maybe", n: 50, plus: true },
	])
	assert.deepEqual(
		detent_row([null, null, null]).map((d) => d.n),
		[null, null, null],
		"couldn't ask stays couldn't ask",
	)
})

test("the undated line is item 2's cost, per clock, and silent at zero", () => {
	assert.equal(
		undated_line({ taken: 3922, created: 0, mtime: 12 }, "taken"),
		"3,922 with no taken date",
	)
	assert.equal(undated_line({ taken: 3922, created: 0, mtime: 12 }, "created"), "")
	assert.equal(undated_line(null, "taken"), "")
})

test("counts_gap says what couldn't be asked, and nothing when the rail is whole", () => {
	assert.equal(counts_gap({ complete: true }), "")
	assert.equal(
		counts_gap({ complete: false, reason: "The librarian didn't answer." }),
		"The librarian didn't answer.",
	)
	assert.match(counts_gap({ complete: false }), /librarian/)
})

// ── what a chip would paint (item 7) ─────────────────────────────────────

const dog = make_filter("label", "dog")

test("a chip's paint is the ids behind its own number", () => {
	const answer = {
		counts: [{ filter: dog, count: 2, add: 0 }],
		ids: { filter: dog, ids: ["losab_barub", "dabab_zajob"], add: [] },
	}
	assert.deepEqual([...ids_painted(answer, dog)], ["losab_barub", "dabab_zajob"])
})

// `null` is "couldn't ask", never "none": an empty set drawn as a paint
// reads as "none of these", which is a different claim and a false one.
test("a list the box couldn't get paints nothing at all", () => {
	assert.equal(ids_painted({ ids: { filter: dog, ids: null, add: null } }, dog), undefined)
	assert.equal(ids_painted({ counts: [] }, dog), undefined, "nobody asked")
	assert.equal(ids_painted(undefined, dog), undefined)
})

// The row is matched on the *question*, not on where it landed: a
// candidate that wasn't in the rail is priced anyway and its row joins
// the end, so `counts` can come back one longer than it went out.
test("a paint is matched by its filter, never by an index", () => {
	const other = make_filter("kind", "image")
	assert.equal(ids_painted({ ids: { filter: other, ids: ["a"] } }, dog), undefined)
	// the server writes absent fields out, so the echo is not byte-for-byte
	assert.ok(ids_painted({ ids: { filter: { type: "label", value: "dog" }, ids: [] } }, dog))
})

test("tree is on the layout picker, and it is the wire's own word", () => {
	assert.ok(SHAPES.some((s) => s.value === "tree"))
	assert.deepEqual(layout_wire("tree", ""), { shape: "tree", name: "given" })
	assert.equal(shape_of({ shape: "tree" }), "tree")
})

// ── the room's two additions: the counter chip, folders' subtractive twin ─

test("the counter chip speaks the counter's own words, and is its own dimension", () => {
	assert.equal(filter_label(make_filter("counted", true)), "On the counter")
	assert.equal(filter_label(make_filter("counted", false)), "Off the counter")
	assert.equal(dimension_of(make_filter("counted", true)), "counted")
})

test("a folder is subtracted once, and un-subtracted by path", () => {
	let m = add_folder_out(empty_membership(), "hosts/bob/cache")
	m = add_folder_out(m, "hosts/bob/cache")
	assert.deepEqual(m.folders_out, ["hosts/bob/cache"], "no duplicate")
	assert.deepEqual(m.folders, [], "the additive list is untouched")
	m = remove_folder_out(m, "hosts/bob/cache")
	assert.deepEqual(m.folders_out, [])
})

test("a membership that only subtracts a folder is not blank — it isn't everything", () => {
	const m = add_folder_out(empty_membership(), "hosts/bob/cache")
	assert.equal(is_blank_membership(m), false)
})

// ── the fence, applied locally (docs/room.md §1 — Room lays it on the sweep) ─

// Created seconds mirror engine.test.js's fixture: fabab 300 ·
// dabab/habab tied at 200 (id ascending breaks it) · babab 100.
const fence_snap = () => ({
	facts: new Map(
		[
			["babab", 100],
			["dabab", 200],
			["fabab", 300],
			["habab", 200],
		].map(([id, created]) => [id, { id, created }]),
	),
})

test("no fence, an empty fence, and no snap all leave the swept ids exactly as given", () => {
	assert.deepEqual(apply_fence(["a", "b"], undefined, fence_snap()), ["a", "b"])
	assert.deepEqual(apply_fence(["a", "b"], { in: [], out: [] }, fence_snap()), ["a", "b"])
	assert.deepEqual(apply_fence(["a", "b"], { in: ["babab"] }, null), ["a", "b"])
	assert.equal(apply_fence(undefined, { in: ["babab"] }, fence_snap()), undefined)
})

test("fence.out subtracts, and the rest keep the swept order untouched", () => {
	// No union happened, so even a non-newest (closest) order survives.
	assert.deepEqual(
		apply_fence(["babab", "fabab", "dabab"], { out: ["fabab"] }, fence_snap()),
		["babab", "dabab"],
	)
})

test("fence.in unions only what the snap owns, re-sorted by the newest key", () => {
	// babab (created 100) fences into a list holding fabab (300): the
	// union lands where its date says — created desc — not at the end;
	// an id the snap doesn't own is dropped, never a ghost cell.
	assert.deepEqual(
		apply_fence(["babab"], { in: ["fabab", "lost_lost"] }, fence_snap()),
		["fabab", "babab"],
	)
	// dabab and habab tie at 200 — id ascending breaks it, the engine's own tie.
	assert.deepEqual(apply_fence(["habab"], { in: ["dabab"] }, fence_snap()), [
		"dabab",
		"habab",
	])
})

test("an id already swept in is not doubled, and the order stands", () => {
	// The fence named a record the filters already matched: nothing to
	// add, so nothing re-sorts — a closest order keeps its rank.
	assert.deepEqual(
		apply_fence(["babab", "fabab"], { in: ["fabab"] }, fence_snap()),
		["babab", "fabab"],
	)
})

test("out beats in — subtraction is applied after the union", () => {
	assert.deepEqual(
		apply_fence(["fabab"], { in: ["babab"], out: ["babab"] }, fence_snap()),
		["fabab"],
	)
})
