import { test } from "node:test"
import assert from "node:assert/strict"
import { brotliCompressSync } from "node:zlib"
import { SocketDB, socket_status$ } from "./socket.ts"
import { status, signed_out$, set_signed_out } from "./status.ts"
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
		db.forget_asks()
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
	// What an open actually does with what it learns: the first one is a
	// connection, not a reconnection (`request_on_reconnect`, tested below),
	// and it ends any run of refusals (the 401 discrimination, also below).
	assert.equal(db.refused, 0)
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

// ── one read, one ask ──
//
// A read asks the box the moment somebody listens to it. If the socket is
// still dialing, `on_open` is already going to re-ask every listening sub the
// instant the dial is up — so a read that also waited in `messages` was sent
// twice in one tick (the owner's devtools: `{"resource":"stage"}` twice in a
// millisecond on a page load). A read waits for the open; a **write** still
// queues (`send`), because a write made before the open has no other road.

test("a read subscribed while the socket is still dialing is asked exactly once when it opens", (t) => {
	const [db, socket] = makeDb(t) // dialing, not open
	const a = db.subscribeTo("stage").subscribe(() => {})
	const b = db.subscribeTo("chunks").subscribe(() => {})
	t.after(() => (a(), b()))

	assert.deepEqual(socket.sent, [], "nothing on the wire yet")

	socket.open()

	// The regression: this used to be `chunks, chunks, stage, stage` — once
	// from the queue's flush, once more from `on_open`'s re-ask.
	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s).resource).sort(),
		["chunks", "stage"],
		"one ask per listening read at the open — never two"
	)
})

test("two readers of one resource cost one ask", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	const a = db.subscribeTo("stage").subscribe(() => {})
	const b = db.subscribeTo("stage").subscribe(() => {})
	t.after(() => (a(), b()))

	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s)),
		[{ resource: "stage" }],
		"the second reader holds the subscription that stands: one resource, one read"
	)
})

test("a write made before the open still queues, and lands exactly once", (t) => {
	const [db, socket] = makeDb(t) // dialing
	const stop = db.subscribeTo("stage").subscribe(() => {})
	t.after(stop)
	db.send({ resource: "stage/kitchen", value: '{"name":"Kitchen"}' })

	assert.deepEqual(
		db.messages.map((m) => JSON.parse(m.text).resource),
		["stage/kitchen"],
		"the write waits for the wire; the read is not in the queue beside it"
	)

	socket.open()

	const frames = socket.sent.map((s) => JSON.parse(s))
	assert.deepEqual(
		frames.filter((m) => m.resource === "stage/kitchen").length,
		1,
		"the queued write, once"
	)
	assert.deepEqual(
		frames.filter((m) => m.resource === "stage").length,
		1,
		"and the read, once"
	)
})

test("a reconnect asks each listening read once — a read asked while the redial is dialing is not queued on top", async (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	db.timeout_ms = 5 // after open: on_open resets the backoff to 10000
	const entered = () => db.subscribeTo("stage").subscribe(() => {})
	let stop = entered()
	t.after(() => stop())

	socket.closed()
	await sleep(15)
	const next = FakeWebSocket.instances[1]
	assert.equal(next.readyState, 0, "the redial is in flight")

	// A view remounts while the socket is dialing: it asks now, and the wire
	// is not up — the open is what must carry the ask, once.
	stop()
	stop = entered()
	next.open()

	assert.deepEqual(
		next.sent.map((s) => JSON.parse(s).resource),
		["stage"],
		"asked once at the open, not once more from the queue"
	)
})

test("a push-fed read still queues — no open will ever re-ask it", (t) => {
	// The subtraction's one exception, kept honest: `request_on: false` is a
	// view that only arrives by push (`History.svelte`'s steps), so a ping's
	// re-ask is the only ask it gets — and if the wire is down when its retry
	// fires, the queue is the only road it has. `on_open` never re-asks it, so
	// nothing is doubled.
	const [db, socket] = makeDb(t) // dialing
	const stop = db.subscribeTo("chunks/1/history", { request_on: false }).subscribe(() => {})
	t.after(stop)
	db.request_sub(db.subs["chunks/1/history"])

	assert.deepEqual(
		db.messages.map((m) => JSON.parse(m.text).resource),
		["chunks/1/history"],
		"queued: waiting for the open is the only road this read has"
	)

	socket.open()

	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s).resource),
		["chunks/1/history"],
		"and it lands once at the open — `on_open` skipped it, the flush sent it"
	)
})

