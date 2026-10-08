#!/usr/bin/env node
/**
 * **The shoot.** One built tree per arm (`harness.mjs`), one browser per
 * (arm, pose), and the poses the panel has to answer for:
 *
 *   before   today's shape — the `.history-c` box over the column
 *   after    this branch — `Modal`'s left plate on a desk, the screen on a
 *            finger; the phone page is then *flipped* to a fine pointer with
 *            no reload, and re-measured (the reactive axis)
 *
 * The tree's `dist/` and the note's `GET /chunk/history/<id>` are served over
 * CDP's Fetch domain — **no server, no port**. `is_touch$` and the CSS query
 * are the app's own, so the phone arm is shot with real touch emulation.
 *
 *   node shoot.mjs before|after [--poses=desk,phone] [--sizes=…]
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { dirname, extname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

import { STEPS } from "./src/fixture.js"

const HERE = dirname(fileURLToPath(import.meta.url))
const WORKSPACE = resolve(HERE, "../../..")
const CDP = join(WORKSPACE, "web/e2e/pixels/cdp.mjs")
const SHOTS = join(HERE, "shots")

const args = process.argv.slice(2)
const arm = args[0] === "after" ? "after" : "before"
const opt = (name, dflt) => {
	const a = args.find((x) => x.startsWith(`--${name}=`))
	return a ? a.slice(name.length + 3) : dflt
}
const OUT = join(WORKSPACE, `.tmp/history-trees/${arm}/web/apps/chunk/__harness__/dist`)
if (!existsSync(join(OUT, "entry.html")))
	throw new Error(`no built tree for '${arm}' — run: node harness.mjs ${arm}`)

const POSES = opt("poses", "desk,phone").split(",")
const SIZES = { desk: [1280, 900], phone: [412, 915] }

const MIME = {
	".html": "text/html",
	".js": "text/javascript",
	".css": "text/css",
	".json": "application/json",
	".svg": "image/svg+xml",
	".png": "image/png",
	".woff2": "font/woff2",
	".woff": "font/woff",
	".ttf": "font/ttf",
	".map": "application/json",
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const log = (...a) => console.error(`[shoot:${arm}]`, ...a)

const { launch, open_page } = await import(CDP)

/** Serve the dist and the note's history over CDP Fetch — no server, no port. */
const serve = (conn, page) => {
	conn.on("Fetch.requestPaused", async (p, sessionId) => {
		if (sessionId !== page.sessionId) return
		const url = new URL(p.request.url)
		const path = decodeURIComponent(url.pathname)
		const answer = async (code, type, body) =>
			page.cmd("Fetch.fulfillRequest", {
				requestId: p.requestId,
				responseCode: code,
				responseHeaders: [{ name: "content-type", value: type }],
				body: Buffer.from(body).toString("base64"),
			})
		if (/^\/chunk\/history\/[^/]+$/.test(path)) return answer(200, "application/json", JSON.stringify(STEPS))
		const file = join(OUT, path.replace(/^\/+/, ""))
		if (!file.startsWith(OUT) || !existsSync(file)) return answer(404, "text/plain", "")
		return answer(200, MIME[extname(file)] ?? "application/octet-stream", readFileSync(file))
	})
}

async function pose(arm, name) {
	const [w, h] = SIZES[name]
	const touch = name === "phone"
	const browser = await launch({
		profile: join(WORKSPACE, `.tmp/history-chrome/${arm}-${name}`),
		hover: !touch,
	})
	try {
		const page = await open_page(browser)
		await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*" }] })
		serve(browser.conn, page)
		await page.set_viewport({ width: w, height: h, touch })
		await page.goto("http://fixture.local/entry.html")
		await page.settle(300)
		await page.waitFor("window.__ready === true && document.querySelectorAll('.row').length > 0", "the listing")
		await page.settle(300)
		const shot = await page.screenshot()
		mkdirSync(SHOTS, { recursive: true })
		const file = join(SHOTS, `${arm}-${name}.png`)
		writeFileSync(file, shot)
		const measured = await page.eval("window.__measure()")
		log(name, JSON.stringify(measured.panel), measured.panel_class, `coarse=${measured.coarse}`)
		const result = { ...measured }

		if (touch) {
			// the reactive flip: a mouse plugged into the tablet. No reload.
			await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: false })
			await page.settle(300)
			const flipped = await page.eval("window.__measure()")
			log(name, "flipped", JSON.stringify(flipped.panel), flipped.panel_class, `coarse=${flipped.coarse}`)
			result.flipped = flipped
		}

		// Escape puts the *panel* away (the editor holds no keydown in this
		// fixture; the dialog's own listener is the whole faithful half).
		await page.eval("window.__closed = 0")
		for (const type of ["keyDown", "keyUp"])
			await page.cmd("Input.dispatchKeyEvent", {
				type,
				key: "Escape",
				code: "Escape",
				windowsVirtualKeyCode: 27,
				nativeVirtualKeyCode: 27,
			})
		await page.settle(200)
		result.escape = await page.eval(
			`({ panel: !!document.querySelector('.modal, .history-c'), closed: window.__closed, editor: !!document.querySelector('.fake-editor') })`,
		)
		log(name, "escape", JSON.stringify(result.escape))
		const errors = await page.eval("window.__errors ?? []")
		if (errors.length) log("page errors:", errors)
		return result
	} finally {
		await browser.close()
	}
}

const run = { arm, poses: {} }
for (const name of POSES) run.poses[name] = await pose(arm, name)
const out = join(SHOTS, `run-${arm}.json`)
writeFileSync(out, JSON.stringify(run, null, 2))
log("wrote", out)
