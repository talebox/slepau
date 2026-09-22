/**
 * SHELL-10: the notification cards are announced.
 *
 * The card container is the only error channel for login and password change
 * (`Login.svelte`) and for uploads — and it was silent to assistive tech:
 * `{#each}` appends a card, and nothing told a screen reader it had arrived.
 * The whole fix the audit asked for is **one attribute**, `role="status"`: a
 * polite live region. The role implies `aria-live="polite"`, so there is
 * nothing to write twice, and `status` (not `alert`) is the right politeness —
 * a failed login has no second to spare, but it is not an interruption.
 *
 * A source guard, deliberately: web's `node --test` has no DOM lane
 * (`docs/app_testing.md` lane 3 is still a plan), so nothing here can watch the
 * accessibility tree. Checkable as text: that the attribute is on the div that
 * actually holds the cards, and not merely somewhere in the file.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const src = readFileSync(new URL("./Notifications.svelte", import.meta.url), "utf8")

test("the card container is a polite live region", () => {
	const container = src.match(/<div\b[^>]*class="container[^"]*"[^>]*>/)
	assert.ok(container, "the container div is still there")
	assert.match(container[0], /\brole="status"/, `a card is announced as it appears: ${container[0]}`)
	// …and it is *this* div that holds the cards: an attribute moved to a
	// wrapper, or to a div the cards never land in, announces nothing.
	const after = src.slice(src.indexOf(container[0]) + container[0].length)
	assert.match(after.trimStart(), /^\{#each/, "the cards are the container's children")
})
