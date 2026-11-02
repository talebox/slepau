import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { create_sync, as_message, refused } from "./lib/sync.js"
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
	const sync = create_sync(
		async (body, door) => (posts.push([body, door]), { conversation: "c", seq: 4 }),
		{ mint: () => "d-1" },
	)
	const r = await sync.send("c", "morning Anna", { door: DOOR_PLAIN, attachments: [CAT] })
	assert.equal(r.ok, true)
	assert.equal(posts[0][1], DOOR_PLAIN)
	// Nothing a model would read: no `messages`, no `detach`, no thinking —
	// the words, the files, and the id this message is retried under.
	assert.deepEqual(posts[0][0], {
		text: "morning Anna",
		conversation: "c",
		client_id: "d-1",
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
		{ mint: () => "d-1" },
	)
	// A room's first line is plain and the chat is unborn: the people travel
	// with it — and the name the picker's field gave the room, which the box reads
	// where it mints the conversation (`ends.rs::born_title`) — and nothing a
	// model would read is in the body.
	await sync.send("c", "morning all", {
		door: DOOR_PLAIN,
		members: ["me", "anna"],
		assistant: false,
		title: "the lake plan",
	})
	assert.deepEqual(posts[0][0], {
		text: "morning all",
		conversation: "c",
		client_id: "d-1",
		members: ["me", "anna"],
		assistant: false,
		title: "the lake plan",
	})
	// The same room through the OpenAI door — the first line names the box —
	// carries the same three fields beside the message.
	await sync.send("c", "@lyra, morning", {
		door: DOOR_TURN,
		members: ["me", "anna"],
		assistant: true,
		title: "the lake plan",
	})
	assert.deepEqual(posts[1][0], {
		messages: [{ role: "user", content: "@lyra, morning" }],
		conversation: "c",
		detach: true,
		client_id: "d-1",
		members: ["me", "anna"],
		assistant: true,
		title: "the lake plan",
	})
	// **An empty name is nothing to carry** (the picker's field left alone): the
	// box names the room after its first words, exactly as it did before the
	// field existed — and a name that is only spaces is the box's to clean
	// (`view::clean_title`), never this layer's to guess at.
	await sync.send("c", "morning all", {
		door: DOOR_PLAIN,
		members: ["me", "anna"],
		assistant: false,
		title: "",
	})
	assert.deepEqual(posts[2][0], {
		text: "morning all",
		conversation: "c",
		client_id: "d-1",
		members: ["me", "anna"],
		assistant: false,
	})
	// A send that says nothing about a room says nothing about a room: the
	// assistant's own chat, and every plain OpenAI client.
	await sync.send("c", "hello", { door: DOOR_TURN })
	assert.deepEqual(posts[3][0], {
		messages: [{ role: "user", content: "hello" }],
		conversation: "c",
		detach: true,
		client_id: "d-1",
	})
})

test("a reply rides whichever door the send takes: the key on the message", async () => {
	// **A reply is a reference wherever it is sent** (the owner's ruling): the
	// OpenAI door puts `reply_to` on the `messages` entry the POST carries, the
	// plain door puts it on the body itself — the same key, the same spelling
	// (`ends::MessageBody` reads it on the plain door too, without which a reply
	// in a room is dropped before any bar can draw).
	const posts = []
	const sync = create_sync(
		async (body, door) => (posts.push([body, door]), { conversation: "c", seq: 3 }),
		{ mint: () => "d-1" },
	)
	await sync.send("c", "the lake one is from 2019", { door: DOOR_PLAIN, reply_to: "bafoj" })
	assert.equal(posts[0][0].reply_to, "bafoj", "the plain door's own body")
	assert.ok(!posts[0][0].messages, "and no model door was used")
	await sync.send("c", "@lyra, the lake one is from 2019", { door: DOOR_TURN, reply_to: "bafoj" })
	assert.equal(posts[1][0].messages[0].reply_to, "bafoj", "on the message the turn carries")
	assert.ok(!posts[1][0].reply_to, "not beside it — one home for the key")
	// **No key is validated here**: the box drops one that names nothing and the
	// words still land, so the client sends the key it holds, whatever it names.
	await sync.send("c", "hi", { door: DOOR_PLAIN, reply_to: "nope" })
	assert.equal(posts[2][0].reply_to, "nope", "this layer has one rule: the message it replied to")
})

// ── Files: references in the message, never bytes ──────────────────────
const file = (id, name) => ({ id, name, url: `/kurji/${id}` })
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
	// `url` is the device's rendering, not the box's business.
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

