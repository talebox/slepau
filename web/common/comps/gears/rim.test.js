/**
 * The rim's word, pinned: the name is the name.
 *
 * Row 9 of the "show, don't tell" wave (`docs/ui/interiors.md` §The
 * vocabulary): the frame's lower rim used to carry `your story` under the
 * name — a label repeating what the machine already says, and a second
 * type line that read as a second-class citizen at ink contrast. The
 * frame now carries one word: on `#rim-top` in the ring pose, on one rack
 * in the train pose, with the other rack bare metal (the ring's analogue).
 *
 * Read as text — a `.svelte` cannot be imported here — and compiled, so
 * an edit that breaks the component fails this file rather than the next
 * `yarn watch`.
 */

import test from "node:test"
import assert from "node:assert"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src_of = (f) => readFileSync(new URL(f, import.meta.url), "utf8")

/** The live source: HTML comments (`<!-- … -->`) stripped. The tagline's
 * only surviving copies sit in the deliberately kept big-type block, and
 * it is the *live* template and styles this file keeps free of it. */
const live_of = (s) => s.replace(/<!--[\s\S]*?-->/g, "")

/** The template only — the script and the stylesheet out of the way. */
const markup_of = (s) => {
	const after = s.slice(s.lastIndexOf("</script>") + "</script>".length)
	return after.split("<style>")[0]
}

const rim = src_of("./Rim.svelte")
const rim_live = live_of(rim)
const rim_markup = markup_of(rim_live)

/** The two poses, split at the one `{:else}`. */
const ring = rim_markup.slice(0, rim_markup.indexOf("{:else}"))
const train = rim_markup.slice(rim_markup.indexOf("{:else}"))

test("the tagline is gone from the live template and the styles", () => {
	assert.ok(rim_markup.includes("{:else}"), "the two poses are still one `{#if}`")
	assert.ok(!rim_live.includes("your story"), "`your story` survives nowhere live")
	assert.ok(!rim_markup.includes("your story"), "…and nowhere in the template")
	// The name is the name: no words have taken the tagline's place
	assert.equal(
		(rim_live.match(/\{word\}/g) || []).length,
		2,
		"one `{word}` per pose, and that is all the rim writes"
	)
})

test("the drawn-but-unfitted big-type block is kept, explanation and all", () => {
	// An earlier author deliberately kept this block (`{#if etch}` and all):
	// the day the rim carries bigger type it is simply correct.
	assert.match(rim, /\{#if etch\}/, "the wrapper stays")
	assert.ok(rim.includes("rim-bottom-lo"), "the lower rim's low copy stays")
	assert.ok(rim.includes("rim-bottom-hi"), "and its high copy")
	assert.match(rim, /bigger type/, "with the note naming the day it returns")
	assert.ok(
		!rim_live.includes("rim-bottom-lo"),
		"…and it is a comment, not live markup — stripped, it leaves the template"
	)
	assert.equal(
		(rim.match(/your story/g) || []).length,
		2,
		"the tagline survives only in that block's two lower-rim copies"
	)
})

test("no `.rim-sub` survives — not a selector, not a class", () => {
	assert.ok(!rim.includes(".rim-sub"), "the selector is gone from the stylesheet")
	assert.ok(!rim_live.includes("rim-sub"), "and the class from the live markup")
})

test("the ring carries the name on `#rim-top`, and nothing under it", () => {
	assert.equal((ring.match(/<text\b/g) || []).length, 1, "one line, one `<text>`")
	assert.match(ring, /<textPath href="#rim-top"[\s\S]*?\{word\}/)
	assert.ok(!/#rim-bottom/.test(ring), "nothing rides the lower rim any more")
	assert.ok(!ring.includes("your story"))
})

test("the train renders one rack's worth: one `<text>`, `{word}`, no dead `k`", () => {
	const texts = train.match(/<text\b/g) || []
	assert.equal(texts.length, 1, "the frame writes the name once, not twice over")
	assert.equal((train.match(/<Conveyor\b/g) || []).length, 1, "one rack, one conveyor")
	assert.match(train, /<Conveyor slide=\{conveyor\.slides\[0\]\}/)
	assert.ok(!train.includes("slides[1]"), "the second rack is bare metal")
	assert.match(
		train,
		/\{#each etch \? \[-1, 1, 0\] : \[0\] as b\}/,
		"the etch's three copies stay"
	)
	assert.match(train, /dy=\{TEXT_DY\}/)
	assert.match(train, />\{word\}<\/text/)
	// The one rack's geometry, as the k=0 branch always had it
	assert.match(train, /rotate\(-90 \{sol\.rim\.x\[0\]\} \{conveyor\.y0 \+ dy\}\)/)
	assert.match(train, /x=\{sol\.rim\.x\[0\]\}/)
	assert.match(train, /y=\{conveyor\.y0 \+ dy \+ b \* sol\.rim\.font \* cut\}/)
	assert.ok(!train.includes("<textPath"), "a rack's word is not on a path")
	assert.ok(!train.includes("{k ?"), "no dead `k` conditional left behind")
	assert.ok(!/\bclass:rim-name=/.test(train), "the name is a plain class now")
	assert.ok(!train.includes("your story"))
})

test("Rim.svelte still compiles — no errors, no unused export", () => {
	const { warnings } = compile(rim, { generate: "dom", filename: "Rim.svelte" })
	assert.deepEqual(
		warnings.filter((w) => w.code === "unused-export-let"),
		[],
		warnings.map((w) => w.message).join("; ")
	)
})

test("Gears.svelte mounts both poses with their props untouched", () => {
	const gears = src_of("../Gears.svelte")
	assert.ok(
		gears.includes(`<Rim pose="ring" {sol} {etch} {cut} {word} />`),
		"the ring is the frame's word, and nothing else"
	)
	assert.ok(
		gears.includes(`<Rim pose="train" {sol} {conveyor} {etch} {cut} {word} />`),
		"the train keeps `{conveyor}` — the grain still rides both racks"
	)
	assert.ok(!gears.includes(".rim-sub"), "the caller's specificity note is no longer stale")
})
