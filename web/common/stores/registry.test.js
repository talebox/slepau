/**
 * The registry can't be imported here — it pulls in every island's `.svelte`
 * root — so it is read as text. That's enough for the one thing worth
 * guarding: an island's hue is stated twice, and it has to be the same twice.
 *
 * Behind its own door an app tilts the palette in its `index.scss`, at `:root`.
 * Inside the shell that stylesheet isn't loaded (the shell links its own), so
 * the offset comes from this manifest instead. Two sources, one fact, and a
 * drift between them is invisible until someone notices chunk is the wrong
 * green in one of its two doors.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync, existsSync } from "node:fs"

const registry = readFileSync(new URL("./registry.js", import.meta.url), "utf8")

/** [name, hue_offset] for every entry, straight out of the source. */
const entries = [...registry.matchAll(/name:\s*"(\w+)",\s*\n\s*hue_offset:\s*(-?\d+)/g)].map(
	(m) => [m[1], Number(m[2])]
)

test("the registry parses (or this test is watching nothing)", () => {
	assert.ok(entries.length >= 2, `found ${entries.length} entries`)
})

test("an island's hue is the same through either door", () => {
	for (const [name, offset] of entries) {
		const scss = new URL(`../../apps/${name}/index.scss`, import.meta.url)
		if (!existsSync(scss)) continue
		const src = readFileSync(scss, "utf8")
		const own = src.match(/--hue-offset:\s*(-?\d+)/)
		if (!own) continue
		assert.equal(
			Number(own[1]),
			offset,
			`${name}: index.scss says ${own[1]}, the registry says ${offset}`
		)
	}
})

test("every entry builds its prefix from the shared rule", () => {
	// Not `prefix: "/app/chunk"`. The island calls `app_base(name)` to find its
	// own routes; if the shell wrote its own copy the two could disagree about
	// where the island lives, and the symptom is a blank page, not an error.
	for (const m of registry.matchAll(/prefix:\s*([^,\n]+)/g)) {
		assert.match(
			m[1],
			/island_prefix\(/,
			`prefix must come from island_prefix(), got ${m[1]}`
		)
	}
})
