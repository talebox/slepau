/**
 * The conflicts inbox's logic: copies gather by the note they forked
 * from, and one goes back onto that note as a *field patch*.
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
	keep_patch,
	made_at,
	original_of,
} from "./conflicts.js"

/**
 * A copy as a view has it — the Edit shape, which is the full body and the
 * `value_hash` a write is measured against (`docs/notes.md`, "Writes are
 * field-shaped"). Nothing here is a whole text: the fields are what the web
 * is handed, and the server assembles.
 */
const copy_view = (title, body, base = "11") => ({
	props: { title, conflict_of: "niloj_muruz" },
	body,
	value_hash: base,
})
const original_view = (title, body) => ({
	props: { title, parents: ["lusab_babad"] },
	body,
	value_hash: "22",
})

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

test("keeping a copy sends its fields, with the base the original was read at", () => {
	const kept = keep_patch(
		copy_view("THINGS TO DO BEFORE GIGI & DIEGO ARRIVE (lujip_ziziv)", "BATHROOM 1\n"),
		original_view("THINGS TO DO BEFORE GIGI & DIEGO ARRIVE", "BATHROOM 1\n"),
	)
	assert.deepEqual(
		kept,
		{ body: "BATHROOM 1\n", base: "22" },
		"same title on both sides: the patch names no title, so the original's line 1 stands",
	)
	assert.equal(
		JSON.stringify(kept).includes(CONFLICT_OF),
		false,
		"the marker is the copy's block, and a patch never carries a block",
	)
})

test("a title the writer typed themselves comes with the copy", () => {
	const kept = keep_patch(
		copy_view("Things before Gigi&Diego (nahis_maful)", "one\n"),
		original_view("THINGS TO DO BEFORE GIGI & DIEGO ARRIVE", "BATHROOM 1\n"),
	)
	assert.deepEqual(kept, { title: "Things before Gigi&Diego", body: "one\n", base: "22" })
})

test("the original's parents and props survive the writer's new title", () => {
	// Not an assertion about the patch — it names neither, which is the point:
	// `parents:` is a block line, the patch says nothing about the block, and
	// the server keeps every line the editor never held.
	const kept = keep_patch(copy_view("Renamed (nahis_maful)", "body\n"), original_view("Old", "body\n"))
	assert.deepEqual(Object.keys(kept).sort(), ["base", "body", "title"])
})

test("nothing to put back is no write at all", () => {
	assert.equal(keep_patch(undefined, original_view("T", "body")), undefined)
	assert.equal(keep_patch(copy_view("T", undefined), original_view("T", "body")), undefined)
	// No base: an edit that names no version is an overwrite, and the server
	// refuses one — so the inbox asks a human instead of sending it
	assert.equal(keep_patch(copy_view("T", "body"), { props: {}, body: "body" }), undefined)
	assert.equal(keep_patch(copy_view("T", "body"), undefined), undefined)
})

test("the card counts and names itself", () => {
	assert.equal(copies_line(1), "1 copy")
	assert.equal(copies_line(14), "14 copies")
	assert.match(group_line(1), /Two edits met/)
	assert.match(group_line(14), /14 copies of one note/)
	assert.match(group_line(14), /newest/)
})
