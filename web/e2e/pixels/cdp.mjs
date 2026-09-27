/**
 * The browser end of the pixel harness: one headless chromium, spoken to over
 * its own DevTools protocol. No dependencies — Node 22 has `fetch` and a
 * global `WebSocket`, and chromium is a system package (`/usr/bin/chromium`).
 *
 * This file is plumbing only: launch, one page, viewport, real clicks,
 * screenshots as buffers. The flow and the numbers live in `shoot.mjs`.
 *
 * Why CDP and not a driver library: the harness has to run on a machine that
 * has Rust, nushell, nginx and chromium already, and nothing else. A
 * dependency-free client is ~200 lines and cannot drift with a lockfile.
 *
 * What this deliberately does not do: touch the machine's normal browser
 * profile or port. Chromium is spawned with `--remote-debugging-port=0` and a
 * scratch profile, and the DevTools URL is read off its stderr — so two
 * harness runs (or two agents) never fight over a port.
 */
import { spawn } from "node:child_process"
import { mkdirSync } from "node:fs"
import { dirname } from "node:path"

export const CHROME = process.env.PIXELS_CHROME || "/usr/bin/chromium"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

/** The PNG's own IHDR, so a shot can be checked against the size asked for. */
export function png_size(buf) {
	if (buf.length < 24 || buf.toString("latin1", 1, 4) !== "PNG")
		throw new Error("screenshot is not a PNG")
	return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) }
}

/** Spawn chromium and wait until it prints where its DevTools socket is.
 *
 * `hover: true` says a pointer is attached — the desk browser's own truth.
 * Headless chromium otherwise reports `hover: none`/`pointer: fine` (no
 * mouse, no touch): an app that reveals a control on hover then draws its
 * *touch* branch in a 1600px window, which is nobody's desk. Kurji's walks
 * were shot that way and stay that way; the chat's are not (shoot.mjs asks
 * for the flag on the tavla flows), because the hover-revealed message meta
 * line is exactly what those pictures are asked to judge. `availableHoverTypes`
 * is the media-list answer; `primaryHoverType` what `hover` matches. */
export async function launch({ profile, timeout = 20000, hover = false }) {
	mkdirSync(dirname(profile), { recursive: true })
	const extra = hover
		? [
				"--blink-settings=primaryHoverType=2,availableHoverTypes=2," +
					"primaryPointerType=4,availablePointerTypes=4",
			]
		: []
	const proc = spawn(
		CHROME,
		[
			"--headless=new",
			"--disable-gpu",
			"--no-sandbox",
			"--disable-dev-shm-usage",
			"--no-first-run",
			"--no-default-browser-check",
			"--force-color-profile=srgb",
			"--remote-debugging-port=0",
			`--user-data-dir=${profile}`,
			"--window-size=1600,1000",
			...extra,
			"about:blank",
		],
		{ stdio: ["ignore", "pipe", "pipe"] }
	)
	let on_stderr = ""
	let exited = null
	proc.on("exit", (code, signal) => (exited = { code, signal }))
	proc.stderr.on("data", (b) => (on_stderr += b.toString()))
	const url = await new Promise((resolve, reject) => {
		const until = Date.now() + timeout
		const poll = setInterval(() => {
			const m = /DevTools listening on (ws:\/\/\S+)/.exec(on_stderr)
			if (m) {
				clearInterval(poll)
				resolve(m[1])
			} else if (exited) {
				clearInterval(poll)
				reject(new Error(`chromium exited before opening DevTools: ${on_stderr.trim()}`))
			} else if (Date.now() > until) {
				clearInterval(poll)
				reject(new Error(`chromium printed no DevTools URL in ${timeout}ms: ${on_stderr.trim()}`))
			}
		}, 50)
	})
	const conn = await connect(url)
	return { proc, conn, stderr: () => on_stderr, close: () => kill(proc) }
}

function kill(proc) {
	return new Promise((resolve) => {
		if (proc.exitCode !== null || proc.signalCode) return resolve()
		proc.on("exit", resolve)
		proc.kill("SIGTERM")
		setTimeout(() => proc.kill("SIGKILL"), 2000).unref()
	})
}

function connect(url) {
	return new Promise((resolve, reject) => {
		const ws = new WebSocket(url)
		ws.addEventListener("error", () => reject(new Error(`could not open ${url}`)))
		ws.addEventListener("open", () => resolve(new Conn(ws)))
	})
}

