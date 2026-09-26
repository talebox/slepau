/**
 * The write path's pure half, pinned. The audit of 2026-09-23 found four
 * ways the room's *saved view* autosave lost a person's question, and the
 * decisions that lost it lived inline in `Room.svelte` — a shape
 * comparison with no clock, a PATCH with no version, a catch that set
 * `saving = "error"`, and a mint that dropped the typed tail. Here they
 * are functions, no DOM, no store: `write_plan` says what to put on the
 * wire and when not to; `landed` says whether an answer may become the
 * record on hand; `moved`/`save_line` say what a refusal was and what
 * word it owes; `mint_membership` says what naming keeps.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import {
	asked_shape,
	landed,
	listed_record,
	mint_membership,
	moved,
	save_line,
	saved_shape,
	write_plan,
} from "./save.js"
import {
	add_filter,
	empty_membership,
	filters_of,
	is_word_filter,
	layout_wire,
	make_filter,
	near_word,
	set_date_filter,
	with_near_cut,
	word_of,
} from "./views.js"

// ── a question and a record, the wire's own shapes ───────────────────────

const question = (over = {}) => ({
	membership: empty_membership(),
	q: "",
	clock: "taken",
	order: "newest",
	layout: "flat",
	group: "",
	...over,
})

const record = (over = {}) => ({
	id: "mid",
	name: "mine",
	membership: empty_membership(),
	layout: layout_wire("flat"),
	order: "newest",
	clock: "taken",
	edits: 3,
	fence: { in_: [], out: [] },
	created: 0,
	starter: false,
	root: false,
	...over,
})

// ── what the record holds ────────────────────────────────────────────────

test("asked and saved read the record's own question — the clock included", () => {
	assert.equal(asked_shape(question()), saved_shape(record()))
	// A clock the record does not hold is a change, not "saved": the room
	// used to compare neither side, so a When-clock pick read as saved and
	// reset on reload (the audit's item 4b).
	assert.notEqual(asked_shape(question({ clock: "mtime" })), saved_shape(record()))
	// A date filter's own clock is the record's clock, whether or not the
	// view-level field ever rode it.
	const dated = record({
		membership: set_date_filter(empty_membership(), { within: "month", clock: "mtime" }),
	})
	assert.equal(
		asked_shape(question({ membership: dated.membership, clock: "mtime" })),
		saved_shape(dated),
	)
})

// ── write_plan ───────────────────────────────────────────────────────────

test("unchanged is no write at all", () => {
	const plan = write_plan({ view: record(), question: question() })
	assert.equal(plan.skip, true)
	assert.equal(plan.patch, null)
	assert.equal(plan.at, 3)
})

test("a change takes the version the question was written from", () => {
	const plan = write_plan({
		view: record({ edits: 7 }),
		question: question({ clock: "mtime", order: "oldest" }),
		sent: { at: 7 },
	})
	assert.equal(plan.skip, false)
	assert.equal(plan.at, 7)
	assert.equal(plan.patch.at, 7, "the version travels on the wire")
	assert.equal(plan.patch.clock, "mtime", "the clock is part of the question")
	assert.equal(plan.patch.order, "oldest")
})

test("a fresh question with no base yet is written from the record on hand", () => {
	const plan = write_plan({ view: record({ edits: 7 }), question: question({ order: "oldest" }) })
	assert.equal(plan.skip, false)
	assert.equal(plan.patch.at, 7)
})

test("a write already in the air is never sent a second time — the question waits", () => {
	const plan = write_plan({
		view: record(),
		question: question({ order: "oldest" }),
		sent: { at: 3, in_flight: true },
	})
	assert.equal(plan.skip, true)
	assert.equal(
		plan.patch,
		null,
		"no second PATCH: it would carry the same `at` and refuse itself",
	)
	assert.equal(plan.waiting, true, "the caller keeps the pending question — it is not dropped")
})

test("a record newer than the question's base refuses the write — no second PATCH", () => {
	// The `409` case: another write moved the record past the generation
	// this question was written from. Sending would replace a newer
	// question, so the loop sends nothing and the question stays pending
	// (the person's next edit re-bases it on the record the `409` re-read).
	const plan = write_plan({
		view: record({ edits: 6 }),
		question: question({ order: "oldest" }),
		sent: { at: 3 },
	})
	assert.equal(plan.skip, true)
	assert.equal(plan.stale, true)
	assert.equal(plan.patch, null)
})

test("the + scratch persists nothing — naming is the mint", () => {
	const plan = write_plan({ view: null, question: question({ q: "dog" }) })
	assert.equal(plan.skip, true)
	assert.equal(plan.patch, null)
})

// ── what an answer may become ────────────────────────────────────────────

test("a landed answer newer than the record on hand is adopted", () => {
	const held = record({ edits: 5 })
	const answer = record({ edits: 6, name: "renamed" })
	assert.equal(landed(held, answer), answer)
	assert.equal(landed(held, null), held, "a failed re-read changes nothing")
})

test("a second tab's edit arrives by its own listing, not by a refusal", () => {
	const held = record({ edits: 5, name: "mine" })
	const theirs = record({ edits: 6, name: "renamed elsewhere" })
	const other = record({ id: "other", edits: 99 })
	// The `views` ping's listing names this view and carries its newer
	// record: the room follows it when it owes no question.
	assert.equal(listed_record(held, [other, theirs], false), theirs)
	// A listing that crossed a write of the room's own can never rewind it
	// (`landed`'s rule: the record's own version, never arrival order).
	assert.equal(listed_record(held, [other, record({ id: held.id, edits: 4 })], false), held)
	assert.equal(listed_record(held, [other, record({ id: held.id, edits: 5 })], false), held)
	// A room that owes a question keeps its own record — the listing is not
	// adopted at all — so the person's narrowing stands and the `409` on its
	// next write is what says so.
	assert.equal(listed_record(held, [theirs], true), held)
	// Nothing to read: a view of another id, a body that isn't a list, no
	// record at all — all of them leave the room exactly as it is.
	assert.equal(listed_record(held, [], false), held)
	assert.equal(listed_record(held, null, false), held)
	assert.equal(listed_record(held, { id: held.id }, false), held)
	assert.equal(listed_record(null, [theirs], false), null)
})

test("an answer older than the record on hand is refused — the newer question stays", () => {
	const held = record({ edits: 6, name: "newer" })
	const late = record({ edits: 5, name: "older" })
	assert.equal(
		landed(held, late),
		held,
		"an out-of-order answer must not set the record (and 'saved') from the older body",
	)
	assert.equal(landed(held, held), held, "the same generation has nothing to adopt")
})

// ── the box's own reading is the shape ───────────────────────────────────
// **A save that changed nothing is no write at all** (`DB::edit_view`'s
// `Edit::is_identity`, `slepau/kurji/src/db/views.rs`): the door compares
// *decoded* values, so a group the body doesn't name decodes as that group
// empty, and a `near` clause's `threshold` — `Option<f32>` on the wire —
// decodes **rounded**. The room's guard must ask the door's own question:
// on 2026-09-26 `/app/kurji` compared spellings instead, demanded a write
// the door kept answering as an unchanged record, and PATCHed once a second
// — forever, the gear turning — until a reload re-seeded the question from
// the door's own bytes.

/** The box's own reading of a membership — `Edit::is_identity`'s side:
 * every group present (an unnamed one is empty), a `near` cut at the
 * `f32` the wire carries (`Filter::Near`'s `threshold`), everything else
 * as written. */
