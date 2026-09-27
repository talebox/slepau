/**
 * A brand-new chat's threshold (`docs/ui/plan.md` §The vocabulary row 4, and
 * §The chat's own silence).
 *
 * **The only words are the conversation's.** The threshold is what the box can
 * answer, drawn — a picture, a chart, a weather tile — and nothing else: the
 * `Ask {called} anything` sentence that used to stand above it is gone with
 * the rule ("the only words to appear in tavla should be the user's
 * conversations and lyra's answers"), and so is the box's name it needed. What
 * stands is a faint strip of the answer shapes themselves: a threshold, not a
 * control — `aria-hidden`, no words, nothing invented that cannot exist.
 *
 * An empty *room* keeps its greeting (`Say something to anna and john`): that
 * is a room's own sentence about the people in it, not machinery, and it is
 * not this file's.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src = readFileSync(new URL("./Log.svelte", import.meta.url), "utf8")

/** The template only — the scripts and the stylesheet out of the way. */
const markup = src
	.slice(src.lastIndexOf("</script>") + "</script>".length)
	.split("<style>")[0]

const strip = (() => {
	const at = markup.indexOf('class="answer-shapes"')
	assert.ok(at > -1, "the strip is the threshold")
	return markup.slice(at, markup.indexOf("</div>", at))
})()

test("a new chat's threshold carries no sentence at all", () => {
	assert.ok(!/Ask \{called\} anything/.test(markup), "the invitation sentence is gone")
	assert.ok(!/search the web/.test(markup), "and the old capability list stays gone")
	assert.ok(!/run commands/.test(markup), "…and nothing of it was relocated")
})

test("the threshold is the answer shapes themselves, drawn and wordless", () => {
	assert.ok(strip.length, "the strip stands in the empty chat")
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

test("Log.svelte still compiles, threshold and all", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "Log.svelte" })
	assert.deepEqual(
		warnings.map((w) => `${w.code}: ${w.message}`),
		[]
	)
})