test("an unanswered subscription is re-requested, a bounded number of times", (t) => {
	// The invariant is a count, not a deadline: the request plus two retries,
	// then quiet, however long the box takes to have them — each retry a reply's
	// worth of silence after the last. A wall clock turns that count into a race
	// the machine can win: under a Rust compile this read 2, of 100 runs 20
	// times, because one stall of the event loop delivers the first retry's
	// 15 ms timer after the 100 ms the test was willing to wait (and the second
	// retry then hasn't happened yet). So the clock is driven here: ticking past
	// the reply windows *is* the elapsed time, and only the store's own timers
	// move it — nothing below can be rushed or delayed by the machine.
	t.mock.timers.enable({ apis: ["setTimeout"] })
	const [db, socket] = makeDb(t)
	db.reply_timeout_ms = 15
	socket.open()

	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	// No reply ever arrives — and in the app the bridge socket never closes,
	// so the close → reconnect → re-request recovery can't run. This timer
	// path is the only one.
	const asks = () =>
		socket.sent.filter((s) => JSON.parse(s).resource === "chunks").length
	assert.equal(asks(), 1, "the request, at once")

	t.mock.timers.tick(14)
	assert.equal(asks(), 1, "still inside the reply window: quiet")
	t.mock.timers.tick(1)
	assert.equal(asks(), 2, "a reply's worth of silence: ask again")
	t.mock.timers.tick(15)
	assert.equal(asks(), 3, "and once more")

	// Two retries is the bound — well past both windows, it stays quiet
	t.mock.timers.tick(10000)
	assert.equal(asks(), 3, "then quiet: no third retry, however long it waits")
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
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	// the mount's own read is answered first: a request still out is a reply a
	// notice would only wait for (the burst cells below say the whole rule)
	db.coalesce_ms = 0
	socket.message(JSON.stringify({ resource: "chunks", value: "[]" }))
	socket.sent.length = 0

	db.maybe_request_update("chunks")
	db.maybe_request_update("nobody-listens")
	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s)),
		[{ resource: "chunks" }]
	)
})

// ── one burst, one ask (the owner's trace, 2026-11-30) ──
//
// One pause in devtools showed four reads for state the notices had already
// carried. The notices carry their values now (`c92b38d9`); this is the page's
// own half: a resource has one value, so a burst of notices about it is one
// ask, and never a second while the first request is still out
// (`maybe_request_update`).

test("a burst of notices for one resource is one ask", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	const stop = db.subscribeTo("stage").subscribe(() => {})
	t.after(stop)
	const asks = () => socket.sent.filter((s) => JSON.parse(s).resource === "stage").length
	// **the burst is left to the request, not to time**: the mount's own read is
	// answered first, then three notices come as fast as the wire can say them
	db.coalesce_ms = 0
	socket.message(JSON.stringify({ resource: "stage", value: "[]" }))
	socket.sent.length = 0

	// the first asks, the rest are behind a request already on its way to the
	// same answer
	db.maybe_request_update("stage")
	db.maybe_request_update("stage")
	db.maybe_request_update("stage")
	assert.equal(asks(), 1, "one ask for the burst")
})

test("the reply clears the in-flight mark, and pays the notices it folded once", async (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	const stop = db.subscribeTo("stage").subscribe(() => {})
	t.after(stop)
	const asks = () => socket.sent.filter((s) => JSON.parse(s).resource === "stage").length
	db.coalesce_ms = 20
	// the mount's read is answered and its window is allowed to pass: the two
	// notices below are this ask's, not the mount's
	socket.message(JSON.stringify({ resource: "stage", value: "[]" }))
	await sleep(30)
	socket.sent.length = 0

	db.maybe_request_update("stage")
	db.maybe_request_update("stage") // arrived behind the request: owed a trailing ask
	assert.equal(asks(), 1, "one on the wire, one folded")

	// the reply is the first notice's answer; the notice folded behind it may be
	// newer, so it is paid once, on the window's edge
	socket.message(JSON.stringify({ resource: "stage", value: "[]" }))
	assert.equal(asks(), 1, "the reply answers what the folded notice would have asked")
	await sleep(40)
	assert.equal(asks(), 2, "one trailing ask, never a stream")
	await sleep(40)
	assert.equal(asks(), 2, "and then quiet")
})

