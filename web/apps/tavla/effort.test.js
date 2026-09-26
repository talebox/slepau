/**
 * The header's effort control (`docs/ui/plan.md` §The vocabulary row 7): one meter,
 * three segments, the level as shape, the word said once.
 *
 * The control used to be a `<select>` whose every option read `Thinking: …`
 * — the same two words three times over, and the thing being chosen (how much
 * thinking the turn gets) never drawn. It is now a meter whose three segments
 * are its three rungs: click one and the meter fills to it, `off` leaving it
 * empty, `high` lighting two, `max` all three. This file holds the ladder's
 * own rules (`lib/effort.js`) and the control's markup — a meter that lost
 * its radios would look identical and be unreachable by keyboard, so both
 * halves are pinned.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"
import { EFFORT_BARS, EFFORT_LEVELS, EFFORT_WORD, effort_bars, effort_said } from "./lib/effort.js"

const src = readFileSync(new URL("./App.svelte", import.meta.url), "utf8")

/** The template only — the scripts and the stylesheet out of the way. */
const markup = src
	.slice(src.lastIndexOf("</script>") + "</script>".length)
	.split("<style>")[0]

/** The meter's own markup: from its opening tag to the `{#if exportable}`
 *  block that follows it in the header. */
const meter = (() => {
	const at = markup.indexOf('class="thinking-meter"')
	assert.ok(at > -1, "the meter's own markup is in the header")
	return markup.slice(at, markup.indexOf("{#if exportable}", at))
})()

test("the ladder climbs: a higher rung lights more of the meter", () => {
	assert.deepEqual(EFFORT_LEVELS, ["off", "high", "max"], "low to high")
	assert.equal(effort_bars("off"), 0, "off lights nothing — an empty meter is the picture")
	assert.equal(
		effort_bars("max"),
		EFFORT_LEVELS.length,
		"max fills the meter it is drawn with, segment for rung"
	)
	const [off, high, max] = EFFORT_LEVELS.map(effort_bars)
	assert.ok(high > off && max > high, "more effort, more metal")
	assert.equal(
		effort_bars("medium"),
		0,
		"a rung this header does not draw lights nothing (the box also knows low/medium)"
	)
	assert.deepEqual(
		EFFORT_LEVELS.map(effort_bars),
		EFFORT_LEVELS.map((l) => EFFORT_BARS[l]),
		"the rung's shape is the table's, not recomputed"
	)
})

test("every rung is still nameable for a screen reader", () => {
	for (const level of EFFORT_LEVELS) {
		assert.match(effort_said(level), /^Thinking: /, "the control is named with the rung")
		assert.ok(effort_said(level).endsWith(EFFORT_WORD[level]), "and the rung has its word")
	}
	assert.equal(effort_said("high"), "Thinking: High")
	assert.equal(
		new Set(EFFORT_LEVELS.map(effort_said)).size,
		EFFORT_LEVELS.length,
		"each rung is its own name"
	)
})

test("a rung fills the segment it is set by — off is the empty meter", () => {
	EFFORT_LEVELS.forEach((level, n) => {
		const lit = effort_bars(level) > n
		if (n === 0) assert.equal(lit, false, "off lights nothing: the meter is empty")
		else assert.equal(lit, true, `${level} lights the segment it is chosen by`)
	})
})

test("the header's one control is a meter, not a select full of labels", () => {
	assert.ok(meter.length, "the meter is in the header")
	assert.ok(!/<select/.test(markup), "the select is gone")
	assert.ok(!/Thinking: Off/.test(markup), "no option repeats the words")
	assert.equal((meter.match(/Thinking/g) ?? []).length, 1, "the word Thinking is said once")
	assert.match(meter, /role="radiogroup"/)
	assert.match(meter, /aria-labelledby="thinking-label"/)
	assert.match(meter, /id="thinking-label"/)
	assert.match(meter, /\{#each EFFORT_LEVELS as level, n\}/, "one segment per rung")
	assert.equal((meter.match(/type="radio"/g) ?? []).length, 1, "each segment is a radio")
	assert.match(meter, /name="thinking-effort"/, "…all one radio group")
	assert.match(meter, /checked=\{\$thinking === level\}/, "the checked rung is the store's level")
	assert.match(meter, /on:change=\{\(\) => set_thinking\(level\)\}/, "and picking one sets it")
	assert.match(meter, /disabled=\{\$busy\}/, "a running turn keeps the control still")
	assert.match(
		meter,
		/class="said">\{effort_said\(level\)\}/,
		"each rung's name is read, not painted"
	)
	assert.match(
		meter,
		/class:lit=\{effort_bars\(\$thinking\) > n\}/,
		"the meter's fill is the level in force"
	)
})

test("the segments are the ladder in the metal: ascending, and named for their rung", () => {
	const scss = readFileSync(new URL("./index.scss", import.meta.url), "utf8")
	const heights = [...scss.matchAll(/&\.(off|high|max) i \{\n\t+height: ([\d.]+)em;/g)].map(
		([, level, em]) => [level, Number(em)]
	)
	assert.deepEqual(
		heights.map(([level]) => level),
		EFFORT_LEVELS,
		"one height per rung, low to high"
	)
	for (let i = 1; i < heights.length; i++)
		assert.ok(heights[i][1] > heights[i - 1][1], `taller the higher: ${heights[i]}`)
	assert.match(scss, /input:focus-visible ~ i \{/, "the visible focus rides the segment")
})

test("App.svelte still compiles, meter and all", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "App.svelte" })
	assert.deepEqual(
		warnings.map((w) => `${w.code}: ${w.message}`),
		[]
	)
})
