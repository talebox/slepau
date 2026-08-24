import { test } from "node:test"
import assert from "node:assert/strict"
import { brotliCompressSync } from "node:zlib"
import { SocketDB, socket_status$ } from "./socket.ts"
import { status } from "./status.ts"
import { debounce_clear } from "../utils/timeout.js"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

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
		(this.listeners[type] ??= []).push(fn)
	}
	removeEventListener(type, fn) {
		this.listeners[type] = (this.listeners[type] ?? []).filter((f) => f !== fn)
	}
	send(data) {
		this.sent.push(data)
	}
	close() {
		this.readyState = 3 // CLOSED
	}
	fire(type, event = {}) {
		;(this.listeners[type] ?? []).forEach((f) => f(event))
	}
	// Test helpers: simulate what a real socket fires
	open() {
		this.readyState = 1 // OPEN
		this.fire("open")
	}
	message(data) {
		this.fire("message", { data })
	}
	closed() {
		this.readyState = 3
		this.fire("close")
	}
}

const makeDb = (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	// Constructing no longer dials — a socket is open exactly while something
	// is watching. These tests are about what happens *on* a connection, so
	// they ask for one; the lifecycle itself is tested at the bottom.
	db.connect()
	const socket = FakeWebSocket.instances[0]
	t.after(() => {
		clearTimeout(db.timeout)
		for (const id in db.callbacks) clearTimeout(db.callbacks[id][2])
		for (const k in db.subs) clearTimeout(db.subs[k].retry_timer)
		debounce_clear("status")
	})
	return [db, socket]
}

test("messages sent before open are queued and flushed on open", (t) => {
	const [db, socket] = makeDb(t)
	db.send({ resource: "chunks" })
	assert.equal(socket.sent.length, 0)
	assert.equal(db.messages.length, 1)

	socket.open()
	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s)),
		[{ resource: "chunks" }]
	)
	assert.equal(db.messages.length, 0)
	assert.equal(db.ever_opened, true)
})

test("messages send immediately once the socket is open", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	db.send({ resource: "chunks" })
	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s)),
		[{ resource: "chunks" }]
	)
})

test("callback'd sends get an id; Ok replies resolve with the parsed value", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()

	let got
	db.send({ resource: "chunks/123/value" }, (v) => (got = v))
	assert.deepEqual(JSON.parse(socket.sent[0]), {
		id: 1,
		resource: "chunks/123/value",
	})

	socket.message(
		JSON.stringify({ id: 1, type: "Ok", value: JSON.stringify({ a: 1 }) })
	)
	assert.deepEqual(got, { a: 1 })
	assert.equal(db.callbacks[1], undefined)
})

test("Err replies fire on_err and surface in the status store", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()

	// setStatus stores a rejected promise; handle it so Node doesn't
	// treat the rejection as unhandled
	let status_value
	const unsub = status.subscribe((p) => {
		status_value = p
		p?.catch(() => {})
	})
	t.after(unsub)

	let err
	db.send({ resource: "chunks" }, undefined, (v) => (err = v))
	socket.message(JSON.stringify({ id: 1, type: "Err", value: "NotFound" }))
	assert.equal(err, "NotFound")
	assert.equal(db.callbacks[1], undefined)
	return assert.rejects(status_value, (e) => e === "NotFound")
})

test("a reply that never arrives times out into on_err", async (t) => {
	const [db, socket] = makeDb(t)
	db.reply_timeout_ms = 20
	socket.open()

	let err
	db.send({ resource: "chunks" }, undefined, (v) => (err = v))
	await sleep(40)
	assert.equal(err, "Request timed out")
	assert.equal(db.callbacks[1], undefined)
})

test("resource + value messages update the subscription store", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()

	let latest
	db.subscribeTo("chunks").subscribe((v) => (latest = v))
	socket.message(JSON.stringify({ resource: "chunks", value: "[1,2]" }))
	assert.deepEqual(latest, [1, 2])
})

test("Err messages never touch the subscription store", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()

	let latest = "untouched"
	db.subscribeTo("chunks").subscribe((v) => (latest = v))
	socket.message(
		JSON.stringify({ resource: "chunks", type: "Err", value: '"NoAccess"' })
	)
	assert.equal(latest, undefined)
})

test("subscribing requests the resource (default request_on)", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	// The request fires when the first subscriber attaches, not on subscribeTo
	db.subscribeTo("chunks")
	assert.equal(socket.sent.length, 0)
	db.subscribeTo("chunks").subscribe(() => {})
	assert.ok(
		socket.sent.some((s) => JSON.parse(s).resource === "chunks"),
		"expected a request for 'chunks'"
	)
})

