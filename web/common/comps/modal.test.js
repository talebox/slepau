/**
 * **The house dialog's two poses are the pointer's, never the width.**
 * `Modal` is one surface with an opt-in shape: a centred plate by default
 * (every `Confirm`), the *screen* under `full` on a coarse pointer
 * (`@media (pointer: coarse)`; `Emojis.svelte` and the media picker ask for
 * it), and a *left-hung plate* under `left` (`pages/Edit.svelte` puts the
 * history listing in it, asking `is_touch$` for the answer). That caller's
 * class is the plate's whole switch — a finger never passes it — so the two
 * opt-in poses read off the same axis `is_touch$` reads and a mouse plugged
 * into a tablet re-poses with nothing left in the CSS to disagree.
 *
 * These pins are the shell's own: `full` still means the screen — edge to
 * edge, no radius, no hairline, the guest owning the scroll (`Emojis.svelte`'s
 * `.picker` and the media picker lean on exactly that) — and `left` is never
 * reached from the coarse block. What they do not pin is the plate's geometry:
 * the gap, the rounding and the width are the owner's
 * (`Modal.svelte`'s `.modal.left`), not a test's.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const src = readFileSync(new URL("./Modal.svelte", import.meta.url), "utf8")

test("a phone gets the screen, and `full` still means exactly that", () => {
	const coarse = src.slice(src.indexOf("@media (pointer: coarse)"))
	assert.ok(coarse.length > 1, "the coarse pose is a query, not an inline rule")
	const full = coarse.slice(coarse.indexOf(".modal.full"))
	assert.match(full, /inset:\s*0/, "the surface is the screen")
	assert.match(full, /border-radius:\s*0/, "no plate edge")
	assert.match(full, /outline:\s*none/, "…and no hairline either")
	assert.match(full, /overflow:\s*hidden/, "the guest owns its own scroll")
})

test("the left plate is the class the pointer sets; `full` stays the coarse screen", () => {
	const coarse = src.slice(src.indexOf("@media (pointer: coarse)"))
	assert.ok(!/\.modal\.left/.test(coarse), "a finger never gets the plate")
	// …and the plate is not behind a pointer query of its own: the component
	// that wants it asks `is_touch$` (`pages/Edit.svelte`), so the switch flips
	// with the pointer and no query can fall out of step with it.
	const up_to_coarse = src.slice(0, src.indexOf("@media (pointer: coarse)"))
	assert.match(up_to_coarse, /\.modal\.left\s*\{/, "the plate is a bare class")
	const left = src.slice(src.indexOf(".modal.left"))
	assert.match(left, /top:\s*/, "the plate stands off the top")
	assert.match(left, /bottom:\s*/, "and the bottom")
	assert.match(
		left,
		/background:\s*var\(--background-body\)/,
		"the plate is the ground its rows stand on, not the rows' own alt",
	)
})