test("a subscribeTo mount asks at once, never behind a notice's window", (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	const first = db.subscribeTo("chunks").subscribe(() => {})
	// **the mount's read is answered**, so what keeps the notice below from
	// asking is the window alone — a first paint must not wait it out
	db.coalesce_ms = 10_000
	socket.message(JSON.stringify({ resource: "chunks", value: "[]" }))
	socket.sent.length = 0

	db.maybe_request_update("chunks") // a notice, folded into the window
	assert.equal(socket.sent.length, 0, "no ask yet: the window is open")
	first() // the view leaves...
	const back = db.subscribeTo("chunks").subscribe(() => {})
	t.after(back)

	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s).resource),
		["chunks"],
		"the remount's own read asks now — a user's edge is not a burst"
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

// ── back from the shell's freeze (the app, 2026-10-05) ──
//
// A socket the shell carries never sees its own wire die (`app/src/bridge.js`,
// `CoreSocket`: open from birth, and the core never closes it), so `on_open` —
// the one place a reconnect re-requests a subscription — runs once per page
// load. Coming back is the only moment such a socket can hear that a ping went
// missing while the page was frozen, and it must ask its open reads again. A
// real WebSocket must not: its own close → dial → `on_open` already
// re-requests, and asking here too would be a second read per tab switch.

/** A socket the shell carries: open from birth, and never closed by the core */
const makeCarried = (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url), {
		carried: true,
	})
	db.connect()
	const socket = FakeWebSocket.instances[0]
	socket.open()
	t.after(() => {
		clearTimeout(db.timeout)
		for (const id in db.callbacks) clearTimeout(db.callbacks[id][2])
		for (const k in db.subs) clearTimeout(db.subs[k].retry_timer)
		db.forget_asks()
		debounce_clear("status")
	})
	return [db, socket]
}

test("back from the freeze, a carried socket asks every open read again — the read's own value and all", (t) => {
	const [db, socket] = makeCarried(t)
	const a = db
		.subscribeTo("conversations/1", {
			value: JSON.stringify({ limit: 20 }),
			init_with: null,
		})
		.subscribe(() => {})
	const b = db.subscribeTo("user", { init_with: null }).subscribe(() => {})
	t.after(() => {
		a()
		b()
	})
	const dials = FakeWebSocket.instances.length
	socket.sent.length = 0 // the first requests, not the ones a resume sends

	db.wake()

	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s)),
		[{ resource: "conversations/1", value: '{"limit":20}' }, { resource: "user" }],
		"a lost ping is asked for again, as the same read"
	)
	assert.equal(FakeWebSocket.instances.length, dials, "asked, not redialed")
})

test("a read nobody is listening to is not re-asked on the way back", (t) => {
	const [db, socket] = makeCarried(t)
	db.subscribeTo("chunks") // created, but never subscribed to
	const stop = db.subscribeTo("user").subscribe(() => {})
	t.after(stop)
	socket.sent.length = 0

	db.wake()

	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s).resource),
		["user"],
		"only what somebody is holding open"
	)
})

test("a room left and re-entered asks again: a remount is not a way to skip the wire", (t) => {
	// The owner's other half — *even going to another chat and coming back to
	// it doesn't render what she said*. A room's subscription is the socket's
	// (`subscribeTo` hands the same one back for the same resource), and the
	// rule that makes a remount a read rather than a re-render is that the
	// last listener leaving is `listening: false` and the next one is a 0 → 1
	// again: the start callback runs, and it asks. What a remount cannot do is
	// make the *answer* fresh — that is the wire's business, and only the
	// day the wire is back (`wire_back.test.js`).
	const [db, socket] = makeCarried(t)
	const value = JSON.stringify({ limit: 40 })
	const entered = () =>
		db.subscribeTo("conversations/1", { value, init_with: null }).subscribe(() => {})
	const left = entered()
	socket.sent.length = 0
	left() // the chat switch: the derived store's own cleanup
	assert.equal(db.subs["conversations/1"].listening, false, "nobody is holding it")

	const back = entered()
	t.after(back)
	assert.deepEqual(
		socket.sent.map((s) => JSON.parse(s)),
		[{ resource: "conversations/1", value }],
		"the same read again — not a redraw of what was held"
	)
})

