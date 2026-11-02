/**
 * **The trash is the box's page, so offline it owed a sentence or its
 * last-known rows — never "Asking the server…" for ever.**
 *
 * `views/trash` has no mirror (`app/src-tauri/src/core/mod.rs::resync_walk`
 * walks `views/notes` and the notes it lists, never the trash), so a device
 * that never visited the page has nothing to draw offline and the socket's
 * request is never answered. The page sat on `{#if !rows}` — a spinner as the
 * last word (`docs/offline.md`: "no spinner is the last word").
 *
 * One branch, the machine's own declared state (`pending$`'s `offline`, in a
 * shell) and the house's one sentence (`@comps/Offline`). A listing that
 * answered, however stale, is last-known and keeps its rows; online nothing
 * changes.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const trash = readFileSync(new URL("./Trash.svelte", import.meta.url), "utf8")

test("a trash that never arrived says the one offline sentence, not a spinner", () => {
	assert.match(
		trash,
		/import Offline from "@comps\/Offline\.svelte"/,
		"the house's one sentence, not a second wording"
	)
	assert.match(
		trash,
		/\$: offline = in_app && \$pending\$\?\.state === "offline"/,
		"the machine's declared state, and only in a shell"
	)
	assert.match(
		trash,
		/\{#if !rows && offline\}\s*<Offline \/>\s*\{:else if !rows\}\s*<p class="detail">Asking the server…<\/p>/,
		"the sentence stands exactly where the unanswered page spun"
	)
})

test("a trash that answered keeps its rows, and online nothing changes", () => {
	// Last-known is not a sentence: `rows` may be stale and still draw, and
	// the empty listing's own words are untouched.
	assert.ok(
		/\{:else if !rows\.length\}\s*<div class="tip fc">\s*<span>Nothing in the trash\.<\/span>/.test(
			trash
		),
		"the empty trash still says so"
	)
	assert.ok(
		/\{:else\}\s*<p class="detail">\{TRASH_LINE\}<\/p>/.test(trash),
		"an answered listing is still drawn"
	)
	// The spinner is the online branch: the offline test can only be reached
	// through the guard, so a page asked online keeps its old behaviour.
	assert.ok(
		!/\{#if !rows\}\s*<p class="detail">Asking the server…<\/p>/.test(trash),
		"the unanswered page no longer spins unconditionally"
	)
})
