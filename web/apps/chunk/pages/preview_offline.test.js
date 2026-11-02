/**
 * **A preview is a note the box serves, so a box that isn't there is not the
 * owner's share line.**
 *
 * `Preview.svelte` is the guest door's page (`/preview/:id`), a plain browser
 * with no core, no mirror and nothing queued. Its view arrives over the
 * socket, and `{:else}` blamed the owner for every empty one: "Chunk not
 * available — check that the owner has at least allowed read access by
 * public `share: public read`." Offline, or with the box down, that is a
 * false accusation — nobody answered, so nobody refused.
 *
 * The guest door's one honesty surface is the socket (`socket_status$`,
 * `@utils/honesty`): a view that never arrived while the wire is down says the
 * one offline sentence (`@utils/offline`). A box that answered "no" — no such
 * note, no public read — leaves the socket up, so the sharing sentence keeps
 * its case.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const preview = readFileSync(new URL("./Preview.svelte", import.meta.url), "utf8")

test("a box that isn't there says so, instead of blaming the owner's sharing", () => {
	assert.match(
		preview,
		/import \{ socket_status\$ \} from "@stores\/socket"/,
		"the guest door's connection state, not a core 503 it can't receive"
	)
	assert.match(
		preview,
		/\$: unreachable = !view && !!\$socket_status\$/,
		"only a missing view on a down socket is unreachable"
	)
	assert.match(
		preview,
		/import \{ OFFLINE \} from "@utils\/offline"/,
		"the house's one sentence, not a second wording"
	)
	assert.match(
		preview,
		/\{:else if unreachable\}\s*<h1>\{OFFLINE\}<\/h1>\s*<p>/,
		"the sentence stands where the false accusation did"
	)
})

test("online, a box that answered keeps the sharing sentence", () => {
	// The refusal is still the owner's share line — that is the one case the
	// old page was written for, and the new branch must not swallow it.
	assert.match(
		preview,
		/\{:else\}\s*<h1>Chunk not available<\/h1>\s*<p>\s*Check that the owner has at least allowed read access by public\s*<code>share: public read<\/code>/,
		"an answered \"no\" still names the share"
	)
	// A view that arrived draws the note exactly as before.
	assert.match(
		preview,
		/\{#if view\}\s*<h1>\{view\.props\?\.title \?\? ""\}<\/h1>/,
		"an answered note is untouched"
	)
})
