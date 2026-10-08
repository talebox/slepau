// Shoot the chip fixture. 412x915 (a phone) and 1280x900 (a desk). No port,
// no server: cdp.mjs launches chromium with --remote-debugging-port=0 and a
// scratch profile under this dir.
import { mkdirSync, writeFileSync } from "node:fs"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const PROF = new URL("./chrome-profile", HERE).pathname
mkdirSync(new URL("./shots/", HERE), { recursive: true })

const SIZES = [
	{ name: "412x915", w: 412, h: 915 },
	{ name: "1280x900", w: 1280, h: 900 },
]

const browser = await launch({ profile: PROF })
const page = await open_page(browser)
try {
	await page.goto("file://" + new URL("./chips.html", HERE).pathname)
	for (const { name, w, h } of SIZES) {
		await page.set_viewport({ width: w, height: h })
		await page.settle(150)
		const buf = await page.screenshot()
		writeFileSync(new URL(`./shots/chips__${name}.png`, HERE), buf)
		const m = await page.eval(`(() => {
			const files = [...document.querySelectorAll(".files")]
			return files.map((f) => {
				const chip = f.querySelector(".file")
				const r = (el) => { const b = el.getBoundingClientRect(); return [Math.round(b.width), Math.round(b.height)] }
				return {
					chip: r(chip),
					img: chip.querySelector("img") ? r(chip.querySelector("img")) : null,
					imgHidden: chip.querySelector("img") ? getComputedStyle(chip.querySelector("img")).visibility : null,
					spinner: !!chip.querySelector(".spinner"),
				}
			})
		})()`)
		console.log(name, JSON.stringify(m), buf.length)
	}
} finally {
	await browser.close()
}