// ── Offline sends: the queued ghost (`docs/tavla.md` §9, P8) ─────────
// A send that gets no answer at all — offline, a sleeping radio, a dropped
// socket — is owed, not lost: it keeps its words, its files and the id it was
// minted with, and it drains when there is somewhere to drain to. A send the
// box *answered* is rule 4, unchanged: the text is the caller's again.
test("a send the transport dropped is owed, and drains under the same id", async () => {
	const posts = []
	let online = false
	const sync = create_sync(
		async (body) => {
			posts.push(body)
			if (!online) throw "Couldn't reach /tavla/v1/chat/completions: Failed to fetch"
			return { conversation: body.conversation, seq: 7 }
		},
		{ mint: () => "d-1" },
	)
	const r = await sync.send("c", "are you there?")
	assert.equal(r.ok, false)
	assert.equal(r.queued, true, "owed, not lost")
	assert.equal(r.refused, undefined)
	// A queued message is not in flight: no ghost, and the room echoes what is
	// owed instead (store.js).
	assert.ok(!get(sync.ghosts$).has("c"))
	const owed = sync.owed("c")
	assert.equal(owed.length, 1)
	assert.deepEqual(
		{ state: owed[0].state, text: owed[0].text, client_id: owed[0].client_id },
		{ state: "queued", text: "are you there?", client_id: "d-1" },
	)

	// The radio comes back. The retry is the same POST, byte for byte — most
	// of all the same `client_id`, so a first attempt that *did* land (the
	// reply was what got lost) is a no-op at the box rather than a second
	// message. (A box that restarted in between has forgotten the id:
	// `slepau/tavla/src/once.rs`'s named residue — one duplicate, visible.)
	online = true
	assert.deepEqual(await sync.drain(), [])
	assert.equal(posts.length, 2)
	assert.deepEqual(posts[1], posts[0])
	assert.equal(posts[1].client_id, "d-1")
	assert.equal(sync.owed("c")[0].state, "sent")
	// …and the receipt's view is the echo's death, exactly as rule 4's is.
	sync.view("c", { seq: 7, messages: [], pending: null })
	assert.deepEqual(sync.owed("c"), [])
})

test("a refused send is never queued: the text is the caller's, the sentence is the box's", async () => {
	const sync = create_sync(async () => {
		throw "409 Still answering that one. Wait for it, or stop it."
	})
	const r = await sync.send("c", "another one")
	assert.equal(r.ok, false)
	assert.equal(r.refused, true)
	assert.equal(r.queued, undefined)
	assert.deepEqual(sync.owed("c"), [], "nothing is owed, ever")
	// …which is also true of the wall, the door that isn't there, and every
	// other no the box has a sentence for.
	for (const no of ["413 This chat is full.", "404 not found", "400 A message needs words or a file."]) {
		const other = create_sync(async () => {
			throw no
		})
		const sent = await other.send("c", "hi")
		assert.equal(sent.refused, true, no)
		assert.deepEqual(other.owed("c"), [], no)
	}
	assert.deepEqual(await sync.drain(), [], "and there is nothing to drain")
})

test("one room's queue survives another room's traffic", async () => {
	let offline = true
	const sync = create_sync(async (body) => {
		if (offline) throw "Couldn't reach /tavla/conversations/a/messages: Failed to fetch"
		return { conversation: body.conversation, seq: body.conversation === "a" ? 3 : 9 }
	})
	await sync.send("a", "the lake photo please", { door: DOOR_PLAIN })
	// A busy room next door: a send of its own that also drops, a view, and
	// then a whole drain.
	await sync.send("b", "morning")
	sync.view("b", { seq: 9, messages: [], pending: null })
	assert.equal(sync.owed("a").length, 1)
	assert.equal(sync.owed("b").length, 1)
	offline = false
	assert.deepEqual(await sync.drain(), [])
	// Each died by its own receipt's view, and neither touched the other.
	sync.view("a", { seq: 3, messages: [], pending: null })
	assert.deepEqual(sync.owed("a"), [])
	assert.deepEqual(sync.owed("b"), [])
})

test("a box that says 'not now' holds the queue open; a final no closes it", async () => {
	let reply = () => {
		throw "Couldn't reach /tavla/v1/chat/completions: Failed to fetch"
	}
	const sync = create_sync(async (body) => reply(body))
	await sync.send("c", "one")
	assert.equal(sync.owed("c")[0].state, "queued")
	// The box is answering something else: not a refusal to show, a later.
	reply = () => {
		throw "409 Still answering that one. Wait for it, or stop it."
	}
	assert.deepEqual(await sync.drain(), [])
	assert.equal(sync.owed("c")[0].state, "queued", "still owed, still first in line")
	// The wall, though, is final for this message: it is shown as refused and
	// the drain never asks again.
	reply = () => {
		throw "413 This chat is full (150k tokens). Start a new one, or drop older messages."
	}
	const refused = await sync.drain()
	assert.equal(refused.length, 1)
	assert.equal(refused[0].id, "c")
	assert.equal(refused[0].entry.text, "one")
	assert.match(refused[0].error, /^413/)
	assert.equal(sync.owed("c")[0].state, "refused")
	reply = () => {
		throw "413 still full"
	}
	assert.deepEqual(await sync.drain(), [], "nothing queued is left to try")
})

