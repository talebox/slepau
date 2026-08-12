/**
 * The registry and the loaders (`islands.js`) are read as text — importing
 * them would pull `.svelte` roots into node — which is enough for the one
 * thing worth guarding: the manifest and the loader map are two files
 * describing the same set of islands, and a drift between them is a blank
 * island, not an error. (They are two files on purpose: the guest door
 * shares the manifest for `app_href`, and a loader `import()` in a shared
 * module is what used to trip Parcel's bundler — see islands.js.)
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const registry = readFileSync(new URL("./registry.js", import.meta.url), "utf8")
const islands = readFileSync(new URL("./islands.js", import.meta.url), "utf8")

/** [name, hue_offset] for every entry, straight out of the source. */
const entries = [...registry.matchAll(/name:\s*"(\w+)",\s*\n\s*hue_offset:\s*(-?\d+)/g)].map(
	(m) => [m[1], Number(m[2])]
)

test("the registry parses (or this test is watching nothing)", () => {
	assert.ok(entries.length >= 2, `found ${entries.length} entries`)
})

test("every island in the manifest has a loader, and no loader is orphaned", () => {
	const loaders = [...islands.matchAll(/^\t(\w+):/gm)].map((m) => m[1])
	const names = entries.map(([name]) => name)
	assert.deepEqual(loaders.sort(), [...names].sort())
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
