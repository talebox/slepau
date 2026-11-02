/**
 * **The one sentence for a box that isn't there** (`@utils/offline`) — and the
 * component that renders it, read as text the way the house holds its pages
 * (`apps/auth/desk.test.js`).
 *
 * The marker itself lives with the transport that mints it
 * (`network.test.js`: only the core's own `503 Offline` counts, never a real
 * service's 503); this file holds the words and that every page that can meet
 * that marker says the same ones.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

import { OFFLINE, saved_here } from "./offline.js"

test("with nothing held, the box simply isn't there", () => {
	assert.equal(OFFLINE, "Offline — the box isn't here.")
	assert.equal(saved_here(), OFFLINE)
	assert.equal(saved_here(0), OFFLINE)
	assert.equal(saved_here("0"), OFFLINE)
})

test("with writes held, the journal's count rides the one line", () => {
	// The brief's exact shape (`docs/offline.md`): Offline — N saved here.
	assert.equal(saved_here(1), "Offline — 1 saved here")
	assert.equal(saved_here(3), "Offline — 3 saved here")
	// A bridge answer is normalized, but the rule is the rule: never -1, never
	// a fraction, never "NaN saved here".
	assert.equal(saved_here(-2), OFFLINE)
	assert.equal(saved_here("4"), "Offline — 4 saved here")
	assert.equal(saved_here(2.9), "Offline — 2 saved here")
	assert.equal(saved_here("nope"), OFFLINE)
})

test("the component renders the one line from the journal's count", () => {
	const src = readFileSync(
		new URL("../comps/Offline.svelte", import.meta.url),
		"utf8",
	)
	// The count is `pending$`'s — the journal's own, never a local tally.
	assert.match(src, /import \{ pending\$ \} from "\.\.\/stores\/bridge"/)
	assert.match(src, /\{saved_here\(\$pending\$\?\.count\)\}/)
	// It is a line, not a spinner and not an error card.
	assert.ok(!/import Loading|<Loading/.test(src), "no spinner: the wait is over")
	assert.ok(!/statusText|<status/.test(src), "no wire words")
	assert.doesNotThrow(() =>
		compile(src, { generate: "dom", filename: "./Offline.svelte" }),
	)
})
