/**
 * Who gets the hand-over after a refusal (docs/auth_roles.md, Decision 5).
 *
 * The refusal shape is `fetchE`'s — `"<status> <body>"` — and the body is
 * `assert_name_free`'s sentence, from slepau/auth/src/db/new.rs. The phrase
 * is the contract between the box and the button, so the last test reads
 * new.rs itself: a sentence reworded there without this phrase goes red
 * here, rather than quietly costing every super the hand-over.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { DEPARTED, is_departed, offer_reclaim } from "./reclaim.js"

/** What `POST /auth/users` answers for a departed name, as the box writes it */
const departed = (name) =>
	`500 '${name}' belonged to somebody who left, and their things still carry the name. A super can hand the name over if that's really what you want — the new ${name} inherits the old one's tale.`

test("a super who trips on a departed name is offered the hand-over", () => {
	assert.equal(is_departed(departed("bob")), true)
	assert.equal(offer_reclaim(departed("bob"), true), true)
})

test("a member or an admin keeps the sentence, which already names who to ask", () => {
	assert.equal(offer_reclaim(departed("bob"), false), false)
	assert.equal(offer_reclaim(departed("bob"), undefined), false)
})

test("any other refusal is just a refusal", () => {
	for (const e of [
		'403 "UserTaken"',
		'403 {"InvalidUsername":"a-z, 0-9, _, 3 to 20 long"}',
		"500 Internal error",
		"Network error",
		new TypeError("Failed to fetch"),
		undefined,
	]) {
		assert.equal(is_departed(e), false, String(e))
		assert.equal(offer_reclaim(e, true), false, String(e))
	}
})

test("the phrase is the box's own — new.rs still says it", () => {
	const src = readFileSync(
		new URL("../../../slepau/auth/src/db/new.rs", import.meta.url),
		"utf8",
	)
	assert.match(src, DEPARTED)
})