const as_the_box_reads_it = (m) => {
	const filter = (f) =>
		f?.type === "near" && f.value?.threshold != null
			? { ...f, value: { ...f.value, threshold: Math.fround(f.value.threshold) } }
			: f
	const group = (k) => (m?.[k] ?? []).map(filter)
	return {
		all_of: group("all_of"),
		any_of: group("any_of"),
		none_of: group("none_of"),
		folders: m?.folders ?? [],
		folders_out: m?.folders_out ?? [],
	}
}

/** One PATCH, answered by the box: the same record and the same generation
 * when the body asks for what the record already holds (an identity — no
 * write, no ping), a new generation when it really changes something
 * (`DB::edit_view`). */
const the_box_answers = (view, patch) => {
	const membership = as_the_box_reads_it(patch.membership)
	const same =
		JSON.stringify(membership) === JSON.stringify(as_the_box_reads_it(view.membership)) &&
		JSON.stringify(patch.layout) === JSON.stringify(view.layout) &&
		patch.order === view.order &&
		patch.clock === view.clock
	if (same) return view
	return {
		...view,
		membership,
		layout: patch.layout,
		order: patch.order,
		clock: patch.clock,
		edits: view.edits + 1,
	}
}

test("a group the question doesn't carry is empty — the door's own reading, not a spelling", () => {
	// The builder's memberships start from `empty_membership()` (four
	// groups); every record the door answers spells all five. The door
	// decodes both to one membership — and so must the room, or the
	// question reads as unsaved the moment it first lands.
	const m = add_filter(empty_membership(), "all_of", make_filter("kind", "image"))
	const held = record({ membership: as_the_box_reads_it(m) })
	assert.equal(
		asked_shape(question({ membership: m })),
		saved_shape(held),
		"the record already says this question — nothing to write",
	)
	assert.equal(write_plan({ view: held, question: question({ membership: m }) }).skip, true)
})

