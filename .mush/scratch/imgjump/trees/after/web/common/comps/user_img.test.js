/**
 * The avatar's photo is a door's bytes, and a *named* `<img>` left failed is
 * Firefox's torn-image glyph with your username over the disc — the one thing
 * this component must never be (it says so itself: no photo is the normal
 * state, not an error, "so it must never render as one").
 *
 * A source guard, deliberately, in `notifications.test.js`'s idiom: web's
 * `node --test` has no DOM lane (`docs/app_testing.md` lane 3 is still a
 * plan), so what can be checked here is that the photo's own element hands
 * its failure back to the component — which shows the mark (the disc, the
 * hash's own shape and hue) instead.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src = readFileSync(new URL("./UserImg.svelte", import.meta.url), "utf8")

test("a photo the door wouldn't serve shows the mark, never a torn glyph", () => {
	const img = src.match(/<img\b[\s\S]*?\/>/)
	assert.ok(img, "the photo element is still there")
	// A content image keeps its name: the alt is the member's, and the ask
	// is the kurji door's (this is the avatar, not a bare decoration)
	assert.match(img[0], /alt=\{subject\.user \?\? "user"\}/)
	assert.match(img[0], /\/kurji\/kurji\/\$\{subject\.photo\}\?max=125_2/)
	// …and its failure is the component's own state: the failed element
	// unmounts (before anything paints) and the mark takes its place — the
	// SVG branch, keyed on the photo id, so a new photo is cold again
	assert.match(img[0], /on:error=\{\(\) => \(missed = subject\.photo\)\}/)
	assert.match(src, /\{#if subject\.photo && missed !== subject\.photo\}/)
	assert.match(src, /\{:else\}\s*<svg/, "the else is the mark's own disc")
})

test("UserImg still compiles", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "UserImg.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => w.message).join("; ")
	)
})
