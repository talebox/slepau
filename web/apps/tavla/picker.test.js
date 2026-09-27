/**
 * The people picker's rows (`docs/tavla.md` §9 step 4).
 *
 * **A click has to paint.** The rows read `chosen.includes(name)` in the
 * markup, and they are written that way for a reason this file exists to hold:
 * they used to reach the list through a helper —
 *
 *     const has = (user) => chosen.includes(user)
 *     … class:chosen={has(person.user)}  {#if has(person.user)}✓{/if}
 *
 * — which reads better and is a *bug*. Svelte's compiler tracks the variables
 * an expression *names*; a closure's body is not one of them, so every one of
 * those updates was guarded on `others` alone. Clicking a name changed the
 * state and repainted nothing: no tick, no shade, no pressed state — a row
 * that looked dead. The owner's report, clicking their own name in the list.
 *
 * The compiled guard is what is pinned here, because that is where the bug
 * lived: source that *looks* reactive was not.
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src = readFileSync(new URL("./Picker.svelte", import.meta.url), "utf8")

/** The compiler's answer for the bundled component. */
const built = () => {
	const { js, warnings } = compile(src, { generate: "dom", filename: "Picker.svelte" })
	assert.deepEqual(
		warnings.map((w) => `${w.code}: ${w.message}`),
		[],
		"the picker compiles clean"
	)
	return js.code
}

test("a person's row repaints when the picked list changes", () => {
	const code = built()
	// The tick's own update: `{#if chosen.includes(person.user)}`.
	const guard = /if \(dirty & (\/\*[^)]*?\*\/ \d+)\) show_if = /.exec(code)
	assert.ok(guard, "the row's tick has its own update")
	assert.match(
		guard[1],
		/chosen/,
		"and `chosen` is one of the things it is recomputed for"
	)
	// The row's own update has to run at all, and the shade and the pressed
	// state have to be recomputed with it.
	assert.match(code, /dirty & \/\*chosen[^*]*\*\/ \d+\)/, "the rows update on `chosen`")
	assert.match(code, /toggle_class\(button, "chosen", \/\*chosen\*\/ ctx\[\d+\]\.includes\(/)
	assert.match(code, /button_aria_pressed_value = \/\*chosen\*\/ ctx\[\d+\]\.includes\(/)
})

test("the list itself says the list: no closure stands in for it", () => {
	// A helper called from the markup is invisible reactivity, however it is
	// spelled — the markup has to name the list it is reading.
	const markup = src.slice(0, src.indexOf("<style>"))
	assert.ok(
		!/class:chosen=\{\w+\(/.test(markup),
		"the row's shade reads the list directly"
	)
	assert.ok(
		!/\{#if \w+\(person\.user\)\}/.test(markup),
		"…and so does its tick"
	)
	assert.match(markup, /class:chosen=\{chosen\.includes\(person\.user\)\}/)
	assert.match(markup, /aria-pressed=\{chosen\.includes\(person\.user\)\}/)
	assert.match(markup, /\{#if chosen\.includes\(person\.user\)\}/)
})

test("the box's own row is a real button with its own state", () => {
	const markup = src.slice(0, src.indexOf("<style>"))
	// The box is a member like any other: one row, its own place, its own tick.
	assert.match(markup, /class:chosen=\{kept\}/)
	assert.match(markup, /aria-pressed=\{kept\}/)
	assert.match(markup, /on:click=\{\(\) => \(kept = !kept\)\}/)
	assert.match(markup, /\{#if kept\}<span class="tick">✓<\/span>\{\/if\}/)
	// …and a click reaches every row: no row is a label without a handler.
	assert.equal(
		(markup.match(/class="person"/g) ?? []).length,
		2,
		"the people's rows and the box's"
	)
	assert.equal(
		(markup.match(/on:click=\{\(\) => toggle\(person\.user\)\}/g) ?? []).length,
		1,
		"a person's row toggles"
	)
})

test("the panel's doors are doors — a tap opens, and only the ticks tick", () => {
	const markup = src.slice(0, src.indexOf("<style>"))
	// The head is one pure rule for both modes (`lib/rooms.js`, `picker_head`):
	// the panel says which list this is, so a tap that opens is never guessed at.
	assert.match(markup, /\{picker_head\(mode, fresh\)\}/)
	// The box stands first, its own tap: a fresh thread with it.
	assert.match(markup, /<button class="door box" on:click=\{\(\) => on_pick_box\?\.\(\)\}>/)
	// A person's row hands the name to App, which owns the choice — their
	// one-to-one where one exists, a fresh draft where it does not
	// (`one_to_one_with`).
	assert.match(markup, /<button class="door" on:click=\{\(\) => on_pick\?\.\(person\.user\)\}>/)
	// Last, the one row that is not a conversation: it turns this list into the
	// ticks, where a room is put together.
	assert.match(markup, /<button class="door group" on:click=\{\(\) => on_group\?\.\(\)\}>/)
	// A door wears no tick state: `chosen` belongs to the ticks alone.
	assert.ok(!/class="door[^"]*"[^>]*class:chosen/.test(markup), "no door ticks")
})

test("you are never a row here", () => {
	// The picker's own contract: your name is filtered out of the roster, and
	// the picker is not how you leave a room of your own.
	assert.match(src, /p\.user !== me/)
	assert.match(src, /export let me = ""/)
})
