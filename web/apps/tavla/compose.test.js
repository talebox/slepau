import { test } from "node:test"
import assert from "node:assert/strict"

import { compose, settled } from "./lib/compose.js"

const user = (content, node) => ({ role: "user", content, node })
const asst = (content, node, parts) => ({ role: "assistant", content, node, parts })

test("the view alone is the log", () => {
	const view = [user("hi", "a"), asst("hello", "b", [{ kind: "text", text: "hello" }])]
	assert.deepEqual(compose({ view }), view)
	assert.deepEqual(compose({ view: null }), [])
})

test("an in-flight message shows until the view carries it", () => {
	const view = [user("hi", "a"), asst("hello", "b")]
	const live = { role: "assistant", content: "", parts: [] }
	// Sent, not yet in the view: shown after the view, before the live answer.
	const out = compose({ view, pending: [{ role: "user", content: "and?" }], live })
	assert.deepEqual(out.map((m) => m.content), ["hi", "hello", "and?", ""])
	// The view caught up: the same message isn't shown twice.
	const caught = [...view, user("and?", "c")]
	const out2 = compose({ view: caught, pending: [{ role: "user", content: "and?" }], live })
	assert.deepEqual(out2.map((m) => m.content), ["hi", "hello", "and?", ""])
})

test("queued messages follow the live answer", () => {
	const view = [user("hi", "a")]
	const live = { role: "assistant", content: "hel", parts: [] }
	const pending = [
		{ role: "user", content: "hi" },
		{ role: "user", content: "second", queued: true },
		{ role: "user", content: "third", queued: true },
	]
	const out = compose({ view, pending, live })
	assert.deepEqual(out.map((m) => m.content), ["hi", "hel", "second", "third"])
	assert.equal(out[2].queued, true)
})

test("a queued message with nothing in flight is still queued", () => {
	const view = [user("hi", "a"), asst("hello", "b")]
	const pending = [{ role: "user", content: "later", queued: true }]
	const out = compose({ view, pending })
	assert.deepEqual(out.map((m) => m.content), ["hi", "hello", "later"])
	assert.equal(out[2].queued, true)
})

test("this device's thinking rides the view's answer", () => {
	const view = [user("hi", "a"), asst("hello", "b", [{ kind: "text", text: "hello" }])]
	const local = {
		b: { parts: [{ kind: "reasoning", text: "hmm" }, { kind: "text", text: "hello" }], stopped: true },
	}
	const out = compose({ view, local })
	assert.equal(out[1].parts.length, 2)
	assert.equal(out[1].parts[0].kind, "reasoning")
	assert.equal(out[1].stopped, true)
	// Untouched view objects: the view is the socket's, not ours to mutate.
	assert.equal(view[1].parts.length, 1)
})

test("a live copy settles only once the view has caught up", () => {
	assert.equal(settled({ running: true }, { ended: true }), false)
	assert.equal(settled({ running: false }, { ended: false }), false)
	assert.equal(settled({ running: false }, { ended: true }), true)
	assert.equal(settled(null, { ended: true }), false)
	assert.equal(settled({ running: false }, null), false)
})
