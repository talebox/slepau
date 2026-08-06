/**
 * The bridge, exercised the way a webview uses it.
 *
 * `bridge.js` is plain JS with no bundler and no types, injected as a Tauri
 * init script, and it is the only thing between the webview and the core — so
 * the parts that are easy to get quietly wrong get a test. Run by `check_app`.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

/** Everything the bridge asked the core to do, in order */
const calls = []
/** Pushes a message the way `core::emit(EV_SOCKET, …)` does */
let deliver

// The globals an init script may assume, and nothing more
globalThis.addEventListener = () => {}
globalThis.__TAURI__ = {
	core: {
		invoke: (cmd, args) => {
			calls.push([cmd, args])
			return Promise.resolve(
				cmd === "http_fetch"
					? { status: 200, status_text: "OK", headers: [], body: "{}" }
					: undefined
			)
		},
	},
	event: {
		listen: (event, cb) => {
			if (event === "talebox://socket") deliver = (text) => cb({ payload: text })
			return Promise.resolve(() => {})
		},
	},
}

// An init script, not a module: it defines a global and returns
new Function(readFileSync(new URL("./bridge.js", import.meta.url), "utf8"))()
const bridge = globalThis.__talebox__

/** A macrotask, so every queued microtask has run */
const tick = () => new Promise((r) => setTimeout(r, 0))
const sent = () => calls.filter(([cmd]) => cmd === "socket_send")

test("the bridge is what stores/bridge.ts expects", () => {
	assert.equal(bridge?.version, 1)
	for (const seam of ["make_socket", "fetch", "pending", "on_pending"])
		assert.equal(typeof bridge[seam], "function", seam)
})

test("chunk's stream is carried: it reaches the core, and hears it", async () => {
	const socket = bridge.make_socket("ws://tauri.localhost/chunk/stream")
	const heard = []
	socket.addEventListener("message", (e) => heard.push(e.data))
	await tick()
	assert.equal(socket.readyState, 1, "open from birth")
	assert.equal(socket.carried, true)

	calls.length = 0
	socket.send('{"id":1,"resource":"chunks"}')
	assert.deepEqual(sent(), [["socket_send", { text: '{"id":1,"resource":"chunks"}' }]])

	deliver('{"id":1,"type":"Ok","resource":"chunks"}')
	assert.deepEqual(heard, ['{"id":1,"type":"Ok","resource":"chunks"}'])
})

test("a stream the core doesn't carry refuses, and never lies", async () => {
	// chunk's editor pulls media's store in through AllSelectable.svelte, so
	// this socket exists on the notes page whether or not the app does media
	const socket = bridge.make_socket("ws://tauri.localhost/media/stream")
	const heard = []
	const closed = []
	socket.addEventListener("message", (e) => heard.push(e.data))
	socket.addEventListener("close", () => closed.push(1))
	await tick()

	// Open, so `SocketDB` neither backs off nor sets socket_status$ — which is
	// one store shared by every SocketDB on the page, and would otherwise tell
	// the member the *notes* lost their connection
	assert.equal(socket.readyState, 1)
	assert.equal(socket.carried, false)

	calls.length = 0
	socket.send('{"id":4,"resource":"views/media"}')
	await tick()
	assert.deepEqual(sent(), [], "nothing is smuggled onto chunk's connection")

	assert.equal(heard.length, 1)
	const m = JSON.parse(heard[0])
	assert.equal(m.id, 4)
	assert.equal(m.type, "Err")
	assert.equal(m.resource, "views/media", "echoed, the way the node echoes it")
	// JSON-encoded, the way `common::socket` sends error values
	assert.match(JSON.parse(m.value), /doesn't carry media yet/)

	// The core's messages belong to the socket that asked for them
	deliver('{"id":4,"type":"Ok","resource":"chunks"}')
	assert.equal(heard.length, 1)

	// Fire-and-forget gets no answer at all: a fake Ok would be invented data
	socket.send('{"resource":"views/media"}')
	await tick()
	assert.equal(heard.length, 1)

	// And through all of it, it never claims the connection died
	assert.deepEqual(closed, [])
})

test("an upload rides as bytes, with the type the Blob knows", async () => {
	calls.length = 0
	const bytes = Uint8Array.from([0, 1, 250, 255])
	const reply = await bridge.fetch("/media/media", {
		method: "POST",
		body: new Blob([bytes], { type: "image/png" }),
	})
	assert.equal(reply.status, 200)

	const [[, { request }]] = calls.filter(([cmd]) => cmd === "http_fetch")
	assert.equal(request.method, "POST")
	assert.equal(request.body, null, "not text")
	assert.equal(request.body_base64, Buffer.from(bytes).toString("base64"))
	// What the browser's own fetch would have inferred from the Blob
	assert.deepEqual(request.headers, [["content-type", "image/png"]])
})

test("a text body is still text, and its content-type is left alone", async () => {
	calls.length = 0
	await bridge.fetch("/auth/login", {
		method: "POST",
		body: '{"user":"rubend"}',
		headers: { "content-type": "application/json" },
	})
	const [[, { request }]] = calls.filter(([cmd]) => cmd === "http_fetch")
	assert.equal(request.body, '{"user":"rubend"}')
	assert.equal(request.body_base64, null)
	assert.deepEqual(request.headers, [["content-type", "application/json"]])
})

test("a body that is neither says so, and says what it was", async () => {
	await assert.rejects(
		() => bridge.fetch("/media/media", { method: "POST", body: new FormData() }),
		/carries text and bytes, not FormData/
	)
})

test("the console is copied to the core, level and all", async () => {
	calls.length = 0
	console.warn("[test]", { a: 1 })
	await tick()
	const logs = calls.filter(([cmd]) => cmd === "log")
	assert.deepEqual(logs, [["log", { level: "warn", message: '[test] {"a":1}' }]])
})
