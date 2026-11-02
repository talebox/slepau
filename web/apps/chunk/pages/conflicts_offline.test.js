/**
 * **Conflicts are the box's page, so offline the unanswered inbox says the
 * one sentence instead of spinning.**
 *
 * A conflict copy is a real chunk the box recognised (`conflict_of`) and the
 * mirror never invents one — `views/conflicts` is the box's list, not a local
 * overlay (`docs/offline.md`, "What still needs a box"). Fetched online it is
 * cached and answers last-known, but a device that never visited the inbox is
 * waiting on a request nobody will answer, and `{#if !$conflicts$}` left
 * "Asking the server…" as the last word for ever.
 *
 * One branch, on the machine's own declared state (`pending$`'s `offline`, in
 * a shell), and the house's one sentence (`@comps/Offline`). An inbox that
 * answered — even an empty one — keeps what it said, and online nothing
 * changes.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const conflicts = readFileSync(new URL("./Conflicts.svelte", import.meta.url), "utf8")

test("an inbox that never arrived says the one offline sentence, not a spinner", () => {
	assert.match(
		conflicts,
		/import Offline from "@comps\/Offline\.svelte"/,
		"the house's one sentence, not a second wording"
	)
	assert.match(
		conflicts,
		/\$: offline = in_app && \$pending\$\?\.state === "offline"/,
		"the machine's declared state, and only in a shell"
	)
	assert.match(
		conflicts,
		/\{#if !\$conflicts\$ && offline\}\s*<Offline \/>\s*\{:else if !\$conflicts\$\}\s*<p class="detail">Asking the server…<\/p>/,
		"the sentence stands exactly where the unanswered page spun"
	)
})

test("an inbox that answered keeps its rows, and online nothing changes", () => {
	// Last-known is not a sentence: an empty inbox keeps its own invitation,
	// and a pile keeps its cards.
	assert.match(
		conflicts,
		/\{:else if !groups\.length\}\s*<div class="tip fc">\s*<span>Nothing to resolve/,
		"the empty inbox still says so"
	)
	assert.match(
		conflicts,
		/\{:else\}\s*<!-- `out:slide\|local`/,
		"an answered inbox is still drawn"
	)
	assert.ok(
		!/\{#if !\$conflicts\$\}\s*<p class="detail">Asking the server…<\/p>/.test(
			conflicts
		),
		"the unanswered inbox no longer spins unconditionally"
	)
})
