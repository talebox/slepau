/**
 * The drawer's search, held without a browser: the query, the ticket that
 * makes only the newest answer count, the cursor, and where a row's match is
 * (`lib/search.js`) — plus the name an export lands under (`lib/export_md.js`,
 * which the box names the same way in its own header).
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { clean, latest, step, find, split, has_query, is_answered, search_key } from "./lib/search.js"
import { file_name, href } from "./lib/export_md.js"

// ── What goes on the wire ──────────────────────────────────────────────
test("a query is trimmed, and whitespace is nothing to look for", () => {
	assert.equal(clean("  lake  "), "lake")
	assert.equal(clean("lake photo"), "lake photo")
	assert.equal(clean(""), "")
	assert.equal(clean("   "), "")
	assert.equal(clean(null), "")
	assert.equal(clean(undefined), "")
})

test("only the newest ask counts", () => {
	const tickets = latest()
	const first = tickets.take()
	assert.ok(tickets.current(first))
	// A keystroke later: the older ask is nobody's business any more.
	const second = tickets.take()
	assert.ok(!tickets.current(first), "the answer already in flight is dropped")
	assert.ok(tickets.current(second))
})

// ── The cursor ─────────────────────────────────────────────────────────
test("the cursor walks the rows and never leaves them", () => {
	assert.equal(step(-1, 3, 1), 0, "the first row is where Enter starts")
	assert.equal(step(0, 3, 1), 1)
	assert.equal(step(2, 3, 1), 2, "no wrap off the end")
	assert.equal(step(0, 3, -1), 0, "no wrap off the top")
	assert.equal(step(1, 3, -1), 0)
	assert.equal(step(0, 0, 1), -1, "nothing to stand on")
})

// ── Where the match is ─────────────────────────────────────────────────
test("a match is found whatever the case, and cut back out of the text", () => {
	assert.deepEqual(find("the Lake photo", "lake"), { start: 4, end: 8 })
	// The box's excerpt is the title or a message; a query that isn't in the
	// string is no match at all, never a whole-string highlight.
	assert.equal(find("the lake photo", "zebra"), null)
	assert.equal(find("the lake photo", ""), null)
	assert.equal(find("", "lake"), null)
	// The last word of a message: the walk ends on the text's own end.
	assert.deepEqual(find("a lake", "lake"), { start: 2, end: 6 })
})

test("a fold longer than its character still cuts on a character boundary", () => {
	// 'İ'.toLowerCase() is two characters; the match must not split it.
	const text = "İstanbul"
	const at = find(text, "stan")
	assert.equal(text.slice(at.start, at.end), "stan")
	// And an accent that folds one-for-one.
	const accented = "un café très fort"
	const cafe = find(accented, "CAFÉ")
	assert.equal(accented.slice(cafe.start, cafe.end), "café")
})

test("a row's text splits into before, match and after", () => {
	assert.deepEqual(split("the lake photo", "LAKE"), {
		before: "the ",
		hit: "lake",
		after: " photo",
	})
	// The snippet the box framed: the match is inside it, so it is picked out.
	assert.deepEqual(split("…in there, somewhere…", "there"), {
		before: "…in ",
		hit: "there",
		after: ", somewhere…",
	})
	// No match is one piece — the row shows the whole text, plainly.
	assert.deepEqual(split("…a snippet the query is not in…", "zebra"), {
		before: "…a snippet the query is not in…",
		hit: "",
		after: "",
	})
})

// ── The highlight follows the one matching rule ────────────────────────
test("a multi-word query highlights the first word the box matched, not the phrase", () => {
	// The words-apart case: there is no literal "stale bread" to underline,
	// so the drawer marks the first word the box's own rule found.
	assert.deepEqual(split("the stale loaf, and the bread", "stale bread"), {
		before: "the ",
		hit: "stale",
		after: " loaf, and the bread",
	})
	// And a word the text does not hold is no match at all.
	assert.equal(find("the stale loaf", "zebra"), null)
})

// ── The name an export lands under ─────────────────────────────────────
test("an export is named for the chat, never for a path", () => {
	assert.equal(file_name("the lake photo"), "the lake photo.md")
	assert.equal(file_name("  Groceries  "), "Groceries.md")
	assert.equal(file_name("../../etc/passwd"), "etcpasswd.md")
	assert.equal(file_name('a"quoted" name'), "aquoted name.md")
	assert.equal(file_name("Café notes"), "Caf notes.md")
	assert.equal(file_name("日本語"), "chat.md", "nothing left is chat")
	assert.equal(file_name(""), "chat.md")
	assert.equal(file_name(null), "chat.md")
	assert.equal(file_name("..."), "chat.md")

	// A long title is cut, and the cut never leaves an edge the name cannot
	// end on — the box's own rule (`ends.rs::export_name`), to the character.
	const long = file_name("a".repeat(200))
	assert.equal(long, `${"a".repeat(60)}.md`)
	assert.ok(file_name("b".repeat(59) + "   ...   more").length <= 63)
})

test("the export door is one url, and it is the id's own", () => {
	assert.equal(href("babab_dabab"), "/tavla/conversations/babab_dabab/export")
})

// ── the drawer's predicate and keymap, as a rule (§3g) ─────────────────

test("a query in the box means results; an empty list is 'nothing matches' only after an answer", () => {
	assert.equal(has_query("lake"), true)
	assert.equal(has_query("   "), false, "whitespace is nothing to look for")
	assert.equal(has_query(""), false)
	assert.equal(has_query(null), false)

	assert.equal(is_answered("lake", "lake"), true, "the answer on screen is this query's")
	assert.equal(is_answered("lake ", "lake"), true, "both sides are the query the box hears")
	assert.equal(is_answered("lake", "river"), false, "an answer to a query typed past is nobody's")
	assert.equal(is_answered("lake", ""), false, "the ask is still out")
	assert.equal(is_answered("", ""), false, "no query, no results to answer")
})

test("the keymap is one rule: Escape clears, the arrows move, Enter opens", () => {
	const hits = [{ id: "a" }, { id: "b" }]
	assert.equal(search_key("Escape", [], 0), "clear", "Escape leaves the search, hits or no hits")
	assert.equal(search_key("Enter", [], 0), null, "nothing to open: the input's own key")
	assert.equal(search_key("ArrowDown", hits, 0), "down")
	assert.equal(search_key("ArrowUp", hits, 1), "up")
	assert.equal(search_key("Enter", hits, 1), "open")
	assert.equal(search_key("a", hits, 0), null, "typing is the input's own business")
	assert.equal(search_key("ArrowDown", [], 0), null, "a list that never answered moves nothing")
	// The cursor only `step` moves never leaves the list, so Enter always stands
	// on a hit — the dead `?? hits[0]` answered a state that cannot exist (§4).
	assert.equal(step(0, 2, -1), 0)
	assert.equal(step(1, 2, 1), 1)
})
