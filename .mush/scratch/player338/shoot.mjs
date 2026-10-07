// Shoot the player fixtures. 412x915 with a fine pointer (a resized desk
// window — what headless gives), 412x915 coarse (a thumb), and 1280x900 (a
// desk). No port, no server: cdp.mjs launches chromium with
// --remote-debugging-port=0 and a scratch profile under this dir.
import { mkdirSync, writeFileSync } from "node:fs"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const PROF = new URL("./chrome-profile", HERE).pathname
mkdirSync(new URL("./shots/", HERE), { recursive: true })

const SIZES = [
	{ name: "412fine", w: 412, h: 915, touch: false },
	{ name: "412coarse", w: 412, h: 915, touch: true },
	{ name: "1280", w: 1280, h: 900, touch: false },
]
const CLIPS = ["portrait", "landscape"]
const arms = process.argv.slice(2).length ? process.argv.slice(2) : ["before", "after"]

const browser = await launch({ profile: PROF })
const page = await open_page(browser)
try {
	for (const arm of arms)
		for (const clip of CLIPS) {
			await page.goto("file://" + new URL(`./${arm}-${clip}.html`, HERE).pathname)
			for (const { name, w, h, touch } of SIZES) {
				await page.cmd("Emulation.setDeviceMetricsOverride", {
					width: w,
					height: h,
					deviceScaleFactor: 1,
					mobile: false,
					screenWidth: w,
					screenHeight: h,
				})
				await page.cmd("Emulation.setTouchEmulationEnabled", {
					enabled: touch,
					maxTouchPoints: touch ? 5 : 1,
				})
				await page.settle(120)
				const buf = await page.screenshot()
				writeFileSync(new URL(`./shots/${arm}__${clip}__${name}.png`, HERE), buf)
				const m = await page.eval(`(() => {
					const box = (el) => { if (!el) return null; const r = el.getBoundingClientRect();
						return [Math.round(r.width), Math.round(r.height)] }
					const row = document.querySelector(".row")
					return {
						pointer: matchMedia("(pointer: coarse)").matches ? "coarse" : "fine",
						row: box(row),
						bar: box(document.querySelector(".bar")),
						vol: box(document.querySelector(".vol")),
						marks: [...document.querySelectorAll(".mark")].map((m) => box(m)[0]),
						stageH: Math.round(document.querySelector(".stage").getBoundingClientRect().height),
						videoH: Math.round(document.querySelector("video").getBoundingClientRect().height),
					}
				})()`)
				console.log(`${arm}__${clip}__${name}`, JSON.stringify(m), buf.length)
			}
		}
} finally {
	await browser.close()
}
