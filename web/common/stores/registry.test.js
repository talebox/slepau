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
import { readFileSync, readdirSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { join, sep } from "node:path"

const registry = readFileSync(new URL("./registry.js", import.meta.url), "utf8")
const islands = readFileSync(new URL("./islands.js", import.meta.url), "utf8")
const atoms = readFileSync(new URL("../utils/atoms.js", import.meta.url), "utf8")
const optics = readFileSync(
	new URL("../../../scripts/optics.nu", import.meta.url),
	"utf8"
)

/** [name, hue_offset] for every entry, straight out of the source. */
const entries = [...registry.matchAll(/name:\s*"(\w+)",\s*\n\s*hue_offset:\s*(-?\d+)/g)].map(
	(m) => [m[1], Number(m[2])]
)
/** name → hue for the standalone doors, out of the same source… */
const door_hues = Object.fromEntries(
	[...registry.match(/DOOR_HUES = \{([^}]*)\}/)[1].matchAll(/(\w+):\s*(-?\d+)/g)].map(
		(m) => [m[1], Number(m[2])]
	)
)
/** …and the whole fan, islands and doors — registry.js's HUES, re-derived. */
const hues = { ...Object.fromEntries(entries), ...door_hues }

test("the registry parses (or this test is watching nothing)", () => {
	assert.ok(entries.length >= 2, `found ${entries.length} entries`)
})

test("every island in the manifest has a loader, and no loader is orphaned", () => {
	const loaders = [...islands.matchAll(/^\t(\w+):/gm)].map((m) => m[1])
	const names = entries.map(([name]) => name)
	assert.deepEqual(loaders.sort(), [...names].sort())
})

// Catches two apps landing on the same tilt — tavla took 45 while samn's door
// still said 45; the fan must stay one offset per app.
test("hue offsets are unique across islands and doors", () => {
	assert.ok(Object.keys(door_hues).length >= 2, "DOOR_HUES parses")
	const vals = Object.values(hues)
	assert.equal(new Set(vals).size, vals.length, JSON.stringify(hues))
})

// Catches a geared island with no atoms of its own — Atoms.svelte falls back
// to vreji's dialect silently, so tavla shipped geared and mute.
test("every geared island speaks a dialect", () => {
	const geared = [
		...registry.matchAll(/name:\s*"(\w+)",\s*\n\s*hue_offset:\s*-?\d+,\s*\n\s*teeth:\s*\d+/g),
	].map((m) => m[1])
	assert.ok(geared.length >= 2, `found ${geared.length} geared islands`)
	const dialects = [
		...atoms.match(/export const DIALECTS = \{([^}]*)\}/)[1].matchAll(/\w+/g),
	].map((m) => m[0])
	for (const name of geared)
		assert.ok(dialects.includes(name), `${name} has a gear but no dialect in atoms.js`)
})

// Catches a door's own scss tilting a hue the table left behind — samn moved
// to 60 in the registry while its :root said 45. chunk tilts in two files;
// every occurrence must agree with the fan.
test("every :root hue tilt under web/apps matches the fan", () => {
	const apps_dir = fileURLToPath(new URL("../../apps/", import.meta.url))
	let found = 0
	for (const rel of readdirSync(apps_dir, { recursive: true })) {
		if (!rel.endsWith(".scss")) continue
		const app = rel.split(sep)[0]
		const src = readFileSync(join(apps_dir, rel), "utf8")
		for (const m of src.matchAll(/:root\s*\{\s*--hue-offset:\s*(-?\d+)/g)) {
			found++
			assert.equal(
				Number(m[1]),
				hues[app],
				`${rel} tilts ${m[1]}, the registry says ${hues[app]}`
			)
		}
	}
	assert.ok(found >= 5, `found ${found} :root tilts (is the regex watching nothing?)`)
})

// Catches optics.nu baking favicons on a stale offset — its HUES table had no
// tavla row and samn stuck at 45. Extras there (emojis, login, play) are its own.
test("optics.nu's HUES mirrors the registry", () => {
	const block = optics.match(/const HUES = \{([\s\S]*?)\}/)[1]
	const table = Object.fromEntries(
		[...block.matchAll(/(\w+):\s*(-?\d+)/g)].map((m) => [m[1], Number(m[2])])
	)
	for (const [name, hue] of Object.entries(hues))
		assert.equal(table[name], hue, `optics.nu HUES.${name}`)
})

// Catches a corner named in the registry and never published — the gear parks
// somewhere the entry did not ask for, or the island lays out around a corner
// that moved (`docs/ui/chrome.md`, the notch discipline).
test("the corner an island asks for is published where the stylesheet reads it", () => {
	// exactly the islands that ask for one say so, and the sample is not empty
	const asked = [...registry.matchAll(/corner:\s*"(left|right)",/g)];
	assert.equal(asked.length, 1, "found " + asked.length + " corners (is this watching nothing?)");
	assert.equal(asked[0][1], "right", "the right corner is tavla's, whose drawer owns the left");
	const at = registry.indexOf("corner:");
	assert.ok(
		registry.lastIndexOf('name: "tavla"', at) > registry.lastIndexOf('name: "kurji"', at),
		"the corner sits in tavla's entry, beside its teeth"
	);
	// …and the loaders publish it on the body, the element the stylesheet's
	// notch classes and the machine both read — left written out, so the
	// document never keeps a corner the island that asked for it has left
	assert.match(
		islands,
		/dataset\.gearCorner\s*=\s*entry\.corner === "right"\s*\?\s*"right"\s*:\s*"left"/
	);
});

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