test("a retry with nothing new to say is not a message, so a dropped transport does not queue it", async () => {
	const sync = create_sync(async () => {
		throw "Couldn't reach /tavla/v1/chat/completions: Failed to fetch"
	})
	const r = await sync.send("c", null, { anchor: { node: "n1", branch: true } })
	assert.equal(r.ok, false)
	assert.equal(r.queued, undefined)
	assert.deepEqual(sync.owed("c"), [])
})

test("a status is the box answering; anything else is the transport", () => {
	// The whole of P8 turns on this fork: the box's own sentence means the text
	// is the caller's again, and a silent transport means the message is owed.
	assert.ok(refused("409 Still answering that one. Wait for it, or stop it."))
	assert.ok(refused("413 This chat is full (150k tokens). Start a new one, or drop older messages."))
	assert.ok(refused("404 not found"))
	assert.ok(!refused("Couldn't reach /tavla/conversations/c/messages: Failed to fetch"))
	assert.ok(!refused(new TypeError("NetworkError when attempting to fetch resource.")))
	assert.ok(!refused(undefined))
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

// ── The queue across a reload, and the core's own "no box" 503 ────────
// `owed$` is memory-only by nature, so the device's blob carries it
// (`lib/storage.js`), and a boot adopts it before the socket speaks
// (`store/views.js`'s `trusted$`). The core's fabricated offline 503 is the
// transport, not the box: inside the shell every send goes through it, and
// read as a refusal the words would come back to the composer instead of
// being owed.
test("a restored queue drains under the id it was minted with", async () => {
	// What the blob holds after a reload: one queued message, its body and its
	// `client_id` — the id the box dedupes on, so a first attempt that did
	// land is a no-op rather than a second message.
	const held = {
		c: [
			{
				client_id: "d-9",
				text: "yesterday's lake",
				attachments: [{ id: "m1", name: "lake.jpg" }],
				door: DOOR_TURN,
				body: {
					messages: [{ role: "user", content: "yesterday's lake" }],
					conversation: "c",
					detach: true,
					client_id: "d-9",
				},
				state: "queued",
				seq: null,
			},
		],
	}
	const posts = []
	const sync = create_sync(async (body) => {
		posts.push(body)
		return { conversation: body.conversation, seq: 4 }
	})
	sync.restore(held)
	assert.equal(sync.owed("c").length, 1)
	assert.equal(sync.owed("c")[0].text, "yesterday's lake")
	assert.deepEqual(await sync.drain(), [])
	// The same POST the first boot would have sent — most of all the same id.
	assert.equal(posts.length, 1)
	assert.equal(posts[0].client_id, "d-9")
	// …and the receipt's view is where it dies, exactly as a live send's does.
	sync.view("c", { seq: 4, messages: [], pending: null })
	assert.deepEqual(sync.owed("c"), [])
})

test("a restored queue with no box stays owed", async () => {
	const sync = create_sync(async () => {
		throw "Couldn't reach /tavla/conversations/c/messages: Failed to fetch"
	})
	sync.restore({ c: [{ client_id: "d-1", text: "hi", attachments: [], door: DOOR_PLAIN, body: {}, state: "queued", seq: null }], bad: "nope" })
	assert.equal(sync.owed("c").length, 1)
	assert.deepEqual(await sync.drain(), [])
	assert.equal(sync.owed("c")[0].state, "queued", "still the device's to send")
	assert.deepEqual(sync.owed("bad"), [], "a room that isn't a list is not a queue")
})

test("the core's offline 503 is no answer at all, so the message is owed", async () => {
	// What `@utils/network` rejects with inside the shell: the fabricated 503,
	// marked (`offline: true`). It is not the box saying no.
	const no_box = () =>
		Promise.reject(
			Object.assign(
				new String("503 Couldn't reach your family's boxes: nothing answered"),
				{ status: 503, offline: true },
			),
		)
	const sync = create_sync(no_box, { mint: () => "d-3" })
	const r = await sync.send("c", "typed with no box")
	assert.equal(r.ok, false)
	assert.equal(r.queued, true, "owed, not handed back to the composer")
	assert.equal(r.refused, undefined)
	assert.equal(sync.owed("c")[0].client_id, "d-3")
	assert.deepEqual(await sync.drain(), [], "still no box")
	assert.equal(sync.owed("c")[0].state, "queued")
})
