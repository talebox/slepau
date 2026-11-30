/**
 * The touch editor's logic (`docs/notes.md`, "The touch editor"): what an
 * editor opens on, what a save sends, and which notes the picker may offer —
 * held without a DOM, like the rest of the page logic here.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import {
	access_of,
	body_to_box,
	can_edit_structure,
	can_write,
	candidates,
	chip_label,
	descendants_of,
	fields_of,
	fit_run,
	level_of,
	level_short,
	next_level,
	parents_of,
	patch_of,
	PUBLIC_HINT,
	rejection_of,
	row_title,
	same_access,
	same_fields,
	seed_of,
	share_names,
	shares_in_order,
	snapshot_of,
	still_queued,
	titles_of,
	write_denied_sentence,
} from "./fields.js"

/** A view, in the shape `ChunkView` sends: fields, and the version hash */
const view = (title, body, parents = [], hash = "h1", access = []) => ({
	props: { title, parents, access },
	body,
	value_hash: hash,
})

/** **The box's framing**, as `notci/src/note.rs`'s `write_body` does it: the
 *  stored body region terminates the last line — "a body whose last line has
 *  no terminator gets one" — and leaves a body that already ends in a newline
 *  byte for byte. This is what a view hands back. */
const stored = (body) => (body && !body.endsWith("\n") ? `${body}\n` : body)

test("a view's fields are what an editor opens on", () => {
	assert.deepEqual(fields_of(view("Trip", "pack socks\n", ["babab_dabab"])), {
		title: "Trip",
		// The view's body is the value's body *region*, terminator and all
		// (`plain_note`: `"# Trip\n\nPack socks\n"` reads back as
		// `"Pack socks\n"`); the editor holds the writer's text.
		body: "pack socks",
		parents: ["babab_dabab"],
		access: [],
	})
	// A note with no parents carries no `parents` prop at all
	assert.deepEqual(fields_of(view("Trip", "")).parents, [])
	assert.deepEqual(fields_of(undefined), {
		title: "",
		body: "",
		parents: [],
		access: [],
	})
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
	const echoed = fields_of(view("Trip", stored(sent.body), [], "h2"))
	assert.deepEqual(echoed, opened)
	assert.ok(same_fields(echoed, opened), "a save's own echo leaves the editor clean")
})

test("two newlines at the end are not one (the owner, 2026-10-06)", () => {
	// The writer pressed Enter twice and a blank line landed at the body's
	// end. The save hands the box the writer's own newline plus the frame's,
	// and the echo — the view of what it wrote — must read back as the very
	// same fields. Before `patch_of` handed the frame back, the region ended
	// in the writer's two newlines, `fields_of` took one for the frame's, and
	// the control was assigned a shorter body with the caret a line up.
	const fields = { title: "Trip", body: "Pack socks\n\n", parents: [], access: [] }
	const sent = patch_of(fields, "h1")
	const echo = fields_of(view("Trip", stored(sent.body), [], "h2"))
	assert.deepEqual(echo, fields)
	assert.ok(same_fields(echo, fields), "an echo of the writer's own words is no change")
})

test("the read and the write are inverse across the frame newline", () => {
	// A body with no final newline: the box's own frame is the terminator, so
	// the write hands it over untouched and the save is byte-neutral.
	assert.equal(body_to_box("Pack socks"), "Pack socks")
	const plain = fields_of(view("Trip", "Pack socks\n"))
	assert.equal(plain.body, "Pack socks")
	assert.equal(patch_of(plain, "h1").body, "Pack socks")
	assert.equal(stored(patch_of(plain, "h1").body), "Pack socks\n")

	// A body the writer ended with a blank line: the region is the writer's
	// newline plus the frame's, the write hands the writer's own plus one
	// more, and the round trip lands the bytes it read — the writer's blank
	// line survives, and an unchanged save changes no byte.
	assert.equal(body_to_box("Pack socks\n"), "Pack socks\n\n")
	const blank = fields_of(view("Trip", "Pack socks\n\n"))
	assert.equal(blank.body, "Pack socks\n")
	const sent = patch_of(blank, "h1")
	assert.equal(sent.body, "Pack socks\n\n", "the write re-frames the writer's blank line")
	assert.equal(stored(sent.body), "Pack socks\n\n", "an unchanged save changes no byte")
	assert.deepEqual(fields_of(view("Trip", stored(sent.body))), blank)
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
		access: [],
	})
	assert.ok(!same_fields(live, snapshot), "a keystroke makes the editor dirty")
	// A copy all the way down: the array is the snapshot's own
	assert.notEqual(snapshot.parents, live.parents)
	// Absent fields normalize like `fields_of`'s
	assert.deepEqual(snapshot_of(undefined), {
		title: "",
		body: "",
		parents: [],
		access: [],
	})
})