test("a dragged cut is the wire's f32 — the record's answer is not a new question", () => {
	// 2026-09-26: the bar's drag handed a cosine at double width, the wire
	// kept `f32`, and the record answered `0.14396344` — while the room
	// held `0.1439634412345678` and read the two as two questions. Every
	// PATCH that followed was one the door answered as an unchanged record.
	const held = record({
		membership: add_filter(
			empty_membership(),
			"all_of",
			make_filter("near", {
				seed: { type: "word", value: "cat" },
				threshold: 0.14396344,
			}),
		),
	})
	const q = question({
		membership: add_filter(
			empty_membership(),
			"all_of",
			with_near_cut(near_word("cat"), 0.1439634412345678),
		),
	})
	assert.equal(
		asked_shape(q),
		saved_shape(held),
		"the box holds this cut — the person's question is saved",
	)
	assert.equal(write_plan({ view: held, question: q }).skip, true)
})

test("an idle room goes quiet: one write, then nothing", () => {
	// The runaway itself, at the pure level: the room's guard, the write it
	// demands, and the door's own answer, pass after pass. A question that
	// differs from the record never settles the loop; the door answers an
	// identity and the room PATCHes again, once per debounce, forever.
	const dated = add_filter(
		empty_membership(),
		"all_of",
		make_filter("date_range", { from: 1655008424, to: 1789948800, clock: "taken" }),
	)
	const runs = [
		// the dragged cut (the 478-byte answers, 17:03–17:13)
		[
			question({
				membership: add_filter(
					empty_membership(),
					"all_of",
					with_near_cut(near_word("cat"), 0.1439634412345678),
				),
			}),
			record({ edits: 9 }),
		],
		// the rail's clear — `empty_membership()`, four groups (the
		// 311-byte answers, 17:13:05–17:13:26, until the reload)
		[question(), record({ edits: 9, membership: dated })],
	]
	for (const [q, start] of runs) {
		let held = start
		let demanded = 0
		for (let pass = 0; pass < 5; pass++) {
			if (asked_shape(q) === saved_shape(held)) break
			const plan = write_plan({ view: held, question: q, sent: { at: held.edits } })
			if (plan.skip) break
			demanded++
			held = landed(held, the_box_answers(held, plan.patch))
		}
		assert.equal(demanded, 1, "one write lands the question; an idle room asks for no second")
		assert.equal(asked_shape(q), saved_shape(held), "and the room reads as saved")
		assert.equal(write_plan({ view: held, question: q }).skip, true, "no PATCH is owed")
	}
})

test("a cut the wire really moved is still a write", () => {
	// The other side of the reading: a cut one f32 step away is a different
	// question, and the loop must still carry it to the door.
	const held = record({
		membership: add_filter(
			empty_membership(),
			"all_of",
			with_near_cut(near_word("cat"), 0.14396344),
		),
	})
	const moved = with_near_cut(near_word("cat"), 0.15)
	const q = question({ membership: add_filter(empty_membership(), "all_of", moved) })
	assert.equal(write_plan({ view: held, question: q }).skip, false)
})

