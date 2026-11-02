/**
 * **A graph that never arrived said why, instead of drawing `Root` alone.**
 *
 * `views/graph` is asked from the socket and only a box answers; fetched
 * online it is cached and answers last-known, but with no box and no cache
 * the page's own defaults (`nodes = []`, `parents = [root]`) drew one lone
 * "Root" node — the map of an empty household rather than a map that never
 * came. That is a silent lie offline, and the house's voice says the truth in
 * one sentence (`@comps/Offline`).
 *
 * The branch is the machine's declared `offline`, and it only stands where
 * nothing was ever held (`!$view$`): a graph that answered, however stale,
 * keeps its map. Online nothing changes.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const graph = readFileSync(new URL("./Graph.svelte", import.meta.url), "utf8")

test("a graph that never arrived says why, in the house's voice", () => {
	assert.match(
		graph,
		/import Offline from "@comps\/Offline\.svelte"/,
		"the house's one sentence, not a second wording"
	)
	assert.match(
		graph,
		/\$: offline = in_app && \$pending\$\?\.state === "offline"/,
		"the machine's declared state, and only in a shell"
	)
	assert.match(
		graph,
		/\{#if offline && !\$view\$\}\s*<div class="absent"><Offline \/><\/div>\s*\{:else\}/,
		"the sentence stands where the map would have"
	)
	// `Root` is a default, not an answer: the `{:else}` above keeps the map —
	// and so the lone root — out of the offline branch.
})

test("a graph that answered keeps its map, and online nothing changes", () => {
	// Last-known is not a sentence: `$view$` holding an answer draws it,
	// whether it is fresh or stale.
	assert.match(
		graph,
		/\{:else\}\s*\{#each nodes_flat as node \(node\.id\)\}/,
		"an answered graph is still drawn"
	)
	assert.match(
		graph,
		/\$: view\$ = db\.subscribeTo\(CHUNK\.view_graph\(id \|\| null\)\);/,
		"the read is untouched"
	)
	// The side actions (zoom, and the select/add/remove stack) are not the
	// map: they stand outside the branch, so offline still offers them.
	assert.match(
		graph,
		/\{\/if\}\n\n\t<div class="side-actions">/,
		"the actions are outside the branch"
	)
})
