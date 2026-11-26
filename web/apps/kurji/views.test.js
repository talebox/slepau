import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { strip_comments } from "../../lint_islands.js"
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
	load_state,
	refusal_line,
	load_line,
	fence_refusals,
	debounce_trailing,
	by_date_sections,
	by_kind_sections,
	by_label_sections,
	by_person_sections,
	flat_sections,
	kind_word,
	layout_notice,
	sections_of,
	KIND_FACETS,
	ARRIVALS,
	WINDOWS,
	NEAR_SEEDS,
	FILTER_KIND,
	FILTER_KINDS,
	filter_sig,
	filter_unreadable,
	filters_of,
	folder_list,
	read_folder_list,
	fence_ids,
	normalize_filter,
	normalize_membership,
	read_filter,
	UNREADABLE_LINE,
	UNGROUPED,
	FRESH_NAME,
	is_fresh_untouched,
	filter_name,
	filter_min,
	filter_key,
	is_word_filter,
	word_of,
	near_word,
	near_cut,
	with_near_cut,
	NEAR_CUT,
	swap_filter,
	same_filter,
	with_min,
	detent_word,
	toggle_filter,
	or_mode,
	composition_word,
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
	apply_fence,
	fence_body,
	FENCE_VERBS,
	SHAPES,
	is_home,
	home_of,
	needs_home,
	pin_home,
} from "./views.js"
import { sweep } from "./engine.js"
import { count_line, head_of } from "./rail.js"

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

// docs/kurji.md's forward-compat rule, on this side of the wire: a key a
// newer box put inside a filter *this* build can read is theirs, and an
// edit here must hand it on. `set_date_filter` is the edit that rebuilds a
// date range — the point where a When-strip change would have flattened it.
test("an unknown key inside a known filter survives an edit", () => {
	const newer = { type: "date_range", value: { fuzz: 3, within: "45d", clock: "sundial" } }
	assert.deepEqual(
		make_filter("date_range", newer.value),
		newer,
		"an extra key a newer box wrote rides through untouched",
	)
	assert.deepEqual(
		make_filter("date_range", { from: null, fuzz: 3, to: undefined }),
		{ type: "date_range", value: { fuzz: 3 } },
		"…and an absent bound is still left off, never written as a null",
	)
	const edited = set_date_filter(add_filter(empty_membership(), "all_of", newer), {
		...newer.value,
		to: 200,
	}).all_of[0]
	assert.equal(edited.value.fuzz, 3, "the When strip's edit doesn't cost the newer key")
	assert.deepEqual(edited.value, { fuzz: 3, within: "45d", clock: "sundial", to: 200 })
	// The window chips hand a *fresh* `{within, clock}` rather than a spread
	// (`Rail.svelte`'s `set_window`), so the four owned words replace and
	// everything else rides: the newer key doesn't depend on which edit did it.
	const chip = set_date_filter(add_filter(empty_membership(), "all_of", newer), {
		within: "90d",
		clock: "taken",
	}).all_of[0]
	assert.deepEqual(chip.value, { fuzz: 3, within: "90d", clock: "taken" })
})

test("make_filter wraps everything else as a bare value", () => {
	assert.deepEqual(make_filter("person", "rosa"), { type: "person", value: "rosa" })
	assert.deepEqual(make_filter("arrival", "drop"), { type: "arrival", value: "drop" })
})

// ── the word strip's two filters: the librarian's words, and the bar ─────

test("near_word mints a bare word seed; the cut rides threshold and only when dragged", () => {
	const bare = near_word("guitar")
	assert.deepEqual(bare, { type: "near", value: { seed: { type: "word", value: "guitar" } } })
	assert.equal(near_cut(bare), NEAR_CUT.word, "no threshold names the seed's own cut: 0.10")
	const dragged = with_near_cut(bare, 0.35)
	assert.deepEqual(dragged.value, { seed: { type: "word", value: "guitar" }, threshold: 0.35 })
	assert.equal(near_cut(dragged), 0.35)
	// A drag back onto the seed's own default writes the bare clause back,
	// `with_min`'s habit: a filter at today's default is the wire it was.
	assert.deepEqual(with_near_cut(dragged, 0.1), bare)
	assert.equal(with_near_cut(dragged, 0.1).value.threshold, undefined)
	assert.deepEqual(with_near_cut(bare, 0.5).value.threshold, 0.5, "0.10 is the default, 0.5 is not")
})

test("the cut by seed kind is lanli's own: a word 0.10, an item or place 0.55", () => {
	assert.deepEqual(NEAR_CUT, { word: 0.1, item: 0.55, place: 0.55 })
	const item = make_filter("near", { seed: { type: "item", value: "babab_dabab" } })
	assert.equal(near_cut(item), 0.55, "a recipe against a recipe is a different question")
	assert.equal(near_cut(make_filter("near", { seed: { type: "place", value: "hosts/anna" } })), 0.55)
	assert.equal(near_cut(make_filter("text", "guitar")), undefined, "a detent filter has no cosine cut")
})

test("a word filter is either side of the same word; word_of reads both", () => {
	const said = make_filter("text", "guitar")
	const bar = near_word("guitar")
	assert.equal(is_word_filter(said), true)
	assert.equal(is_word_filter(bar), true)
	assert.equal(word_of(said), "guitar")
	assert.equal(word_of(bar), "guitar")
	assert.equal(is_word_filter(make_filter("near", { seed: { type: "item", value: "babab" } })), false)
	assert.equal(word_of(make_filter("label", "dog")), "")
	assert.equal(filter_key(said) !== filter_key(bar), true, "the two sides are two conditions")
})