test("a patch carries every field, and the base only when there is one", () => {
	const fields = { title: "Trip", body: "pack socks\n", parents: ["babab_dabab"] }
	// The body goes out through `body_to_box`: a writer's body ending in a
	// newline is handed the frame's as one more, so the box stores the
	// writer's blank line rather than reading it as the frame's terminator.
	assert.deepEqual(patch_of(fields, "abc"), {
		title: "Trip",
		body: "pack socks\n\n",
		parents: ["babab_dabab"],
		access: [],
		base: "abc",
	})
	// No base: a birth, which is exactly what a note the box hasn't answered
	// for yet is (`slepau/chunk`'s `Patch`)
	assert.deepEqual(patch_of(fields), {
		title: "Trip",
		body: "pack socks\n\n",
		parents: ["babab_dabab"],
		access: [],
	})
	assert.equal("base" in patch_of(fields, ""), false, "an empty base is no base")
	// **All four, never a delta**: a queued run of saves coalesces on the
	// resource and the newest value wins (`client/src/journal.rs`), so a
	// patch that named only what changed would drop an earlier save's field.
	assert.deepEqual(Object.keys(patch_of(fields)).sort(), [
		"access",
		"body",
		"parents",
		"title",
	])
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
		fields: { title: "T", body: "b", parents: ["losab_badub"], access: [] },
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
	assert.deepEqual(draft.fields, {
		title: "T",
		body: "b",
		parents: ["losab_badub"],
		access: [],
	})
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
	// No title to carry — a value whose line 1 is no heading: the opening of
	// the excerpt it does carry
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

test("an expanded access set collapses to the highest per user", () => {
	// `nina a` reaches a view as three rows (`extract_access`: `a` implies
	// `w` and `r`); the editor holds one per person, at the top of them.
	assert.deepEqual(
		access_of({
			props: {
				access: [
					{ user: "nina", access: "Read" },
					{ user: "nina", access: "Admin" },
					{ user: "nina", access: "Write" },
					{ user: "poca", access: "Read" },
				],
			},
		}),
		[
			{ user: "nina", access: "Admin" },
			{ user: "poca", access: "Read" },
		],
	)
	// …and the collapsed set is what the editor opens on
	assert.deepEqual(
		fields_of(view("T", "", [], "h1", [{ user: "nina", access: "Write" }])).access,
		[{ user: "nina", access: "Write" }],
	)
	assert.deepEqual(access_of(undefined), [])
})

test("a level change is a change; a re-order is not", () => {
	const fields = (access) => ({ title: "T", body: "b", parents: [], access })
	assert.ok(
		same_fields(
			fields([{ user: "nina", access: "Read" }]),
			fields([{ user: "nina", access: "Read" }]),
		),
	)
	// The box sends the expanded set in a `HashSet`'s order, so an order that
	// mattered would call every reopen dirty
	assert.ok(
		same_fields(
			fields([
				{ user: "nina", access: "Read" },
				{ user: "poca", access: "Read" },
			]),
			fields([
				{ user: "poca", access: "Read" },
				{ user: "nina", access: "Read" },
			]),
		),
		"a re-order is not a change",
	)
	assert.ok(
		!same_fields(
			fields([{ user: "nina", access: "Read" }]),
			fields([{ user: "nina", access: "Write" }]),
		),
		"a level is",
	)
	assert.ok(
		!same_fields(fields([{ user: "nina", access: "Read" }]), fields([])),
		"adding is",
	)
})

test("access is a set of pairs: a re-order is not a change, a level or a user is", () => {
	const pair = (user, access) => ({ user, access })
	// The box's prop arrives in a `HashSet`'s own order, so an order that
	// mattered would call every reopen dirty
	assert.equal(
		same_access(
			[pair("nina", "Read"), pair("poca", "Read")],
			[pair("poca", "Read"), pair("nina", "Read")],
		),
		true,
		"a re-order is not a change",
	)
	assert.equal(same_access([pair("nina", "Read")], [pair("nina", "Write")]), false, "a level is")
	assert.equal(same_access([pair("nina", "Read")], [pair("poca", "Read")]), false, "a user swap is")
	// nothing on both sides is the same set — a queued patch naming no access
	assert.equal(same_access([], []), true)
	assert.equal(same_access(undefined, []), true)
})

test("patch_of names the access it holds, collapsed", () => {
	const expanded = fields_of(
		view("T", "b", [], "h1", [
			{ user: "nina", access: "Admin" },
			{ user: "nina", access: "Write" },
			{ user: "nina", access: "Read" },
			{ user: "poca", access: "Read" },
		]),
	)
	assert.deepEqual(expanded.access, [
		{ user: "nina", access: "Admin" },
		{ user: "poca", access: "Read" },
	])
	assert.deepEqual(patch_of(expanded, "h1").access, [
		{ user: "nina", access: "Admin" },
		{ user: "poca", access: "Read" },
	])
})

test("the share picker offers the names the rows hold, plus public and free text", () => {
	const options = share_names({
		view: { props: { access: [{ user: "nina", access: "Read" }] }, owner: "john" },
		notes: [{ owner: "sara" }],
		around: [{ props: { access: [{ user: "poca", access: "Read" }] } }],
	})
	assert.deepEqual(
		options.map((o) => o.name),
		["nina", "john", "sara", "poca", "public"],
	)
	// The names already standing as chips are not offered twice
	assert.deepEqual(
		share_names({
			view: { props: { access: [{ user: "nina", access: "Read" }] } },
			exclude: ["nina"],
		}).map((o) => o.name),
		["public"],
	)
	// `public` earns its honest line, and nothing else does — a link is all it
	// answers to, said once (the rail's own "Copy Static Page Link" is where
	// the link comes from, `Edit.svelte`, and the picker does not repeat it).
	assert.equal(options.find((o) => o.name === "public").hint, PUBLIC_HINT)
	assert.equal(PUBLIC_HINT, "Anyone with the link")
	assert.equal(options.find((o) => o.name === "nina").hint, undefined)
	// Filtered by what is typed …
	assert.deepEqual(
		share_names({ notes: [{ owner: "sara" }], query: "sa" }).map((o) => o.name),
		["sara"],
	)
	// … and a name nobody has mentioned is still offerable: the box decides
	assert.deepEqual(
		share_names({ notes: [], query: "kajad_dokot" }).map((o) => o.name),
		["kajad_dokot"],
	)
	// The household's roster leads, and a member the notes never named is
	// still findable (auth's own `GET /auth/fed` people, handed in as data)
	assert.deepEqual(
		share_names({
			members: [{ user: "milo" }, { user: "nina" }],
			view: { props: { access: [{ user: "nina", access: "Read" }] }, owner: "john" },
		}).map((o) => o.name),
		["milo", "nina", "john", "public"],
	)
	// …and `exclude` still rules a roster name already standing as a chip
	assert.deepEqual(
		share_names({ members: ["milo"], exclude: ["milo"] }).map((o) => o.name),
		["public"],
	)
	// The query filters the roster too
	assert.deepEqual(
		share_names({ members: ["milo", "nina"], query: "mil" }).map((o) => o.name),
		["milo"],
	)
	// **No cap**: a household of twenty is offered whole — the menu scrolls,
	// nothing is silently dropped (…plus `public`)
	assert.equal(
		share_names({ members: Array.from({ length: 20 }, (_, i) => `p${i}`) }).length,
		21,
	)
})

test("a level's short spelling, and the tap that cycles it", () => {
	assert.equal(level_short("Read"), "r")
	assert.equal(level_short("Write"), "w")
	assert.equal(level_short("Admin"), "a")
	assert.equal(next_level("Read"), "Write")
	assert.equal(next_level("Write"), "Admin")
	assert.equal(next_level("Admin"), "Read")
})

// ── the box's fence, read from the view (2026-10-06) ─────────────────────
// `slepau/chunk/src/db/dbchunk.rs::try_clone_to`: the owner may change
// anything; an `Admin` may too (but must stay one); a `Write` may change the
// note's writing — title and body — and not its access or parents, which the
// box refuses by name; anyone else may change nothing. The editor reads the
// same rule off the view so it never offers what would be refused.

const with_owner = (owner, access = []) => ({
	...view("T", "b", [], "h1", access),
	owner,
})

test("the level a view names: owner, share line, or nothing at all", () => {
	// The owner is the `owner` field, never a share line
	assert.equal(level_of(with_owner("john"), "john"), "Owner")
	// `w`, `a`, `r` come from `props.access`, highest per user
	assert.equal(
		level_of(with_owner("john", [{ user: "nina", access: "Write" }]), "nina"),
		"Write",
	)
	assert.equal(
		level_of(with_owner("john", [{ user: "nina", access: "Admin" }]), "nina"),
		"Admin",
	)
	assert.equal(
		level_of(with_owner("john", [{ user: "nina", access: "Read" }]), "nina"),
		"Read",
	)
	// The box expands `a` to `a`/`w`/`r`; the highest wins
	assert.equal(
		level_of(
			with_owner("john", [
				{ user: "nina", access: "Read" },
				{ user: "nina", access: "Admin" },
			]),
			"nina",
		),
		"Admin",
	)
	// **A view with no `access` at all means nothing about the reader**: the
	// editor's own view (`ViewType::Edit`) carries no `ChunkView.access` badge,
	// only the fields' `owner` and `props.access`. Absence is never ownership, so
	// a name the note does not carry holds nothing.
	assert.equal(level_of({ ...view("T", "b"), owner: "john" }, "poca"), undefined)
	assert.equal(level_of(view("T", "b"), "poca"), undefined)
	// A member who can open a `public` note their name is not on holds Read in
	// the box's mind (the `public` line grants it) — and `level_of` says so by
	// holding nothing, which is the same refusal to write.
	assert.equal(
		level_of(with_owner("john", [{ user: "public", access: "Read" }]), "poca"),
		undefined,
	)
	// No viewer at all is no level
	assert.equal(level_of(with_owner("john"), undefined), undefined)
})

test("who may write what: `w` writes the note, `a` and the owner move it too", () => {
	const owner = with_owner("john")
	assert.ok(can_write(owner, "john"))
	assert.ok(can_edit_structure(owner, "john"))

	const w = with_owner("john", [{ user: "nina", access: "Write" }])
	assert.ok(can_write(w, "nina"), "`w` writes the title and the body")
	assert.ok(!can_edit_structure(w, "nina"), "`w` may not move parents or shares")

	const a = with_owner("john", [{ user: "nina", access: "Admin" }])
	assert.ok(can_write(a, "nina"))
	assert.ok(can_edit_structure(a, "nina"), "`a` moves the row too")

	const r = with_owner("john", [{ user: "nina", access: "Read" }])
	assert.ok(!can_write(r, "nina"))
	assert.ok(!can_edit_structure(r, "nina"))

	// A reader of a public note: the level is absent, and both are false
	const pub = with_owner("john", [{ user: "public", access: "Read" }])
	assert.ok(!can_write(pub, "poca"))
	assert.ok(!can_edit_structure(pub, "poca"))
	// A stranger, and no viewer: false
	assert.ok(!can_write(w, "poca"))
	assert.ok(!can_write(w, undefined))
})

test("the sentence a locked note is owed, in the house's voice", () => {
	// One sentence, not two: the chip row a `Write` holder may read and not move
	// says it by its dimming alone (owner, 2026-10-06: *no row lines for write
	// access, just the dimmed*).
	assert.equal(
		write_denied_sentence({ owner: "rubend" }),
		"Only rubend can change this note.",
	)
	assert.equal(
		write_denied_sentence(undefined),
		"Only the owner can change this note.",
	)
})

// ── the row when it overflows (owner, 2026-10-06: option 3 collapse) ───────
test("`shares_in_order` puts `public` last, whatever the sort did", () => {
	// The owner's own rule: *public if shared with is always the rightmost*
	// (2026-10-06). `access_of` sorts by user, so left alone `public` can sit
	// in the middle of a row; the collapse's cut has to fall before it.
	const ordered = shares_in_order([
		{ user: "zed", access: "Read" },
		{ user: "public", access: "Read" },
		{ user: "anna", access: "Read" },
	])
	assert.deepEqual(
		ordered.map((entry) => entry.user),
		["zed", "anna", "public"],
		"the others keep their order; public moves to the end",
	)
	assert.deepEqual(shares_in_order([{ user: "anna", access: "Read" }]), [
		{ user: "anna", access: "Read" },
	])
	assert.deepEqual(shares_in_order(undefined), [])
})

test("the row's fit: the leading chips that stand before the +N cut", () => {
	// Fake widths, a fake budget — no layout. The rule is `fit_run`.
	// All three fit, with their gaps: no cut, no stand-in
	assert.deepEqual(
		fit_run({ widths: [100, 100, 100], budget: 320, gap: 10 }),
		{ visible: 3, hidden: 0 },
	)
	// Exactly the budget is no overflow at all
	assert.deepEqual(
		fit_run({ widths: [100, 100], budget: 210, gap: 10, stand_in: 40 }),
		{ visible: 2, hidden: 0 },
	)
	// One over: the stand-in and its own gap come off before a name does, so
	// the last chip hides and the cut falls after the second
	assert.deepEqual(
		fit_run({ widths: [100, 100, 100], budget: 250, gap: 10, stand_in: 40 }),
		{ visible: 1, hidden: 2 },
	)
	// A `pinned` chip (public) is spent first: its width and gap are gone from
	// the budget before the fit, so the room for names is what is left
	assert.deepEqual(
		fit_run({ widths: [100, 100], budget: 200, gap: 10, stand_in: 40 }),
		{ visible: 1, hidden: 1 },
	)
	assert.deepEqual(
		fit_run({
			widths: [100, 100],
			budget: 200,
			gap: 10,
			stand_in: 40,
			pinned: 110,
		}),
		{ visible: 0, hidden: 2 },
		"pinned room is not the names' room",
	)
	// **Nothing is drawn that the row cannot afford.** The stand-in takes 100 of
	// the 120, so the first name does not fit beside it and hides behind it —
	// one tap away, on the row's one line (owner, 2026-10-06: *wasn't the point
	// of the wrap and + to NOT make another row?*). The rule this replaces
	// showed that name anyway; with `flex-wrap` an unaffordable chip is another
	// line, and `public` — pinned rightmost — is what got pushed onto it.
	assert.deepEqual(
		fit_run({ widths: [100, 100], budget: 120, gap: 10, stand_in: 100 }),
		{ visible: 0, hidden: 2 },
		"a name that does not fit beside the +N chip is behind it",
	)
	// …and with a `pinned` chip waiting at the far end, its room is spent first,
	// so the cut never falls so late that `public` leaves the line
	assert.deepEqual(
		fit_run({
			widths: [110, 110, 110],
			budget: 300,
			gap: 6,
			stand_in: 55,
			pinned: 126,
		}),
		{ visible: 1, hidden: 2 },
		"one name fits beside the +N chip and public, and no more",
	)
	// …and when not even the first chip fits the room it has, the stand-in
	// stands alone
	assert.deepEqual(
		fit_run({ widths: [100, 100], budget: 80, gap: 10, stand_in: 40 }),
		{ visible: 0, hidden: 2 },
	)
	assert.deepEqual(
		fit_run({ widths: [], budget: 500, gap: 10 }),
		{ visible: 0, hidden: 0 },
		"nothing to hide",
	)
})

/**
 * **A save that never left the device is not a version the box made.**
 *
 * `FieldEditor.svelte` asks the box where a note is before its next patch when
 * a save landed and no view has named the version it made (`unconfirmed`) —
 * without it the next patch rides a base the box has left behind, and
 * `fast_forward_with` puts the words in a conflict copy. Offline that question
 * has no answer: the write is in this device's own queue, the box has seen
 * nothing, and the base is still the version of record — which is exactly what
 * `Log::push_at` keeps when the next patch coalesces onto the queued one. Ask
 * anyway, and the save goes nowhere at all: the read has no answer, and the
 * words never leave the editor.
 *
 * The rule reads two queues, because there are two: the shell's journal (the
 * app, `pending$`, which names every resource it holds) and a real socket's
 * own unsent messages (the browser, `SocketDB.messages`).
 */
test("a save is only stranded when it is queued and no box is there", () => {
	const ID = "babab_dabab"
	const patch = `chunks/${ID}/patch`
	const journal = (resources, state) => ({ count: resources.length, resources, state })
	const unsent = (resource) => [{ id: 1, text: JSON.stringify({ resource, id: 1 }) }]

	// The app, offline: the journal holds this note's patch, and the core says
	// there is no box to ask
	assert.equal(still_queued({ id: ID, pending: journal([patch], "offline") }), true)
	// …and the same in a browser, where the socket's queue says it and the
	// socket's own status says nobody is listening
	assert.equal(
		still_queued({ id: ID, pending: { resources: [], state: "ok" }, messages: unsent(patch), socket_down: "Connection lost, reconnecting…" }),
		true,
	)

	// **A box that is there is asked**, even with the write still queued: the
	// drain is about to hand it over, and a version it names is worth waiting a
	// read for
	assert.equal(still_queued({ id: ID, pending: journal([patch], "syncing") }), false)
	assert.equal(still_queued({ id: ID, pending: journal([patch], "ok") }), false)
	assert.equal(
		still_queued({ id: ID, pending: { resources: [], state: "ok" }, messages: unsent(patch) }),
		false,
		"socket_down is what says nobody is there in a browser",
	)

	// Anything else is not this note's business: another note's patch, a whole
	// value, no id at all
	assert.equal(still_queued({ id: ID, pending: journal([`chunks/other_note/patch`], "offline") }), false)
	assert.equal(
		still_queued({ id: ID, pending: journal([`chunks/${ID}/value`], "offline") }),
		false,
	)
	assert.equal(still_queued({ id: undefined, pending: journal([patch], "offline") }), false)
	// …and no state at all is a browser with no shell: nothing is ever stranded
	assert.equal(still_queued({ id: ID }), false)
})
