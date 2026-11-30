/**
 * **The membership parity corpus**, client half
 * (`config/view_membership_vectors.json`): the same file
 * `slepau/kurji/src/db/parity.rs` drives `DB::resolve_membership` /
 * `DB::resolve_view` with, and the same pattern `config/note_vectors.json`
 * set for the note format — one corpus both languages answer to.
 *
 * A case's records are folded into a snapshot the way `snapshot.js` folds
 * the box's own pages (`facts`, `places`, and the librarian's `marks` or a
 * `/kurji/members` set), the case's `now` pins the sweep's clock, and
 * `sweep`/`sweep_cold` must answer exactly what the case expects — or, for
 * a case that declines, must report settling and produce no number.
 *
 * What each field means is the corpus's own `doc` array, which is the
 * contract text; this file is only its JavaScript runner. A failure names
 * its case.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { sweep, sweep_cold } from "./engine.js"
import {
	FILTER_KINDS,
	FLOORS,
	NEAR_CUT,
	UNREADABLE_LINE,
	filter_key,
	filter_sig,
	normalize_membership,
	read_filter,
} from "./views.js"
import { mark_source } from "./snapshot.js"

const CORPUS = JSON.parse(
	readFileSync(new URL("../../../config/view_membership_vectors.json", import.meta.url), "utf8"),
)

/** The kinds a clause is judged off the librarian's own marks (`engine.js`
 * `cond_of`), one source for all four. */
const MARKS_TYPES = ["label", "person", "event", "shelf"]

/** Every filter of a membership, all three groups. */
const filters_of = (m) =>
	["all_of", "any_of", "none_of"].flatMap((g) =>
		Array.isArray(m?.[g]) ? m[g] : [],
	)

const sorted = (ids) => [...ids].map(String).sort()

/**
 * One case's snapshot, built the way the box ships it (`docs/room.md` §2):
 * the records as `facts/mine` rows, their tree paths as `facts/places`
 * rows, and the case's `answers` as the librarian's own reads.
 *
 * **A clause with no answer is a refusal, never an empty set.** A `text` or
 * `near` clause has no `/kurji/members` set (the engine settles it); a
 * label/person/event/shelf clause means the marks door itself did not
 * answer — the client has no half-answer for one word — so `marks` is
 * `failed` and the engine says so. Both are the corpus's own doc.
 */
const snap_of = (kase) => {
	const facts = new Map()
	const places = new Map()
	for (const r of kase.records) {
		facts.set(r.id, {
			id: r.id,
			b3: `b3_${r.id}`,
			name: r.name,
			kind: r.kind,
			size: 1,
			created: r.created,
			counted: r.counted,
			...(r.taken != null ? { taken: { ts: r.taken } } : {}),
			...(r.arrival
				? {
						arrival:
							r.arrival.batch == null
								? { how: r.arrival.how }
								: { how: r.arrival.how, batch: r.arrival.batch },
					}
				: {}),
		})
		if (Array.isArray(r.paths) && r.paths.length)
			places.set(r.id, { paths: r.paths, mtime: r.mtime ?? null })
	}
	const marks = new Map()
	const sets = new Map()
	const rows = new Map()
	for (const row of kase.answers ?? []) {
		const read = read_filter(row.filter)
		if (read.unreadable) continue
		rows.set(filter_sig(row.filter), row)
		const scores = new Map(Object.entries(row.scores))
		if (MARKS_TYPES.includes(read.type))
			marks.set(`${read.type}:${read.value.name}`, {
				kind: read.type,
				word: read.value.name,
				marks: new Map([...scores].map(([id, s]) => [id, { s, told: false }])),
			})
		else sets.set(filter_key(row.filter), scores)
	}
	const marks_declined = filters_of(kase.membership).some((f) => {
		const read = read_filter(f)
		return (
			!read.unreadable &&
			MARKS_TYPES.includes(read.type) &&
			!rows.has(filter_sig(f))
		)
	})
	let snap = {
		facts,
		marks,
		colours: new Map(),
		// The corpus is self-contained: these records are everything the box
		// holds, so the tree walk landed (even if it named nobody).
		places,
		sets,
	}
	snap = mark_source(snap, "facts", "landed")
	snap = mark_source(snap, "places", "landed")
	snap = mark_source(
		snap,
		"marks",
		marks_declined ? "failed" : "landed",
		marks_declined ? "The librarian didn't answer." : "",
	)
	return snap
}

const question_of = (kase) => ({
	membership: normalize_membership(kase.membership),
	q: "",
	clock: kase.clock ?? "taken",
	order: kase.order ?? "newest",
	layout: { shape: "flat", name: "given" },
	now: kase.now,
})

const exclude_of = (kase) => (Array.isArray(kase.fence_out) ? kase.fence_out : [])

