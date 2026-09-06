import { test } from "node:test"
import assert from "node:assert/strict"

import { compose, settled } from "./lib/compose.js"

const user = (content, node) => ({ role: "user", content, node })
const asst = (content, node, parts) => ({ role: "assistant", content, node, parts })
/** A message this page sent: a local key, and the node once the box named it. */
const sent = (content, node = null, key = "k1") => ({ role: "user", content, key, node })

test("the view alone is the log", () => {
	const view = [user("hi", "a"), asst("hello", "b", [{ kind: "text", text: "hello" }])]
	assert.deepEqual(compose({ view }), view)
	assert.deepEqual(compose({ view: null }), [])
})

test("an unacknowledged message shows, before the live answer", () => {
	const view = [user("hi", "a"), asst("hello", "b")]
	const live = { role: "assistant", content: "", parts: [] }
	const msg = sent("and?")
	const out = compose({ view, pending: [msg], live })
	assert.deepEqual(out.map((m) => m.content), ["hi", "hello", "and?", ""])
	// Even when the view already holds the same words: no node, no match.
	const out2 = compose({ view: [...view, user("and?", "c")], pending: [msg], live })
	assert.deepEqual(out2.map((m) => m.content), ["hi", "hello", "and?", "and?", ""])
	// A new chat: no view yet, the message stands alone.
	assert.deepEqual(compose({ view: null, pending: [msg] }).map((m) => m.content), ["and?"])
})

test("an acknowledged message is dropped once the view carries its node", () => {
	const view = [user("hi", "a"), asst("hello", "b")]
	const live = { role: "assistant", content: "", parts: [] }
	const msg = sent("and?", "c")
	// Named by the box, not yet in the view: still shown.
	const out = compose({ view, pending: [msg], live })
	assert.deepEqual(out.map((m) => m.content), ["hi", "hello", "and?", ""])
	// The view caught up: the view's copy stands in for ours.
	const out2 = compose({ view: [...view, user("and?", "c")], pending: [msg], live })
	assert.deepEqual(out2.map((m) => m.content), ["hi", "hello", "and?", ""])
	assert.equal(out2[2].node, "c")
	// The same text under another node is somebody else's message.
	const out3 = compose({ view: [...view, user("and?", "zzz")], pending: [msg], live })
	assert.deepEqual(out3.map((m) => m.content), ["hi", "hello", "and?", "and?", ""])
})

test("identical text twice is two messages", () => {
	const view = [user("hi", "a"), asst("hello", "b")]
	const live = { role: "assistant", content: "", parts: [] }
	const again = sent("hi", "c")
	assert.deepEqual(compose({ view, pending: [again], live }).map((m) => m.content), ["hi", "hello", "hi", ""])
	const caught = [...view, user("hi", "c")]
	assert.deepEqual(compose({ view: caught, pending: [again], live }).map((m) => m.content), ["hi", "hello", "hi", ""])
	// Trailing whitespace is the box's to trim; it plays no part here.
	const spaced = sent("hi ", "c")
	assert.deepEqual(compose({ view: caught, pending: [spaced], live }).map((m) => m.content), ["hi", "hello", "hi", ""])
})

test("queued messages follow the live answer", () => {
	const view = [user("hi", "a")]
	const live = { role: "assistant", content: "hel", parts: [] }
	const pending = [
		sent("hi", "a"),
		{ ...sent("second", null, "k2"), queued: true },
		{ ...sent("third", null, "k3"), queued: true },
	]
	const out = compose({ view, pending, live })
	assert.deepEqual(out.map((m) => m.content), ["hi", "hel", "second", "third"])
	assert.equal(out[2].queued, true)
})

test("a queued message with nothing in flight is still queued", () => {
	const view = [user("hi", "a"), asst("hello", "b")]
	const pending = [{ ...sent("later"), queued: true }]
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

test("a live copy settles only against a later view that isn't running", () => {
	const live = { start_seq: 3, ended: true }
	assert.equal(settled({ running: false, seq: 4 }, live), true)
	assert.equal(settled({ running: true, seq: 4 }, live), false)
	// Same save as the one that started the turn, or older: not yet.
	assert.equal(settled({ running: false, seq: 3 }, live), false)
	assert.equal(settled({ running: false, seq: 1 }, live), false)
	// `ended` plays no part: the view says when the answer is saved.
	assert.equal(settled({ running: false, seq: 4 }, { start_seq: 3, ended: false }), true)
	// A copy that doesn't know its turn's seq yet can't settle.
	assert.equal(settled({ running: false, seq: 4 }, { start_seq: null }), false)
	assert.equal(settled({ running: false, seq: 4 }, { start_seq: undefined }), false)
	assert.equal(settled(null, live), false)
	assert.equal(settled({ running: false, seq: 4 }, null), false)
})

test("a view that already holds the answer's node has settled it, running or not", () => {
	const live = { start_seq: 3, ended: true, asst: { role: "assistant", node: "b" } }
	// The next turn began before this page saw the save that ended this one.
	const next = { running: true, seq: 5, messages: [user("hi", "a"), asst("hello", "b"), user("more", "c")] }
	assert.equal(settled(next, live), true)
	// Another answer's node is not ours.
	assert.equal(settled({ ...next, messages: [user("hi", "a"), asst("hello", "zzz")] }, live), false)
	// No node yet (no `turn_end`): only seq decides.
	assert.equal(settled(next, { start_seq: 3, asst: { role: "assistant" } }), false)
})
