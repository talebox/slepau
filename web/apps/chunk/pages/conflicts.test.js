/**
 * The conflicts inbox's logic: copies gather by the note they forked
 * from, and one goes back onto that note whole.
 *
 * The shapes here are the ones a real box produced — fourteen copies of
 * one shared to-do list in twenty-seven seconds, made while somebody
 * retyped its heading.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import {
	CONFLICT_OF,
	copies_line,
	copy_title,
	group_copies,
	group_line,
	keep_value,
	made_at,
	original_of,
} from "./conflicts.js"

const body = "\nBATHROOM 1\n\n- contact paper\n\nshare: rubend w\n"
const original = `# THINGS TO DO BEFORE GIGI & DIEGO ARRIVE${body}`
const copy = (title, op) =>
	`# ${title} (${op}) -> niloj_muruz${body}${CONFLICT_OF}: niloj_muruz\n`

test("copies gather under the note they forked from, newest first", () => {
	const groups = group_copies([
		{ id: "vufok_suzok", conflict_of: "niloj_muruz", modified: 10 },
		{ id: "jugir_zadar", conflict_of: "niloj_muruz", modified: 30 },
		{ id: "forat_pugop", props: { conflict_of: "niloj_muruz" }, modified: 20 },
		{ id: "lonely", conflict_of: "hidig_jofog", modified: 5 },
	])
	assert.equal(groups.length, 2, "two originals, two cards")
	assert.equal(groups[0].original, "niloj_muruz", "the busiest note is newest")
	assert.deepEqual(
		groups[0].copies.map((c) => c.id),
		["jugir_zadar", "forat_pugop", "vufok_suzok"],
	)
	assert.equal(groups[0].newest.id, "jugir_zadar", "the one Keep newest takes")
	assert.equal(groups[1].original, "hidig_jofog")
})

test("a copy naming no original is still a card, never dropped", () => {
	const groups = group_copies([{ id: "orphan", modified: 1 }])
	assert.equal(groups.length, 1)
	assert.equal(groups[0].original, undefined)
	assert.equal(groups[0].copies.length, 1)
})

test("nothing to show is no cards, whatever it arrives as", () => {
	for (const v of [undefined, null, [], "nope", [{ no: "id" }]]) {
		assert.deepEqual(group_copies(v), [], `${JSON.stringify(v)}`)
	}
})

test("made_at falls back to created, then to nothing", () => {
	assert.equal(made_at({ modified: 7, created: 3 }), 7)
	assert.equal(made_at({ created: 3 }), 3)
	assert.equal(made_at({}), 0)
	assert.equal(original_of({ props: { conflict_of: "x" } }), "x")
})

test("a copy's title reads as the words somebody typed", () => {
	assert.equal(copy_title("Things to do (lujip_ziziv)"), "Things to do")
	assert.equal(copy_title("Things to do"), "Things to do")
	// Not everything in parentheses is an op id
	assert.equal(copy_title("Notes (draft)"), "Notes (draft)")
	assert.equal(copy_title(undefined), "")
})

test("keeping a copy puts its words on the original, marker gone", () => {
	const kept = keep_value(copy("THINGS TO DO BEFORE GIGI & DIEGO ARRIVE", "lujip_ziziv"), original)
	assert.equal(
		kept,
		original,
		"same heading on both sides: the original's line 1 stands, and the body comes back byte for byte",
	)
	assert.ok(!kept.includes(CONFLICT_OF), "the marker never goes onto the original")
})

test("a title the writer typed themselves comes with the copy", () => {
	const kept = keep_value(copy("Things before Gigi&Diego", "nahis_maful"), original)
	assert.equal(kept, `# Things before Gigi&Diego${body}`)
})

test("the original's parents survive the writer's new title", () => {
	const kept = keep_value(
		`# Renamed (nahis_maful) -> niloj_muruz\nbody\n${CONFLICT_OF}: niloj_muruz\n`,
		"# Old -> lusab_babad, fasib_gonad\nbody\n",
	)
	assert.equal(
		kept,
		"# Renamed -> lusab_babad, fasib_gonad\nbody\n",
		"where a note lives is not what the conflict was about",
	)
})

test("nothing to put back is no write at all", () => {
	assert.equal(keep_value("", original), undefined)
	assert.equal(keep_value(copy("Trip", "lujip_ziziv"), ""), undefined)
	assert.equal(keep_value(undefined, undefined), undefined)
})

test("the card counts and names itself", () => {
	assert.equal(copies_line(1), "1 copy")
	assert.equal(copies_line(14), "14 copies")
	assert.match(group_line(1), /Two edits met/)
	assert.match(group_line(14), /14 copies of one note/)
	assert.match(group_line(14), /newest/)
})
