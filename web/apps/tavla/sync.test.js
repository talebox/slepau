import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { create_sync, as_message } from "./lib/sync.js"
import { DOOR_PLAIN, DOOR_TURN } from "./lib/rooms.js"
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

// ── The two doors, one discipline ──────────────────────────────────────
// Which door a message takes is the room's rule (`lib/rooms.js`), read at the
// composer; this file only has to carry it out — and the ghost must die the
// same way whichever door it went through, because both answer the same
// receipt (`docs/tavla.md` §2).
test("the plain door carries a person's message: the words and the id, no model", async () => {
	const posts = []
	const sync = create_sync(async (body, door) => (posts.push([body, door]), { conversation: "c", seq: 4 }))
	const r = await sync.send("c", "morning Anna", { door: DOOR_PLAIN, attachments: [CAT] })
	assert.equal(r.ok, true)
	assert.equal(posts[0][1], DOOR_PLAIN)
	// Nothing a model would read: no `messages`, no `detach`, no thinking.
	assert.deepEqual(posts[0][0], {
		text: "morning Anna",
		conversation: "c",
		attachments: [{ id: CAT.id, name: "cat.png" }],
	})
	// The same receipt shape as the OpenAI door, so the ghost dies by the
	// same rule: a view at or past `seq`.
	sync.view("c", { seq: 3, messages: [], pending: null })
	assert.ok(get(sync.ghosts$).has("c"))
	sync.view("c", { seq: 4, messages: [], pending: null })
	assert.ok(!get(sync.ghosts$).has("c"))
})

test("the OpenAI door is the default, and the only one a retry rides", async () => {
	const posts = []
	const sync = create_sync(async (body, door) => (posts.push([body, door]), { seq: 1 }))
	await sync.send("c", "@lyra hello", { door: DOOR_TURN, enable_thinking: true })
	assert.equal(posts[0][1], DOOR_TURN)
	assert.equal(posts[0][0].detach, true)
	assert.deepEqual(posts[0][0].messages, [{ role: "user", content: "@lyra hello" }])
	// A turn with nothing new to say (a retry) names no door: the turn door is
	// what `anchor`/`branch` mean, and `rest` still rides the body.
	await sync.send("c", null, { anchor: { node: "n1", branch: true } })
	assert.equal(posts[1][1], DOOR_TURN)
	assert.deepEqual(posts[1][0].messages, [])
	assert.deepEqual(posts[1][0].anchor, { node: "n1", branch: true })
})

test("a room rides the send that starts a chat, on either door", async () => {
	const posts = []
	const sync = create_sync(
		async (body, door) => (posts.push([body, door]), { conversation: "c", seq: 2 }),
	)
	// A room's first line is plain and the chat is unborn: the people travel
	// with it, and nothing a model would read is in the body.
	await sync.send("c", "morning all", {
		door: DOOR_PLAIN,
		members: ["me", "anna"],
		assistant: false,
	})
	assert.deepEqual(posts[0][0], {
		text: "morning all",
		conversation: "c",
		members: ["me", "anna"],
		assistant: false,
	})
	// The same room through the OpenAI door — the first line names the box —
	// carries the same two fields beside the message.
	await sync.send("c", "@lyra, morning", {
		door: DOOR_TURN,
		members: ["me", "anna"],
		assistant: true,
	})
	assert.deepEqual(posts[1][0], {
		messages: [{ role: "user", content: "@lyra, morning" }],
		conversation: "c",
		detach: true,
		members: ["me", "anna"],
		assistant: true,
	})
	// A send that says nothing about a room says nothing about a room: the
	// assistant's own chat, and every plain OpenAI client.
	await sync.send("c", "hello", { door: DOOR_TURN })
	assert.deepEqual(posts[2][0], {
		messages: [{ role: "user", content: "hello" }],
		conversation: "c",
		detach: true,
	})
})

// ── Files: references in the message, never bytes ──────────────────────
const file = (id, name) => ({ id, name, url: `/kurji/${id}`, image: true })
const CAT = file("hobab_dabab_kizuz_bogab", "cat.png")

test("a message's files ride the POST as `{id, name}` — the wire's half only", async () => {
	const posts = []
	const sync = create_sync(async (b) => (posts.push(b), { seq: 3 }))
	await sync.send("c", "what is this?", { attachments: [CAT] })
	assert.deepEqual(posts[0].messages, [
		{
			role: "user",
			content: "what is this?",
			attachments: [{ id: CAT.id, name: "cat.png" }],
		},
	])
	// `url`/`image` are the device's rendering, not the box's business.
	assert.deepEqual(Object.keys(posts[0].messages[0].attachments[0]).sort(), ["id", "name"])
	// …and the files are the message's, never the body's.
	assert.equal(posts[0].attachments, undefined)
	// The ghost shows the same files the message will (rule 4).
	assert.deepEqual(get(sync.ghosts$).get("c").attachments, [CAT])
})

test("a message can be files and no words at all", async () => {
	const posts = []
	const sync = create_sync(async (b) => (posts.push(b), { seq: 1 }))
	await sync.send("c", "", { attachments: [CAT] })
	assert.deepEqual(posts[0].messages, [
		{ role: "user", content: "", attachments: [{ id: CAT.id, name: "cat.png" }] },
	])
	// A ghost it is: the message was sent, it just had nothing to say.
	assert.ok(get(sync.ghosts$).has("c"))
})

test("no files, no field: the shape a text-only message always had", async () => {
	const posts = []
	const sync = create_sync(async (b) => (posts.push(b), { seq: 1 }))
	await sync.send("c", "hello", { attachments: [] })
	assert.deepEqual(posts[0].messages, [{ role: "user", content: "hello" }])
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
test("pending renders exactly like a message, thinking and all", () => {
	const pending = {
		role: "assistant",
		content: "let me",
		node: "n2",
		parts: [
			{ kind: "reasoning", text: "hmm…" },
			{ kind: "text", text: "let me" },
			{ kind: "tools", tools: [{ id: "t1", name: "search", arguments: "{}", result: null, done: false }] },
		],
	}
	const msg = as_message(pending)
	assert.equal(msg.role, "assistant")
	// Keyed by its node: the DOM survives the pending→saved swap.
	assert.equal(msg.node, "n2")
	assert.equal(msg.pending, true)
	// The parts are the box's, in the box's order — nothing prepended,
	// nothing to keep on the side.
	assert.deepEqual(msg.parts, pending.parts)
	assert.equal(pending.pending, undefined, "the view's object is the socket's")
	assert.equal(as_message(null), null)
})
