/**
 * The touch editor's logic (`docs/notes.md`, "The touch editor"): what an
 * editor opens on, what a save sends, and which notes the picker may offer —
 * held without a DOM, like the rest of the page logic here.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import {
	candidates,
	chip_label,
	descendants_of,
	fields_of,
	parents_of,
	patch_of,
	rejection_of,
	row_title,
	same_fields,
	seed_of,
	snapshot_of,
	titles_of,
} from "./fields.js"

/** A view, in the shape `ChunkView` sends: fields, and the version hash */
const view = (title, body, parents = [], hash = "h1") => ({
	props: { title, parents },
	body,
	value_hash: hash,
})

test("a view's fields are what an editor opens on", () => {
	assert.deepEqual(fields_of(view("Trip", "pack socks\n", ["babab_dabab"])), {
		title: "Trip",
		// The view's body is the value's body *region*, terminator and all
		// (`plain_note`: `"# Trip\n\nPack socks\n"` reads back as
		// `"Pack socks\n"`); the editor holds the writer's text.
		body: "pack socks",
		parents: ["babab_dabab"],
	})
	// A note with no parents carries no `parents` prop at all
	assert.deepEqual(fields_of(view("Trip", "")).parents, [])
	assert.deepEqual(fields_of(undefined), { title: "", body: "", parents: [] })
	assert.deepEqual(parents_of({ props: { parents: ["a", 3, ""] } }), ["a"])
})

test("the body's frame newline comes off — exactly one", () => {
	// `notci/src/note.rs`'s `layout` ends the body region at the blank line
	// that sets the block off, so the last body line's own terminator rides in
	// the view's body. It is the frame's, not the writer's: `build` and
	// `set_body` write it back for a body whose last line has none.
	assert.equal(fields_of(view("Trip", "Pack socks\n")).body, "Pack socks")
	// No terminator: untouched
	assert.equal(fields_of(view("Trip", "Pack socks")).body, "Pack socks")
	// A deliberate blank line at the end is the body's, and keeps all but the
	// frame's one newline
	assert.equal(fields_of(view("Trip", "Pack socks\n\n")).body, "Pack socks\n")
	// An empty body has no frame newline to take
	assert.equal(fields_of(view("Trip", "")).body, "")
	assert.equal(fields_of(view("Trip", undefined)).body, "")
})

test("the fields a save sends come back the same from the box's view", () => {
	// The round trip the box makes: the editor's body — the writer's own text —
	// goes out in a patch, `write_body` frames it, and the view it echoes
	// carries the frame newline, which `fields_of` takes off again. So the
	// writer's own save is never a value change in their control, and `dirty()`
	// reads clean after it.
	const opened = fields_of(view("Trip", "Pack socks\n"))
	const sent = patch_of(opened, "h1")
	assert.equal(sent.body, "Pack socks")
	const echoed = fields_of(view("Trip", `${sent.body}\n`, [], "h2"))
	assert.deepEqual(echoed, opened)
	assert.ok(same_fields(echoed, opened), "a save's own echo leaves the editor clean")
})

test("the same fields are the same fields, order included", () => {
	const a = fields_of(view("T", "b", ["x", "y"]))
	assert.ok(same_fields(a, fields_of(view("T", "b", ["x", "y"]))))
	assert.ok(!same_fields(a, fields_of(view("T", "b", ["y", "x"]))), "text order")
	assert.ok(!same_fields(a, fields_of(view("T ", "b", ["x", "y"]))))
	assert.ok(!same_fields(a, fields_of(view("T", "b c", ["x", "y"]))))
	// The frame newline is not a field difference: `"b\n"` opens on `"b"`
	assert.ok(same_fields(a, fields_of(view("T", "b\n", ["x", "y"]))))
	assert.ok(!same_fields(undefined, a))
})

