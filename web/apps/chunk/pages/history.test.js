/**
 * The undo window's logic (docs/timeline.md Phase 3, "chunk trash +
 * history"): which step a row restores by, how a step reads, and what changed
 * between two texts.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import {
	KEEP,
	WINDOW_DAYS,
	WINDOW_LINE,
	TRASH_LINE,
	step_of,
	restore_path,
	name_of,
	quoted,
	step_line,
	changer,
	newer_of,
	line_diff,
	fold_diff,
	diff_counts,
	change_line,
	same_step,
	rekeyed,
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

/**
 * The two numbers are the server's (`db::history`'s `KEEP` and
 * `WINDOW_SECS`); a page that says 32 while the box keeps 16 is a lie in
 * the one line about the window. So the source is read, not trusted.
 */
test("the window the page says is the window history.rs keeps", () => {
	const src = readFileSync(
		new URL("../../../../slepau/chunk/src/db/history.rs", import.meta.url),
		"utf8",
	)
	assert.match(src, new RegExp(`pub const KEEP: usize = ${KEEP};`))
	assert.match(src, new RegExp(`pub const WINDOW_SECS: u64 = ${WINDOW_DAYS} \\* 24 \\* 3600;`))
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

// ── the listing moves under the page ────────────────────────────────────
//
// Steps are numbered from the newest, so a write that lands while the
// history page is open renumbers every one of them: what was step n is
// step n+1 now. A text fetched under the old number would then show under
// another step's label, with "Restore this" aimed at that other step.

const listing = [
	{ id: "konud_gabov", n: 0, at: 300, modified: 250, by: "anna", bytes: 40 },
	{ id: "konud_gabov", n: 1, at: 250, modified: 200, by: "john", bytes: 38 },
	{ id: "konud_gabov", n: 2, at: 200, modified: 100, by: "john", bytes: 12 },
]
/** A write landed: one more step in front, every number one on */
const landed = [
	{ id: "konud_gabov", n: 0, at: 400, modified: 300, by: "anna", bytes: 44 },
	...listing.map((s) => ({ ...s, n: s.n + 1 })),
]

test("a write that lands while a step is open renumbers the steps, and what was fetched under the old numbers is dropped", () => {
	assert.equal(same_step(listing[1], landed[2]), true, "the same step, one number on")
	assert.equal(same_step(listing[1], landed[1]), false, "the number stayed, the step didn't")
	const values = { 1: "v1", 2: "v2" }
	// Nothing moved: everything stays, the very same object
	assert.equal(rekeyed(values, listing, listing), values)
	// A write landed: every number now names another step
	assert.deepEqual(rekeyed(values, listing, landed), {})
	// The oldest fell out of the window: the numbers in front still hold
	assert.deepEqual(rekeyed(values, listing, listing.slice(0, 2)), { 1: "v1" })
	assert.deepEqual(rekeyed({ 0: true }, undefined, listing), {}, "nothing to compare against, nothing kept")
})

// ── The history page with no box (docs/offline.md) ─────────────────────
// The listing is one HTTP read (`GET /chunk/history/{id}`), so the app's
// mirror never answered it. With no box the page said "Couldn't load the
// history — 503 Couldn't reach your family's boxes: …" and left "Asking the
// server…" underneath when the socket answer didn't come. Offline is the
// core's own 503 (`@utils/network`'s `is_offline`): one sentence, and stop.
const page = readFileSync(new URL("./History.svelte", import.meta.url), "utf8")

test("the history page says 'no box' once instead of the wire's sentence", () => {
	assert.match(page, /import \{ fetchE, is_offline \} from "@utils\/network"/)
	assert.match(page, /import Offline from "@comps\/Offline\.svelte"/)
	assert.match(page, /else if \(is_offline\(e\)\) offline = true;/)
	assert.match(page, /\{#if offline\}\s*<Offline \/>\s*\{:else if problem\}/)
	// A refused version read offline is not news the page already said.
	assert.match(page, /if \(!is_offline\(e\)\)\s*notifications\.addError\(`Couldn't read that version/)
})