test("refresh on a socket that let go asks nothing and dials nothing", (t) => {
	const [db, socket] = makeCarried(t)
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	db.detach() // detached is not released-but-listening; there is no wire
	socket.sent.length = 0
	const dials = FakeWebSocket.instances.length

	db.refresh()

	assert.deepEqual(socket.sent, [], "nothing to ask a wire that isn't there")
	assert.equal(FakeWebSocket.instances.length, dials, "and no reason to dial one")
})

test("a real socket is not re-asked on the way back: its own reconnect already did it", (t) => {
	const [db, socket] = makeDb(t) // carried defaults to false — a network socket
	socket.open()
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	socket.sent.length = 0

	db.wake()

	assert.deepEqual(socket.sent, [], "an open socket is left alone")
	assert.equal(FakeWebSocket.instances.length, 1)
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

// ── one write, one fate (robustness 2026-09-06, WEB-2) ──
//
// The send queue and the reply timeout used to disagree about a write made
// while disconnected: the timeout reported it failed, and the reconnect sent
// it anyway. Either it lands and the caller was told it was waiting, or it
// doesn't and the caller was told it failed — never "failed, then landed".

test("a write queued while disconnected is never reported failed and then sent", async (t) => {
	const [db, socket] = makeDb(t) // dialing, not open
	db.reply_timeout_ms = 20
	let err
	db.send({ resource: "chunks/a/value", value: "x" }, undefined, (v) => (err = v))
	// the whole reply window passes while it sits unsent
	await sleep(50)
	socket.open()
	const landed = socket.sent
		.map((s) => JSON.parse(s))
		.filter((m) => m.resource === "chunks/a/value")
	if (err) {
		assert.equal(landed.length, 0, `reported '${err}', so it must never land`)
	} else {
		assert.equal(landed.length, 1, "queued, will send — and it did")
		assert.ok(db.callbacks[1], "still waiting for its reply: the clock starts at the send")
	}
	// …and once it is on the wire the reply clock is real
	await sleep(40)
	assert.equal(err, "Request timed out")
	assert.equal(db.callbacks[1], undefined)
})

test("a write that timed out on the wire is not resent by the reconnect", async (t) => {
	const [db, socket] = makeDb(t)
	db.reply_timeout_ms = 20
	socket.open()
	db.timeout_ms = 5 // after open: on_open resets the backoff to 10000
	let err
	db.send({ resource: "chunks/a/value", value: "x" }, undefined, (v) => (err = v))
	socket.closed() // and no reply ever comes
	await sleep(40)
	assert.equal(err, "Request timed out")
	const next = FakeWebSocket.instances[1]
	next.open()
	assert.equal(
		next.sent.filter((s) => JSON.parse(s).resource === "chunks/a/value").length,
		0,
		"told it failed; it may not land behind the caller's back"
	)
})

test("letting go tells a queued write it will not be sent", (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	let err
	db.send({ resource: "chunks/a/value", value: "x" }, undefined, (v) => (err = v))
	assert.equal(db.messages.length, 1, "queued: nothing is open yet")
	db.detach()
	assert.equal(err, "Connection released")
	assert.equal(db.messages.length, 0, "and gone from the queue in the same breath")
	t.after(() => clearTimeout(db.timeout))
})

// ── a session that expired mid-use (robustness 2026-09-06, WEB-4) ──
//
// A 401'd upgrade closes the socket before it ever opens, exactly like a box
// that is down. Retrying forever with one message was the whole answer; now a
// run of refusals asks home which it is.

test("a socket home keeps refusing is asked why once, and a 401 means signed out — not reconnecting forever", async (t) => {
	const [db, socket] = makeDb(t)
	db.timeout_ms = 5
	let probes = 0
	db.probe = async () => (probes++, "signed_out")
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	let page
	const unsub = socket_status$.subscribe((v) => (page = v))
	t.after(unsub)
	let out
	const unsub2 = signed_out$.subscribe((v) => (out = v))
	t.after(unsub2)

	// Closed before it ever opened — twice in a row, on fresh dials
	socket.closed()
	await sleep(15)
	assert.equal(FakeWebSocket.instances.length, 2, "one refusal is a hiccup: it redials")
	assert.equal(probes, 0)
	FakeWebSocket.instances[1].closed()
	await sleep(15)

	assert.equal(probes, 1, "asked home once")
	assert.match(page, /signed out/i, "the page's status says so")
	assert.equal(out, true, "and the page knows it is signed out")
	const dials = FakeWebSocket.instances.length
	await sleep(30)
	assert.equal(FakeWebSocket.instances.length, dials, "the loop stopped")

	// The way back in without a click: signed in elsewhere, the page wakes,
	// the dial opens, and the fact is un-learned
	db.wake()
	FakeWebSocket.instances.at(-1).open()
	assert.equal(out, false)
	assert.equal(page, undefined)
	assert.equal(db.refused, 0)
})

test("a box that is merely down keeps the reconnect loop, and is asked again", async (t) => {
	const [db, socket] = makeDb(t)
	db.timeout_ms = 5
	let probes = 0
	db.probe = async () => (probes++, "unknown")
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	let page
	const unsub = socket_status$.subscribe((v) => (page = v))
	t.after(unsub)
	let out = false
	const unsub2 = signed_out$.subscribe((v) => (out = v))
	t.after(unsub2)

	socket.closed()
	await sleep(15)
	FakeWebSocket.instances[1].closed()
	await sleep(15)
	FakeWebSocket.instances[2].closed()
	await sleep(15)
	assert.ok(FakeWebSocket.instances.length >= 4, "still dialing")
	assert.match(page, /reconnecting/i)
	assert.equal(out, false, "nothing was learned, so nothing is claimed")
	assert.ok(probes >= 2, "an answer that couldn't be had is asked for again")
})

test("signed out, a queued write is told with home's sentence and leaves the queue", async (t) => {
	const [db, socket] = makeDb(t)
	db.timeout_ms = 5
	db.probe = async () => "signed_out"
	let err
	db.send({ resource: "chunks/a/value", value: "typed" }, undefined, (v) => (err = v))
	socket.closed()
	await sleep(15)
	FakeWebSocket.instances[1].closed()
	await sleep(15)
	assert.match(err, /signed out/i, "not the generic timeout, and not silence")
	assert.equal(db.messages.length, 0, "it will never be sent by this page")
	assert.deepEqual(db.callbacks, {})
})

// ── healing after a reconnect (robustness 2026-09-06, WEB-5) ──

test("a push-fed view can ask to be re-requested on reconnect, once; one that didn't ask is left alone", async (t) => {
	const [db, socket] = makeDb(t)
	socket.open()
	db.timeout_ms = 5 // after open: on_open resets the backoff to 10000
	const a = db
		.subscribeTo("chunks/a", { request_on: false, request_on_reconnect: true })
		.subscribe(() => {})
	const b = db.subscribeTo("chunks/b", { request_on: false }).subscribe(() => {})
	t.after(() => (a(), b()))
	assert.equal(socket.sent.length, 0, "request_on: false — the first open asks nothing")

	socket.closed()
	await sleep(15)
	const next = FakeWebSocket.instances[1]
	next.open()
	assert.deepEqual(
		next.sent.map((s) => JSON.parse(s).resource),
		["chunks/a"],
		"the one that asked, exactly once; the other not at all"
	)
})

test("a stale 401 never stops the loop after a dial went through meanwhile", async (t) => {
	const [db, socket] = makeDb(t)
	db.timeout_ms = 5
	let answer
	db.probe = () => new Promise((r) => (answer = r))
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	// The page's fact is one per page; an earlier test may have left it set
	set_signed_out(false)
	let out = false
	const unsub = signed_out$.subscribe((v) => (out = v))
	t.after(unsub)

	socket.closed()
	await sleep(15)
	FakeWebSocket.instances[1].closed()
	await sleep(15)
	assert.ok(answer, "asked home, and home is slow to answer")

	// Signed in again elsewhere: the dial in flight opens — then the wifi
	// drops, and the loop redials
	FakeWebSocket.instances.at(-1).open()
	db.timeout_ms = 5 // on_open reset the backoff
	FakeWebSocket.instances.at(-1).closed()
	await sleep(15)
	// …and only now does the slow probe answer with what it saw before
	answer("signed_out")
	await sleep(15)
	assert.equal(db.signed_out, false, "the verdict is about a session that has since been let in")
	assert.equal(out, false)
	// The loop is still running: a dial is in flight, and when the wifi
	// refuses that one too, the next follows
	const dials = FakeWebSocket.instances.length
	const dialing = FakeWebSocket.instances.at(-1)
	assert.equal(dialing.readyState, 0, "a dial is in flight")
	dialing.closed()
	await sleep(15)
	assert.ok(FakeWebSocket.instances.length > dials, "the loop is still running")
})

test("a write sent while signed out is told at once and never queued; once a dial opens, writes queue again", async (t) => {
	const [db, socket] = makeDb(t)
	db.timeout_ms = 5
	db.probe = async () => "signed_out"
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(stop)
	socket.closed()
	await sleep(15)
	FakeWebSocket.instances[1].closed()
	await sleep(15)
	assert.equal(db.signed_out, true)

	// (nothing of the subscription's is in the queue — a read is not queued at
	// all — and this write must not be: the sign-in page load would discard it)
	const queued = (resource) => db.messages.filter((m) => JSON.parse(m.text).resource === resource).length
	let err
	db.send({ resource: "chunks/a/value", value: "typed" }, undefined, (v) => (err = v))
	assert.equal(queued("chunks/a/value"), 0, "never queued: the sign-in page load would discard it")
	await sleep(0)
	assert.match(err, /signed out/i, "told with home's sentence, at once")
	assert.deepEqual(db.callbacks, {}, "nothing left waiting")
	// A fire-and-forget has nobody to tell: dropped, not queued
	db.send({ resource: "views/notes" })
	assert.equal(queued("views/notes"), 0)

	// Signed in elsewhere: the page wakes, the dial opens — and from here a
	// write made while the wifi is out waits like any other
	db.wake()
	FakeWebSocket.instances.at(-1).open()
	assert.equal(db.signed_out, false)
	db.timeout_ms = 5
	FakeWebSocket.instances.at(-1).closed()
	db.send({ resource: "chunks/a/value", value: "more" }, undefined, () => {})
	assert.equal(queued("chunks/a/value"), 1, "queued, will send")
})

// ── a one-off write is a reason to be connected, until it is answered ──

test("a one-off write on a socket nobody watches lets go once it is answered — the last subscriber's grace, not a second mechanism", async (t) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	// The fake stands in for a network socket here, not the app's bridge
	db.injected = false
	db.grace_ms = 10
	db.reply_timeout_ms = 10
	t.after(() => {
		clearTimeout(db.timeout)
		clearTimeout(db.grace_timer)
		for (const id in db.callbacks) clearTimeout(db.callbacks[id][2])
		debounce_clear("status")
	})
	let ok
	db.send({ resource: "chunks/a/value", value: "x" }, (v) => (ok = v))
	const socket = FakeWebSocket.instances[0]
	socket.open()
	assert.equal(db.detached, false, "dialed for the write")
	socket.message(JSON.stringify({ id: 1, type: "Ok", resource: "chunks/a/value", value: "done" }))
	assert.equal(ok, "done")
	await sleep(25)
	assert.equal(db.detached, true, "answered, and nothing is watching: let go")
	assert.equal(socket.readyState, 3)

	// A reply that never comes: the timeout is the answer, and it lets go too
	let err
	db.send({ resource: "chunks/a/value", value: "y" }, undefined, (v) => (err = v))
	const again = FakeWebSocket.instances[1]
	again.open()
	assert.equal(db.detached, false)
	await sleep(15)
	assert.equal(err, "Request timed out")
	await sleep(25)
	assert.equal(db.detached, true, "given up on, and nothing is watching: let go")
})
