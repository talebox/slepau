/**
 * The undo window's logic (docs/timeline.md Phase 3, "chunk trash +
 * history"): which step a row restores by, how a step reads, what changed
 * between two texts, and the receipt a delete leaves — Undo, Got it.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import {
	KEEP,
	WINDOW_DAYS,
	WINDOW_LINE,
	TRASH_LINE,
	step_of,
	restore_path,
	name_of,
	quoted,
	title_of,
	step_line,
	changer,
	newer_of,
	line_diff,
	fold_diff,
	diff_counts,
	change_line,
	RECEIPTS_MAX,
	receipt_of,
	undo_rows,
	deleted_line,
	back_line,
	receipts_add,
	receipts_drop,
	receipts_settle,
} from "./history.js"

const trash = [
	{ id: "konud_gabov", n: 0, at: 100, by: "john", title: "Trip", bytes: 1200 },
	{ id: "lusab_babad", n: 0, at: 90, by: "john", bytes: 3 },
]

test("the window is the server's two knobs, said once", () => {
	assert.equal(KEEP, 32)
	assert.equal(WINDOW_DAYS, 30)
	assert.equal(WINDOW_LINE, "The last 32 versions, up to 30 days back.")
	assert.equal(TRASH_LINE, "Deleted notes stay 30 days.")
})

test("a trash row restores by its step 0, a history row by its own n", () => {
	assert.equal(step_of(trash[0]), 0)
	assert.equal(step_of({ n: 3 }), 3)
	assert.equal(step_of({}), 0, "no n on the row: the newest step, what undo means")
	assert.equal(step_of({ n: -1 }), 0)
	assert.equal(restore_path("konud_gabov", 2), "/chunk/history/konud_gabov/2")
	assert.equal(restore_path("konud_gabov"), "/chunk/history/konud_gabov/0")
})

test("a row is named by its title, else by the id you restore it by", () => {
	assert.equal(name_of(trash[0]), "Trip")
	assert.equal(name_of(trash[1]), "lusab_babad")
	assert.equal(name_of({ id: "x", title: "  " }), "x", "a blank title is no title")
	assert.equal(quoted(trash[0]), '"Trip"')
	assert.equal(quoted(trash[1]), "lusab_babad", "an id needs no quotes")
	assert.equal(title_of("# Packing list\ntent"), "Packing list")
	assert.equal(title_of("tent\n## not a title"), undefined)
	assert.equal(title_of(undefined), undefined)
})

test("a step reads as the note before someone's edit — yours, or the deleter's", () => {
	assert.equal(step_line({ n: 1, by: "anna" }, "john"), "Before anna's edit")
	assert.equal(step_line({ n: 1, by: "john" }, "john"), "Before your edit")
	assert.equal(step_line({ n: 0, by: "john" }, "john", true), "Before you deleted it")
	assert.equal(step_line({ n: 0, by: "anna" }, "john", true), "Before anna deleted it")
	// Only step 0 of a deleted note is the delete; older steps are edits
	assert.equal(step_line({ n: 1, by: "anna" }, "john", true), "Before anna's edit")
	assert.equal(step_line({ n: 2 }, "john"), "Before an edit")
	assert.equal(changer({ by: "john" }, "john"), "you")
	assert.equal(changer({ by: "anna" }, "john"), "anna")
})

test("what a step's write produced is the next-newer text, or the live note", () => {
	const values = { 0: "v0", 1: "v1", 2: "v2" }
	assert.equal(newer_of(0, values, "live"), "live")
	assert.equal(newer_of(1, values, "live"), "v0")
	assert.equal(newer_of(2, values, "live"), "v1")
	assert.equal(newer_of(4, values, "live"), undefined, "not fetched yet")
	assert.equal(newer_of(0, values, undefined, true), null, "a deleted note's step 0 has no after")
})

test("a diff keeps the common head and tail and names what moved", () => {
	const a = "# Trip\n\npack tent\npack stove\n\nleave at 6"
	const b = "# Trip\n\npack tent\npack stove\npack map\n\nleave at 7"
	const d = line_diff(a, b)
	assert.deepEqual(d, [
		[" ", "# Trip"],
		[" ", ""],
		[" ", "pack tent"],
		[" ", "pack stove"],
		["+", "pack map"],
		[" ", ""],
		["-", "leave at 6"],
		["+", "leave at 7"],
	])
	assert.deepEqual(diff_counts(d), { gone: 1, came: 2 })
	assert.equal(change_line(d), "+2 −1 lines")
	assert.equal(change_line(line_diff("a", "a")), "Nothing changed.")
	assert.equal(change_line(line_diff("a", "a\nb")), "+1 line")
	// Empty text is zero lines, like the server's diff
	assert.deepEqual(line_diff("", "one"), [["+", "one"]])
	assert.deepEqual(line_diff("one", ""), [["-", "one"]])
	assert.deepEqual(line_diff(undefined, undefined), [])
})

test("a middle too big to compare shows as one block out and one in", () => {
	const a = Array.from({ length: 50 }, (_, i) => `a${i}`).join("\n")
	const b = Array.from({ length: 50 }, (_, i) => `b${i}`).join("\n")
	const d = line_diff(`same\n${a}\nsame`, `same\n${b}\nsame`, 100)
	assert.deepEqual(d[0], [" ", "same"])
	assert.deepEqual(d.at(-1), [" ", "same"])
	assert.deepEqual(diff_counts(d), { gone: 50, came: 50 })
	assert.equal(d[1][0], "-")
	assert.equal(d[51][0], "+")
})

test("a folded diff shows the changes with a little context and counts the rest", () => {
	const lines = Array.from({ length: 12 }, (_, i) => `l${i}`)
	const a = lines.join("\n")
	const b = [...lines.slice(0, 6), "new", ...lines.slice(6)].join("\n")
	const folded = fold_diff(line_diff(a, b), 2)
	assert.deepEqual(folded, [
		["…", 4],
		[" ", "l4"],
		[" ", "l5"],
		["+", "new"],
		[" ", "l6"],
		[" ", "l7"],
		["…", 4],
	])
	assert.deepEqual(fold_diff(line_diff(a, a)), [], "nothing changed, nothing to show")
})

test("a delete's receipt names what the trash says landed, and only that is undoable", () => {
	const r = receipt_of(["konud_gabov", "lusab_babad", "dabab_babab", "konud_gabov"], trash, 7)
	assert.equal(r.key, "7:konud_gabov,lusab_babad,dabab_babab")
	assert.equal(r.rows.length, 3, "an id counted once")
	assert.deepEqual(r.rows[0], { id: "konud_gabov", n: 0, title: "Trip" })
	assert.deepEqual(r.rows[2], { id: "dabab_babab", gone: true })
	assert.deepEqual(
		undo_rows(r).map((x) => x.id),
		["konud_gabov", "lusab_babad"],
	)
	// The trash couldn't be read: the receipt still counts the delete
	const blind = receipt_of(["konud_gabov"], undefined, 8)
	assert.equal(undo_rows(blind).length, 0)
	assert.equal(deleted_line(blind), "Deleted konud_gabov")
})

test("the receipt's sentence: the title in quotes, or the count", () => {
	assert.equal(deleted_line(receipt_of(["konud_gabov"], trash)), 'Deleted "Trip"')
	assert.equal(deleted_line(receipt_of(["lusab_babad"], trash)), "Deleted lusab_babad")
	assert.equal(deleted_line(receipt_of(["konud_gabov", "lusab_babad"], trash)), "Deleted 2 notes")
	assert.equal(back_line([trash[0]]), '"Trip" is back.')
	assert.equal(back_line([trash[0], trash[1]]), "2 notes are back.")
	assert.equal(back_line([]), "Nothing came back.")
})

test("receipts stack newest first and never more than a few; Got it drops one", () => {
	let list = []
	for (let i = 0; i < RECEIPTS_MAX + 2; i++)
		list = receipts_add(list, receipt_of([`id${i}`], [], i))
	assert.equal(list.length, RECEIPTS_MAX)
	assert.equal(list[0].at, RECEIPTS_MAX + 1, "newest first")
	const key = list[1].key
	const after = receipts_drop(list, key)
	assert.equal(after.length, RECEIPTS_MAX - 1)
	assert.ok(!after.some((r) => r.key === key))
})

test("an undo settles the receipt: what came back leaves it, an emptied one leaves the page", () => {
	const two = receipt_of(["konud_gabov", "lusab_babad"], trash, 1)
	const other = receipt_of(["konud_gabov"], trash, 2)
	let list = receipts_add(receipts_add([], two), other)
	// One of two came back (the second failed): the receipt stays for it
	list = receipts_settle(list, two.key, ["konud_gabov"])
	assert.equal(list.length, 2)
	assert.deepEqual(
		list.find((r) => r.key === two.key).rows.map((x) => x.id),
		["lusab_babad"],
	)
	// Both back: gone from the page, the other receipt untouched
	list = receipts_settle(list, two.key, ["lusab_babad"])
	assert.deepEqual(
		list.map((r) => r.key),
		[other.key],
	)
	// A receipt whose only rows couldn't be restored leaves too
	const blind = receipt_of(["dabab_babab"], [], 3)
	assert.deepEqual(receipts_settle([blind], blind.key, []), [])
})
