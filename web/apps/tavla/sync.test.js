import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { create_sync, as_message, with_thinking } from "./lib/sync.js"
import { mint_id } from "./lib/ids.js"

const user = (content, node) => ({ role: "user", content, node })
const asst = (content, node, parts) => ({ role: "assistant", content, node, parts })
const never = async () => assert.fail("nothing should be POSTed")

// ── Rule 1: render the last view received, replace wholesale ──────────
test("a view replaces the held one wholesale — the object itself, no blending", () => {
	const sync = create_sync(never)
	const v1 = { seq: 1, messages: [user("hi", "a")], pending: asst("hel", "x", []) }
	const v2 = { seq: 2, messages: [user("hi", "a"), asst("hello", "x")], pending: null }
	sync.view("c", v1)
	assert.equal(sync.view("c", v2), v2)
	assert.equal(get(sync.views$).get("c"), v2)
})

// ── Rule 2: drop lower seq, accept equal ───────────────────────────────
test("a lower seq is dropped, an equal one accepted", () => {
	const sync = create_sync(never)
	const held = { seq: 3, messages: [user("hi", "a")], pending: null }
	sync.view("c", held)
	// Older news: the held view stands.
	assert.equal(sync.view("c", { seq: 2, messages: [], pending: null }), held)
	assert.equal(get(sync.views$).get("c"), held)
	// Equal: pending grows without a save.
	const grown = { seq: 3, messages: [user("hi", "a")], pending: asst("hel", "x") }
	assert.equal(sync.view("c", grown), grown)
	assert.equal(get(sync.views$).get("c"), grown)
})

// ── Rule 4: the ghost ──────────────────────────────────────────────────
test("the ghost dies at `seq >= reply.seq` — no text, no node matching", async () => {
	const sync = create_sync(async () => ({ conversation: "c", seq: 5 }))
	const r = await sync.send("c", "hi there")
	assert.deepEqual(r, { ok: true, id: "c", seq: 5 })
	assert.equal(get(sync.ghosts$).get("c").text, "hi there")
	// A view from before the save: the ghost survives.
	sync.view("c", { seq: 4, messages: [], pending: null })
	assert.ok(get(sync.ghosts$).has("c"))
	// The save's view — carrying no matching text or node at all.
	sync.view("c", { seq: 5, messages: [], pending: null })
	assert.ok(!get(sync.ghosts$).has("c"))
})

test("a ghost whose POST hasn't replied yet outlives every view", async () => {
	let reply
	const sync = create_sync(() => new Promise((res) => (reply = res)))
	const done = sync.send("c", "hi")
	sync.view("c", { seq: 9, messages: [], pending: null })
	assert.ok(get(sync.ghosts$).has("c")) // no seq to die by yet
	reply({ conversation: "c", seq: 9 })
	await done
	// The receipt landed after the view: the death check runs then.
	assert.ok(!get(sync.ghosts$).has("c"))
})

test("a failed POST takes the ghost with it and hands the text back", async () => {
	const sync = create_sync(async () => {
		throw "500 the box is having a day"
	})
	const r = await sync.send("c", "hi")
	assert.equal(r.ok, false)
	assert.equal(r.error, "500 the box is having a day")
	assert.ok(!get(sync.ghosts$).has("c"))
})

test("409: nothing saved — the ghost goes, the text is the caller's again", async () => {
	const sync = create_sync(async () => {
		throw "409 a turn is already running"
	})
	const r = await sync.send("c", "another?")
	assert.equal(r.ok, false)
	assert.match(String(r.error), /^409/)
	assert.ok(!get(sync.ghosts$).has("c"))
	// The held view was never touched.
	assert.equal(get(sync.views$).get("c"), undefined)
})

test("one turn per conversation: at most one ghost", async () => {
	const sync = create_sync(async () => ({ seq: 1 }))
	await sync.send("c", "one")
	await sync.send("c", "two")
	const ghosts = get(sync.ghosts$)
	assert.equal([...ghosts.keys()].length, 1)
	assert.equal(ghosts.get("c").text, "two")
})

test("a turn with nothing new to say (retry) casts no ghost", async () => {
	const posts = []
	const sync = create_sync(async (b) => (posts.push(b), { seq: 7 }))
	const r = await sync.send("c", null, { anchor: { node: "n1", branch: true } })
	assert.equal(r.ok, true)
	assert.deepEqual(posts[0].messages, [])
	assert.deepEqual(posts[0].anchor, { node: "n1", branch: true })
	assert.ok(!get(sync.ghosts$).has("c"))
})

// ── The minted-id send flow ────────────────────────────────────────────
test("a new chat: minted id on the POST, the empty transcript isn't the save", async () => {
	const posts = []
	const sync = create_sync(async (body) => {
		posts.push(body)
		return { conversation: body.conversation, seq: 1 }
	})
	const id = mint_id()
	// Subscribing first: an unknown-but-well-formed id answers the empty
	// transcript — an empty chat, never an error.
	sync.view(id, { seq: 0, messages: [], pending: null })
	const r = await sync.send(id, "first!", { enable_thinking: true, reasoning_effort: "high" })
	assert.equal(r.ok, true)
	assert.equal(posts[0].conversation, id)
	assert.equal(posts[0].detach, true)
	assert.deepEqual(posts[0].messages, [{ role: "user", content: "first!" }])
	assert.equal(posts[0].reasoning_effort, "high")
	// The empty transcript (seq 0) held from before: the ghost lives on
	// until the save's view arrives.
	assert.ok(get(sync.ghosts$).has(id))
	sync.view(id, { seq: 1, messages: [user("first!", "n1")], pending: null })
	assert.ok(!get(sync.ghosts$).has(id))
})

// ── The pending render path ────────────────────────────────────────────
test("pending renders exactly like a message, thinking in front", () => {
	const pending = {
		role: "assistant",
		content: "let me",
		node: "n2",
		thinking: "hmm…",
		parts: [
			{ kind: "text", text: "let me" },
			{ kind: "tools", tools: [{ id: "t1", name: "search", arguments: "{}", result: null, done: false }] },
		],
	}
	const msg = as_message(pending)
	assert.equal(msg.role, "assistant")
	// Keyed by its node: the DOM survives the pending→saved swap.
	assert.equal(msg.node, "n2")
	assert.equal(msg.pending, true)
	assert.deepEqual(msg.parts[0], { kind: "reasoning", text: "hmm…" })
	assert.deepEqual(msg.parts.slice(1), pending.parts)
	// The view's object is the socket's, untouched.
	assert.equal(pending.parts.length, 2)
	assert.equal(pending.pending, undefined)
	// No thinking, no reasoning part; no pending, no message at all.
	assert.equal(as_message({ ...pending, thinking: undefined }).parts.length, 2)
	assert.equal(as_message(null), null)
})

test("kept thinking decorates a saved answer — and only a string does", () => {
	const saved = asst("42", "n3", [{ kind: "text", text: "42" }])
	const dressed = with_thinking(saved, "thought hard")
	assert.equal(dressed.parts[0].kind, "reasoning")
	assert.equal(dressed.parts[0].text, "thought hard")
	assert.equal(saved.parts.length, 1)
	// A cache entry from the event-stream days ({parts, stopped}) is ignored.
	assert.equal(with_thinking(saved, { parts: [] }), saved)
	assert.equal(with_thinking(saved, undefined), saved)
	assert.equal(with_thinking(saved, ""), saved)
})
