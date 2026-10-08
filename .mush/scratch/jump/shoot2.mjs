#!/usr/bin/env node
/**
 * Settled shots of an open: load the harness page (its own tree, built by
 * `harness.mjs`) over `file://` through the repo's own CDP client, answer every
 * `/kurji/` and `/tavla/charts/` request the way `harness.mjs` does (a PNG at
 * the record's own dims, the chart's SVG, a real silent audio file), wait for
 * the timeline to finish (`window.__done`, ~4.2 s — every byte landed), and
 * shoot.
 *
 * The `harness.mjs` shot is taken *while the bytes are in flight*; this one is
 * the other half of the proof: what the open looks like once it has settled, so
 * a box that was *reserved* can be told from a drawing that changed.
 *
 * Usage: node shoot2.mjs before|after 1280x900|412x915 known|d700|warm
 */
import { createRequire } from "node:module"
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"

import { MANIFEST } from "./src/fixture.js"

const HERE = dirname(fileURLToPath(import.meta.url))
const WORKSPACE = join(HERE, "../../..")
const WEB = join(WORKSPACE, "web")
const CDP = join(WEB, "e2e/pixels/cdp.mjs")

const [pass, view, arm] = process.argv.slice(2)
const [w, h] = view.split("x").map(Number)
process.env.PIXELS_CHROME = join(HERE, "chrome-wrapper.sh")

const { launch, open_page } = await import(CDP)
const require = createRequire(join(WEB, "package.json"))
const sharp = require("sharp")
const cache = new Map()
const png = async (w, h) => {
	const k = `${w}x${h}`
	if (!cache.has(k))
		cache.set(
			k,
			await sharp({ create: { width: w, height: h, channels: 3, background: { r: 60, g: 90, b: 130 } } })
				.png()
				.toBuffer()
		)
	return cache.get(k)
}
const svg = existsSync(join(WORKSPACE, ".tmp/dev/tavla/charts/dikof_navok.svg"))
	? readFileSync(join(WORKSPACE, ".tmp/dev/tavla/charts/dikof_navok.svg"))
	: Buffer.from(
			`<svg width="800" height="480" viewBox="0 0 800 480" xmlns="http://www.w3.org/2000/svg"><rect width="800" height="480" fill="none"/><text x="20" y="40" font-size="18" fill="currentColor">Vibe check</text></svg>`
		)
const tone = { ogg: readFileSync(join(HERE, "media/tone.ogg")), flac: readFileSync(join(HERE, "media/tone.flac")) }

const profile = join(HERE, "profiles", `shoot-${pass}-${arm}-${view}`)
rmSync(profile, { recursive: true, force: true })
const browser = await launch({ profile })
const page = await open_page(browser)

page.conn.on("Fetch.requestPaused", async (p, sid) => {
	if (sid !== page.sessionId) return
	const rid = p.requestId
	const path = (p.request.url.startsWith("file://") ? p.request.url.slice(7) : p.request.url).split(/[?#]/)[0]
	if (!/^\/kurji\//.test(path) && !/^\/tavla\/charts\//.test(path)) {
		page.cmd("Fetch.continueRequest", { requestId: rid }).catch(() => {})
		return
	}
	const m = /^\/kurji\/([^/?#]+)/.exec(path)
	const man = m ? MANIFEST[decodeURIComponent(m[1])] : null
	const is_svg = path.startsWith("/tavla/charts/")
	let body
	let type
	if (is_svg) {
		body = svg.toString("base64")
		type = "image/svg+xml"
	} else if (man?.kind === "audio") {
		body = tone[man.audio].toString("base64")
		type = man.audio === "ogg" ? "audio/ogg" : "audio/flac"
	} else {
		body = (await png(man?.w ?? 480, man?.h ?? 320)).toString("base64")
		type = man?.kind === "video" ? "video/mp4" : man?.kind === "txt" ? "text/plain" : "image/png"
	}
	page.cmd("Fetch.fulfillRequest", {
		requestId: rid,
		responseCode: 200,
		responseHeaders: [
			{ name: "content-type", value: type },
			{ name: p.request.method === "HEAD" ? "content-length" : "x", value: String(man?.size ?? 12345) },
			{ name: "access-control-allow-origin", value: "*" },
		],
		body: p.request.method === "HEAD" ? "" : body,
	}).catch(() => {})
})

await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*", requestStage: "Request" }] })
await page.set_viewport({ width: w, height: h })

const q = [arm === "warm" || arm === "known" ? "warm=1" : "", arm === "known" ? "known=1" : ""]
	.filter(Boolean)
	.join("&")
const file = join(WORKSPACE, `.tmp/jump-trees/${pass}/web/apps/tavla/__harness__/dist/entry.html`)
await page.goto(`file://${file}?arm=${arm}${q ? "&" + q : ""}`)
await page.waitFor("window.__frames && window.__frames.length > 0", "mount", 15000)
// A shot while the bytes are still in flight…
await new Promise((r) => setTimeout(r, 200))
mkdirSync(join(HERE, "shots"), { recursive: true })
writeFileSync(join(HERE, "shots", `settled-${pass}-${arm}-${view}.inflight.png`), await page.screenshot())
// …and the settled one.
await page.waitFor("window.__done === true", "settled", 15000)
const out = join(HERE, "shots", `settled-${pass}-${arm}-${view}.png`)
writeFileSync(out, await page.screenshot())
browser.close()
console.log(out)