for (const kase of CORPUS.cases) {
	test(`parity: ${kase.name}`, () => {
		const snap = snap_of(kase)
		const question = question_of(kase)
		const exclude = exclude_of(kase)
		const warm = sweep(snap, question, exclude)
		const cold = sweep_cold(snap, { ...question, exclude })
		// The memo is not the answer: a hit and a cold read are one answer.
		assert.deepEqual(sorted(warm.ids), sorted(cold.ids), `case ${kase.name}: memo vs cold`)
		assert.deepEqual(warm.settling, cold.settling, `case ${kase.name}: settling`)
		assert.deepEqual(warm.why, cold.why, `case ${kase.name}: why`)
		assert.equal(warm.total, cold.total, `case ${kase.name}: total`)
		assert.equal(warm.excluded, cold.excluded, `case ${kase.name}: excluded`)

		const expect = kase.expect
		if (expect.state === "answered") {
			assert.deepEqual(
				warm.settling,
				[],
				`case ${kase.name}: answered, so nothing settles (why: ${kase.why})`,
			)
			assert.deepEqual(
				sorted(warm.ids),
				sorted(expect.ids),
				`case ${kase.name}: the held set (why: ${kase.why})`,
			)
			assert.equal(warm.total, expect.count, `case ${kase.name}: count`)
			if (expect.excluded != null)
				assert.equal(
					warm.excluded,
					expect.excluded,
					`case ${kase.name}: fence.out removed the wrong number`,
				)
			return
		}
		// declined: neither side may produce a number.
		assert.ok(
			warm.settling.length > 0,
			`case ${kase.name}: declined (${expect.why}), so the sweep must settle — it answered ${warm.total}`,
		)
		// The box's own sentence is asserted where both sides say it: an
		// unreadable clause. `lanli` and `near_unaskable` are the server's
		// declines; the client only settles (it asks lanli itself).
		if (expect.why === "unreadable" && expect.line != null)
			assert.ok(
				Object.values(warm.why).includes(expect.line),
				`case ${kase.name}: the box's own sentence — got ${JSON.stringify(warm.why)}`,
			)
	})
}

/** **The fixture is the matrix.** Every kind `FILTER_KINDS` carries has to
 * appear in a case, or a kind the room reads was never pinned against the
 * server's own resolve (`slepau/kurji/src/db/parity.rs` asserts the same of
 * `Filter`'s variants, and refuses a kind that lands without a case). */
test("the corpus covers every filter kind", () => {
	const seen = new Set()
	for (const kase of CORPUS.cases)
		for (const f of filters_of(kase.membership)) seen.add(read_filter(f).type)
	for (const row of FILTER_KINDS)
		assert.ok(seen.has(row.type), `the corpus has no ${row.type} case`)
	// …and the unknown filter type this build can't read is pinned too.
	assert.ok(seen.has("hologram"), "the corpus pins no unknown filter type")
})

/** `Near::cut`'s copy this side (`NEAR_CUT`) is asserted here and pinned by
 * behaviour in the near cases above: the corpus's own table is lanli's
 * (`Near::cut`), the stub cuts at it, and this side must cut at its own
 * copy — a change to either alone fails the other's cases. */
test("NEAR_CUT is the corpus's own cut table", () => {
	assert.deepEqual(NEAR_CUT, CORPUS.near_cuts)
})

/** The three floors are `views.js`'s one table (`FLOORS`) — the sweep's
 * clauses, the rail's chips and the section header all read it — and the
 * corpus is what pins it: `label_default_floor_is_likely`,
 * `label_floor_certain` and `label_floor_maybe` each put records exactly on
 * a floor and just under it, and `slepau/kurji/src/db/parity.rs` runs the
 * same cases against `Detent::floor`
 * (`slepau/kurji/src/db/views.rs:871`). The runner below is the pin; this
 * cell keeps the boundary cases sitting on the table's numbers, so a floor
 * that moved cannot be papered over by a retuned case. */
const FLOOR_CASE = {
	certain: "label_floor_certain",
	likely: "label_default_floor_is_likely",
	maybe: "label_floor_maybe",
}
test("every floor the page answers at is a case on the corpus's boundary", () => {
	for (const [detent, floor] of Object.entries(FLOORS)) {
		const kase = CORPUS.cases.find((c) => c.name === FLOOR_CASE[detent])
		assert.ok(kase, `the corpus has no ${detent} floor case (${FLOOR_CASE[detent]})`)
		const scores = Object.values(kase.answers?.[0]?.scores ?? {})
		assert.ok(
			scores.includes(floor),
			`${FLOOR_CASE[detent]} sits no record exactly on ${detent}'s floor ${floor}`,
		)
		assert.ok(
			scores.some((s) => s < floor),
			`${FLOOR_CASE[detent]} has no record just under ${detent}'s floor ${floor}`,
		)
	}
})

/** The client's own refusal sentence is pinned to the box's, verbatim —
 * `Filter::unreadable` says it when the server refuses, and the room may
 * never say something different. */
test("the unreadable sentence is the box's own", () => {
	assert.equal(UNREADABLE_LINE, CORPUS.cases.find((c) => c.expect.line)?.expect.line)
})
