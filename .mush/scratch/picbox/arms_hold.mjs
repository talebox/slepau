/** arms_hold — the arm matrix with real bytes held open by Fetch: each reading
 *  is the true pre-bytes state, then the same arms once the bytes land. */
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
import { resolve } from "node:path"

const HERE = new URL(".", import.meta.url).pathname
const browser = await launch({ profile: resolve(HERE, "profile") })
const page = await open_page(browser)
await page.set_viewport({ width: 1200, height: 2400 })

let held = []
browser.conn.on("Fetch.requestPaused", (p, s) => {
	if (s === page.sessionId) held.push(p.requestId)
})
await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*img/*" }] })

const I = {
	wide: { file: "portrait-wide.png", w: 1125, h: 2436 },
	tall: { file: "portrait-tall.png", w: 562, h: 1000 },
	land: { file: "landscape.png", w: 1000, h: 562 },
	pano: { file: "panorama.png", w: 3000, h: 562 },
	sq: { file: "square.png", w: 1000, h: 1000 },
}
const CASES = [
	["wide", "wide", 768], ["wide-user", "wide", 768, "user"], ["wide-390", "wide", 390],
	["tall", "tall", 768], ["tall-390", "tall", 390],
	["land", "land", 768], ["land-user", "land", 768, "user"], ["land-390", "land", 390],
	["pano", "pano", 768], ["pano-user", "pano", 768, "user"], ["sq", "sq", 768],
]
for (const [name, key, col, shape] of CASES) {
	const im = I[key]
	held = []
	await page.goto(`file://${HERE}arms.html`)
	await page.eval(`window.__arm(${JSON.stringify({ w: im.w, h: im.h, col, shape, src: `file://${HERE}img/${im.file}` })})`)
	await page.eval(`new Promise(d=>requestAnimationFrame(()=>requestAnimationFrame(d)))`)
	const pre = await page.eval(`window.__read()`)
	for (const id of held) await page.cmd("Fetch.continueRequest", { requestId: id }).catch(() => {})
	await page.eval(`new Promise(d=>setTimeout(d,200))`)
	const post = await page.eval(`window.__read()`)
	console.log(`\n== ${name} ${im.w}x${im.h} col=${col} ${shape || "assistant"}`)
	for (let i = 0; i < pre.length; i++) {
		const a = pre[i], b = post[i]
		const fit = b.nat !== "0x0" ? `${b.w}x${b.h}` : "?"
		const ok = a.w === b.w && a.h === b.h ? "OK " : "DIFF"
		console.log(`  ${a.id.padEnd(9)} pre ${String(a.w).padStart(7)}x${String(a.h).padStart(6)}  loaded ${String(b.w).padStart(7)}x${String(b.h).padStart(6)}  ${ok}`)
	}
}
browser.close()
