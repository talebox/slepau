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
		/<span class="public" title=\{public_sentence\(public_access\)\}>\s*<PublicMark size=\{size\} \/>/,
		"the mark's own sentence for this note, drawn as one mark"
	)
	// It is drawn **only** for a public note, and it stands first.
	assert.match(
		stack,
		/\{#if public_access\}[\s\S]*?<span class="public" title=\{public_sentence\(public_access\)\}>/,
		"no mark where the note is not public"
	)
	assert.ok(
		stack.indexOf('<span class="public"') < stack.indexOf("{#each shown"),
		"the mark leads the faces"
	)
	// The house's stroke vocabulary, a glyph — never a filled disc.
	assert.match(mark, /viewBox="0 0 24 24"/)
	assert.match(mark, /stroke="currentColor"/)
	assert.match(mark, /stroke-width="1\.7"/)
	assert.match(mark, /stroke-linecap="round"/)
	assert.match(mark, /aria-hidden="true"/)
	assert.ok(!/class="disc"|fill="oklch/.test(mark), "no generated person-disc")
	assert.ok(!/on:click|<button/.test(stack), "a mark, never a door")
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
