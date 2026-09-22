/**
 * SHELL-8, pinned at the source: the login door lets you zoom, and every
 * field has a name a screen reader reads.
 *
 * A *source* guard, deliberately — not a browser test. web's `node --test` has
 * no DOM lane (`docs/app_testing.md` lane 3 is still a plan), so nothing here
 * can mount an `<input>` and ask the accessibility tree what it is called. What
 * is checkable is exactly the two strings the audit found missing: the
 * viewport's `user-scalable` refusal, and the name/autocomplete every field of
 * both form components must carry.
 *
 * `autocomplete` earns the strictest check of the three, because its token is
 * a closed vocabulary with no second reader: `new_pass` for `new-password`
 * compiles, renders, and only shows up as the browser filling the wrong field.
 *
 * The counts are part of the contract. A new field that nobody labelled should
 * fail here rather than slip in behind a loop that found nothing.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")

const html = read("./index.html")

/** `[\s\S]` rather than `.` so a multi-line tag counts — Invite's inputs are one attribute per line. */
const INPUT = /<input\b[\s\S]*?\/>/g

/** The value of `name`'s attribute in `tag`, or undefined. Attribute must start the tag or follow whitespace. */
const attr = (tag, name) => tag.match(new RegExp(`(?:^|\\s)${name}="([^"]*)"`))?.[1]

const AUTOCOMPLETE = ["username", "current-password", "new-password"]

test("the door lets you pinch-zoom", () => {
	assert.ok(!/user-scalable/.test(html), "no `user-scalable` token anywhere in the viewport meta")
	assert.match(
		html,
		/content="[^"]*width=device-width[^"]*"/,
		"…and the viewport it stopped refusing is still a viewport",
	)
})

for (const [name, count] of [
	["Login.svelte", 5], // three reset fields, two sign-in fields
	["Invite.svelte", 3], // username, password, password again
]) {
	test(`all ${count} fields in ${name} have an accessible name and an autocomplete token`, () => {
		const src = read(`./${name}`)
		const tags = src.match(INPUT) ?? []
		assert.equal(
			tags.length,
			count,
			`expected ${count} <input> in ${name}, found ${tags.length} — the count is the contract`,
		)
		for (const tag of tags) {
			assert.ok(attr(tag, "aria-label")?.trim(), `no accessible name: ${tag}`)
			const token = attr(tag, "autocomplete")?.trim()
			assert.ok(token, `no autocomplete: ${tag}`)
			assert.ok(
				AUTOCOMPLETE.includes(token),
				`"${token}" is not one of ${AUTOCOMPLETE.join(", ")}: ${tag}`,
			)
		}
	})
}