// ── what a refusal means, and the word it owes ───────────────────────────

const refused = (status, body) => Object.assign(new String(`${status} ${body}`), { status })

test("a 409 means the record moved under the question — the retry re-reads first", () => {
	assert.equal(moved(refused(409, "The view moved while we were asking — try again.")), true)
	assert.equal(moved(refused(500, "spine unavailable")), false)
	assert.equal(moved("429 Too Many Requests! Wait for 2s"), false)
	assert.equal(moved(undefined), false)
})

test("a refused save's word says why, in the door's own words", () => {
	assert.equal(
		save_line(refused(409, "The view moved while we were asking — try again.")),
		"Couldn't save this view. The view moved while we were asking — try again.",
	)
	assert.equal(
		save_line(refused(429, "Too Many Requests! Wait for 2s")),
		"Couldn't save this view. Too Many Requests! Wait for 2s",
	)
	assert.equal(
		save_line("502 <html><body>bad gateway</body></html>"),
		"Couldn't save this view",
		"a proxy's page is not a sentence, and the line is never empty",
	)
})

// ── naming keeps what the head counted ───────────────────────────────────

test("naming a scratch keeps the tail the head was counting — crystallized into words", () => {
	const m = mint_membership(question({ q: "dog, beach" }))
	const words = filters_of(m)
		.filter(({ filter }) => is_word_filter(filter))
		.map(({ filter }) => word_of(filter))
	assert.deepEqual(words.slice().sort(), ["beach", "dog"])
	assert.deepEqual(
		filters_of(m).map(({ filter }) => filter.type).sort(),
		["text", "text"],
		"the live tail becomes the librarian's own words, the way Enter does it",
	)
})

test("a word the question already asks is one condition, never two", () => {
	const held = add_filter(empty_membership(), "all_of", make_filter("text", "Dog"))
	const m = mint_membership(question({ membership: held, q: "dog" }))
	assert.deepEqual(m, held, "the box's own dedupe: word_of's lower case, case kept")
})

test("a mint with no tail leaves the question's membership alone", () => {
	const held = empty_membership()
	assert.equal(mint_membership(question({ membership: held, q: "  " })), held)
})

// ── the room wires it ────────────────────────────────────────────────────
// Source pins, the `views.test.js` idiom: the pure rules above are only
// half the fix — the component has to *call* them. Behaviour over a real
// page (a pagehide, a two-tab race) needs a browser, which this lane
// deliberately does not run; these pins hold the wiring and say so.

const room_src = readFileSync(new URL("./Room.svelte", import.meta.url), "utf8")

test("the room's write path decides through save.js, not inline", () => {
	for (const fn of ["write_plan(", "landed(", "save_line(", "moved(", "mint_membership("])
		assert.ok(room_src.includes(fn), `Room.svelte must call ${fn}…)`)
})

test("a refused save sets a word that says why, and the loop owes one retry", () => {
	assert.match(
		room_src,
		/saving = `error:\$\{line\}`/,
		"the word carries the sentence Rail's tipline renders (`error:<line>`)",
	)
	assert.match(room_src, /retry_owed/, "one retry, owned by the loop")
	assert.match(room_src, /notifications\.add\(\{ id: save_notice/, "and the reason is visible")
	assert.match(
		room_src,
		/plan\.stale|plan\.skip/,
		"and a moved record sends nothing until the person's next edit",
	)
})

test("the debounce's tail is flushed on pagehide, keepalive on the wire", () => {
	assert.match(room_src, /addEventListener\("pagehide",/, "a close mid-debounce still leaves the write")
	assert.match(room_src, /flush_patch\(\{ keepalive: true \}\)/)
})

test("naming the scratch mints with the tail kept and the clock it reads", () => {
	assert.match(room_src, /membership: mint_membership\(q\)/)
	assert.match(room_src, /clock: q\.clock/)
})
