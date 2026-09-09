import { test } from "node:test"
import assert from "node:assert/strict"
import {
	SLOTS,
	axis_ticks,
	clock_gaps,
	frac_at,
	has_span,
	matching,
	ns_of,
	pin,
	plan_rail,
	read_rail,
	sentence_of,
	slab_bar,
	t_at,
	tail_of,
	vocabulary_of,
} from "./rail.js"
import {
	MAX_CANDIDATES,
	empty_membership,
	filter_key,
	filter_label,
	make_filter,
	set_date_filter,
	toggle_filter,
} from "./views.js"

const vocab = [
	{ filter: { type: "label", value: "finances/receipts" }, count: 61 },
	{ filter: { type: "label", value: "camera" }, count: 2093 },
	{ filter: { type: "person", value: "rosa" }, count: 3 },
	{ filter: { type: "person", value: "mum" }, count: 40 },
	{ filter: { type: "event", value: "lake trip" }, count: 14 },
]

const strip_of = (plan, key) => plan.strips.find((s) => s.key === key)

// ── the offer ────────────────────────────────────────────────────────────

test("the vocabulary is ordered by the door's own count, and nothing live", () => {
	assert.deepEqual(
		vocabulary_of(vocab, "label").map((r) => r.name),
		["camera", "finances/receipts"],
	)
	assert.deepEqual(
		vocabulary_of(vocab, "person").map((r) => r.name),
		["mum", "rosa"],
	)
	assert.deepEqual(vocabulary_of(vocab, "shelf"), [], "a type the door never answers")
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

// ── the plan: one request for a whole rail ───────────────────────────────

test("every chip on the rail is priced, once, and knows where its answer lands", () => {
	const plan = plan_rail({ membership: empty_membership(), vocabulary: vocab })
	const chips = plan.strips.flatMap((s) => [...(s.terms ?? []), ...s.chips])
	assert.ok(chips.length > 20, "a rail, not a picker")
	for (const c of chips)
		assert.deepEqual(
			plan.candidates[c.at],
			c.filter,
			`${c.key} reads its own candidate back`,
		)
	assert.equal(
		new Set(chips.map((c) => c.at)).size,
		chips.length,
		"no two chips share a slot in the answer",
	)
})

test("the rail holds the eight kinds, the three shelves and the four windows", () => {
	const plan = plan_rail({ membership: empty_membership() })
	assert.equal(strip_of(plan, "kind").chips.length, 8, "item 4: the record knows eight")
	assert.equal(strip_of(plan, "shelf").chips.length, 3)
	assert.equal(strip_of(plan, "when").chips.length, 4)
	assert.deepEqual(
		strip_of(plan, "when").chips.map((c) => c.filter.value.within),
		["7d", "30d", "90d", "365d"],
		"item 1: real rolling windows, never a frozen range",
	)
})

test("the When chips carry the clock being asked about", () => {
	const plan = plan_rail({ membership: empty_membership(), clock: "created" })
	for (const c of strip_of(plan, "when").chips)
		assert.equal(c.filter.value.clock, "created")
})

test("a chosen scored chip is priced three times — once per detent", () => {
	const membership = toggle_filter(empty_membership(), make_filter("label", "dog"))
	const plan = plan_rail({ membership, vocabulary: vocab })
	const tuning = strip_of(plan, "places").tuning
	assert.equal(tuning.word, "dog")
	assert.deepEqual(
		tuning.at.map((at) => plan.candidates[at].value),
		[{ name: "dog", min: "certain" }, "dog", { name: "dog", min: "maybe" }],
		"likely is the bare word — today's wire, and today's behaviour",
	)
})

test("nothing scored in a dimension means no detent row to ask for", () => {
	const membership = toggle_filter(empty_membership(), make_filter("kind", "image"))
	const plan = plan_rail({ membership })
	assert.equal(strip_of(plan, "kind").tuning, undefined)
	assert.equal(strip_of(plan, "places").tuning, undefined)
})

test("the detent row follows the chip the person picked, not just the last one", () => {
	let membership = toggle_filter(empty_membership(), make_filter("label", "dog"))
	membership = toggle_filter(membership, make_filter("label", "cat"))
	const last = plan_rail({ membership, vocabulary: vocab })
	assert.equal(strip_of(last, "places").tuning.word, "cat")
	const picked = plan_rail({
		membership,
		vocabulary: vocab,
		tuned: { label: filter_key(make_filter("label", "dog")) },
	})
	assert.equal(strip_of(picked, "places").tuning.word, "dog")
})

test("a typed word rides the Words strip as a condition of its own", () => {
	const membership = toggle_filter(empty_membership(), make_filter("text", "iceland"))
	const plan = plan_rail({ membership, vocabulary: vocab })
	const words = strip_of(plan, "words")
	assert.deepEqual(
		words.terms.map((t) => t.label),
		["iceland"],
	)
	assert.equal(words.tuning.word, "iceland", "and carries its own detent")
})

test("the plan never sends the door more chips than it will price", () => {
	const many = Array.from({ length: 400 }, (_, i) => ({
		filter: { type: "label", value: `w${i}` },
		count: 400 - i,
	}))
	const plan = plan_rail({ membership: empty_membership(), vocabulary: many })
	assert.ok(plan.candidates.length <= MAX_CANDIDATES)
})

// ── the answer, folded back on ───────────────────────────────────────────

const answer = (plan, per) => ({
	total: 100,
	complete: true,
	counts: plan.candidates.map((filter, i) => ({ filter, ...per(filter, i) })),
})

test("the answer is read back by index, never by matching the echoed filter", () => {
	const plan = plan_rail({ membership: empty_membership(), vocabulary: vocab })
	const rail = read_rail(
		plan,
		// The server writes absent fields out of a filter on the way back,
		// so the echo is deliberately not what was sent.
		answer(plan, (_f, i) => ({ filter: {}, count: i, add: 0 })),
	)
	for (const s of rail.strips)
		for (const c of s.chips) assert.equal(c.n, c.at, `${c.key} read its own row`)
})

test("a chip beside a chosen one shows what it would add, with a +", () => {
	const membership = toggle_filter(empty_membership(), make_filter("kind", "image"))
	const plan = plan_rail({ membership })
	const rail = read_rail(plan, answer(plan, () => ({ count: 900, add: 250 })))
	const kinds = rail.strips.find((s) => s.key === "kind").chips
	const image = kinds.find((c) => c.label === "images")
	const video = kinds.find((c) => c.label === "videos")
	assert.deepEqual([image.chosen, image.n, image.plus], [true, 900, false])
	assert.deepEqual([video.chosen, video.n, video.plus], [false, 250, true])
})

test("a null count reads as couldn't-ask, and an unasked chip as nothing at all", () => {
	const plan = plan_rail({ membership: empty_membership() })
	const asked = read_rail(plan, answer(plan, () => ({ count: null, add: null })))
	const one = asked.strips.find((s) => s.key === "kind").chips[0]
	assert.deepEqual([one.n, one.asked], [null, true])
	const unasked = read_rail(plan, undefined)
	const none = unasked.strips.find((s) => s.key === "kind").chips[0]
	assert.deepEqual([none.n, none.asked], [null, false])
})

test("the detents come back cumulative and land as what each one adds", () => {
	const membership = toggle_filter(empty_membership(), make_filter("person", "mum"))
	const plan = plan_rail({ membership, vocabulary: vocab })
	const at = strip_of(plan, "people").tuning.at
	const rail = read_rail(plan, {
		complete: true,
		counts: plan.candidates.map((filter, i) => ({
			filter,
			count: i === at[0] ? 100 : i === at[1] ? 350 : i === at[2] ? 400 : 0,
			add: 0,
		})),
	})
	assert.deepEqual(
		rail.strips.find((s) => s.key === "people").tuning.detents,
		[
			{ name: "certain", n: 100, plus: false },
			{ name: "likely", n: 250, plus: true },
			{ name: "maybe", n: 50, plus: true },
		],
	)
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
		axis_ticks(decades).map((t) => t.year),
		[1972, 1977, 1982, 1987],
	)
})

test("each clock says what it costs, and says nothing rather than zero when unasked", () => {
	assert.deepEqual(
		clock_gaps({ taken: 3922, created: 0, mtime: 12 }).map((c) => [c.key, c.blank]),
		[
			["taken", 3922],
			["created", 0],
			["mtime", 12],
		],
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
})