test("swap_filter changes the filter at an address, not the membership around it", () => {
	let m = add_filter(empty_membership(), "all_of", make_filter("kind", "image"))
	m = add_filter(m, "all_of", make_filter("text", "guitar"))
	const at = { group: "all_of", index: 1 }
	const swapped = swap_filter(m, at, near_word("guitar"))
	assert.deepEqual(swapped.all_of[0], make_filter("kind", "image"))
	assert.equal(swapped.all_of[1].type, "near")
	assert.equal(m.all_of[1].type, "text", "the membership it was given is untouched")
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

// `GET /kurji/views/{id}/edge` grew a `reason` beside its nulls: "we
// couldn't ask" and "nothing is close" read identically without it, and
// an asker who can't tell them apart can't act on either.
test("an edge that couldn't be worked out says why, when the door said why", () => {
	assert.equal(
		edge_line({ in: null, close: null, near: [], reason: "lanli couldn't be asked." }),
		"Can't tell what's close yet — lanli couldn't be asked.",
	)
	assert.equal(
		edge_line({ in: null, reason: "lanli said no: 503 Service Unavailable" }),
		"Can't tell what's close yet — lanli said no: 503 Service Unavailable.",
		"one sentence, one full stop",
	)
	assert.equal(
		edge_line({ in: null }),
		"Can't tell what's close yet.",
		"an older box sends no reason, and gets no invented one",
	)
	assert.equal(
		edge_line({ in: 212, close: 9, reason: "ignored" }),
		"212 in, 9 more look close.",
		"and a real answer is never explained away",
	)
})

test("inventory_line speaks the corpus's own words for kind and arrival", () => {
	assert.equal(inventory_line(make_filter("kind", "image"), 212), "212 images")
	assert.equal(inventory_line(make_filter("arrival", "drop"), 9), "9 added by hand")
})

// `GET /kurji/vocabulary`'s own rows (`docs/kurji.md`, "Where views are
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

// A door body is not always a sentence: nginx's 502 is a whole page, and a
// page pasted into a notification is noise, not honesty (K1's must-not-break).
test("a door's own page never reaches a person", () => {
	assert.equal(
		refusal_sentence("502 <html>\r\n<head><title>502 Bad Gateway</title></head></html>"),
		"",
	)
	assert.equal(refusal_sentence('500 {"error":"spine write failed"}'), "")
	assert.equal(refusal_sentence("404 Not Found"), "Not Found", "a status text is a sentence and rides")
})

// K1's pure half: a failed read is not a deletion. `fetchE` attaches the
// answer's status to the rejection; an older or hand-made one spells it as
// the leading code, and both must read the same.
test("load_state: only the door's own 404 is gone, everything else is a refusal", () => {
	const refused = (status, body) => Object.assign(new String(`${status} ${body}`), { status })
	assert.equal(load_state(refused(404, "not found")), "gone")
	assert.equal(load_state("404 not found"), "gone", "a rejection without the attached status reads the same")
	assert.equal(load_state(refused(429, "Too Many Requests! Wait for 2s")), "refused")
	assert.equal(load_state(refused(500, "spine unavailable")), "refused")
	assert.equal(load_state("Couldn't reach /kurji/views/x: offline"), "refused", "no answer is not a deletion either")
	assert.equal(load_state(undefined), "refused")
})

test("refusal_line always says the act, and the door's words only when it gave words", () => {
	const refused = (status, body) => Object.assign(new String(`${status} ${body}`), { status })
	assert.equal(
		refusal_line("Couldn't delete this view", refused(429, "Too Many Requests! Wait for 2s")),
		"Couldn't delete this view. Too Many Requests! Wait for 2s",
	)
	assert.equal(
		refusal_line("Couldn't delete this view", "502 <html><body>bad gateway</body></html>"),
		"Couldn't delete this view",
		"no empty notification, and no page where a sentence should be",
	)
	assert.equal(
		load_line("this view", refused(503, "Service Unavailable")),
		"Couldn't load this view — it's still there. Service Unavailable",
	)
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

// The snapshot's own marks shape (`snapshot.js`'s `fold_marks`): words
// keyed `"<kind>:<word>"`, each holding `Map<id, {s, told}>`.
const marks_of = (rows) =>
	new Map(
		rows.map(([kind, word, scores]) => [
			`${kind}:${word}`,
			{ kind, word, marks: new Map(scores.map(([id, s]) => [id, { s, told: false }])) },
		]),
	)
const headers = (items) => items.filter((i) => i.month).map((i) => i.month)
const keys = (items) => items.filter((i) => i.month).map((i) => i.key)
const under = (items, month) => {
	const at = items.findIndex((i) => i.month === month)
	if (at < 0) return []
	const out = []
	for (const item of items.slice(at + 1)) {
		if (item.month) break
		out.push(item.media.id)
	}
	return out
}

test("by_kind_sections speaks the eight kind words the record carries", () => {
	const one = KIND_FACETS.map((kind, i) => ({ id: `k${i}`, kind }))
	const out = by_kind_sections(one)
	assert.deepEqual(
		keys(out),
		KIND_FACETS.map((k) => `k:${k}`),
		"a section per facet, in the facet's own order",
	)
	assert.deepEqual(
		headers(out),
		KIND_FACETS.map((k) => {
			const w = kind_word(k)
			return w.charAt(0).toUpperCase() + w.slice(1)
		}),
		"headers wear the plural word, capitalized",
	)
	assert.deepEqual(
		out.filter((i) => i.media).map((i) => i.media.id),
		one.map((m) => m.id),
		"every member kept, none doubled",
	)
})

test("a record with no kind is other, and a newer box's word sections after the eight", () => {
	const out = by_kind_sections([
		{ id: "a", kind: "hologram" },
		{ id: "b" },
		{ id: "c", kind: "image" },
	])
	assert.deepEqual(keys(out), ["k:image", "k:other", "k:hologram"], "the eight first")
	assert.deepEqual(under(out, "Other files"), ["b"], "no kind means other")
	assert.deepEqual(under(out, "Hologram"), ["a"], "and an unknown word keeps its own name")
})

test("by_person_sections cuts one section per person named, in one alphabetical order", () => {
	const marks = marks_of([
		["person", "rosa", [["b", 0.9]]],
		["person", "ana", [["a", 0.8]]],
	])
	const out = by_person_sections([{ id: "a" }, { id: "b" }, { id: "c" }], marks)
	assert.deepEqual(keys(out), ["p:ana", "p:rosa", "ungrouped"])
	assert.deepEqual(headers(out), ["ana", "rosa", "No one named"])
	assert.deepEqual(under(out, "ana"), ["a"])
	assert.deepEqual(under(out, "rosa"), ["b"])
	assert.deepEqual(under(out, "No one named"), ["c"], "nobody named keeps the tail")
})

test("a person the librarian is only wondering about doesn't get the record", () => {
	const marks = marks_of([["person", "ana", [["a", 0.4]]]])
	const out = by_person_sections([{ id: "a" }], marks)
	assert.deepEqual(headers(out), ["No one named"], "under the view's own floor is not a claim")
	assert.deepEqual(under(out, "No one named"), ["a"])
})

test("with no librarian answer at all, by-person is one honest ungrouped bucket", () => {
	const out = by_person_sections([{ id: "a" }, { id: "b" }])
	assert.deepEqual(keys(out), [UNGROUPED], "the mount's own bucket name")
	assert.deepEqual(headers(out), ["Ungrouped"])
	assert.deepEqual(under(out, "Ungrouped"), ["a", "b"], "nothing dropped, nothing misgrouped")
	assert.equal(
		layout_notice(layout_wire("by-person"), undefined),
		"No one's been named yet, so it's all one pile.",
		"and it says so out loud",
	)
})

test("by_label_sections splits has from hasn't at the view's own floor", () => {
	const marks = marks_of([["label", "beach", [["a", 0.9], ["b", 0.3]]]])
	const out = by_label_sections([{ id: "a" }, { id: "b" }, { id: "c" }], marks, "beach")
	assert.deepEqual(keys(out), ["g:beach", UNGROUPED])
	assert.deepEqual(headers(out), ["“beach”", "Not “beach”"])
	assert.deepEqual(under(out, "“beach”"), ["a"])
	assert.deepEqual(under(out, "Not “beach”"), ["b", "c"], "a guess under the floor is a hasn't")
	const backed = layout_wire("group-by", "beach")
	assert.equal(layout_notice(backed, marks), "", "a real grouping owes no notice")
})

test("a label the librarian never answered for leaves the view ungrouped, and says so", () => {
	const out = by_label_sections([{ id: "a" }], new Map(), "beach")
	assert.deepEqual(keys(out), [UNGROUPED], "never a “Not beach” it can't stand behind")
	assert.deepEqual(headers(out), ["Ungrouped"])
	assert.equal(
		layout_notice(layout_wire("group-by", "beach"), new Map()),
		"Nothing's labelled “beach” yet, so it's all one pile.",
	)
	assert.equal(
		layout_notice(layout_wire("group-by", "")),
		"Pick a label to group by.",
		"and a shape with no label asks for one",
	)
})

// ── the honesty rule, in the layout picker ────────────────────────────────

test("a layout this build has never heard of renders flat, and says so out loud", () => {
	const medias = [{ id: "a", kind: "image" }, { id: "b" }]
	assert.deepEqual(
		sections_of({ shape: "spiral", name: "given" }, medias),
		flat_sections(medias),
		"unknown degrades to flat, never to nothing",
	)
	assert.equal(
		layout_notice({ shape: "spiral", name: "given" }),
		"This box doesn't know that layout yet — here it's a plain list.",
	)
})

// The grid and the mount both draw `tree` now (item 5's mount half,
// `dacru/src/kurji.rs`); the *list* surface still can't, which is what
// `layout_notice` is for. The picker's note says where it shows up — and
// no claim may promise a rendering that doesn't happen: a tooltip
// promising a folder no renderer draws is the same lie as a layout that
// silently does nothing.
test("tree falls through to flat in the list, and points at the renderers that own it", () => {
	const medias = [{ id: "a" }]
	assert.deepEqual(sections_of(layout_wire("tree", ""), medias), flat_sections(medias))
	const notice = layout_notice(layout_wire("tree", ""))
	assert.match(notice, /grid/, "the list's notice says where it shows up")
	assert.ok(!/mount|folder|drive/i.test(notice), `the list still shows a list: ${notice}`)
	// The picker's note is the one place that may promise both surfaces —
	// and it says both, because both really draw it now
	const note = SHAPES.find((s) => s.value === "tree").note
	assert.match(note, /grid/, "the picker says where it shows up before anyone picks it")
	assert.match(note, /mount/, "and the mount draws it too, now")
})

test("a sectioning that is the real thing owes no notice", () => {
	const marks = marks_of([["person", "ana", [["a", 0.9]]]])
	for (const shape of ["flat", "by-date", "by-kind"])
		assert.equal(layout_notice(layout_wire(shape, "")), "", shape)
	assert.equal(layout_notice(layout_wire("by-person"), marks), "")
})

test("every shape on offer is one some surface really draws", () => {
	for (const s of SHAPES) {
		assert.ok(s.note, `${s.value} says what it does`)
		const drawn =
			s.value === "tree" || sections_of(layout_wire(s.value, "x"), [{ id: "a" }]).length > 0
		assert.ok(drawn, `${s.value} has a renderer`)
	}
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

test("sections_of routes every grouping shape, and only flat comes back bare", () => {
	const jan = { id: "a", kind: "image", taken: { ts: Date.UTC(2024, 0, 15) / 1000 } }
	const marks = marks_of([
		["person", "ana", [["a", 0.9]]],
		["label", "beach", [["a", 0.9]]],
	])
	assert.equal(sections_of(layout_wire("flat"), [jan]).length, 1, "no header")
	assert.equal(sections_of(layout_wire("by-date"), [jan]).length, 2, "one header, one cell")
	assert.equal(sections_of(layout_wire("by-kind"), [jan]).length, 2, "kind sections too")
	assert.equal(
		sections_of(layout_wire("by-person"), [jan], marks)[0].month,
		"ana",
		"and by-person, off the librarian's own answer",
	)
	assert.equal(
		sections_of(layout_wire("group-by", "beach"), [jan], marks)[0].month,
		"“beach”",
		"and group-by, at the label it was given",
	)
})

// ── the room's own wiring ─────────────────────────────────────────────────
// `node --test` can't mount a Svelte component (no parcel, no DOM), so the
// screen's half of the parity is pinned two ways: the call shape it makes,
// exercised here for real, and the source itself — because the bug being
// nailed shut was a *second* grouping living inline in `Room.svelte`,
// claiming things this module refuses to claim.

// Comments blanked (the island lint's own `strip_comments`), so a note
// *about* the old claim doesn't read as the claim.
const room_src = strip_comments(
	readFileSync(new URL("./Room.svelte", import.meta.url), "utf8"),
)

// The stale builder offer table (8 of the 12 kinds, `batch` without a strip,
// consumed by nothing) is deleted: `FILTER_KINDS` is the one table every key
// and cache rides (`views.test.js`'s table tests), and a second list beside
// it is how a kind gets offered that nothing can key.
const views_js_src = readFileSync(new URL("./views.js", import.meta.url), "utf8")

test("the stale FILTER_TYPES offer table stays deleted", () => {
	assert.ok(!/FILTER_TYPES/.test(views_js_src), "nothing consumes it — FILTER_KINDS is the table")
	assert.match(views_js_src, /export const FILTER_KINDS = \[/, "and the real table stands")
})
const rail_src = readFileSync(new URL("./Rail.svelte", import.meta.url), "utf8")

test("the room groups through this module, and keeps no second copy of its own", () => {
	assert.match(room_src, /sections_of\(/, "the grouped shapes come from here")
	assert.ok(
		!/Not\s*“/.test(room_src),
		"and nothing on the screen writes its own “Not x” — that claim is by_label_sections', and only when the librarian answered",
	)
	for (const gone of ["person_groups", "kind_groups", "label_groups"])
		assert.ok(!room_src.includes(gone), `${gone} was the inline copy — it's gone`)
	assert.match(room_src, /layout_notice\(/, "and a degraded layout says so on screen")
})

// The browse flow's window counts **items**, and the flow's items include the
// section headers `date_items`/`grouped_sections` write into the list (each on
// its own line). `Room.svelte` used to cut that index into `ordered_ids` —
// media only — so the window's count and the slice's list were two
// vocabularies in one number: every header dropped above the window made the
// slice start that many tiles too late (tiles never mounted, never missed),
// and a list rebuilt *from a slice* grows a fresh month+day at the seam,
// because `date_items` reads the item before it. A by-date view rearranged
// itself under the hand — pictures gone, rows re-justified, the scroll jumping
// (the owner's report, 2026-10-04). `lens.test.js` pins the unit; this pins the
// caller that has to honour it.
test("the flow's window is cut into the list it counted, not into the media under it", () => {
	assert.match(
		room_src,
		/make_items\(ordered_ids\.slice\(0, shown_count\)/,
		"the items are built from the head of the question, headers and all",
	)
	assert.match(
		room_src,
		/browse_items = items_all\.slice\(flow_win\.lo\)/,
		"and the window slices those items — the list `recycle_flow` measured",
	)
	assert.ok(
		!/ordered_ids\.slice\(flow_win\.lo/.test(room_src),
		"an item count must never be cut into the media list",
	)
})

test("the shape picker wears its note, so a layout says where it draws", () => {
	assert.match(
		rail_src,
		/<option[^>]*title=\{s\.note\}/,
		"every SHAPES note reaches a person, the ORDERS idiom",
	)
})

// K3 of the audit: "the search box outlives the question it was asking" —
// a component-local box in `Room.svelte` seeded once and never rebased on a
// tab switch. The room's own toolbar search was **deleted** with the bar's
// subtraction (the bar is only its tabs now), and the one box left is the
// rail's Words tail — which reads and writes `question$` itself, so a tab
// switch replaces the question and the box empties with it. Pinned here
// because no pure seam owns a component's own `let`: `node --test` cannot
// mount the room, so the source is the surface (`views.test.js`'s idiom).
test("the room keeps no search box of its own; the one box is the rail's, on the question", () => {
	assert.ok(
		!/let\s+search\b/.test(room_src),
		"no component-local search state survives in the room — that box was K3's stale text",
	)
	assert.ok(
		!/bind:value=\{\s*search/.test(room_src + rail_src),
		"a box bound to a local would outlive the question the same way",
	)
	assert.match(
		rail_src,
		/value=\{q\}/,
		"the tail's box reads the question's own q, so a tab switch empties it",
	)
	assert.match(
		rail_src,
		/const type_q = \(v\) => on_change\(\{ \.\.\.question, q: v \}\)/,
		"and every keystroke writes the question back — one owner",
	)
})

// K4 of the audit: the shelf's strip rendered `media={{ id: mid }}` with no
// grid, so `as_of` fell through to "image" whatever the member was and a
// record with no picture asked the conversion door for a poster it can
// never be served (400, every visit). The pure decision is `lens.js`'s
// (`lens.test.js`); this is the call shape that has to keep using it.
const views_src = strip_comments(
	readFileSync(new URL("./Views.svelte", import.meta.url), "utf8"),
)

test("the shelf's strip asks for the member's own tile, never a bare {id}", () => {
	assert.match(
		views_src,
		/<Media \{\.\.\.strip_tile\(fact\)\} \/>/,
		"one ask for every cell: the fact row, the pre-warmed poster key, grid",
	)
	assert.ok(
		!/media=\{\{\s*id:/.test(views_src),
		"a bare {id} is the bug — it asks the image door for everything",
	)
})

// The grid grew its own `Flat | Tree` seg (`Field.svelte`'s `picked`): the
// same setting as the rail's picker, a different meaning (a peek nothing
// wrote back, silently reset whenever the question's layout changed), in
// the one place the room can't afford two answers. One setting, one
// control — and it is the rail's, because a shape is a question edit and
// every question edit goes through the rail (`docs/room.md` §1).
const field_src = strip_comments(
	readFileSync(new URL("./Field.svelte", import.meta.url), "utf8"),
)

test("the grid draws the question's shape and never edits it", () => {
	assert.ok(!/\bpicked\b/.test(field_src), "no local layout override survives in the field")
	assert.match(
		field_src,
		/question\?\.layout === "tree"/,
		"and the branch it draws is the question's own word",
	)
})

test("every fence call in the room reads back what was refused", () => {
	const calls = (re) => (room_src.match(re) ?? []).length
	assert.ok(calls(/fence_view\b/g) > 1, "the room does fence")
	assert.ok(
		calls(/fence_refusals\b/g) >= calls(/fence_view\b/g),
		"a refusal rides inside a 200 — a call that doesn't read it is a silent no-op",
	)
	// The 409 a stale `in` gets (`The view moved while we were asking — try
	// again.`) reaches the screen through the same catch, in words: an
	// erasing verb that raced is applied server-side, and one that can't be
	// is never a swallowed rejection.
	assert.match(room_src, /refusal_line\("Couldn't change the fence", e\)/)
})

// The room's own drop is **one batch** (`media.ts`'s `post_many`: one
// `drop_…` id, `X-Batch` on every file, folder paths kept), fenced once for
// the ids that landed — the per-file `post_progress` loop it replaced had
// no run the box could see and no card to narrate it
// (`docs/ingest_status.md` §4/§5). Pinned as text for the same reason K3
// and K4 above are: `node --test` cannot mount the room.
test("the room's drop batches through post_many and fences the whole list", () => {
	assert.match(room_src, /actions\.media\.post_many\(drops, batch\)/)
	assert.ok(!/post_progress\(/.test(room_src), "the per-file upload loop is gone")
	assert.match(room_src, /own_drops\.add\(batch\)/, "the upload card is this drop's voice")
	assert.match(room_src, /uploaded_ids\(results\)/, "the fence groups what landed")
	assert.match(room_src, /fence_view\(v\.id, \{ in: ids \}\)/, "one call, one list")
})

// #125's guard tells the *loser* of a conflict; the room has to *follow*
// the winner too. A view write pings `views` and the listing the room
// already holds (`list$`, the home route's own) carries the moved record;
// the adopt decision is `save.js`'s `listed_record` (pinned in
// save.test.js), and this is the wiring that has to make it — with the very
// question the head calls unsaved, so an un-edited room follows the record
// and a dirty one keeps its own narrowing. **The listing's edge is a
// subscription, not a `$:`**: `question$.set` inside a reactive statement
// dies inside the update pass that ran it (`svelte`'s scheduler drops
// `$$.dirty` right after `$$.update()`), so `view` moved and `question`
// did not — the old list under the new fence, and the autosave writing the
// old question back.
test("the room adopts a second tab's record off the views listing", () => {
	assert.match(
		room_src,
		/list\$\.subscribe\(\(list\) => \{/,
		"the listing is read outside the update pass, or its write is invisible here",
	)
	assert.match(
		room_src,
		/const fresh = listed_record\(view, list, dirty \|\| in_flight\)/,
		"the listing is read with the room's own owed question, and the decision is the pure one",
	)
	assert.match(
		room_src,
		/question\$\.set\(question_of\(fresh\)\)/,
		"an adopted record brings its question, or the room reads narrowed against what it just adopted",
	)
	assert.ok(
		!/adopt_listing\(view, \$list\$/.test(room_src),
		"no `$:` adoption survives beside it — a store written there is a write nothing reads",
	)
})

// #127 left the deadline to this wave: an ask that never landed used to
// leave the room saying `…` forever. The wait is bounded (`snapshot.js`'s
// `expire_asks`), the state says the box's sentence, and one re-ask rides
// the bucket — fired by the loop's own wake, never by the keystroke that
// changed the question.
test("the settling loop bounds the wait and re-asks once, off the bucket", () => {
	assert.match(room_src, /expire_asks\(s\)/, "the pass expires what outlived its deadline")
	assert.match(room_src, /owed_sets\(s, get\(question\$\)\)/, "and reads the owed re-ask")
	assert.match(
		room_src,
		/ask_wake_ms\(s, get\(question\$\), lanli\.wait_ms\(\)\)/,
		"arming on the bucket's own clock",
	)
	assert.match(room_src, /owed\.length && lanli\.open\(\)/, "the re-ask waits for the door")
	assert.match(room_src, /function on_ask_wake\(\)/, "the wake is the loop's own road to it")
	assert.match(room_src, /import \{ lanli \} from "\.\/lanli"/, "the island's one bucket")
})

// The file picker's tail used to be its own and weaker — `post_many` then a
// pull, no `fence_view` and no `refresh_marks` — so a file picked into a view
// landed in the corpus and never became a told, while the same file dropped
// on the grid did. One tail, both doors; pinned as text for K3/K4's reason
// (`node --test` cannot mount the room).
test("the file picker lands through the room's one upload tail, fence included", () => {
	const tail = room_src.match(/async function land_drops[\s\S]*?\n\t\}/)
	assert.ok(tail, "one shared tail exists for the two doors")
	assert.match(tail[0], /fence_view\(v\.id, \{ in: ids \}\)/, "it fences the batch it uploaded")
	assert.match(tail[0], /refresh_marks\(\)/, "and re-reads the marks a drop-in wrote")
	const picker = room_src.match(/function add_media\(\)[\s\S]*?\n\t\}/)
	assert.ok(picker, "the picker's own reader stands")
	assert.match(picker[0], /picked\(this\.files\)/, "it reads its files through the pure helper")
	assert.match(picker[0], /land_drops\(drops\)/, "and lands through the shared tail")
	assert.ok(!/post_many|fence_view/.test(picker[0]), "never a second upload or fence of its own")
	assert.match(room_src, /async function drop\(ev\)[\s\S]*?land_drops\(drops\)/, "the OS drop rides it too")
})

// The room hands `sections_of` the snapshot's own rows and the snapshot's
// own marks (`snapshot.js`: `facts` is `Map<id, row>`, `marks` is
// `Map<"<kind>:<word>", {kind, word, marks}>`). Both floors below were
// real defects on that screen: a person section built on *any* mark at
// all, and a tail that said “Not x” when nobody had answered.
test("a hunch never files a photo under someone's name", () => {
	const rows = [
		{ id: "a", kind: "image", created: 2 },
		{ id: "b", kind: "image", created: 1 },
	]
	const marks = marks_of([["person", "ana", [["a", 0.02]]]])
	const out = sections_of(layout_wire("by-person", ""), rows, marks)
	assert.deepEqual(headers(out), ["No one named"], "0.02 is a wonder, not a name")
	assert.deepEqual(under(out, "No one named"), ["a", "b"])
	const sure = marks_of([["person", "ana", [["a", 0.9]]]])
	assert.deepEqual(
		headers(sections_of(layout_wire("by-person", ""), rows, sure)),
		["ana", "No one named"],
		"and a real answer still gets its section",
	)
})

test("the room's group-by tail never claims a negative nobody answered", () => {
	const rows = [{ id: "a", kind: "image" }]
	const quiet = sections_of(layout_wire("group-by", "beach"), rows, new Map())
	assert.deepEqual(headers(quiet), ["Ungrouped"], "we never got told is not it isn't beach")
	assert.equal(
		layout_notice(layout_wire("group-by", "beach"), new Map()),
		"Nothing's labelled “beach” yet, so it's all one pile.",
		"and the screen's second quiet line says why",
	)
	const answered = marks_of([["label", "beach", [["a", 0.9]]]])
	assert.deepEqual(
		headers(sections_of(layout_wire("group-by", "beach"), [...rows, { id: "b" }], answered)),
		["“beach”", "Not “beach”"],
		"an answer we did get may say the negative",
	)
})

// ── the fence's four verbs ───────────────────────────────────────────────

test("all four fence verbs reach the door, and only the four", () => {
	assert.deepEqual(FENCE_VERBS, ["in", "out", "unin", "unout"])
	assert.deepEqual(
		fence_body({ in: ["a"], out: ["b"], unin: ["c"], unout: ["d"] }),
		{ in: ["a"], out: ["b"], unin: ["c"], unout: ["d"] },
		"an undo the helper drops is a POST that does nothing and says nothing",
	)
	for (const verb of FENCE_VERBS)
		assert.deepEqual(fence_body({ [verb]: ["m"] }), { [verb]: ["m"] }, verb)
	assert.deepEqual(fence_body({ in: [], out: undefined }), {}, "an empty list isn't asked")
	assert.deepEqual(fence_body({ sideways: ["a"] }), {}, "and a word that isn't a verb never rides")
	assert.deepEqual(fence_body(), {})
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
	assert.equal(filter_key(bare), filter_key(with_min(bare, "maybe")))
	assert.equal(filter_key(bare), filter_key(with_min(bare, "certain")))
	assert.equal(same_filter(bare, with_min(bare, "certain")), true)
	assert.equal(same_filter(bare, make_filter("label", "cat")), false)
	assert.equal(same_filter(bare, make_filter("event", "dog")), false, "dimension counts")
})

test("a date range's key carries the window and the clock", () => {
	assert.notEqual(
		filter_key(make_filter("date_range", { within: "30d", clock: "taken" })),
		filter_key(make_filter("date_range", { within: "30d", clock: "created" })),
	)
	assert.notEqual(
		filter_key(make_filter("date_range", { within: "30d" })),
		filter_key(make_filter("date_range", { within: "90d" })),
	)
})

// ── one key per question: the measured collisions (docs/room.md §3) ───────
// Three independent key derivations used to read the same payload and
// disagree: a chip key, the engine's question key, the `/kurji/members`
// cache path. Each pair below shared one key on the unfixed source — so
// one filter's answer could be handed to another — and each is a
// red-before pin.

test("a word seed's ':' is not the seed kind's ':' — the delimiter is gone", () => {
	const word = { type: "near", value: { seed: { type: "word", value: "x:y" } } }
	// a newer box's seed kind, spelled so the old flat join read the same
	const newer = { type: "near", value: { seed: { type: "word:x", value: "y" } } }
	assert.notEqual(filter_key(word), filter_key(newer))
	assert.equal(filter_unreadable(newer), UNREADABLE_LINE, "and the newer kind is unreadable")
	assert.equal(filter_unreadable(word), null)
})

test("the counted chip's two faces never share a key — and a spelled 'false' is refused", () => {
	const spelled = { type: "counted", value: "false" }
	assert.notEqual(filter_key(spelled), filter_key({ type: "counted", value: false }))
	assert.equal(
		filter_unreadable(spelled),
		UNREADABLE_LINE,
		"the box's bool fails a string — so this side declines, never the on face `!!` would print",
	)
	assert.equal(filter_unreadable({ type: "counted", value: 1 }), UNREADABLE_LINE, "and a 1 is not the on face")
	assert.equal(filter_unreadable({ type: "counted", value: 0 }), UNREADABLE_LINE)
	assert.equal(read_filter({ type: "counted", value: false }).value, false)
})

test("an empty date range, an empty `to` and an empty clock are three keys", () => {
	const any = { type: "date_range", value: {} }
	const empty_to = { type: "date_range", value: { to: "" } }
	const empty_clock = { type: "date_range", value: { clock: "" } }
	assert.notEqual(filter_key(any), filter_key(empty_to))
	assert.notEqual(filter_key(empty_to), filter_key(empty_clock))
	assert.equal(filter_unreadable(any), null, "{} is any date at all on the taken clock")
	assert.deepEqual(read_filter(any).value, { from: null, to: null, within: null, clock: "taken" })
	assert.equal(filter_unreadable(empty_to), UNREADABLE_LINE, "an empty bound is a shape, not a 0")
	assert.equal(filter_unreadable(empty_clock), UNREADABLE_LINE, "an empty clock is not the default")
})

// ── the table, and what one read of a filter says ────────────────────────

test("the per-kind table names every kind once, with its fields and its judge", () => {
	const types = FILTER_KINDS.map((r) => r.type)
	assert.deepEqual([...types].sort(), [...new Set(types)].sort(), "one row per type, no duplicates")
	assert.deepEqual(types, [
		"kind",
		"date_range",
		"arrival",
		"batch",
		"label",
		"person",
		"event",
		"text",
		"shelf",
		"machine",
		"counted",
		"near",
	])
	for (const row of FILTER_KINDS) {
		assert.equal(typeof row.normalize, "function", `${row.type} normalizes`)
		assert.ok(row.fields.length > 0, `${row.type} names its fields`)
		assert.ok(Array.isArray(row.key_fields) && row.key_fields.length, `${row.type} names its chip fields`)
		assert.ok(["facts", "marks", "ask", "tree"].includes(row.judges), `${row.type} says who judges`)
		assert.equal(typeof row.needs_ask, "boolean")
	}
	assert.equal(FILTER_KIND.near.needs_ask, true, "only the two word kinds need an ask")
	assert.equal(FILTER_KIND.text.needs_ask, true)
	assert.deepEqual(
		FILTER_KINDS.filter((r) => r.needs_ask).map((r) => r.type),
		["text", "near"],
	)
})

test("every kind reads its own wire spelling, and a newer word is unreadable", () => {
	const ok = (f, value) => assert.deepEqual(read_filter(f).value, value, JSON.stringify(f))
	ok({ type: "kind", value: "image" }, "image")
	ok({ type: "arrival", value: "drop" }, "drop")
	ok({ type: "batch", value: "b1" }, "b1")
	ok({ type: "machine", value: "anna" }, "anna")
	// The box builds `hosts/<name>` and resolves it with `resolve_tree_path`,
	// which drops the empty segments: so the empty segments around a name
	// never change the machine it names, and a real segment after the first
	// is the folder under it (`canon_folder`). A name whose segments are all
	// empty is the whole `hosts/` root and is refused, below.
	ok({ type: "machine", value: "//anna" }, "anna")
	ok({ type: "machine", value: "/anna/" }, "anna")
	ok({ type: "machine", value: "anna//Pictures" }, "anna/Pictures")
	ok({ type: "counted", value: false }, false)
	ok({ type: "counted", value: true }, true)
	ok(
		{ type: "date_range", value: { within: "30d" } },
		{ from: null, to: null, within: "30d", clock: "taken" },
	)
	ok({ type: "label", value: "dog" }, { name: "dog", min: "likely" })
	ok({ type: "label", value: "" }, { name: "", min: "likely" }, "the empty word is still a word")
	ok({ type: "label", value: { name: "dog", min: "certain" } }, { name: "dog", min: "certain" })
	ok({ type: "near", value: { seed: { type: "place", value: "hosts/anna" } } }, {
		seed: { type: "place", value: "hosts/anna" },
		threshold: null,
	})
	// every word the box's own tables have reads; every word they don't is
	// the box's refusal sentence, never a quiet fall back
	for (const word of KIND_FACETS) assert.ok(normalize_filter({ type: "kind", value: word }))
	for (const word of ARRIVALS) assert.ok(normalize_filter({ type: "arrival", value: word }))
	for (const [word, within] of WINDOWS)
		assert.ok(normalize_filter({ type: "date_range", value: { within } }), word)
	for (const clock of ["taken", "created", "mtime"])
		assert.ok(normalize_filter({ type: "date_range", value: { clock } }), clock)
	assert.ok(normalize_filter({ type: "label", value: { name: "dog", min: "maybe" } }))
	for (const seed of NEAR_SEEDS)
		assert.ok(
			normalize_filter({
				type: "near",
				// An item seed's value is a proquint the box's own decode parses;
				// the other two are free strings (`SeedWire`).
				value: { seed: { type: seed, value: seed === "item" ? "babab_babab_babab_babab" : "x" } },
			}),
		)
	for (const f of [
		{ type: "kind", value: "hologram" },
		{ type: "arrival", value: "teleport" },
		{ type: "date_range", value: { within: "99d" } },
		{ type: "date_range", value: { clock: "warped" } },
		{ type: "label", value: { name: "dog", min: "guessed" } },
		{ type: "near", value: { seed: { type: "vibe", value: "x" } } },
		{ type: "wormhole", value: "later" },
		{ type: "kind" },
		{ type: "date_range", value: "dog" },
		{ type: "near", value: { seed: 7 } },
		// A word-valued clause whose word is not a string: the box's own
		// `String`/`Scored`/`SeedWire` decode fails the whole clause into
		// `Filter::Unknown`, and the room may not read the number as the
		// word `"5"` — nor `{}` as the empty word nobody named.
		{ type: "kind", value: 5 },
		{ type: "arrival", value: 5 },
		{ type: "batch", value: 5 },
		{ type: "machine", value: 5 },
		{ type: "label", value: 5 },
		{ type: "label", value: { name: 5 } },
		{ type: "label", value: {} },
		{ type: "near", value: { seed: { type: "word", value: 5 } } },
		{ type: "near", value: { seed: { type: "place", value: 5 } } },
		{ type: "near", value: { seed: { type: "item", value: 5 } } },
		// The refused filter spellings no writer in the tree produces
		// (`config/view_membership_vectors.json`): a counted face that
		// isn't a bool, a date range with no content, a machine that names
		// no machine.
		{ type: "counted", value: "false" },
		{ type: "counted", value: 1 },
		{ type: "date_range", value: null },
		{ type: "date_range" },
		{ type: "machine", value: "" },
		// …and the all-slash spellings that canonicalise to the same
		// nameless root (`"//"` and `"/"` are `hosts/` to the box's walk).
		{ type: "machine", value: "//" },
		{ type: "machine", value: "/" },
		{},
		null,
		"kind",
	])
		assert.equal(filter_unreadable(f), UNREADABLE_LINE, JSON.stringify(f))
	// `read_filter` never throws and always answers one of the two shapes
	for (const f of [null, 7, [], { type: "label", value: [] }, { type: "near" }]) {
		const read = read_filter(f)
		assert.ok(read.unreadable || read.value !== undefined)
	}
})

test("an item seed's value is a proquint the box's own decode parses", () => {
	const item = (value) => ({ type: "near", value: { seed: { type: "item", value } } })
	const read = (value) => read_filter(item(value))
	// The rule is `u64::from_quint`'s: 23 characters, consonant/vowel/`_`/`-`,
	// exactly 64 bits — and the id the box reads is the one it writes back,
	// so every spelling the parser *does* read is the canonical one here.
	assert.equal(read("babab_babab_babab_babab").value.seed.value, "babab_babab_babab_babab")
	assert.equal(
		read("babab-babab-babab-babab").value.seed.value,
		"babab_babab_babab_babab",
		"a `-` separator is one the writer never mints and the parser reads",
	)
	assert.equal(
		read("___bababbababbababbabab").value.seed.value,
		"babab_babab_babab_babab",
		"separators are not positional — the bit count is what decides",
	)
	assert.equal(
		read("_b_abadbababbababbabab_").value.seed.value,
		"babad_babab_babab_babab",
		"the id is decoded and re-spelled, not the separators stripped",
	)
	// …and the values the parser refuses never reach a door: a too-short
	// one, a too-long one, a 23-character one whose bits do not come to 64
	// (12 consonants and 8 vowels), the wrong case, an alphabet the proquint
	// has no letter for.
	for (const value of [
		"babab_babab_babab_baba",
		"babab_babab_babab_babab_",
		"babab_babab_babab_babai",
		"not-a-proquint",
		"BABAB_BABAB_BABAB_BABAB",
		"",
	])
		assert.equal(filter_unreadable(item(value)), UNREADABLE_LINE, value)
})

test("the question key keeps the detent and the cut the chip key drops", () => {
	const bare = make_filter("text", "horse")
	assert.equal(filter_key(bare), filter_key(with_min(bare, "certain")), "one chip")
	assert.notEqual(filter_sig(bare), filter_sig(with_min(bare, "certain")), "two questions")
	const gentle = near_word("horse")
	assert.equal(filter_key(gentle), filter_key(with_near_cut(gentle, 0.7)), "one chip")
	assert.notEqual(filter_sig(gentle), filter_sig(with_near_cut(gentle, 0.7)), "two questions")
})

// ── the guards: a shape that isn't one never crashes a room ─────────────
// One normalization door decides what a filter, a membership and a fence
// payload is (`docs/room.md` §3). A group that isn't a list is an empty
// group; a filter whose shape the wire never had is unreadable; a fence
// side that isn't a list is no fence at all.

test("a membership in any shape reads as the five lists the grammar has", () => {
	assert.deepEqual(normalize_membership(null), {
		all_of: [],
		any_of: [],
		none_of: [],
		folders: [],
		folders_out: [],
		folders_unreadable: null,
		folders_out_unreadable: null,
	})
	const odd = { all_of: [{ type: "kind", value: "image" }, 7, null], folders: ["a/", "b"] }
	assert.equal(filters_of(odd).length, 3, "every entry is a filter slot — read_filter decides the rest")
	assert.deepEqual(folder_list(odd, "folders"), ["a", "b"], "a path is never nothing but slashes")
	// A path is read the way `resolve_tree_path` walks it — `/`-separated
	// segments, empty ones dropped — so a sloppy spelling names the same
	// folder and the room compares the folder, never the spelling.
	assert.deepEqual(
		folder_list({ folders: ["/hosts/anna/Pictures", "hosts//anna//Pictures/", "hosts/anna/Pictures"] }),
		["hosts/anna/Pictures", "hosts/anna/Pictures", "hosts/anna/Pictures"],
	)
	assert.equal(is_blank_membership({ all_of: "dog" }), true, "a broken group is an empty group")
	// A folder list that isn't a list is a refusal, not an empty list: the
	// box fails the whole view's decode, and "no list" would read as a
	// blank question — everything.
	assert.equal(is_blank_membership({ folders: "dogs" }), false)
	assert.deepEqual(
		normalize_membership({ all_of: "dog", none_of: { type: "kind" }, folders: "dogs" }),
		{
			all_of: [],
			any_of: [],
			none_of: [],
			folders: [],
			folders_out: [],
			folders_unreadable: UNREADABLE_LINE,
			folders_out_unreadable: null,
		},
	)
})

test("a folder list the box refused is a refusal, never a coerced path", () => {
	const mixed = normalize_membership({ folders: ["hosts/anna/Pictures", 5] })
	assert.deepEqual(mixed.folders, ["hosts/anna/Pictures"], "the paths it can read stay paths")
	assert.equal(mixed.folders_unreadable, UNREADABLE_LINE, "a 5 is not a path — the whole view fails to decode")
	assert.equal(mixed.folders_out_unreadable, null)
	const out = normalize_membership({ folders_out: [null] })
	assert.deepEqual(out.folders_out, [])
	assert.equal(out.folders_out_unreadable, UNREADABLE_LINE)
	assert.equal(out.folders_unreadable, null)
	// A blank entry names no folder: `""` is the tree's own root, which is
	// *every* record the tree names — the box refuses the view rather than
	// answer everything, and the room may not drop it and read "nothing
	// said".
	assert.deepEqual(read_folder_list({ folders: ["a/", "", "b"] }), {
		paths: ["a", "b"],
		unreadable: true,
	})
	assert.deepEqual(read_folder_list({ folders: ["///"] }), { paths: [], unreadable: true })
	assert.equal(is_blank_membership({ folders: [""] }), false, "a refused list is not nothing said")
	// A list that isn't a list is a shape the box can't decode at all —
	// never silently no list, and never a coerced one. An absent list is
	// still no list: the box's own default.
	assert.deepEqual(read_folder_list({ folders: "dogs" }), { paths: [], unreadable: true })
	assert.deepEqual(read_folder_list({ folders: { path: "dogs" } }), { paths: [], unreadable: true })
	assert.deepEqual(read_folder_list({ folders: null }), { paths: [], unreadable: true })
	assert.deepEqual(read_folder_list({}), { paths: [], unreadable: false })
})

test("a fence side that isn't a list moves no id, and never throws", () => {
	const ids = ["a", "b"]
	assert.deepEqual(apply_fence(ids, { out: "b", in: "a" }), ids)
	assert.deepEqual(apply_fence(ids, { out: 5 }), ids)
	assert.deepEqual(apply_fence(ids, { out: ["b"] }), ["a"])
	assert.deepEqual(fence_ids({ out: ["b"] }), ["b"])
	assert.deepEqual(fence_ids({ out: null }), [])
	assert.deepEqual(fence_ids(undefined), [])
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
	// …read through the box's own walk: the label says the machine the
	// clause names, never the empty segments around it.
	assert.equal(
		filter_label({ type: "machine", value: "//anna-laptop/" }),
		"On anna-laptop",
	)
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

// `music 1 of these` never said which the second tap would be; the strip's
// legend does now (`composition_word`), in the grammar's own words.
test("a strip's legend can say which its own chips compose", () => {
	assert.equal(composition_word(empty_membership(), "label"), "", "nothing chosen, nothing to compose")
	let m = toggle_filter(empty_membership(), make_filter("label", "music"))
	assert.equal(composition_word(m, "label"), "any of", "a second place-word widens")
	m = toggle_filter(m, make_filter("label", "product demos"))
	assert.equal(composition_word(m, "label"), "any of")
	// Occupied by another dimension, the one OR is not the labels' — a
	// second place-word must AND, and the legend says so before the tap.
	let taken = toggle_filter(empty_membership(), make_filter("kind", "image"))
	taken = toggle_filter(taken, make_filter("kind", "video"))
	taken = toggle_filter(taken, make_filter("label", "music"))
	assert.equal(composition_word(taken, "kind"), "any of")
	assert.equal(composition_word(taken, "label"), "all of")
	// A typed word's dimension is never a choice; it stays a condition.
	assert.equal(
		composition_word(toggle_filter(empty_membership(), make_filter("text", "hi")), "text"),
		"all of",
	)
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
	// …and a caller with a record of its own to read (the view's `clock`
	// field) names it as the fallback — a filter's own clock still wins.
	assert.equal(clock_of(empty_membership(), "mtime"), "mtime")
	assert.equal(
		clock_of(set_date_filter(empty_membership(), { within: "7d", clock: "created" }), "mtime"),
		"created",
	)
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

// ── what a chip would paint (item 7) ─────────────────────────────────────
// The counts door's own preview helpers (`view_counts`, `ids_painted`,
// `MAX_CANDIDATES`, `MAX_IDS_FOR`) are **gone** (`docs/room.md` §4): the
// room prices every chip off its own sweep since the engine landed, and
// nothing has consumed the door's client half since.

test("tree is on the layout picker, and it is the wire's own word", () => {
	assert.ok(SHAPES.some((s) => s.value === "tree"))
	assert.deepEqual(layout_wire("tree", ""), { shape: "tree", name: "given" })
	assert.equal(shape_of({ shape: "tree" }), "tree")
})

// ── the room's two additions: the counter chip, folders' subtractive twin ─

test("the counter chip speaks the counter's own words, and is its own dimension", () => {
	assert.equal(filter_label(make_filter("counted", true)), "On the counter")
	assert.equal(filter_label(make_filter("counted", false)), "Off the counter")
	assert.equal(
		filter_label({ type: "counted", value: "false" }),
		UNREADABLE_LINE,
		"a spelled value is neither face, so the label may not invent one",
	)
	// The same rule for every word the box's decode refuses: a number is
	// never printed as the word `"5"`, and a newer word is never read.
	for (const f of [
		{ type: "batch", value: 5 },
		{ type: "machine", value: 5 },
		{ type: "label", value: 5 },
		{ type: "label", value: { name: 5 } },
		{ type: "near", value: { seed: { type: "word", value: 5 } } },
		{ type: "kind", value: "hologram" },
	])
		assert.equal(filter_label(f), UNREADABLE_LINE, JSON.stringify(f))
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

// ── the fence, applied locally (docs/room.md §1 — a view holds exactly
// what its question answers, minus `fence.out`) ──────────────────────────
//
// `fence.in` is not an exemption: a dropped-in record is in the view
// because the drop's told made the question true, so `apply_fence` is a
// subtraction and nothing else. The told's own freshness is the marks
// re-read (`snapshot.js`'s `refresh_marks`), wired into the room's two
// drop-in paths and pinned below.

test("no fence, an empty fence, and no ids all leave the swept list exactly as given", () => {
	assert.deepEqual(apply_fence(["a", "b"], undefined), ["a", "b"])
	assert.deepEqual(apply_fence(["a", "b"], { in: [], out: [] }), ["a", "b"])
	assert.equal(apply_fence(undefined, { in: ["babab"] }), undefined)
})

test("fence.out subtracts, and the rest keep the swept order untouched", () => {
	// The union used to re-sort the merged list by `created`; the
	// subtraction never does, so even a non-newest (closest) order survives.
	assert.deepEqual(apply_fence(["babab", "fabab", "dabab"], { out: ["fabab"] }), [
		"babab",
		"dabab",
	])
})

test("fence.in is inert — a drop-in is never an exemption from the filters", () => {
	// The record the fence names is not in the swept list: it stays out
	// until the question itself answers it (the drop's told landing in the
	// marks the sweep reads), and an id already swept in is not doubled.
	assert.deepEqual(apply_fence(["babab"], { in: ["fabab"] }), ["babab"])
	assert.deepEqual(apply_fence(["babab", "fabab"], { in: ["fabab"] }), ["babab", "fabab"])
	// `in` beside `out` changes nothing about what `out` subtracts.
	assert.deepEqual(apply_fence(["fabab"], { in: ["babab"], out: ["babab"] }), ["fabab"])
	assert.deepEqual(apply_fence(["fabab"], { in: ["babab"], out: ["fabab"] }), [])
})

// ── the owner's case: a fence never makes a question true ────────────────
//
// "if I move When after I select something from How it came it HAS to
// work" — and at the floor: a question that matches nothing stays empty
// however full its fence is. Every surface reads the sweep's held set, so
// the grid, the head, a shelf card and the count line all say zero; before
// the union's death the fence made grid, head and card non-zero.

/** Two records, neither named by anyone: the librarian's marks are empty. */
const owner_snap = (marks = new Map()) => ({
	facts: new Map([
		["babab", { id: "babab", kind: "image", created: 100, taken: { ts: 1000 } }],
		["dabab", { id: "dabab", kind: "image", created: 200, taken: { ts: 2000 } }],
	]),
	marks,
	colours: new Map(),
	places: null,
	sets: new Map(),
})
const owner_q = () => ({
	membership: { ...empty_membership(), all_of: [make_filter("label", "dog")] },
	q: "",
	clock: "taken",
	order: "newest",
	layout: "flat",
})
const told_dog = () =>
	new Map([
		[
			"label:dog",
			{ kind: "label", word: "dog", marks: new Map([["babab", { s: 1, told: true }]]) },
		],
	])

/** `Views.svelte`'s `previews_of` count, exactly: the sweep, then the
 * held ids; a settling dimension says `…` (null), never a number. */
const card_count = (snap, v) => {
	const out = sweep(
		snap,
		{ membership: v.membership, q: "", clock: "taken", order: "newest" },
		v.fence?.out,
	)
	const ids = apply_fence(out.ids, v.fence) ?? []
	return out.settling.length ? null : ids.length
}

test("a question that matched nothing + a fence holding ids is 0 everywhere", () => {
	const snap = owner_snap()
	const question = owner_q()
	const fence = { in: ["babab", "dabab"], out: [] }
	const swept = sweep(snap, question, fence.out)
	assert.deepEqual(swept.ids, [], "a label nobody told is nobody")
	assert.deepEqual(apply_fence(swept.ids, fence), [], "the grid")
	assert.equal(
		head_of({ name: "library" }, question, apply_fence(swept.ids, fence).length),
		'Label "dog" · 0',
		"the head",
	)
	assert.equal(card_count(snap, { membership: question.membership, fence }), 0, "the card")
	assert.equal(
		count_line({ sweep: swept, snap, offer: null, blank: false }),
		"0 of 2 · … places",
		"the count line",
	)
})

test("a question that matched some keeps only its own answer, fence or no fence", () => {
	const snap = owner_snap(told_dog())
	const question = owner_q()
	const fence = { in: ["dabab"], out: [] }
	const swept = sweep(snap, question, fence.out)
	assert.deepEqual(swept.ids, ["babab"], "the fence's own id is no exemption")
	assert.deepEqual(apply_fence(swept.ids, fence), ["babab"])
	assert.equal(head_of({ name: "library" }, question, 1), 'Label "dog" · 1')
	assert.equal(card_count(snap, { membership: question.membership, fence }), 1)
	assert.equal(count_line({ sweep: swept, snap, offer: null, blank: false }), "1 of 2 · … places")
	// and `fence.out` is the one thing that does subtract: the same question
	// with the answered record kept out holds nothing.
	const out_only = sweep(snap, question, ["babab"])
	assert.deepEqual(out_only.ids, [])
	assert.equal(out_only.excluded, 1, "and the sweep counts what it kept back")
	assert.equal(
		count_line({ sweep: out_only, snap, offer: null, blank: false }),
		"0 of 2 · 1 kept out · … places",
	)
})

// The two surfaces that only exist in a `.svelte` are pinned as text
// (`node --test` cannot mount a component — this file's own idiom).
test("the room's grid and head read the one held set, fence.out and all", () => {
	assert.match(
		room_src,
		/sweep\(snap, question, view\?\.fence\?\.out\)/,
		"the view's own subtraction is folded into the sweep, not laid over it",
	)
	assert.match(
		room_src,
		/apply_fence\(swept\?\.ids, view\?\.fence\)/,
		"and the applier takes no snap — `fence.in` unions nothing",
	)
	assert.match(
		room_src,
		/head_parts\(\s*view,\s*question,\s*settling\.length \? null : ordered_ids\.length,\s*dirty,\s*swept\?\.excluded \?\? 0,\s*snap\?\.arriving,?\s*\)/,
		"the head counts the held set, says what the view kept out and what the box is still crossing — `…` while it settles, split so the count can pulse",
	)
})

test("the shelf's cards count the same held set the room draws", () => {
	assert.match(
		views_src,
		/sweep\(\s*snap,[\s\S]{0,400}?v\.fence\?\.out,?\s*\)/,
		"a card sweeps with the fence's own subtraction",
	)
	assert.match(views_src, /apply_fence\(out\.ids, v\.fence\)/, "and applies the same one")
	assert.match(
		views_src,
		/total: out\.settling\.length \? null : ids\.length/,
		"the card's count is the held set's, `…` while a dimension settles",
	)
})

test("the resolve readout says the box's sentence over a walk that stopped short", () => {
	assert.match(
		rail_src,
		/resolve_for_note = source_refusal\(snap, "places"\)/,
		"the tooltip's why comes from the walk's own state",
	)
	assert.match(
		rail_src,
		/\{resolve_for_note \|\| "the tree hasn't answered yet"\}/,
		"a failure must not read as a wait (docs/room.md §2)",
	)
})

test("both drop-in paths re-read the marks before the next sweep", () => {
	assert.match(
		room_src,
		/import \{[^}]*refresh_marks[^}]*\} from "\.\/snapshot"/,
		"the seam is snapshot.js's own marks read",
	)
	assert.match(
		room_src,
		/if \(landed && verb === "in"\) snap\$\.set\(await refresh_marks\(\)\)/,
		"the rail's In button — and only a drop-in changes the marks",
	)
	assert.match(
		room_src,
		/if \(landed\) snap\$\.set\(await refresh_marks\(\)\)/,
		"and the view's own drop, after its `in` call",
	)
})

// ── the room's own view — the listing's `root` ───────────────────────────
// Every owner's list carries exactly one view with `root: true`
// (`docs/room.md` §1; `slepau/kurji/src/db/views.rs`'s `View::root`). What
// the tab row and the shelf do with it is `pin_home`'s: **the marker is
// the only identifier** — names are not unique (`View::create_view` only
// trims) and `created` ties are possible, so nothing here may match on a
// name or on an order.

test("the home view is the one the marker names — never a name", () => {
	// A person's own view may be called `library` too: the marker, not the
	// word, tells the two apart.
	const list = [
		{ id: "one", name: "library" },
		{ id: "two", name: "yesterday", root: true },
	]
	assert.equal(is_home(home_of(list)), true)
	assert.equal(home_of(list).id, "two")
	// `created` ties are possible, so no sort, no "first", no "newest".
	assert.equal(
		home_of([{ id: "a" }, { id: "b", root: true }, { id: "c" }]).id,
		"b",
	)
	assert.equal(is_home({ id: "a", name: "library" }), false, "absent means false")
})

test("a listing without a home view says so — re-ask, never invent", () => {
	assert.equal(needs_home([{ id: "a" }, { id: "b" }]), true)
	assert.equal(needs_home([]), true, "a box that names no views has named no home view")
	assert.equal(needs_home([{ id: "a", root: true }]), false)
	// Absent is "nothing has answered yet", which is not a listing at all —
	// there is nothing to re-ask about, and nothing to promote either.
	assert.equal(needs_home(undefined), false)
	assert.equal(home_of(undefined), undefined)
})

test("pin_home puts the room's own view first and takes it out of the rest", () => {
	const home = { id: "h", name: "library", root: true }
	const a = { id: "a", name: "timeline" }
	const b = { id: "b", name: "added by hand" }
	// The server sorts by `created` ascending and a migrated box's home view
	// is the newest — so the listing alone would draw it last, and a row
	// drawn as "home, then every view by name" would draw it twice.
	const { home: pinned, rest } = pin_home([a, b, home])
	assert.equal(pinned, home)
	assert.deepEqual(rest.map((v) => v.id), ["a", "b"])
	assert.deepEqual([pinned, ...rest].map((v) => v.id), ["h", "a", "b"])
})

test("pin_home never promotes a view when there is no marker", () => {
	const rows = [{ id: "a" }, { id: "b" }]
	const { home, rest } = pin_home(rows)
	assert.equal(home, undefined, "no marker, no home — the caller re-asks")
	assert.deepEqual(rest, rows, "and nothing was moved out of the row")
	assert.deepEqual(pin_home(undefined), { home: undefined, rest: [] })
})
