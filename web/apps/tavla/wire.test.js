/**
 * **The value a subscription carries** (`common/stores/socket.ts`, added for
 * this app): the frame's own `SocketMessage {resource, value}`, taken by a read
 * that has an argument — the history around a node key, the newest page of a
 * chat (`docs/tavla.md` §3) — and carried on **every** request for that
 * resource, so a bounded read stays bounded for the whole life of the
 * subscription instead of a ping quietly shipping the whole path.
 *
 * Tavla is the caller: `store/views.js::transcript` subscribes with
 * `{"limit": TAIL}` (its own cell, `messages.test.js`, reads that call as
 * text), and `store/views.js::TavlaDB.on_message` answers every ping with
 * `maybe_request_update` — the second of the three doors below.
 *
 * The three requests are the whole rule, and each is a cell here: the first ask
 * (0 → 1 subscribers), the re-ask a ping causes, and the re-ask a reconnect
 * causes. The other rule is the one a shared `subs` map forces: **one resource
 * has one value**, the one its subscription was created with — said on the
 * console when a second subscriber asks for another, never silently handed
 * another read's answer.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { SocketDB } from "../../common/stores/socket.ts"

class FakeWebSocket {
	static instances = []
	constructor(url) {
		this.url = url
		this.readyState = 0 // CONNECTING
		this.sent = []
		this.listeners = {}
		FakeWebSocket.instances.push(this)
	}
	addEventListener(type, fn) {
		;(this.listeners[type] ??= []).push(fn)
	}
	removeEventListener(type, fn) {
		this.listeners[type] = (this.listeners[type] ?? []).filter((f) => f !== fn)
	}
	send(data) {
		this.sent.push(JSON.parse(data))
	}
	close() {
		this.readyState = 3 // CLOSED
	}
	fire(type, event = {}) {
		;(this.listeners[type] ?? []).forEach((f) => f(event))
	}
	open() {
		this.readyState = 1 // OPEN
		this.fire("open")
	}
	message(v) {
		this.fire("message", { data: typeof v === "string" ? v : JSON.stringify(v) })
	}
}

const makeDb = (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	// **this file is about what a re-ask carries, not when a burst folds**
	// (`socket.test.js` owns the window): every `maybe_request_update` below is
	// due at once
	db.coalesce_ms = 0
	db.connect()
	const socket = FakeWebSocket.instances[0]
	t.after(() => {
		clearTimeout(db.timeout)
		for (const k in db.subs) clearTimeout(db.subs[k].retry_timer)
		db.forget_asks()
	})
	return [db, socket]
}

/** Every frame this socket sent for `resource`, in order. */
const asks = (socket, resource) => socket.sent.filter((m) => m.resource === resource)

/** What a resource was asked for, as the box reads it: the raw `value` string. */
const asked_with = (socket, resource) =>
	asks(socket, resource).map((m) => m.value)

test("a subscription with no value is the frame this store has always sent", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	db.subscribeTo("chunks").subscribe(() => {})
	assert.deepEqual(asks(socket, "chunks"), [{ resource: "chunks" }], "no value key at all")
	// …and it stays that way on the two re-asks: nothing changes for every other
	// app in the house. The mount's own read is answered first — a notice behind
	// a request that is still out is folded into it (`maybe_request_update`).
	socket.message({ resource: "chunks", value: "null" })
	db.maybe_request_update("chunks")
	socket.open() // a reconnection
	assert.deepEqual(
		asks(socket, "chunks"),
		[{ resource: "chunks" }, { resource: "chunks" }, { resource: "chunks" }]
	)
})

test("the value rides the first ask, the ping's re-ask and the reconnect's", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	const value = JSON.stringify({ limit: 50 })
	let latest
	db.subscribeTo("conversations/x", { value }).subscribe((v) => (latest = v))
	// 1. the first ask, the moment a subscriber attaches
	assert.deepEqual(asks(socket, "conversations/x"), [
		{ resource: "conversations/x", value },
	])
	// 2. the re-ask a ping causes — `store/views.js::TavlaDB.on_message` is this
	// call's only caller, and the box's answer below is the same shape either way
	socket.message({ resource: "conversations/x", value: JSON.stringify({ seq: 3 }) })
	db.maybe_request_update("conversations/x")
	assert.deepEqual(asked_with(socket, "conversations/x"), [value, value], "still the bounded read")
	// 3. the re-ask a reconnection causes (`on_open` → `request_sub`)
	socket.open()
	assert.deepEqual(
		asked_with(socket, "conversations/x"),
		[value, value, value],
		"a reconnected read is bounded too"
	)
	assert.deepEqual(latest, { seq: 3 }, "and the answer landed on the store")
})

test("one resource has one value: the first stands, and a different one is said", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	const first = JSON.stringify({ limit: 50 })
	const other = JSON.stringify({ around: "n1", limit: 5 })
	const said = []
	const complain = console.error
	console.error = (line) => said.push(String(line))
	t.after(() => (console.error = complain))

	db.subscribeTo("conversations/x", { value: first }).subscribe(() => {})
	// The same value again is no conflict: two watchers, one read.
	db.subscribeTo("conversations/x", { value: first }).subscribe(() => {})
	assert.deepEqual(said, [], "nothing to say about the same ask")

	db.subscribeTo("conversations/x", { value: other }).subscribe(() => {})
	assert.equal(said.length, 1, "a second value is a conflict, and never silent")
	assert.match(said[0], /conversations\/x/, "the resource is named")
	assert.match(said[0], /already carries a value/, "and what is wrong with the ask")

	// The subscription keeps the value it was made with — a later request never
	// changes under the subscriber that made it, and the newcomer is never handed
	// the read it did not ask for.
	socket.open()
	assert.deepEqual(asked_with(socket, "conversations/x"), [first, first], "the first value, twice")
})
