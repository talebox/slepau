/**
 * Firefox, headless, driven over its own **WebDriver BiDi** socket — the
 * browser end of the microphone walk (`mic.mjs`). No dependencies, like
 * `../pixels/cdp.mjs`: Node 22 has `fetch` and a global `WebSocket`, and
 * Firefox is a system package (`/usr/bin/firefox`).
 *
 * **Firefox 157 has no CDP door.** `--remote-debugging-port` prints
 * `WebDriver BiDi listening on ws://127.0.0.1:<port>`, and `curl
 * http://127.0.0.1:<port>/json/version` answers **404** — the CDP shim
 * `cdp.mjs` is a client of is gone from this build (`remote.active-protocols`
 * = 3, i.e. both, still answers BiDi only; measured 2026-10-17). So this is a
 * BiDi client, and the one thing it borrows from `cdp.mjs` is its shape: a
 * spawn, an id-keyed JSON-RPC over one socket, and a small `Page`.
 *
 * The BiDi details that are easy to get wrong, all measured rather than
 * assumed: the websocket endpoint is the printed url **plus `/session`** (the
 * bare url answers `httpd.js`'s happy page), `session.new` opens the one
 * session, `browsingContext.getTree` finds the context, and
 * `script.evaluate {target:{context}, awaitPromise, returnByValue}` answers
 * `result.result.value`.
 *
 * **The profile is where a browser becomes a microphone.** `prefs` writes the
 * `user.js` that makes `getUserMedia` answer with a synthetic device and
 * without a prompt, and lets an `AudioContext` start with no gesture — the
 * three things a headless box has none of. A fresh profile directory per run
 * is not tidiness: Firefox refuses to start a second instance on a profile a
 * killed run left locked ("Firefox is already running").
 */
import { spawn } from "node:child_process"
import { mkdirSync, rmSync, writeFileSync } from "node:fs"
import { join } from "node:path"

export const FIREFOX = process.env.MIC_FIREFOX || "/usr/bin/firefox"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/**
 * The prefs a headless microphone needs, and nothing else. Each one is named
 * with what it buys, because a walk that starts failing is usually one of
 * these and not the page.
 */
export const PREFS = [
	// the device: a synthetic capture track, and no permission prompt to
	// answer (there is nobody to answer it)
	["media.navigator.streams.fake", true],
	["media.navigator.permission.disabled", true],
	// an AudioContext may start without a trusted gesture: `default` 0 is
	// `allow`, and `blocking_policy` 0 is "never block" — the page calls
	// `ctx.resume()` on a click here anyway, but a headless walk must not
	// depend on the click having been trusted
	["media.autoplay.default", 0],
	["media.autoplay.blocking_policy", 0],
	["media.autoplay.block-event.enabled", false],
	// a scratch profile owes the machine nothing
	["browser.shell.checkDefaultBrowser", false],
	["browser.aboutwelcome.enabled", false],
	["datareporting.policy.dataSubmissionEnabled", false],
	["toolkit.telemetry.enabled", false],
	["toolkit.telemetry.reportingpolicy.firstRun", false],
	["browser.startup.homepage_override.mstone", "ignore"],
	["browser.sessionstore.resume_from_crash", false],
]

/** Write the scratch profile `launch` starts on: `user.js` and nothing else. */
export function write_profile(dir, prefs = PREFS) {
	rmSync(dir, { recursive: true, force: true })
	mkdirSync(dir, { recursive: true })
	writeFileSync(
		join(dir, "user.js"),
		prefs.map(([k, v]) => `user_pref(${JSON.stringify(k)}, ${JSON.stringify(v)});`).join("\n") + "\n"
	)
	return dir
}

/** One JSON-RPC endpoint, the way `cdp.mjs`'s `Conn` is one: `id`, `method`,
 *  `params` out, `{id, result}` or `{id, error, message}` back. */
class Conn {
	constructor(ws) {
		this.ws = ws
		this.next = 0
		this.pending = new Map()
		ws.addEventListener("message", (ev) => {
			const m = JSON.parse(ev.data)
			if (m.id === undefined || !this.pending.has(m.id)) return
			const p = this.pending.get(m.id)
			this.pending.delete(m.id)
			if (m.type === "error")
				p.reject(new Error(`${m.error}${m.message ? ` — ${m.message}` : ""}`))
			else p.resolve(m.result)
		})
		ws.addEventListener("close", () => {
			for (const p of this.pending.values()) p.reject(new Error("the BiDi socket closed"))
			this.pending.clear()
		})
	}
	send(method, params = {}) {
		const id = ++this.next
		this.ws.send(JSON.stringify({ id, method, params }))
		return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }))
	}
	close() {
		try {
			this.ws.close()
		} catch {}
	}
}

/** A BiDi [remote value](https://w3c.github.io/webdriver-bidi/#data-types-remote)
 *  as plain JS. This is the one place BiDi's value model leaks: with
 *  `returnByValue` an object arrives as a **list of `[key, value]` pairs**
 *  (measured — `{a: 1}` comes back as `{type:"object", value:[["a",{type:"number",
 *  value:1}]]}`), an array as `{type:"array", value:[…]}`, and a primitive as
 *  itself plus a type tag. A walk reads records (rects, labels, card facts), so
 *  it gets them back as records. */
