/**
 * A brand-new chat's threshold (`docs/ui/plan.md` §The vocabulary row 4).
 *
 * Under the h2 there used to stand a capability list — "search the web, run
 * commands, generate images & charts, check the weather…" — a sentence naming
 * what the screen could have drawn. The h2 already extends the invitation, so
 * the list is gone; what stands in its place is a faint strip of the answer
 * shapes themselves: a picture, a chart, a weather tile. The strip is a
 * threshold, not a control — `aria-hidden`, no words, nothing invented that
 * cannot exist.
 *
 * The h2 itself is `Ask {called} anything`: **one box, one name on a screen**
 * (`acts.test.js` holds the rule) — the name the household gave it, never the
 * model's own name beside it.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src = readFileSync(new URL("./App.svelte", import.meta.url), "utf8")

/** The template only — the scripts and the stylesheet out of the way. */
const markup = src
	.slice(src.lastIndexOf("</script>") + "</script>".length)
	.split("<style>")[0]

const strip = (() => {
	const at = markup.indexOf('class="answer-shapes"')
	assert.ok(at > -1, "the strip is under the h2")
	return markup.slice(at, markup.indexOf("</div>", at))
})()

test("a new chat's invitation is the h2, not a list of capabilities", () => {
	assert.ok(!/search the web/.test(markup), "the capability sentence is gone")
	assert.ok(!/run commands/.test(markup), "…and nothing of it was relocated")
	assert.match(
		markup,
		/<h2>Ask \{called\} anything<\/h2>/,
		"the invitation the h2 already extends stays"
	)
})

test("the threshold is the answer shapes themselves, drawn and wordless", () => {
	assert.ok(strip.length, "the strip stands under the h2")
	assert.match(strip, /aria-hidden="true"/, "a threshold, not a control")
	assert.equal((strip.match(/<svg/g) ?? []).length, 3, "a picture, a chart, a weather tile")
	assert.ok(!/>[^<]*[A-Za-z]/.test(strip), `no words in the strip: ${strip}`)
})

test("the shapes are drawn in the house stroke, faint", () => {
	const scss = readFileSync(new URL("./index.scss", import.meta.url), "utf8")
	const at = scss.indexOf(".answer-shapes")
	assert.ok(at > -1, "the strip has its own rule")
	const rule = scss.slice(at, scss.indexOf("\n\t\t}\n", at))
	assert.match(rule, /stroke: currentColor/, "the marks are drawn, in the text's own tone")
	assert.match(rule, /fill: none/, "not filled blobs")
	assert.match(rule, /opacity: 0\.5/, "faint — a threshold, not furniture")
})

test("App.svelte still compiles, threshold and all", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "App.svelte" })
	assert.deepEqual(
		warnings.map((w) => `${w.code}: ${w.message}`),
		[]
	)
})
