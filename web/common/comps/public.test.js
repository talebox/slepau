/**
 * **`public` is not a person** — the mark a note shared with everyone wears
 * (`public.js`, `PublicMark.svelte`, worn first in `FaceStack.svelte`): the
 * level said in words for this note, and the drawing in the house's stroke
 * vocabulary, never a generated disc for the name.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

import { public_level, public_sentence } from "./public.js"

const read = (f) => readFileSync(new URL(f, import.meta.url), "utf8")

test("the level public holds, and the sentence for this note", () => {
	// `props.access` is the box's expanded list: `share: public w` reads as
	// `w` and `r`, so the highest entry for the one user wins.
	assert.equal(public_level([{ user: "public", access: "Read" }]), "Read")
	assert.equal(
		public_level([
			{ user: "public", access: "Read" },
			{ user: "public", access: "Write" },
		]),
		"Write",
		"the highest entry wins"
	)
	assert.equal(public_level([{ user: "john", access: "Admin" }]), "", "not public")
	assert.equal(public_level([]), "")
	assert.equal(public_level(undefined), "")
	// The level said in words here; the card prints no level.
	assert.equal(public_sentence("Read"), "Anyone with the link can read this note.")
	assert.equal(public_sentence("Write"), "Anyone with the link can edit this note.")
	assert.equal(public_sentence("Admin"), "Anyone with the link can edit this note.")
	assert.equal(public_sentence(""), "", "nothing to say where it is not public")
})

test("the stack wears the public mark first, and it is a drawing not a person", () => {
	const stack = read("./FaceStack.svelte")
	const mark = read("./PublicMark.svelte")
	// One mark of its own, drawn before the faces, its own sentence for this note.
	assert.match(stack, /import PublicMark from "\.\/PublicMark\.svelte"/)
	assert.match(stack, /export let public_access = ""/)
	assert.match(stack, /\{#if order\.length \|\| public_access\}/, "drawn even with no people")
	assert.match(
		stack,
		/class="mark"[\s\S]*?title=\{public_sentence\(public_access\)\}[\s\S]*?<PublicMark size=\{size\} \/>/,
		"the mark's own sentence for this note, drawn as one mark"
	)
	// It is drawn **only** for a public note, and it stands first.
	assert.match(
		stack,
		/\{#if public_access\}[\s\S]*?class="mark"/,
		"no mark where the note is not public"
	)
	assert.ok(
		stack.indexOf('class="mark"') < stack.indexOf("{#each shown"),
		"the mark takes the row's first place"
	)
	// … and it stands **in the row's own rhythm** (the owner's ask,
	// 2026-10-06: *don't separate the public icon from the faces, it should be
	// intertwined with them*): the same overlap step as a disc, not a glyph
	// parked behind a gap. It still never costs a face — it stands outside the
	// `{#each shown}`, so `most` counts people alone.
	assert.match(
		stack,
		/\.face,\s*\.mark \{[\s\S]*?margin-left: -0\.5rem/,
		"the mark pulls under its neighbour exactly as a disc does"
	)
	assert.ok(
		!/margin-right: 0\.35rem/.test(stack),
		"nothing parks the mark beside the discs with a gap"
	)
	// The house's stroke vocabulary, a glyph — never a filled disc. And a
	// link, not the globe it replaces: a *round* mark in a row of round discs
	// reads as one more face, which is the confusion the owner named.
	assert.match(mark, /viewBox="0 0 24 24"/)
	assert.match(mark, /stroke="currentColor"/)
	assert.match(mark, /stroke-width="1\.7"/)
	assert.match(mark, /stroke-linecap="round"/)
	assert.match(mark, /aria-hidden="true"/)
	assert.match(mark, /export let size = 22/, "the size the row's discs wear")
	assert.ok(!/<circle/.test(mark), "no round glyph among the discs")
	assert.match(mark, /<path d="M10 13a5 5 0 0 0 7\.54\.54/, "the link's own drawing")
	assert.ok(!/class="disc"|fill="oklch/.test(mark), "no generated person-disc")
	assert.ok(!/on:click|<button/.test(stack), "a mark, never a door")
})

test("the stack ranks its own discs, and cannot outrank a screen", () => {
	// The discs carry a per-disc `z-index` so the lead face paints whole over
	// the ones behind it (`FaceStack.svelte`), and a flex item's z-index counts
	// wherever the stack sits. A room's faces can rank as high as its own
	// `most` (the header's four), and a stack in a grid can paint over a screen
	// added after it — the face the owner saw inside the editor (owner,
	// 2026-10-06: *I literally saw the face from the Well BEHIND the editor
	// show up inside the editor*; it moved when the access list changed,
	// because that changes `shown.length`) over chunk's editor
	// (`apps/chunk/pages/Edit.svelte`, whose container is `z-index: 2`) and the
	// field editor he was typing in (`apps/chunk/comps/FieldEditor.svelte`,
	// `z-index: 5`). The row must open a stacking context of its own, so no
	// number a stack sets can outrank a screen — this one or any screen added
	// after it.
	const stack = read("./FaceStack.svelte")
	assert.match(
		stack,
		/\.faces \{[\s\S]*?isolation: isolate/,
		"the row opens a stacking context, scoping its discs' numbers"
	)
	// And the within-stack order is untouched: the lead face still paints whole.
	assert.match(
		stack,
		/style=\{`z-index:\$\{shown\.length - i\}`\}/,
		"the discs still rank within the row"
	)
})

test("the shared stack imports no app — a common component stays common", () => {
	const stack = read("./FaceStack.svelte")
	assert.match(stack, /import \{ spoken_last \} from "\.\/face_order\.js"/)
	assert.ok(!/from "[^"]*\/apps\//.test(stack), "no import of an app")
	assert.ok(!/from "\.\/lib\//.test(stack), "and no tavla lib")
})

test("the mark and the stack compile without a warning", () => {
	for (const f of ["./PublicMark.svelte", "./FaceStack.svelte"]) {
		const { warnings } = compile(read(f), { generate: "dom", filename: f })
		assert.deepEqual(warnings.map((w) => `${w.code}: ${w.message}`), [], f)
	}
})
