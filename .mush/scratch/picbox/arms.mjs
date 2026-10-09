/** arms — the pre-bytes box of four reservation arms, measured in Chromium.
 *  No bytes ever (no src), so this is the pure reservation: what the tile
 *  paints before the picture arrives. Then the same arms with the bytes. */
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
import { resolve } from "node:path"

const HERE = new URL(".", import.meta.url).pathname
const browser = await launch({ profile: resolve(HERE, "profile") })
const page = await open_page(browser)
await page.set_viewport({ width: 1200, height: 1200 })
await page.goto(`file://${HERE}arms.html`)

const IMGS = {
	wide: { w: 1125, h: 2436 },
	tall: { w: 562, h: 1000 },
	land: { w: 1000, h: 562 },
}
const names = ["width+ratio", "ratio", "attrs", "attrs+ratio"]
for (const [key, im] of Object.entries(IMGS)) {
	for (const col of [768, 390]) {
		await page.eval(`window.__arm(${JSON.stringify({ ...im, col })})`)
		await page.eval(`new Promise(d=>requestAnimationFrame(()=>requestAnimationFrame(d)))`)
		const rows = await page.eval(`window.__read()`)
		console.log(`\n== ${key} ${im.w}x${im.h} col=${col}`)
		rows.forEach((r, i) => console.log(`  ${names[i].padEnd(12)} ${String(r.w).padStart(6)}x${String(r.h).padStart(6)} media=${r.media_w} css=${r.css_w}/${r.css_h} ar=${r.ar} nat=${r.nat}`))
	}
}
// the loaded box, for the same arms (the box the reservation must equal)
await page.eval(`window.__arm(${JSON.stringify({ w: 1125, h: 2436, col: 768 })})`)
const loaded = await page.eval(`window.__loaded(${JSON.stringify({ wide: `file://${HERE}img/portrait-wide.png` })})`)
console.log("\n== loaded (wide 1125x2436, col=768)")
loaded.forEach((r, i) => console.log(`  ${names[i].padEnd(12)} ${String(r.w).padStart(6)}x${String(r.h).padStart(6)} nat=${r.nat}`))
browser.close()