/** One JSON-RPC endpoint. Flat sessions: every message may carry a sessionId. */
class Conn {
	constructor(ws) {
		this.ws = ws
		this.next = 0
		this.pending = new Map()
		this.waiters = []
		this.ons = new Map()
		ws.addEventListener("message", (ev) => {
			const m = JSON.parse(ev.data)
			if (m.id !== undefined && this.pending.has(m.id)) {
				const p = this.pending.get(m.id)
				this.pending.delete(m.id)
				if (m.error) p.reject(new Error(`${m.error.message} (${m.error.code})`))
				else p.resolve(m.result)
				return
			}
			if (!m.method) return
			// The running listeners first: a lane keeping a record of what the
			// browser did (which bytes a picture really landed from) must not eat
			// a one-shot wait's event or be eaten by it.
			for (const fn of this.ons.get(m.method) ?? []) fn(m.params, m.sessionId)
			this.waiters = this.waiters.filter((w) => {
				if (w.method !== m.method || (w.sessionId ?? null) !== (m.sessionId ?? null))
					return true
				clearTimeout(w.timer)
				w.resolve(m.params)
				return false
			})
		})
		ws.addEventListener("close", () => {
			for (const p of this.pending.values()) p.reject(new Error("DevTools socket closed"))
			this.pending.clear()
		})
	}
	send(method, params = {}, sessionId) {
		const id = ++this.next
		const body = { id, method, params }
		if (sessionId) body.sessionId = sessionId
		this.ws.send(JSON.stringify(body))
		return new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }))
	}
	/**
	 * Every event of a method, for as long as the socket lives — the difference
	 * between `once` (one checkpoint's gate) and a lane that keeps a running
	 * record (the media flow reads back which response a picture landed from).
	 */
	on(method, fn) {
		const fns = this.ons.get(method) ?? []
		fns.push(fn)
		this.ons.set(method, fns)
	}
	once(method, sessionId, timeout = 15000) {
		return new Promise((resolve, reject) => {
			const timer = setTimeout(
				() => reject(new Error(`timed out waiting for ${method}`)),
				timeout
			)
			this.waiters.push({ method, sessionId, resolve, timer })
		})
	}
	close() {
		this.ws.close()
	}
}

/** A page: one attached target, with the handful of verbs a flow needs. */
export class Page {
	constructor(conn, sessionId) {
		this.conn = conn
		this.sessionId = sessionId
		this.size = null
	}
	cmd(method, params) {
		return this.conn.send(method, params, this.sessionId)
	}
	async eval(expression) {
		const r = await this.cmd("Runtime.evaluate", {
			expression,
			returnByValue: true,
			awaitPromise: true,
		})
		if (r.exceptionDetails)
			throw new Error(
				`page threw: ${r.exceptionDetails.exception?.description ?? r.exceptionDetails.text}`
			)
		return r.result.value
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
		throw new Error(`waited ${timeout}ms for ${what} (last: ${JSON.stringify(last)})`)
	}
	/** `touch: true` is the phone as a phone: Blink then reports
	 *  `hover: none`/`pointer: coarse`, which is what the island's own
	 *  `@media (hover: none)` branches read (the message meta line, the
	 *  header's ⋯, the image export button). A 390px window with a desk
	 *  mouse is a different screen from a 390px window with a thumb. */
	async set_viewport({ width, height, touch = false }) {
		await this.cmd("Emulation.setDeviceMetricsOverride", {
			width,
			height,
			deviceScaleFactor: 1,
			mobile: false,
			screenWidth: width,
			screenHeight: height,
		})
		// Touch *on* is a phone; touch *off* must not claw back a desk browser's
		// hover (headless already claims `hover: none` without this call), so it
		// is only ever enabled, never disabled: one page, one device per size.
		if (touch)
			await this.cmd("Emulation.setTouchEmulationEnabled", {
				enabled: true,
				maxTouchPoints: 5,
			})
		this.size = { width, height, touch: !!touch }
	}
	/** A real pointer move onto the element's centre: the hover that reveals a
	 *  drawer row's own controls (`.conv-acts`) is CSS `:hover`, so a
	 *  screenshot of it needs the hand actually there. A message's own line
	 *  needs no such move — it is drawn in every state (`MsgLine.svelte`). */
	async hover(selector) {
		const at = await this.at(selector)
		if (!at) throw new Error(`no element for ${selector}`)
		await this.cmd("Input.dispatchMouseEvent", {
			type: "mouseMoved",
			x: at.x + at.w / 2,
			y: at.y + at.h / 2,
		})
	}
	/** Put real files into a hidden `<input type=file>` — the only shape a
	 *  headless browser has for "a person picked a file" (`on:change`). */
	async set_files(selector, paths) {
		const { root } = await this.cmd("DOM.getDocument", { depth: -1 })
		const { nodeId } = await this.cmd("DOM.querySelector", {
			nodeId: root.nodeId,
			selector,
		})
		if (!nodeId) throw new Error(`no file input for ${selector}`)
		await this.cmd("DOM.setFileInputFiles", { nodeId, files: paths })
	}
	/** Where the element's own centre is, in viewport pixels. */
	async at(selector) {
		return this.eval(`(() => {
			const el = document.querySelector(${JSON.stringify(selector)})
			if (!el) return null
			el.scrollIntoView({ block: "center", inline: "center" })
			const r = el.getBoundingClientRect()
			return { x: r.x, y: r.y, w: r.width, h: r.height }
		})()`)
	}
	async goto(url) {
		const loaded = this.conn.once("Page.loadEventFired", this.sessionId, 30000)
		await this.cmd("Page.navigate", { url })
		await loaded
	}
	/** A real click at the element's own centre: it hit-tests, so a control
	 * under an overlay is clicked as a person would click it — and does
	 * nothing, visibly, which is the honest answer for that bug class. */
	async click(selector) {
		return this.click_expr(`document.querySelector(${JSON.stringify(selector)})`)
	}
	/** The same click, on the element an expression names — for the subject a
	 *  CSS selector cannot spell ("the one picture the message is", "the
	 *  album's top tile"). The expression runs in the page; the click is still
	 *  a real one at the element's own centre. */
	async click_expr(expression) {
		const at = await this.eval(`(() => {
			const el = ${expression}
			if (!el) return null
			el.scrollIntoView({ block: "center", inline: "center" })
			const r = el.getBoundingClientRect()
			return { x: r.x, y: r.y, w: r.width, h: r.height }
		})()`)
		if (!at) throw new Error(`no element for ${expression}`)
		if (at.w < 1 || at.h < 1) throw new Error(`${expression} has no box to click`)
		for (const type of ["mousePressed", "mouseReleased"]) {
			await this.cmd("Input.dispatchMouseEvent", {
				type,
				x: at.x + at.w / 2,
				y: at.y + at.h / 2,
				button: "left",
				clickCount: 1,
			})
		}
	}
	/** A real click at a viewport point — for a subject whose *point* is the
	 *  question (a backdrop, the letterbox beside a picture): there is no
	 *  element whose centre means it. Same pressed/released pair as `click`. */
	async click_at(x, y) {
		for (const type of ["mousePressed", "mouseReleased"]) {
			await this.cmd("Input.dispatchMouseEvent", {
				type,
				x,
				y,
				button: "left",
				clickCount: 1,
			})
		}
	}
	/** A real key press: the window's own handlers (`Details.svelte`'s
	 *  ←/→/Escape) read real events, never a synthetic `KeyboardEvent`. */
	async key(key, { code, keyCode } = {}) {
		const common = {
			key,
			code: code ?? key,
			windowsVirtualKeyCode: keyCode,
			nativeVirtualKeyCode: keyCode,
		}
		await this.cmd("Input.dispatchKeyEvent", { type: "rawKeyDown", ...common })
		await this.cmd("Input.dispatchKeyEvent", { type: "keyUp", ...common })
	}
	/** Fonts landed, two frames painted, transitions given one beat. */
	async settle(ms = 250) {
		await this.eval(
			`(async () => {
				await document.fonts.ready
				await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
			})()`
		)
		await sleep(ms)
	}
	async screenshot(clip) {
		const r = await this.cmd("Page.captureScreenshot", {
			format: "png",
			fromSurface: true,
			captureBeyondViewport: false,
			// A clip (CSS pixels of the viewport) is how a probe can watch one
			// box — the media flow's motion pair — without the page's own tick
			// (a stamp's "13 s ago") changing the frame under it.
			...(clip ? { clip: { ...clip, scale: 1 } } : {}),
		})
		return Buffer.from(r.data, "base64")
	}
}

