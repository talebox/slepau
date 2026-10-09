/**
 * WEB-6 (robustness 2026-09-06 §3.8): a save that comes back rejected must
 * not take what you typed with it. The socket's own give-ups — the reply timer,
 * a let-go connection — are not the server saying no, and the paragraph typed
 * since the last ack stays in the box until it can go again. Only a server
 * refusal reverts the box, and even then the words are handed back first.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { TRANSIENT, after_rejection, is_transient } from "./autosave.js"

const saved = "# Note\n\n"
const typed = "# Note\n\nThe paragraph typed since the last ack."

test("a timed-out autosave leaves what you typed in the box, and goes again", () => {
	const r = after_rejection("Request timed out", { typed, saved })
	assert.equal(r.value, typed, "the textarea still holds the typed text")
	assert.equal(r.resend, true)
	assert.equal(r.copy, undefined, "nothing left the box, nothing to hand back")
})

test("a released connection is the same: the server never got to say", () => {
	const r = after_rejection("Connection released", { typed, saved })
	assert.equal(r.value, typed)
	assert.equal(r.resend, true)
})

test("a rejection with no sentence is nobody saying no", () => {
	for (const reason of [undefined, null, ""]) {
		assert.equal(is_transient(reason), true)
		assert.equal(after_rejection(reason, { typed, saved }).value, typed)
	}
})

test("the server's no reverts the box — and hands the words back first", () => {
	for (const reason of ["NotFound", "AuthError", "'nope' is not a ChunkId"]) {
		assert.equal(is_transient(reason), false)
		const r = after_rejection(reason, { typed, saved })
		assert.equal(r.value, saved, "the server's text is the note's truth again")
		assert.equal(r.resend, false, "asking again would only be refused again")
		assert.equal(r.copy, typed, "what you typed is offered as a copy")
	}
})

test("a refusal of text the server already has offers nothing", () => {
	const r = after_rejection("NotFound", { typed: saved, saved })
	assert.equal(r.value, saved)
	assert.equal(r.copy, undefined)
	assert.equal(after_rejection("NotFound", { typed: "", saved }).copy, undefined)
})

/**
 * The classification is by sentence, so the list here and the sentences the
 * socket store actually produces must be one list — a third give-up added to
 * `socket.ts` would otherwise arrive here as a "refusal" and revert the box.
 */
test("the transient sentences are exactly the socket's own", () => {
	const src = readFileSync(new URL("../../../common/stores/socket.ts", import.meta.url), "utf8")
	// Every literal the store hands to an error callback: `cbs?.[1]?.("…")`
	const spoken = [...src.matchAll(/\?\.\[1\]\?\.\(\s*"([^"]+)"\s*\)/g)].map((m) => m[1])
	assert.ok(spoken.length >= 2, "the store's give-ups are still spelled as literals")
	assert.deepEqual(new Set(TRANSIENT), new Set(spoken))
})
