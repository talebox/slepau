// Shoot the player fixtures at 412x915 (the owner's phone) and 1280x900. One
// page per arm and clip, each page's clip row first, so the shot aims the
// scrollport at its own top and the two arms compare. No server, no fixed port:
// cdp.mjs launches chromium with --remote-debugging-port=0 and a scratch
// profile under this dir.
import { mkdirSync, writeFileSync } from "node:fs"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const PROF = new URL("./chrome-profile", HERE).pathname
mkdirSync(new URL("./shots/", HERE), { recursive: true })

const SIZES = [
	{ w: 412, h: 915, touch: true },
	{ w: 1280, h: 900, touch: false },
]
const ARMS = process.argv.slice(2).length ? process.argv.slice(2) : ["before", "after"]
const CLIPS = ["portrait", "landscape"]

const browser = await launch({ profile: PROF })
const page = await open_page(browser)
try {
	for (const arm of ARMS)
		for (const clip of CLIPS) {
			await page.goto("file://" + new URL(`./${arm}-${clip}.html`, HERE).pathname)
			for (const { w, h, touch } of SIZES) {
				await page.set_viewport({ width: w, height: h, touch })
				// The clip must have its intrinsic size before anything is measured.
				await page.eval(`Promise.all([...document.querySelectorAll("video")].map(v =>
					v.readyState >= 1 ? 0 : new Promise(r => v.addEventListener("loadedmetadata", r, { once: true }))))`)
				await page.eval(`document.querySelector(".log").scrollTop = 0`)
				await page.settle(150)
				const buf = await page.screenshot()
				const name = `shots/${arm}__${clip}__${w}x${h}.png`
				writeFileSync(new URL(`./${name}`, HERE), buf)
				const size = await page.eval(`(() => {
					const v = document.querySelector("video")
					const b = v.getBoundingClientRect()
					return [Math.round(b.width), Math.round(b.height), v.videoWidth, v.videoHeight]
				})()`)
				console.log(name, size.join("x"), buf.length)
			}
		}
} finally {
	await browser.close()
}
