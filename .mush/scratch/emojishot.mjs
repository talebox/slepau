/**
 * A one-off pixel fixture for the emoji picker: the built component is served
 * out of `web/tmpfix/out` by intercepting every request (CDP `Fetch`), so no
 * port and no server are taken. Shots at a phone and a desk.
 *
 *   node .mush/scratch/emojishot.mjs before|after
 *
 * The fixture itself is ephemeral (never committed). To rebuild it:
 *
 *   mkdir -p web/tmpfix && cd web/tmpfix
 *   ln -sfn ../common common && ln -sfn ../deps deps   # parcel clamps aliases
 *   # index.html: <div id=app> + <script type=module src=index.js>
 *   # index.js:   import "@styles/water.css"; new Emojis({...})
 *   # package.json: name/private + the @comps/@stores/... aliases of web/package.json
 *   npx parcel build index.html --dist-dir out --public-url ./ --no-source-maps
 *
 * (Building an entry from `web/` no-ops: that package.json declares `targets`,
 * so only `--target <name>` builds, and an entry from a nested root is what
 * gets the ad-hoc `--dist-dir`.)
 */
import { readFileSync, mkdirSync, existsSync } from "node:fs"
import { extname, join, resolve } from "node:path"
import { launch, open_page, png_size } from "../../web/e2e/pixels/cdp.mjs"

const ROOT = resolve(import.meta.dirname, "../..")
const OUT = join(ROOT, "web/tmpfix/out")
const SHOTS = join(ROOT, ".tmp/shots")
const label = process.argv[2] ?? "shot"

const MIME = {
	".html": "text/html",
	".js": "text/javascript",
	".css": "text/css",
	".json": "application/json",
	".db": "application/octet-stream",
	".woff2": "font/woff2",
	".svg": "image/svg+xml",
	".png": "image/png",
}

const serve = (conn, page) => {
	conn.on("Fetch.requestPaused", async (p, sessionId) => {
		if (sessionId !== page.sessionId) return
		const url = new URL(p.request.url)
		const path = join(OUT, decodeURIComponent(url.pathname).replace(/^\/+/, ""))
		if (!existsSync(path)) {
			await page.cmd("Fetch.fulfillRequest", {
				requestId: p.requestId,
				responseCode: 404,
				body: Buffer.from("").toString("base64"),
			})
			return
		}
		await page.cmd("Fetch.fulfillRequest", {
			requestId: p.requestId,
			responseCode: 200,
			responseHeaders: [
				{ name: "content-type", value: MIME[extname(path)] ?? "application/octet-stream" },
			],
			body: readFileSync(path).toString("base64"),
		})
	})
}

const type = (page, value) =>
	page.eval(`(() => {
		const el = document.querySelector("input")
		el.value = ${JSON.stringify(value)}
		el.dispatchEvent(new Event("input", { bubbles: true }))
	})()`)

mkdirSync(SHOTS, { recursive: true })
const browser = await launch({ profile: join(ROOT, ".tmp/chrome-emojis") })
try {
	for (const pose of [
		{ name: "phone", width: 412, height: 915, touch: true },
		{ name: "desk", width: 1280, height: 900, touch: false },
	]) {
		// One page per pose: touch emulation is never turned back off, so a
		// phone's page would still be coarse at a desk's size.
		const page = await open_page(browser)
		await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*" }] })
		serve(browser.conn, page)
		await page.set_viewport({ width: pose.width, height: pose.height, touch: pose.touch })
		await page.goto("http://fixture.local/index.html")
		await page.eval("localStorage.clear()")
		await page.goto("http://fixture.local/index.html")
		await page.settle(500)
		await type(page, "")
		await page.settle(400)
		console.log(
			"empty:",
			JSON.stringify(
				await page.eval(
					`({ cells: document.querySelectorAll(".cell").length, tabs: document.querySelectorAll(".tabs button").length, errs: window.__errors, input_type: document.querySelector("input")?.type, hid: (() => { const i = document.querySelector("input"); return { at: document.elementFromPoint(i.getBoundingClientRect().right - 20, i.getBoundingClientRect().top + i.getBoundingClientRect().height / 2)?.outerHTML?.slice(0, 80), appearance: getComputedStyle(i).webkitAppearance, cancel: getComputedStyle(i, "::-webkit-search-cancel-button").webkitAppearance } })() })`
				)
			)
		)
		const empty = await page.screenshot()
		const p = join(SHOTS, `${label}-${pose.name}-empty.png`)
		mkdirSync(SHOTS, { recursive: true })
		const { writeFileSync } = await import("node:fs")
		writeFileSync(p, empty)
		console.log(p, JSON.stringify(png_size(empty)))
		if (pose.name === "desk") {
			const at = await page.at(".bar")
			writeFileSync(
				join(SHOTS, `${label}-field.png`),
				await page.screenshot({ x: at.x, y: at.y, width: at.w, height: at.h })
			)
		}

		await type(page, "oct")
		await page.settle(700)
		const searched = await page.screenshot()
		const q = join(SHOTS, `${label}-${pose.name}-search.png`)
		writeFileSync(q, searched)
		console.log(q, JSON.stringify(png_size(searched)))
		if (pose.name === "desk") {
			const at = await page.at(".bar")
			writeFileSync(
				join(SHOTS, `${label}-field-filled.png`),
				await page.screenshot({ x: at.x, y: at.y, width: at.w, height: at.h })
			)
			console.log(
				"focus:",
				await page.eval(`(() => {
					const i = document.querySelector("input")
					const active = document.activeElement === i
					i.removeAttribute("autocomplete"); i.removeAttribute("spellcheck"); i.removeAttribute("autocapitalize")
					return { active, attrs: i.outerHTML }
				})()`)
			)
			const at2 = await page.at(".bar")
			writeFileSync(
				join(SHOTS, `${label}-field-bare.png`),
				await page.screenshot({ x: at2.x, y: at2.y, width: at2.w, height: at2.h })
			)
		}

		// A pick makes the emoji the device's latest — the row that proves it.
		await type(page, "")
		await page.settle(300)
		await page.click(".cell")
		await page.settle(400)
		console.log(
			"after a pick:",
			JSON.stringify(
				await page.eval(
					`({ first: document.querySelector(".tabs button")?.textContent, recent: localStorage.getItem("emoji:recent") })`
				)
			)
		)
		const recent = await page.screenshot()
		const r = join(SHOTS, `${label}-${pose.name}-recent.png`)
		writeFileSync(r, recent)
		console.log(r, JSON.stringify(png_size(recent)))

		const errors = await page.eval("window.__errors ?? []")
		if (errors.length) console.log("page errors:", errors)
	}
} finally {
	await browser.close()
}
