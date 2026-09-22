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

/** Spawn chromium and wait until it prints where its DevTools socket is. */
export async function launch({ profile, timeout = 20000 }) {
	mkdirSync(dirname(profile), { recursive: true })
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
	async set_viewport({ width, height }) {
		await this.cmd("Emulation.setDeviceMetricsOverride", {
			width,
			height,
			deviceScaleFactor: 1,
			mobile: false,
			screenWidth: width,
			screenHeight: height,
		})
		this.size = { width, height }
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
		const at = await this.eval(`(() => {
			const el = document.querySelector(${JSON.stringify(selector)})
			if (!el) return null
			el.scrollIntoView({ block: "center", inline: "center" })
			const r = el.getBoundingClientRect()
			return { x: r.x + r.width / 2, y: r.y + r.height / 2, w: r.width, h: r.height }
		})()`)
		if (!at) throw new Error(`no element for ${selector}`)
		if (at.w < 1 || at.h < 1) throw new Error(`${selector} has no box to click`)
		for (const type of ["mousePressed", "mouseReleased"]) {
			await this.cmd("Input.dispatchMouseEvent", {
				type,
				x: at.x,
				y: at.y,
				button: "left",
				clickCount: 1,
			})
		}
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
	async screenshot() {
		const r = await this.cmd("Page.captureScreenshot", {
			format: "png",
			fromSurface: true,
			captureBeyondViewport: false,
		})
		return Buffer.from(r.data, "base64")
	}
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
	// The harness measures static layout; the repo's own motion (the shell's
	// cover, the room's view transitions) is a screenshot hazard and changes
	// no box. Reduced motion turns it off — the same switch the app's own code
	// reads (`Room.svelte` skips `startViewTransition`, cover.js skips the slab).
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [{ name: "prefers-reduced-motion", value: "reduce" }],
	})
	return page
}
