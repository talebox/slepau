/**
 * The notice door's cold-start half: a tap that launched the app.
 *
 * `MainActivity.onCreate` spends a tap's Intent before the webview has loaded
 * a page — before `bridge.js`'s listener exists — and Tauri does not replay an
 * event to a listener that was not registered yet. So the emit falls into the
 * void and the app would land on the place the shell remembered instead
 * (`shell.js`'s `open_notes`), which is the bug this file exists for. The core
 * keeps the path beside a seq (`notify::open`) and the bridge takes it once at
 * load with `open_current`; a warm emit and that queued read carry the same
 * seq and apply exactly once between them.
 *
 * What a desk can pin is that shape and that once — a tap the page never heard
 * still lands on its page, and never twice. Whether the tap and the screen
 * agree on a real phone is `app/TO_FIX.md`'s. Run by `app check` beside the
 * other `app/src/*.test.js`.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const BRIDGE = readFileSync(new URL("./bridge.js", import.meta.url), "utf8")

/** Let the bridge's promise chains settle */
const tick = () => new Promise((resolve) => setImmediate(resolve))

/**
 * Loads `bridge.js` once, with a fake webview. The one answer under test is
 * `open_current` — what a cold start's tap left behind — and what the bridge
 * clicked, or navigated to, is what "a page landed" looks like from here.
 *
 * `body: false` is the init script's own moment, before the document has
 * anywhere to click; every other test boots with a body.
 */
function boot({ current = null, refuse = false, body = true } = {}) {
	const clicked = []
	const landed = []
	const heard = {}
	const stored = new Map()

	globalThis.addEventListener = () => {}
	globalThis.location = {
		origin: "http://tauri.localhost",
		pathname: "/",
		get href() {
			return "http://tauri.localhost/"
		},
		set href(url) {
			landed.push(String(url))
		},
	}
	globalThis.localStorage = {
		getItem: (k) => stored.get(k) ?? null,
		setItem: (k, v) => stored.set(k, String(v)),
		removeItem: (k) => stored.delete(k),
	}
	globalThis.history = { pushState() {}, replaceState() {} }
	globalThis.document = {
		body: body ? { appendChild() {} } : null,
		createElement: () => ({
			href: "",
			// A real anchor always has one; `bridge.js` marks the outside
			// landing on it (`bridge.test.js` pins the mark).
			dataset: {},
			click() {
				clicked.push(this.href)
			},
			remove() {},
		}),
		addEventListener() {},
	}
	globalThis.__TAURI__ = {
		core: {
			invoke: (cmd) =>
				cmd !== "open_current"
					? Promise.resolve(undefined)
					: refuse
						? Promise.reject("The shell isn't ready yet")
						: Promise.resolve(current),
		},
		event: {
			listen: (event, cb) => {
				heard[event] = cb
				return Promise.resolve(() => {})
			},
		},
	}

	// An init script, not a module: a fresh page is a fresh load
	delete globalThis.__talebox__
	new Function(BRIDGE)()

	return {
		clicked,
		landed,
		stored,
		/** The event `core::emit(notify::EV_OPEN, …)` delivers */
		fire: (payload) => heard["talebox://open"]?.({ payload }),
	}
}

const NOTE = "/app/chunk/edit/babab_dabab"

test("a cold start's tap lands on its page, once", async () => {
	const app = boot({ current: { seq: 7, path: NOTE } })
	await tick()

	// The page the tap named, through the shell's own delegator
	assert.deepEqual(app.clicked, [NOTE])
	// **And the place the shell remembers is that place.** `shell.js` hands
	// over to `talebox:last_path` when it finishes booting, a moment after
	// this — without the write below it would hand over to the old place and
	// overwrite the tap, which is the cold start's own failure.
	assert.equal(app.stored.get("talebox:last_path"), NOTE)

	// The emit that fired while this page was loading is the same tap, and it
	// carries the stored seq: one tap, one page, whichever door arrives first
	app.fire({ seq: 7, path: NOTE })
	await tick()
	assert.equal(app.clicked.length, 1, "one tap, one page")

	// A newer tap is a new tap
	app.fire({ seq: 8, path: "/app/tavla?c=babab_dabab" })
	assert.deepEqual(app.clicked, [NOTE, "/app/tavla?c=babab_dabab"])
})

test("the emit first, the queued read second, is still one page", async () => {
	const app = boot({ current: { seq: 3, path: NOTE } })
	// The warm emit lands before the `open_current` answer can: the queued
	// read is then the *older* stamp and must not open anything again
	app.fire({ seq: 4, path: "/app" })
	await tick()
	assert.deepEqual(app.clicked, ["/app"], "the live tap, and no haunting")
})

test("a cold start with nowhere to click still lands — by navigation", async () => {
	// An init script runs before the document has a body, and a cold start's
	// tap is exactly that early: there is no island to swap yet, so this is
	// an ordinary navigation. It also beats the shell's own hand-over, which
	// is where a lost tap came from.
	const app = boot({ current: { seq: 1, path: NOTE }, body: false })
	await tick()
	assert.deepEqual(app.landed, [NOTE])
	assert.deepEqual(app.clicked, [], "nothing to click in yet")
})

test("nothing stored, nothing moves", async () => {
	const app = boot()
	await tick()
	assert.deepEqual(app.clicked, [])
	assert.deepEqual(app.landed, [])
	assert.equal(app.stored.get("talebox:last_path"), undefined)
})

test("a path that is not one of ours is not a page", async () => {
	for (const path of ["//evil.example/app", "https://evil.example", "", null]) {
		const app = boot({ current: { seq: 2, path } })
		await tick()
		assert.deepEqual(app.clicked, [], `${path} is not a page`)
		assert.deepEqual(app.landed, [], `${path} is not a place to go`)
	}
})

test("a core that cannot answer the read does not shout", async () => {
	// "The shell isn't ready yet" is the bridge's own refusal, and a cold
	// start that arrives before the core can be asked is the same nothing as
	// no tap at all — never an unhandled rejection in the page's console
	const app = boot({ refuse: true })
	await tick()
	assert.deepEqual(app.clicked, [])
})