test("a snapshot is a value: a keystroke must not move it", () => {
	const live = fields_of(view("Trip", "pack socks\n", ["babab_dabab"]))
	const snapshot = snapshot_of(live)
	// The editor's title is `bind:value`, which Svelte compiles into an
	// in-place write (`fields.title = this.value` — the audit's CH-4), so the
	// object an editor holds *is* the live one. A "what the server last
	// confirmed" that aliased it would move with the next keystroke, and
	// `dirty()` — the value comparison above — would never see one: it would
	// compare the fields with themselves and send nothing.
	live.title = "Trip "
	live.body = "pack socks\nand a map"
	live.parents.push("kajad_dokot")
	assert.deepEqual(snapshot, {
		title: "Trip",
		body: "pack socks",
		parents: ["babab_dabab"],
	})
	assert.ok(!same_fields(live, snapshot), "a keystroke makes the editor dirty")
	// A copy all the way down: the array is the snapshot's own
	assert.notEqual(snapshot.parents, live.parents)
	// Absent fields normalize like `fields_of`'s
	assert.deepEqual(snapshot_of(undefined), { title: "", body: "", parents: [] })
})

test("a patch carries every field, and the base only when there is one", () => {
	const fields = { title: "Trip", body: "pack socks\n", parents: ["babab_dabab"] }
	assert.deepEqual(patch_of(fields, "abc"), {
		title: "Trip",
		body: "pack socks\n",
		parents: ["babab_dabab"],
		base: "abc",
	})
	// No base: a birth, which is exactly what a note the box hasn't answered
	// for yet is (`slepau/chunk`'s `Patch`)
	assert.deepEqual(patch_of(fields), {
		title: "Trip",
		body: "pack socks\n",
		parents: ["babab_dabab"],
	})
	assert.equal("base" in patch_of(fields, ""), false, "an empty base is no base")
	// **All three, never a delta**: a queued run of saves coalesces on the
	// resource and the newest value wins (`client/src/journal.rs`), so a
	// patch that named only what changed would drop an earlier save's field.
	assert.deepEqual(Object.keys(patch_of(fields)).sort(), ["body", "parents", "title"])
})

test("a rejected save: a give-up goes again, a refusal stands", () => {
	// The socket's own sentences (`@stores/socket`'s reply timer and detach)
	// are not the server saying no: the fields stay and the save is retried
	// (`pages/autosave.js` is the same rule for the raw textarea).
	for (const give_up of ["Request timed out", "Connection released", undefined, null])
		assert.equal(rejection_of(give_up), "resend", String(give_up))
	// A refusal names the base: our own create landed between the keystroke
	// and the save (`Patch::apply`: "an edit needs the base it was made
	// against"). One re-read decides that race, and only the first refusal
	// gets it — one race, not a session.
	const sentence = "babab_dabab is already here, so an edit needs the base it was made against."
	assert.equal(rejection_of(sentence), "reread")
	assert.equal(rejection_of(sentence, { retried: true }), "refuse")
	// The server's other sentences stand as they are
	assert.equal(rejection_of("no access"), "refuse")
	assert.equal(rejection_of("NotFoundException"), "refuse")
})

test("a note's own draft is the seed; another note's is not", () => {
	const draft = {
		id: "babab_dabab",
		fields: { title: "T", body: "b", parents: ["losab_badub"] },
	}
	const seed = seed_of(draft, "babab_dabab")
	assert.deepEqual(seed, draft.fields)
	// **The seed is a copy, not the draft's own object.** `FieldEditor` aliases
	// it (`export let fields = seed ?? …`) and its title is `bind:value`, an
	// *in-place* write (`fields.title = this.value`): a seed that were
	// `draft$.fields` itself would let one keystroke into a freshly opened
	// editor rewrite the draft while it stands — the same trap `snapshot_of`
	// closed in the editor, one layer out. Nothing re-reads the draft today;
	// the copy is what keeps that true.
	assert.notEqual(seed, draft.fields, "a value of its own")
	seed.title = "T "
	seed.body = "and a map"
	seed.parents.push("kajad_dokot")
	assert.deepEqual(draft.fields, { title: "T", body: "b", parents: ["losab_badub"] })
	assert.notEqual(seed.parents, draft.fields.parents, "a copy all the way down")
	// `Edit.svelte`'s gate is `value || view || seed`: a draft for a different
	// id must not open this note on someone else's words
	assert.equal(seed_of(draft, "kajad_dokot"), undefined)
	assert.equal(seed_of(undefined, "babab_dabab"), undefined)
	// …and two absences are not a match: the editor with neither a draft nor
	// an id (`Edit.svelte`'s reactive seed) used to step into `draft.fields`
	// and throw `can't access property "fields", draft is undefined`
	assert.equal(seed_of(undefined, undefined), undefined)
	assert.equal(seed_of(draft, undefined), undefined, "a note with no id is nobody's draft")
	assert.equal(seed_of(null, null), undefined)
})