/** A header's value, whatever case the server spelled it in. */
const header_of = (headers, name) => {
	for (const [k, v] of Object.entries(headers ?? {})) if (k.toLowerCase() === name) return v
	return null
}

/** One page on a fresh browser, with the domains a flow needs enabled. */
export async function open_page(browser) {
	const { targetId } = await browser.conn.send("Target.createTarget", { url: "about:blank" })
	const { sessionId } = await browser.conn.send("Target.attachToTarget", {
		targetId,
		flatten: true,
	})
	const page = new Page(browser.conn, sessionId)
	await page.cmd("Page.enable")
	await page.cmd("Runtime.enable")
	await page.cmd("Network.enable")
	// **The page's own exceptions, kept where a failure can read them.** A mount
	// that threw explains a control that never appeared far better than "last:
	// false"; nothing else is listening to the console, so they are collected on
	// the page itself (`tavla.mjs`'s `wait_for` reads `window.__errors` on a
	// timeout, and a quiet page leaves the array empty).
	await page.cmd("Page.addScriptToEvaluateOnNewDocument", {
		source: `
			window.__errors = [];
			addEventListener("error", (e) => window.__errors.push(String((e && (e.message || e.error)) || e)));
			addEventListener("unhandledrejection", (e) => window.__errors.push("rejection: " + String(e && e.reason)));
		`,
	})
	// The harness measures static layout; the repo's own motion (the shell's
	// cover, the room's view transitions) is a screenshot hazard and changes
	// no box. Reduced motion turns it off — the same switch the app's own code
	// reads (`Room.svelte` skips `startViewTransition`, cover.js skips the slab).
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "reduce" }],
	})
	// **What the browser really fetched.** The lane's one claim no DOM can
	// carry: an `<img>`'s `currentSrc` says which URL asked, and this says what
	// came back — the content-type of the bytes on screen (a gif's own
	// `image/gif` from `?raw=true`, never a derived still's `image/webp`).
	page.responses = []
	browser.conn.on("Network.responseReceived", (p, sessionId) => {
		if (sessionId !== page.sessionId) return
		page.responses.push({
			url: p.response.url,
			type: p.type,
			status: p.response.status,
			mimeType: p.response.mimeType,
			fromDiskCache: !!p.response.fromDiskCache,
			contentType: header_of(p.response.headers, "content-type"),
		})
	})
	return page
}