function local_of(v) {
	if (!v || typeof v !== "object") return v
	switch (v.type) {
		case "undefined":
			return undefined
		case "null":
			return null
		case "string":
		case "number":
		case "boolean":
		case "bigint":
		case "date":
			return v.value
		case "array":
		case "set":
			return (v.value ?? []).map(local_of)
		case "object":
		case "map":
			return Object.fromEntries((v.value ?? []).map(([k, val]) => [k, local_of(val)]))
		default:
			// a node, a window, a function, a symbol: nothing a JSON-shaped walk
			// has to say about it
			return undefined
	}
}

/** A page: the one browsing context this session opened, with the handful of
 *  verbs the walk needs. */
export class Page {
	constructor(conn, context) {
		this.conn = conn
		this.context = context
	}
	async goto(url, timeout = 30000) {
		await this.conn.send("browsingContext.navigate", {
			context: this.context,
			url,
			wait: "complete",
		})
		// `wait: complete` answers when the *document* is done; the bundle's
		// own `onMount` (the roster, the socket) runs after that.
		await sleep(150)
		void timeout
	}
	async eval(expression) {
		const r = await this.conn.send("script.evaluate", {
			expression,
			target: { context: this.context },
			awaitPromise: true,
			returnByValue: true,
		})
		if (r.type === "exception")
			throw new Error(`page threw: ${r.exceptionDetails?.text ?? "an exception"}`)
		return local_of(r.result)
	}
	/** Poll a page expression until it is truthy. `what` is what a failure names. */
	async waitFor(expression, what = expression, timeout = 20000) {
		const until = Date.now() + timeout
		let last
		while (Date.now() < until) {
			last = await this.eval(expression)
			if (last) return last
			await sleep(100)
		}
		throw new Error(`waited ${timeout} ms for ${what} (last: ${JSON.stringify(last)})`)
	}
	/** Where the element's own centre is, in viewport pixels. */
	at(selector) {
		return this.eval(`(() => {
			const el = document.querySelector(${JSON.stringify(selector)})
			if (!el) return null
			const r = el.getBoundingClientRect()
			return { x: r.x + r.width / 2, y: r.y + r.height / 2, w: r.width, h: r.height }
		})()`)
	}
	/** A real pointer, held down: BiDi's `input.performActions` is the browser's
	 *  own input, so `pointerdown` is trusted and the button's `pointerdown`
	 *  handler runs the way a finger makes it run. The button stays down until
	 *  `release` — which is the whole point of "hold to talk". */
	async press(selector, { button = 0 } = {}) {
		const at = await this.at(selector)
		if (!at) throw new Error(`no element for ${selector}`)
		await this.conn.send("input.performActions", {
			context: this.context,
			actions: [
				{
					type: "pointer",
					id: "mouse",
					parameters: { pointerType: "mouse" },
					actions: [
						{ type: "pointerMove", x: Math.round(at.x), y: Math.round(at.y), origin: "viewport" },
						{ type: "pointerDown", button, buttons: 1 },
					],
				},
			],
		})
	}
	async release() {
		await this.conn.send("input.releaseActions", { context: this.context })
	}
}

/**
 * Start one headless Firefox on a scratch profile, open its BiDi session and
 * hand back the page plus a `close`.
 *
 * A fresh profile directory is written under `profile`; `--new-instance` and
 * the profile's own path keep this out of the desktop browser's way (the
 * owner's Firefox is on its own profile, and nothing here touches it).
 */
export async function launch({ profile, log = () => {}, timeout = 40000 } = {}) {
	if (!profile) throw new Error("launch needs a profile directory")
	write_profile(profile)
	const proc = spawn(
		FIREFOX,
		[
			"--headless",
			"--new-instance",
			"--profile",
			profile,
			"--remote-debugging-port",
			"0",
			"--window-size=1280,900",
			"about:blank",
		],
		{ stdio: ["ignore", "pipe", "pipe"] }
	)
	let noise = ""
	let at = null
	proc.stderr.on("data", (b) => {
		noise += b.toString()
		const m = /WebDriver BiDi listening on (ws:\/\/\S+)/.exec(noise)
		if (m && !at) at = m[1]
	})
	proc.on("exit", (code, signal) => log(`[mic] firefox exited (${code ?? signal})`))

	const close = async () => {
		try {
			proc.kill("SIGKILL")
		} catch {}
		await sleep(200)
		rmSync(profile, { recursive: true, force: true })
	}

	const until = Date.now() + timeout
	while (!at && Date.now() < until && proc.exitCode === null) await sleep(150)
	if (!at) {
		await close()
		throw new Error(`firefox never opened its BiDi door:\n${noise.trim()}`)
	}
	log(`[mic] firefox is up: ${at}`)

	const ws = new WebSocket(`${at}/session`)
	const conn = new Conn(ws)
	await new Promise((resolve, reject) => {
		ws.addEventListener("open", resolve, { once: true })
		ws.addEventListener("error", () => reject(new Error(`could not open ${at}/session`)), {
			once: true,
		})
	})
	const session = await conn.send("session.new", {
		capabilities: { alwaysMatch: { acceptInsecureCerts: true } },
	})
	log(`[mic] firefox ${session.capabilities.browserVersion}, session up`)
	const tree = await conn.send("browsingContext.getTree", {})
	const context = tree.contexts?.[0]?.context
	if (!context) {
		conn.close()
		await close()
		throw new Error("firefox opened no browsing context")
	}
	return {
		page: new Page(conn, context),
		version: session.capabilities.browserVersion,
		profile,
		async close() {
			conn.close()
			await close()
		},
	}
}