test("a row is called by its title field, never by a parsed line", () => {
	assert.equal(row_title({ id: "x", props: { title: "Trip" }, body: "b" }), "Trip")
	// A Notes row carries no props: the opening of the excerpt it does carry
	assert.equal(row_title({ id: "x", body: "pack socks\nand a map" }), "pack socks")
	assert.equal(row_title({ id: "x", value: "an excerpt" }), "an excerpt")
	assert.equal(row_title({ id: "babab_dabab" }), "babab_dabab")
	assert.equal(row_title({ id: "x", props: { title: "  " }, body: "  " }), "x")
})

test("the picker offers search first, then notes, then around me", () => {
	const notes = [
		{ id: "a", body: "the first note" },
		{ id: "b", body: "the second note" },
	]
	const around = [{ id: "c", props: { title: "Around me" } }]
	const hits = [{ id: "d", props: { title: "Found it" } }]

	// Nothing typed: notes first (cached, offline-safe), then the graph
	assert.deepEqual(
		candidates({ notes, around }).map((c) => c.id),
		["a", "b", "c"],
	)
	// Typing: the search's answer leads — it is the one list that knows
	// what was asked — and the rows already held fill in behind it
	assert.deepEqual(
		candidates({ notes, around, hits, query: "found" }).map((c) => c.id),
		["d"],
	)
	assert.deepEqual(
		candidates({ notes, around, hits: [], query: "second" }).map((c) => c.id),
		["b"],
	)
	// Ids answer too: they are names a person reads back
	assert.deepEqual(
		candidates({ notes, query: "a" }).map((c) => c.id),
		["a"],
	)
})

test("the picker never offers this note, or a parent it already has", () => {
	const notes = [{ id: "a" }, { id: "self" }, { id: "b" }]
	assert.deepEqual(
		candidates({ notes, self: "self", exclude: ["b"] }).map((c) => c.id),
		["a"],
	)
	// …and never the same note twice
	assert.deepEqual(
		candidates({ notes: [{ id: "a" }, { id: "a", props: { title: "again" } }] }).map(
			(c) => c.id,
		),
		["a"],
	)
	// A picker that can grow past a screen is a list
	assert.equal(candidates({ notes: Array.from({ length: 40 }, (_, i) => ({ id: `n${i}` })) }).length, 8)
})

test("around me is what hangs off this note", () => {
	const graph = [
		{ id: "me" },
		[
			[{ id: "child", props: { title: "Child" } }, [[{ id: "grand" }]]],
			[{ id: "other" }],
		],
	]
	assert.deepEqual(
		descendants_of(graph).map((n) => n.id),
		["child", "grand", "other"],
	)
	assert.deepEqual(descendants_of(undefined), [])
	assert.deepEqual(descendants_of([]), [])
})

test("titles we know, by id — chips and rows say what they can", () => {
	const known = titles_of([{ id: "a", props: { title: "Trip" } }, { id: "b", body: "words" }])
	assert.equal(known.get("a"), "Trip")
	assert.equal(known.get("b"), "words")
	assert.equal(known.get("c"), undefined)
	assert.deepEqual(chip_label("a", known), { id: "a", title: "Trip" })
	assert.deepEqual(chip_label("c", known), { id: "c", title: undefined })
})