test("request_on 'undefined' skips the request when a value exists", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	db.subscribeTo("user", { init_with: { name: "john" }, request_on: "undefined" })
	assert.equal(socket.sent.length, 0)
})

test("an unanswered subscription is re-requested, a bounded number of times", async (t) => {
	const [db, socket] = makeDb(t)
	db.reply_timeout_ms = 15
	socket.open()

	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	// No reply ever arrives — and in the app the bridge socket never closes,
	// so the close → reconnect → re-request recovery can't run. This timer
	// path is the only one.
	await sleep(100)
	const asks = socket.sent.filter((s) => JSON.parse(s).resource === "chunks")
	assert.equal(asks.length, 3, "the request plus two retries, then quiet")
})

test("a value arriving makes the retry timer a no-op", async (t) => {
	const [db, socket] = makeDb(t)
	db.reply_timeout_ms = 15
	socket.open()

	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	socket.message(JSON.stringify({ resource: "chunks", value: "[1]" }))
	await sleep(60)
	const asks = socket.sent.filter((s) => JSON.parse(s).resource === "chunks")
	assert.equal(asks.length, 1, "answered: the stale timer fires into nothing")
})

test("maybe_request_update re-requests only listening resources", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	db.subscribeTo("chunks").subscribe(() => {})
	socket.sent.length = 0

	db.maybe_request_update("chunks")
	db.maybe_request_update("nobody-listens")
	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s)),
		[{ resource: "chunks" }]
	)
})

test("close sets socket_status$, backs off, and reconnects", async (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	db.timeout_ms = 10 // after open: on_open resets the backoff to 10000
	// Somebody has to be relying on this connection for its loss to be the
	// page's news — see the two tests at the bottom.
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)

	let status_value
	const unsub = socket_status$.subscribe((v) => (status_value = v))
	t.after(unsub)

	socket.closed()
	assert.match(status_value, /reconnecting/i)
	assert.equal(db.timeout_ms, 13) // 10 * 1.3 backoff

	await sleep(40)
	assert.equal(FakeWebSocket.instances.length, 2, "expected a reconnect")
	// The old socket was replaced and its close listener detached
	assert.equal(socket.listeners.close?.length ?? 0, 0)
})

test("waking the page cuts a pending reconnect backoff short", async (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	// A backoff that grew while the page slept: the retry is a minute away
	db.timeout_ms = 60000
	socket.closed()
	assert.equal(FakeWebSocket.instances.length, 1, "the retry is still waiting")

	db.wake()
	assert.equal(FakeWebSocket.instances.length, 2, "wake dials now, not in a minute")
	assert.equal(db.timeout_ms, 10000, "and the backoff starts over")

	// A healthy connection is left alone
	FakeWebSocket.instances[1].open()
	db.wake()
	assert.equal(FakeWebSocket.instances.length, 2, "an open socket is not redialed")
})

test("brotli-encoded binary messages are decompressed and handled", async (t) => {
	const [db, socket] = makeDb(t)
	socket.open()

	let latest
	db.subscribeTo("chunks").subscribe((v) => (latest = v))

	const compressed = brotliCompressSync(
		Buffer.from(JSON.stringify({ resource: "chunks", value: "[3]" }))
	)
	socket.message({
		arrayBuffer: async () =>
			compressed.buffer.slice(
				compressed.byteOffset,
				compressed.byteOffset + compressed.byteLength
			),
	})
	await sleep(10)
	assert.deepEqual(latest, [3])
})

// ── the lifecycle ──
//
// A socket is open exactly when a subscription is being listened to. These
// four tests are the whole contract; there is nothing to acquire or release.

test("constructing does not dial — importing a store must not open a socket", (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	t.after(() => db.detach())
	assert.equal(FakeWebSocket.instances.length, 0)
	// Subscribing without *listening* is still nobody watching
	db.subscribeTo("chunks")
	assert.equal(FakeWebSocket.instances.length, 0)
})

test("the first listener dials, and the last one leaving lets go", async (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	// The fake stands in for a real network socket here — injected (bridge)
	// sockets skip the grace on purpose, see the test below.
	db.injected = false
	db.grace_ms = 20
	t.after(() => db.detach())

	const stop = db.subscribeTo("chunks").subscribe(() => {})
	assert.equal(FakeWebSocket.instances.length, 1)
	assert.equal(db.detached, false)

	stop()
	// Still up: the grace is the point — crossing away and back is common
	assert.equal(db.detached, false)
	await sleep(40)
	assert.equal(db.detached, true)
	assert.equal(FakeWebSocket.instances[0].readyState, 3)
})

