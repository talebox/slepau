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
/** Pushes a message the way `core::emit_socket(stream, text)` does */
let deliver
/** Every Tauri event the bridge subscribed to, by name */
const listeners = new Map()
/** The hrefs the bridge clicked — how a notice reaches the shell */
const clicked = []
/** Every anchor the bridge made — so the outside-landing mark can be read */
const created = []
/** Every event the bridge replayed on the document — a remote's key, today */
const dispatched = []
/**
 * A `KeyboardEvent` the way a webview has one. Node has none, and the bridge
 * must not invent a key outside a page (`bridge.js`'s `key_event`): a test that
 * ran there would be asking a guard it also proves.
 */
globalThis.KeyboardEvent = class {
	constructor(type, init) {
		Object.assign(this, init)
		this.type = type
	}
}

/** What the *real* fetch was handed — i.e. what the bridge declined to carry */
const passed = []

// The globals an init script may assume, and nothing more
globalThis.addEventListener = () => {}
globalThis.location = {
	href: "http://tauri.localhost/",
	origin: "http://tauri.localhost",
	pathname: "/",
}
globalThis.fetch = (input) => {
	passed.push(String(input))
	return Promise.resolve(new Response("an asset"))
}
/** What the bridge remembered under `talebox:last_path` (L6) */
const stored = new Map()
globalThis.localStorage = {
	getItem: (k) => stored.get(k) ?? null,
	setItem: (k, v) => stored.set(k, String(v)),
	removeItem: (k) => stored.delete(k),
}
/** A history for the push/replace wrappers to wrap */
globalThis.history = {
	pushState: () => {},
	replaceState: () => {},
}
/**
 * Just enough document for the two places the bridge touches one: the
 * download delegator it registers, and the anchor a clicked notice becomes.
 */
