/**
 * **A carried socket asks again when the core's wire really comes back** —
 * the other half of rule 3, and the reason a chat that was answered while the
 * phone slept renders on the way back in.
 *
 * The road this cell holds, in order, because the order is the bug:
 *
 *   1. the page's resume edge (`talebox://resumed` → `on_resume` →
 *      `socket.wake()`) fires when the *webview* is back — on a phone that is
 *      before the core has a wire again, because the same resume pokes a wire
 *      a freeze left silent and redials it (`client/src/conn/dial.rs`).
 *   2. a read sent in that window races the dial. `dial.rs` answers it
 *      `Offline`, and `app/src-tauri/src/commands.rs::read` reads that as
 *      "the box couldn't be asked" and answers from the core's last-known
 *      view of that resource — the view from *before* the answer landed.
 *   3. the page holds it. A carried socket never sees its own wire die, so
 *      there is no close → dial → `on_open` to re-request; the turn it was
 *      waiting on has ended, so it pings nobody again; and a value that is
 *      there (stale, but there) is what `request_sub`'s retry waits to be
 *      *absent*. So the room shows a turn frozen mid-answer until the app is
 *      restarted.
 *   4. the wire does come back, and the core says so — the honesty state is
 *      `Live::kind` over `Status`, and `Connecting`/`Offline` read as
 *      `offline`. Leaving that state is the reconnect a carried socket can
 *      never see, and this is the cell that says it asks its open reads again
 *      then.
 *
 * The bridge is read at *import* time (`bridge.ts`), so this file installs a
 * fake shell before it imports the store — the same seam `app/src/bridge.js`
 * publishes, narrowed to what a wire needs. The module is imported
 * dynamically, and that is the whole reason this is a file of its own.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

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
		;(this.listeners[type] ??= []).push(fn)
	}
	removeEventListener(type, fn) {
		this.listeners[type] = (this.listeners[type] ?? []).filter((f) => f !== fn)
	}
	send(data) {
		this.sent.push(data)
	}
	close() {
		this.readyState = 3
	}
	fire(type, event = {}) {
		;(this.listeners[type] ?? []).forEach((f) => f(event))
	}
	open() {
		this.readyState = 1
		this.fire("open")
	}
}

/** A shell as `bridge.ts` reads it, plus the test's hand on its pending state. */
function shell({ state = "offline" } = {}) {
	const listeners = new Set()
	let now = { count: 0, resources: [], state }
	return {
		bridge: {
			version: 1,
			make_socket: () => {
				throw new Error("this cell's sockets are injected")
			},
			fetch: () => Promise.reject(new Error("no")),
			pending: async () => now,
			on_pending: (cb) => {
				listeners.add(cb)
				return () => listeners.delete(cb)
			},
			on_resume: () => () => {},
		},
		/** The core's own honesty state changed (`EV_PENDING`). */
		told: (kind) => {
			now = { ...now, state: kind }
			for (const cb of [...listeners]) cb(now)
		},
	}
}

/** Every frame a socket sent for `resource`, parsed. */
const asks = (socket, resource) =>
	socket.sent.map((s) => JSON.parse(s)).filter((m) => m.resource === resource)

/** A carried socket on a page hosted by `bridge`: open from birth, never closed. */
const carried = (SocketDB) => {
	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url), {
		carried: true,
	})
	db.connect()
	const socket = FakeWebSocket.instances[0]
	socket.open()
	return { db, socket }
}

test("the wire coming back re-asks what the dial race answered from the cache", async (t) => {
	const { bridge, told } = shell()
	globalThis.__talebox__ = bridge
	const { SocketDB } = await import("./socket.ts")
	t.after(() => delete globalThis.__talebox__)

	const { db, socket } = carried(SocketDB)
	const value = JSON.stringify({ limit: 40 })
	const stop = db.subscribeTo("conversations/deep_mokur", { value }).subscribe(() => {})
	t.after(() => {
		stop()
		clearTimeout(db.timeout)
		for (const k in db.subs) clearTimeout(db.subs[k].retry_timer)
	})
	socket.sent.length = 0

	// The page is back: the shell's resume edge, which is what tavla's store
	// wires (`store/views.js::on_resume`). The core is dialing, so this read
	// is answered from its last-known view — the turn frozen mid-answer.
	await Promise.resolve() // the one-shot: the wire is down
	db.wake()
	assert.equal(asks(socket, "conversations/deep_mokur").length, 1, "the resume edge asks")

	// The core's wire comes back — the state the page already hears for the
	// honesty widget. With nobody asking again, the stale answer above is the
	// last word this room ever gets: no ping follows a turn that ended, and a
	// carried socket has no reconnect of its own.
	const before = asks(socket, "conversations/deep_mokur").length
	told("ok")
	assert.equal(
		asks(socket, "conversations/deep_mokur").length,
		before + 1,
		"the wire is back: ask again, and the box answers the turn that ended"
	)
	// Same read, same value: this is the subscription's own ask, not a second
	// road to the same resource.
	assert.deepEqual(asks(socket, "conversations/deep_mokur").at(-1), {
		resource: "conversations/deep_mokur",
		value,
	})

	// Not a hammer: the state settles, the queue drains, and nothing asks twice.
	const settled = asks(socket, "conversations/deep_mokur").length
	told("ok")
	told("syncing")
	told("ok")
	assert.equal(
		asks(socket, "conversations/deep_mokur").length,
		settled,
		"one ask per wire, not one per pending update"
	)
})

test("a real socket is left to its own reconnect", async (t) => {
	const { bridge, told } = shell()
	globalThis.__talebox__ = bridge
	const { SocketDB } = await import("./socket.ts")
	t.after(() => delete globalThis.__talebox__)

	FakeWebSocket.instances = []
	const db = new SocketDB("ws://test/stream", (url) => new FakeWebSocket(url))
	db.connect()
	const socket = FakeWebSocket.instances[0]
	socket.open()
	const stop = db.subscribeTo("chunks").subscribe(() => {})
	t.after(() => {
		stop()
		clearTimeout(db.timeout)
		for (const k in db.subs) clearTimeout(db.subs[k].retry_timer)
	})
	socket.sent.length = 0

	await Promise.resolve()
	told("ok")

	assert.deepEqual(socket.sent, [], "its own close → dial → `on_open` is the re-ask")
})
