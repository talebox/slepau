// Shoot the fold fixtures at 412x915 and 1280x900. `data-shot` labels each row so
// a page of several questions can be aimed at one at a time. No server, no fixed
// port: cdp.mjs launches chromium with --remote-debugging-port=0 and a scratch
// profile under this dir.
import { mkdirSync, writeFileSync } from "node:fs"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const PROF = new URL("./chrome-profile", HERE).pathname
mkdirSync(new URL("./shots/", HERE), { recursive: true })

const PAGES = {
	before: ["prose", "code", "room", "pair"],
	after: ["prose", "code", "room", "pair"],
	landed: ["m1", "m4"],
	lenient: ["m1", "m4"],
	open: ["m1", "m4"],
}
const SIZES = [
	{ w: 412, h: 915, touch: true },
	{ w: 1280, h: 900, touch: false },
]

const browser = await launch({ profile: PROF })
const page = await open_page(browser)
try {
	for (const [base, labels] of Object.entries(PAGES)) {
		await page.goto("file://" + new URL(`./${base}.html`, HERE).pathname)
		for (const { w, h, touch } of SIZES) {
			await page.set_viewport({ width: w, height: h, touch })
			for (const label of labels) {
				await page.eval(`(() => {
					const log = document.querySelector(".log")
					const m = document.querySelector('[data-shot="${label}"]')
					if (!log || !m) return false
					log.scrollTop += m.getBoundingClientRect().top - log.getBoundingClientRect().top - 8
					return Math.round(log.scrollTop)
				})()`)
				await page.settle(120)
				const buf = await page.screenshot()
				const name = `shots/${base}__${w}x${h}__${label}.png`
				writeFileSync(new URL(`./${name}`, HERE), buf)
				console.log(name, buf.length)
			}
		}
	}
} finally {
	await browser.close()
}
