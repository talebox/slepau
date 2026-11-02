/**
 * **The well has no mirror of its own, so offline it owed a sentence.**
 *
 * The core's walk fetches `views/notes` and the notes it lists
 * (`app/src-tauri/src/core/mod.rs::resync_walk`), never `views/well/{id}` —
 * the well's own view arrives only if the page once read it online. A device
 * that never did drew an empty `.container`: no card, no words, which reads
 * as *you have no notes* rather than *the box isn't here*. It is the island's
 * landing (`Views.svelte` sends `/` to `/well/`), so that was the first thing
 * a person met offline.
 *
 * One branch, the shared component and the shared words (`@comps/Offline`,
 * `@utils/offline`), and the machine's own declared state — not a timeout and
 * not a guess. A well that *answered*, however stale, is last-known and keeps
 * its rows; only the well that never arrived says it.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const well = readFileSync(new URL("./Well.svelte", import.meta.url), "utf8")

test("a well that never arrived says the one offline sentence", () => {
	assert.match(
		well,
		/import Offline from "@comps\/Offline\.svelte"/,
		"the house's one sentence, not a second wording"
	)
	assert.match(
		well,
		/\$: offline = in_app && \$pending\$\?\.state === "offline"/,
		"the machine's declared state, and only in a shell"
	)
	// Where the rows would have stood: the `{#if nodes}` else, after the empty
	// well's own ghost card has had its say.
	assert.match(
		well,
		/\{:else if offline\}\s*<Offline \/>\s*\{\/if\}/,
		"the branch stands where the rows would have"
	)
})

test("an empty well online is still the invitation, not a sentence", () => {
	// `nodes = []` (the box answered: nothing here yet) keeps the ghost card;
	// the sentence is for a view that never came, so the ghost and the branch
	// are siblings under `{#if nodes}` rather than one replacing the other.
	const empty = /\{:else\}\s*<!-- An empty well/.test(well)
	assert.ok(empty, "the empty well's ghost card is still the else of a drawn well")
	assert.ok(
		!/\{:else if offline\}[\s\S]{0,200}ghost/.test(well),
		"offline is not the empty well's branch"
	)
})