test("coming back inside the grace reuses the connection", async (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	db.injected = false
	db.grace_ms = 50
	t.after(() => db.detach())

	db.subscribeTo("chunks").subscribe(() => {})()
	await sleep(10)
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	await sleep(60)
	assert.equal(FakeWebSocket.instances.length, 1, "no second socket")
	assert.equal(db.detached, false, "still watched, so still up")
	stop()
})

test("an injected (bridge) socket never detaches on grace", async (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://bridge/stream", (url) => new FakeWebSocket(url))
	db.grace_ms = 10
	t.after(() => db.detach())

	db.subscribeTo("chunks").subscribe(() => {})()
	await sleep(40)
	assert.equal(db.detached, false, "holding IPC is free; detaching churns")
	assert.equal(FakeWebSocket.instances.length, 1)
})

// ── the page's honesty, with more than one connection ──
//
// The shell keeps two islands' sockets alive at once (one on its grace), so
// "the socket status" is no longer a thing there is one of.

test("a socket nobody is relying on does not speak for the page", async (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://left-behind/stream", (url) => new FakeWebSocket(url))
	db.grace_ms = 1000
	t.after(() => db.detach())

	const stop = db.subscribeTo("chunks").subscribe(() => {})
	FakeWebSocket.instances[0].open()
	stop() // the island was left; the connection is in its grace

	let page
	const unsub = socket_status$.subscribe((v) => (page = v))
	t.after(unsub)

	FakeWebSocket.instances[0].closed()
	assert.equal(db.status, "Connection lost, reconnecting…", "its own truth")
	assert.equal(page, undefined, "but not the page's: nothing was counting on it")
	t.after(() => clearTimeout(db.timeout))
})

test("two sockets on one page: the watched one is the one reported", async (t) => {
	FakeWebSocket.instances = []
	const left = new SocketDB("ws://left/stream", (url) => new FakeWebSocket(url))
	const here = new SocketDB("ws://here/stream", (url) => new FakeWebSocket(url))
	left.grace_ms = 1000
	t.after(() => (left.detach(), here.detach()))

	const stop_left = left.subscribeTo("a").subscribe(() => {})
	const sock_left = FakeWebSocket.instances[0]
	sock_left.open()
	stop_left()

	const stop_here = here.subscribeTo("b").subscribe(() => {})
	t.after(stop_here)
	const sock_here = FakeWebSocket.instances[1]
	sock_here.open()

	let page
	const unsub = socket_status$.subscribe((v) => (page = v))
	t.after(unsub)

	// The island we left drops. The one we're on is fine, and that is what the
	// chrome must say — the old single global reported the last writer.
	sock_left.closed()
	assert.equal(page, undefined)

	// And when the one we're actually on drops, it is heard.
	sock_here.closed()
	assert.match(page, /reconnecting/i)
	t.after(() => (clearTimeout(left.timeout), clearTimeout(here.timeout)))
})

test("an unwatched socket still speaks while a write waits on it", async (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://writing/stream", (url) => new FakeWebSocket(url))
	db.grace_ms = 1000
	t.after(() => db.detach())

	db.connect()
	FakeWebSocket.instances[0].open()
	db.send({ resource: "chunks", value: "x" }, () => {}, () => {})

	let page
	const unsub = socket_status$.subscribe((v) => (page = v))
	t.after(unsub)

	FakeWebSocket.instances[0].closed()
	assert.match(page, /reconnecting/i, "a write in flight is something to lose")
	t.after(() => {
		clearTimeout(db.timeout)
		for (const id in db.callbacks) clearTimeout(db.callbacks[id][2])
	})
})

test("letting go stops the reconnect loop and frees pending callbacks", async (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	db.grace_ms = 10
	const socket = (db.connect(), FakeWebSocket.instances[0])
	socket.open()

	let err
	db.send({ resource: "chunks" }, undefined, (v) => (err = v))
	db.detach()
	assert.ok(err, "a reply that can no longer arrive must not latch the caller")

	// A close *after* we let go is not a reason to redial
	socket.closed()
	await sleep(30)
	assert.equal(FakeWebSocket.instances.length, 1)
	t.after(() => clearTimeout(db.timeout))
})
