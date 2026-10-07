// Shoot every fixture in this dir at 412x915 and 1280x900, one shot per
// message context, into PNGs beside them. No server, no fixed port: cdp.mjs
// launches chromium with --remote-debugging-port=0 and a scratch profile.
import { mkdirSync, writeFileSync, readdirSync } from "node:fs"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const PROF = new URL("./chrome-profile", HERE).pathname
mkdirSync(new URL("./shots/", HERE), { recursive: true })

const CTX = ["answer", "room", "code", "mine"]
const SIZES = [
	{ w: 412, h: 915, touch: true },
	{ w: 1280, h: 900, touch: false },
]

const files = readdirSync(HERE).filter((f) => f.endsWith(".html"))
const only = process.argv.slice(2)
const picked = only.length ? files.filter((f) => only.some((o) => f.includes(o))) : files

const browser = await launch({ profile: PROF })
const page = await open_page(browser)
try {
	for (const file of picked) {
		const base = file.replace(/\.html$/, "")
		await page.goto("file://" + new URL(`./${file}`, HERE).pathname)
		for (const { w, h, touch } of SIZES) {
			await page.set_viewport({ width: w, height: h, touch })
			await page.eval(`document.querySelectorAll(".msg").length`)
			for (let i = 0; i < CTX.length; i++) {
				await page.eval(`(() => {
					const log = document.querySelector(".log")
					const m = document.querySelectorAll(".msg")[${i}]
					if (!log || !m) return false
					log.scrollTop += m.getBoundingClientRect().top - log.getBoundingClientRect().top - 8
					return Math.round(log.scrollTop)
				})()`)
				await page.settle(120)
				const buf = await page.screenshot()
				const name = `shots/${base}__${w}x${h}__${CTX[i]}.png`
				writeFileSync(new URL(`./${name}`, HERE), buf)
				console.log(name, buf.length)
			}
			// The hand on the mark: full ink, and the ground it takes there.
			if (base === "final") {
				await page.eval(`document.querySelector(".log").scrollTop = 0`)
				await page.hover(".clamp-more")
				await page.settle(120)
				const buf = await page.screenshot()
				const name = `shots/${base}__${w}x${h}__hover.png`
				writeFileSync(new URL(`./${name}`, HERE), buf)
				console.log(name, buf.length)
			}
		}
	}
} finally {
	await browser.close()
}