const on_document = new Map()
globalThis.document = {
	addEventListener: (event, cb) => on_document.set(event, cb),
	dispatchEvent: (e) => dispatched.push(e),
	body: { appendChild: () => {} },
	createElement: () => {
		const a = {
			href: "",
			dataset: {},
			click() {
				clicked.push(this.href)
			},
			remove() {},
		}
		created.push(a)
		return a
	},
}
/** The next `http_fetch` answer, when a test needs a specific one */
let next_reply
globalThis.__TAURI__ = {
	core: {
		invoke: (cmd, args) => {
			calls.push([cmd, args])
			if (cmd === "http_fetch")
				return Promise.resolve(
					next_reply ?? { status: 200, status_text: "OK", headers: [], body: "{}" }
				)
			// What the bridge caches as the family's box origin
			if (cmd === "family_get")
				return Promise.resolve({ at: "http://node.example:8000/" })
			// What the identity card's switcher reads and does
			if (cmd === "families")
				return Promise.resolve([
					{ root: "aa", name: "losab_badub", active: true },
					{ root: "bb", name: "zifab_rovid", active: false },
				])
			if (cmd === "family_switch")
				return Promise.resolve({ root: args.root, name: "zifab_rovid", signed_in: false })
			return Promise.resolve(undefined)
		},
	},
	event: {
		listen: (event, cb) => {
			listeners.set(event, cb)
			if (event === "talebox://socket")
				deliver = (stream, text) => cb({ payload: { stream, text } })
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
	for (const seam of ["make_socket", "fetch", "pending", "on_pending", "on_resume"])
		assert.equal(typeof bridge[seam], "function", seam)
	for (const seam of ["now_playing", "now_playing_clear", "on_media"])
		assert.equal(typeof bridge[seam], "function", seam)
	for (const seam of ["family", "families", "switch_family"])
		assert.equal(typeof bridge[seam], "function", seam)
})

test("the family seams reach the core: read, list, switch", async () => {
	calls.length = 0
	assert.equal((await bridge.family()).at, "http://node.example:8000/")
	assert.deepEqual(await bridge.families(), [
		{ root: "aa", name: "losab_badub", active: true },
		{ root: "bb", name: "zifab_rovid", active: false },
	])
	// A switch is by key — never an index, never an address
	assert.equal((await bridge.switch_family("bb")).name, "zifab_rovid")
	assert.deepEqual(calls, [
		["family_get", undefined],
		["families", undefined],
		["family_switch", { root: "bb" }],
	])
})

test("chunk's stream is carried: it reaches the core, and hears it", async () => {
	const socket = bridge.make_socket("ws://tauri.localhost/chunk/stream")
	const heard = []
	socket.addEventListener("message", (e) => heard.push(e.data))
	await tick()
	assert.equal(socket.readyState, 1, "open from birth")
	assert.equal(socket.carried, true)
	assert.equal(socket.stream, "/chunk/stream")

	calls.length = 0
	socket.send('{"id":1,"resource":"chunks"}')
	assert.deepEqual(sent(), [
		[
			"socket_send",
			{ text: '{"id":1,"resource":"chunks"}', stream: "/chunk/stream" },
		],
	])

	deliver("/chunk/stream", '{"id":1,"type":"Ok","resource":"chunks"}')
	assert.deepEqual(heard, ['{"id":1,"type":"Ok","resource":"chunks"}'])
})

test("kurji's stream rides the core, and the two never cross", async () => {
	// chunk's editor pulls kurji's store in through MediaPicker.svelte, so
	// this socket exists on the notes page as well as on kurji's own. It used
	// to be refused ("the app doesn't carry kurji yet"); it is carried now,
	// and what keeps the two apart is the *stream* on every message — both
	// SocketDBs number their ids from 1, and one IPC channel feeds them both.
	const notes = bridge.make_socket("ws://tauri.localhost/chunk/stream")
	const photos = bridge.make_socket("ws://tauri.localhost/kurji/stream")
	const heard = { notes: [], photos: [] }
	const closed = []
	notes.addEventListener("message", (e) => heard.notes.push(e.data))
	photos.addEventListener("message", (e) => heard.photos.push(e.data))
	photos.addEventListener("close", () => closed.push(1))
	await tick()

	assert.equal(photos.readyState, 1)
	assert.equal(photos.carried, true, "no refusal any more")
	assert.equal(photos.stream, "/kurji/stream")

	calls.length = 0
	photos.send('{"id":1,"resource":"views"}')
	notes.send('{"id":1,"resource":"views/notes"}')
	await tick()
	assert.deepEqual(
		sent(),
		[
			[
				"socket_send",
				{ text: '{"id":1,"resource":"views"}', stream: "/kurji/stream" },
			],
			[
				"socket_send",
				{ text: '{"id":1,"resource":"views/notes"}', stream: "/chunk/stream" },
			],
		],
		"each message names the connection it belongs on"
	)

	// Same id, two answers: each reaches exactly the socket that asked
	deliver("/kurji/stream", '{"id":1,"type":"Ok","resource":"views"}')
	deliver("/chunk/stream", '{"id":1,"type":"Ok","resource":"views/notes"}')
	assert.deepEqual(heard.photos, ['{"id":1,"type":"Ok","resource":"views"}'])
	assert.deepEqual(heard.notes, ['{"id":1,"type":"Ok","resource":"views/notes"}'])

	// A broadcast on one stream is not news on the other
	deliver("/kurji/stream", '{"resource":"media"}')
	assert.equal(heard.notes.length, 1)
	assert.equal(heard.photos.length, 2)

	// And it never claims the connection died
	assert.deepEqual(closed, [])
})

test("tavla's stream is carried too, on its own connection", async () => {
	// The chat's views (the sidebar, a transcript, what's answering) ride
	// the core like kurji's do — read-only, and told apart by stream.
	const chat = bridge.make_socket("ws://tauri.localhost/tavla/stream")
	const heard = []
	chat.addEventListener("message", (e) => heard.push(e.data))
	await tick()
	assert.equal(chat.readyState, 1)
	assert.equal(chat.carried, true)
	assert.equal(chat.stream, "/tavla/stream")

	calls.length = 0
	chat.send('{"id":1,"resource":"conversations"}')
	await tick()
	assert.deepEqual(sent(), [
		[
			"socket_send",
			{ text: '{"id":1,"resource":"conversations"}', stream: "/tavla/stream" },
		],
	])
	// An answer on kurji's stream with the same id is not this socket's
	deliver("/kurji/stream", '{"id":1,"type":"Ok","resource":"views"}')
	deliver("/tavla/stream", '{"id":1,"type":"Ok","resource":"conversations"}')
	assert.deepEqual(heard, ['{"id":1,"type":"Ok","resource":"conversations"}'])
})

test("a stream the core still doesn't carry refuses, and never lies", async () => {
	// vreji, samn, zarci: nothing in the shell hosts them yet, and a socket
	// that pretended otherwise would strand every request on SocketDB's 15s
	// timeout — or, worse, answer with data we made up.
	const socket = bridge.make_socket("ws://tauri.localhost/vreji/stream")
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
	socket.send('{"id":4,"resource":"views/logs"}')
	await tick()
	assert.deepEqual(sent(), [], "nothing is smuggled onto a carried connection")

	assert.equal(heard.length, 1)
	const m = JSON.parse(heard[0])
	assert.equal(m.id, 4)
	assert.equal(m.type, "Err")
	assert.equal(m.resource, "views/logs", "echoed, the way the node echoes it")
	// JSON-encoded, the way `common::socket` sends error values
	assert.match(JSON.parse(m.value), /doesn't carry vreji yet/)

	// The core's messages belong to the sockets that asked for them
	deliver("/chunk/stream", '{"id":4,"type":"Ok","resource":"chunks"}')
	deliver("/vreji/stream", '{"id":4,"type":"Ok","resource":"views/logs"}')
	assert.equal(heard.length, 1, "an uncarried socket hears nothing from the core")

	// Fire-and-forget gets no answer at all: a fake Ok would be invented data
	socket.send('{"resource":"views/logs"}')
	await tick()
	assert.equal(heard.length, 1)

	// And through all of it, it never claims the connection died
	assert.deepEqual(closed, [])
})

test("a message the core refuses is answered with the core's sentence, not the 15 s timeout", async () => {
	// `socket_send` rejecting is the core saying no — not signed in, a journal
	// that can't take it. Logging it and letting `SocketDB` wait out its
	// generic timeout hid the one sentence that said why (robustness
	// 2026-09-06, WEB-8c).
	const socket = bridge.make_socket("ws://tauri.localhost/chunk/stream")
	const heard = []
	socket.addEventListener("message", (e) => heard.push(JSON.parse(e.data)))
	await tick()
	const core = globalThis.__TAURI__.core.invoke
	globalThis.__TAURI__.core.invoke = (cmd, args) =>
		cmd === "socket_send" ? Promise.reject("Not signed in") : core(cmd, args)
	try {
		socket.send('{"id":7,"resource":"chunks/a/value","value":"x"}')
		await tick()
		assert.equal(heard.length, 1, "answered, now")
		assert.equal(heard[0].id, 7)
		assert.equal(heard[0].type, "Err")
		assert.equal(heard[0].resource, "chunks/a/value", "echoed, the way the node echoes it")
		// JSON-encoded, the way `common::socket` sends error values
		assert.match(JSON.parse(heard[0].value), /Not signed in/)

		// A fire-and-forget the core refuses has nobody to tell — and a fake
		// reply would be invented data
		socket.send('{"resource":"views/notes"}')
		await tick()
		assert.equal(heard.length, 1)
	} finally {
		globalThis.__TAURI__.core.invoke = core
	}
	// The refusal is still on the record
	await tick()
	const logs = calls.filter(([cmd]) => cmd === "log").map(([, a]) => a)
	assert.ok(logs.some((l) => /refused a message/.test(l.message)))
})

test("closing an injected socket is a debug line, not a warning", async () => {
	// The socket store's idle grace churns these (being fixed in parallel to
	// not release injected sockets at all) — recurring noise, not an alarm
	const socket = bridge.make_socket("ws://tauri.localhost/chunk/stream")
	await tick()
	calls.length = 0
	socket.close()
	await tick()
	const logs = calls.filter(([cmd]) => cmd === "log").map(([, a]) => a)
	const line = logs.find((l) => /closed the bridge socket/.test(l.message))
	assert.ok(line, "the close is still logged")
	assert.equal(line.level, "debug")
})

test("an upload rides as bytes, with the type the Blob knows", async () => {
	calls.length = 0
	const bytes = Uint8Array.from([0, 1, 250, 255])
	const reply = await bridge.fetch("/kurji/kurji", {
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
		() => bridge.fetch("/kurji/kurji", { method: "POST", body: new FormData() }),
		/carries text and bytes, not FormData/
	)
})

test("a null-body status is delivered, not thrown", async () => {
	// `new Response(body, {status: 205})` throws TypeError — the reply must
	// lose its body before the constructor sees it
	for (const status of [204, 205, 304]) {
		next_reply = { status, status_text: "", headers: [], body: "ignored" }
		const reply = await bridge.fetch("/auth/user")
		assert.equal(reply.status, status)
		assert.equal(await reply.text(), "")
	}
	next_reply = undefined
})

test("a status a Response can't say becomes a 502 that names it", async () => {
	// Sub-200 is a RangeError in the constructor, and 101/103 can't be built
	// at all — a rejection here would surface as a TypeError, not a sentence
	for (const status of [101, 103, 199, 600]) {
		next_reply = { status, status_text: "?", headers: [], body: "" }
		const reply = await bridge.fetch("/auth/user")
		assert.equal(reply.status, 502)
		assert.equal(reply.statusText, `upstream said ${status}`)
	}
	next_reply = undefined
})

test("a binary reply comes back as the bytes the node sent", async () => {
	// `body_base64` is http.rs saying the body wasn't text — see item 21
	const bytes = Uint8Array.from([0, 1, 250, 255])
	next_reply = {
		status: 200,
		status_text: "OK",
		headers: [["content-type", "image/png"]],
		body: "",
		body_base64: Buffer.from(bytes).toString("base64"),
	}
	const reply = await bridge.fetch("/kurji/kurji/babab_dabab")
	assert.deepEqual(new Uint8Array(await reply.arrayBuffer()), bytes)
	next_reply = undefined
})

test("the patched global routes the table the front door routes", async () => {
	// Twin of `the_door_routes_what_nginx_routes` in
	// `src-tauri/src/protocol.rs`: the door carries element loads, this carries
	// `fetch`, and a path only one of them claims would behave differently
	// depending on which one asked for it.
	calls.length = 0
	passed.length = 0
	const node = [
		"/kurji/babab_dabab",
		"/kurji/kurji/babab_dabab?max=21x21",
		"/auth/user/babab_dabab/photo",
		"/chunk/chunks",
		"/vreji/logs",
		// The old member-door url: the node's now, which answers 302 to
		// /app/chunk — the bundle stopped carrying it (`app_dist`)
		"/chunk/app",
	]
	const ours = ["/", "/web/chunk/index.js", "/login", "/chunk/", "/app/chunk"]
	for (const url of [...node, ...ours]) await globalThis.fetch(url)

	assert.deepEqual(
		calls.filter(([cmd]) => cmd === "http_fetch").map(([, a]) => a.request.url),
		node,
		"the node's, over the core's transport"
	)
	assert.deepEqual(passed, ours, "the bundle's, left to the webview")
})

test("an absolute url is only ours on our origins", async () => {
	// The page's own origin and the family's box are ours to carry; a
	// foreign one that merely *looks* like a node path is not — over the
	// core it would come back a fabricated 503
	calls.length = 0
	passed.length = 0
	await globalThis.fetch("http://tauri.localhost/chunk/chunks")
	await globalThis.fetch("http://node.example:8000/kurji/babab_dabab")
	await globalThis.fetch("https://example.com/kurji/babab_dabab")
	assert.deepEqual(
		calls.filter(([cmd]) => cmd === "http_fetch").map(([, a]) => a.request.url),
		[
			"http://tauri.localhost/chunk/chunks",
			"http://node.example:8000/kurji/babab_dabab",
		]
	)
	assert.deepEqual(passed, ["https://example.com/kurji/babab_dabab"])
})

test("the bridge's regexes are the routing table's", () => {
	// `NODE_PATH`/`GUEST_PATH` are hand-written twins of the lists
	// `src-tauri/build.rs` generates from `config/routes.toml` — an init
	// script can't read a file at runtime, so this pins them to the table
	// instead. A light regex scan, not a TOML parser: the shapes it reads
	// (`[slepau.<name>]`, `app = true`, `relay = …`, `[front].public`) are
	// the same ones build.rs consumes.
	const table = readFileSync(
		new URL("../../config/routes.toml", import.meta.url),
		"utf8"
	)
	const services = []
	let guest = []
	let node_own = []
	let current
	for (const raw of table.split("\n")) {
		const line = raw.trim()
		const header = line.match(/^\[(.+)\]$/)
		if (header) {
			const svc = header[1].match(/^slepau\.(\w+)$/)
			current = svc ? { name: svc[1], relay: false, app: false } : undefined
			if (current) services.push(current)
			if (header[1] === "front") current = "front"
			continue
		}
		if (current === "front") {
			// public = { "/page/" = "chunk" } — the guest face(s), which are
			// the homes `app_dist` (scripts/app.nu) puts in the bundle
			const pub_ = line.match(/^public\s*=\s*\{(.*)\}/)
			if (pub_)
				guest = [...pub_[1].matchAll(/=\s*"(\w+)"/g)].map((m) => m[1])
			// release = "/release/" — the node's own webview-facing lane,
			// the same key build.rs turns into NODE_OWN
			const rel = line.match(/^release\s*=\s*"\/(\w+)\/"/)
			if (rel) node_own = [rel[1]]
		} else if (current) {
			if (/^relay\s*=/.test(line)) current.relay = true
			if (/^app\s*=\s*true/.test(line)) current.app = true
		}
	}
	assert.ok(services.length >= 6, "the table scan found the slepau")

	// The regexes, out of the source the harness already read
	const source = readFileSync(new URL("./bridge.js", import.meta.url), "utf8")
	const names_in = (name) => {
		const m = source.match(new RegExp(`const ${name} = /\\^\\\\/\\((.+?)\\)`))
		assert.ok(m, `${name} is where this test expects it`)
		return m[1].split("|").sort()
	}

	// NODE_PATH: every slepau except the relay (lasna), whose wildcard host
	// is its own server block — a path can't mean it
	assert.deepEqual(
		names_in("NODE_PATH"),
		services.filter((s) => !s.relay).map((s) => s.name).sort()
	)
	// GUEST_PATH: the guest face's home, and nothing else
	assert.deepEqual(names_in("GUEST_PATH"), guest.sort())
	// NODE_OWN: the node's own lanes — [front].release today
	assert.deepEqual(names_in("NODE_OWN"), node_own.sort())

	// And the member-door urls of every `app = true` slepau go to the node,
	// which answers 302 to /app/<name> — mirror of
	// `the_old_member_doors_go_home_via_the_node` in protocol.rs
	const NODE = new RegExp(source.match(/const NODE_PATH = \/(.+)\//)[1])
	const GUEST = new RegExp(source.match(/const GUEST_PATH = \/(.+)\//)[1])
	for (const { name } of services.filter((s) => s.app)) {
		const path = `/${name}/app`
		assert.ok(NODE.test(path) && !GUEST.test(path), `${path} is the node's`)
	}
})

test("the member's place is remembered — but only a place in the shell", async () => {
	// A route change inside the SPA shell is a place to come back to after
	// Android kills the process; the shell reads it back in `open_notes`
	stored.clear()
	globalThis.history.pushState(null, "", "/app/chunk/notes?q=1#top")
	assert.equal(stored.get("talebox:last_path"), "/app/chunk/notes?q=1#top")
	globalThis.history.replaceState(null, "", "/app/kurji")
	assert.equal(stored.get("talebox:last_path"), "/app/kurji")
	// `/login` mid-flow isn't a place, and neither is anything outside /app
	// (`/apple` included — "under /app" is a segment, not a prefix)
	for (const url of ["/login", "/login/reset", "/logout", "/", "/apple/pie"])
		globalThis.history.pushState(null, "", url)
	assert.equal(stored.get("talebox:last_path"), "/app/kurji")
	// The shell's own front page counts, and an absolute url resolves
	globalThis.history.pushState(null, "", "http://tauri.localhost/app")
	assert.equal(stored.get("talebox:last_path"), "/app")
	// The wrapper's own debug lines forward to the core; drain them so they
	// don't land inside the next test's window
	await tick()
})

test("the shell saying it resumed reaches whoever is asking to be told", async () => {
	// `lib.rs`'s mobile `WindowEvent::Resumed` arm emits this; on Android the
	// WebView delivers `focus` but drops `visibilitychange`'s "visible" edge,
	// and a socket the core carries never hears its wire die — so this is the
	// edge that tells an app store to ask its open reads again.
	const resumed = listeners.get("talebox://resumed")
	assert.equal(typeof resumed, "function", "the bridge listens for it")
	let came_back = 0
	const off = bridge.on_resume(() => came_back++)
	resumed({ payload: null })
	assert.equal(came_back, 1)
	off()
	resumed({ payload: null })
	assert.equal(came_back, 1, "released means released")
})

test("a sound reaches the phone's card, and the card's keys reach the page", async () => {
	// The Android WebView has no media-session surface (`NowPlaying.kt`), so the
	// page's `navigator.mediaSession` words go through the core instead — and
	// the card's own transport keys come back on `talebox://media`
	// (`commands::EV_MEDIA`) for `stores/sound.js` to press.
	calls.length = 0
	bridge.now_playing({ key: "abc", title: "note", playing: true, position: 3 })
	bridge.now_playing_clear()
	assert.deepEqual(calls, [
		["now_playing", { args: { key: "abc", title: "note", playing: true, position: 3 } }],
		["now_playing_clear", undefined],
	])

	const media = listeners.get("talebox://media")
	assert.equal(typeof media, "function", "the bridge listens for it")
	const pressed = []
	const stop = bridge.on_media((cmd) => pressed.push(cmd))
	media({ payload: { action: "seekforward", position: 0 } })
	assert.deepEqual(pressed, [{ action: "seekforward", position: 0 }])
	stop()
	media({ payload: { action: "play", position: 0 } })
	assert.equal(pressed.length, 1, "released means released")
})

test("a screen's remote key is replayed as the page's own keydown", async () => {
	// **One handler, one keymap** (`docs/vidni.md` §7.3): Android consumes the
	// D-pad event (`MainActivity.dispatchKeyEvent`), so the WebView never answers
	// it — the page hears exactly this replay, which a keyboard would have sent
	// natively. Kotlin's half of the guard is that `return true`.
	const key = listeners.get("talebox://key")
	assert.equal(typeof key, "function", "the bridge listens for the room's keys")
	dispatched.length = 0
	key({ payload: { key: "Enter", phase: "down", repeat: false } })
	key({ payload: { key: "Enter", phase: "up", repeat: false } })
	key({ payload: { key: "MediaPlayPause", phase: "down", repeat: true } })
	assert.deepEqual(
		dispatched.map((e) => [e.type, e.key, e.repeat, e.bubbles, e.cancelable]),
		[
			["keydown", "Enter", false, true, true],
			["keyup", "Enter", false, true, true],
			["keydown", "MediaPlayPause", true, true, true],
		],
		"the phase is the event type, and a repeat is a repeat"
	)
})

test("a clicked notice becomes an <a> click, not a pushState", async () => {
	// The shell swaps islands in `show()`, which only the document's
	// `<a>`-click delegator calls alongside `navigate()`. A pushState here
	// would move the URL and leave the old island mounted — blank page.
	const open = listeners.get("talebox://open")
	assert.equal(typeof open, "function", "the bridge listens for it")
	clicked.length = 0
	created.length = 0
	open({ payload: { path: "/app/chunk/edit/babab_dabab" } })
	assert.deepEqual(clicked, ["/app/chunk/edit/babab_dabab"])
	// …and the anchor says it is an **outside landing**, so the shell keeps the
	// island's front beneath the target (a notice has no ancestors of its own).
	assert.equal(created.at(-1)?.dataset?.landing, "outside", "the shell is told it is an outside landing")
	// Anything that isn't one of ours is not a place to go
	for (const path of ["//evil.example/app", "https://evil.example", "", null])
		open({ payload: { path } })
	assert.equal(clicked.length, 1, "only the one real path")
})

test("the console is copied to the core, level and all", async () => {
	calls.length = 0
	console.warn("[test]", { a: 1 })
	await tick()
	const logs = calls.filter(([cmd]) => cmd === "log")
	assert.deepEqual(logs, [["log", { level: "warn", message: '[test] {"a":1}' }]])
})

test("a download with no click behind it lands in the core", async () => {
	// The Android WebView's listener (`Downloads.kt`) hands back a download no
	// `<a download>` explains — a navigation a node answered with
	// `Content-Disposition: attachment`. The core fetches it with its own
	// cookie and the member's sheet saves it (`commands::download`), and what
	// travels is the node path, never the webview's own origin.
	calls.length = 0
	assert.equal(
		bridge.download("http://tauri.localhost/kurji/babab_dabab?raw=true", "x.zip"),
		true
	)
	await tick()
	assert.deepEqual(calls, [
		["download", { url: "/kurji/babab_dabab?raw=true", name: "x.zip" }],
	])
})

test("an <a download> tap is carried, and stops navigating", async () => {
	// The road Home's "Download my data" and kurji's `?raw=true` links take,
	// on every platform: the bridge catches the tap before the webview can
	// act, so nothing tries to save a page it cannot — the core does the
	// fetch and the sheet the save.
	const catch_click = on_document.get("click")
	assert.equal(typeof catch_click, "function", "the bridge catches the tap")
	const anchor = (href, download) => ({
		target: { closest: (sel) => (sel === "a[download]" ? { href, download } : null) },
	})
	let stopped = false
	calls.length = 0
	catch_click({
		...anchor("http://tauri.localhost/kurji/kurji/babab_dabab?raw=true", "x.bin"),
		preventDefault: () => {
			stopped = true
		},
	})
	await tick()
	assert.deepEqual(calls, [
		["download", { url: "/kurji/kurji/babab_dabab?raw=true", name: "x.bin" }],
	])
	assert.equal(stopped, true, "the tap never navigates")
	// A page the bundle owns is not the core's, so it is left to the webview
	calls.length = 0
	stopped = false
	catch_click({
		...anchor("http://tauri.localhost/web/talebox/run.html", "run.html"),
		preventDefault: () => {
			stopped = true
		},
	})
	await tick()
	assert.deepEqual(calls, [])
	assert.equal(stopped, false)
})

test("a download off our origin, or one the bundle owns, is left alone", async () => {
	// A public URL is the system browser's business (Kotlin never asks for
	// one), and a bundle asset is nobody's to save. Neither becomes a
	// fabricated fetch: the door answers no, so the caller knows.
	calls.length = 0
	assert.equal(bridge.download("https://example.com/kurji/x", "x"), false)
	assert.equal(bridge.download("/web/talebox/run.html", ""), false)
	await tick()
	assert.deepEqual(calls, [])
})
