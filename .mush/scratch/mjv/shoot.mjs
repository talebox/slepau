// Shoot before.html and after.html at 412x915 (touch) and 1280x900 (desk),
// scrolling the one message to the top of the log, into shots/. And print the
// evidence: what each page's <img> really is.
import { mkdirSync, writeFileSync } from "node:fs"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const PROF = new URL("./chrome-profile", HERE).pathname
mkdirSync(new URL("./shots/", HERE), { recursive: true })

const SIZES = [
	{ w: 412, h: 915, touch: true },
	{ w: 1280, h: 900, touch: false },
]

const FILES = ["before.html", "after.html"]

// What the page's img is, plus what the sheet would say about the real route
// (`img[src*="/kurji/"]`), probed on a hidden clone of it.
const PROBE = `(() => {
	const img = document.querySelector(".bubble.md img")
	const cur = getComputedStyle(img).cursor
	const probe = img.cloneNode()
	probe.src = "/kurji/rosip_mupir_jizig_damon?type=image/webp&max=1000_2&ss=1"
	probe.style.position = "absolute"
	probe.style.left = "-9999px"
	img.after(probe)
	const route_cursor = getComputedStyle(probe).cursor
	probe.remove()
	return {
		src: img.getAttribute("src"),
		naturalWidth: img.naturalWidth,
		naturalHeight: img.naturalHeight,
		complete: img.complete,
		currentSrc: img.currentSrc,
		cursor: cur,
		route_cursor,
	}
})()`

const browser = await launch({ profile: PROF })
const page = await open_page(browser)
try {
	for (const file of FILES) {
		await page.goto("file://" + new URL(`./${file}`, HERE).pathname)
		for (const { w, h, touch } of SIZES) {
			await page.set_viewport({ width: w, height: h, touch })
			await page.waitFor(`!!document.querySelector(".bubble.md img")`, "the message's img")
			await page.eval(`(() => {
				const log = document.querySelector(".log")
				const m = document.querySelector(".msg")
				log.scrollTop += m.getBoundingClientRect().top - log.getBoundingClientRect().top - 8
				return Math.round(log.scrollTop)
			})()`)
			// The picture is a local file: let it land before taking the shot.
			await page.eval(`document.querySelector(".bubble.md img").decode().catch(() => {})`)
			await page.settle(150)
			const buf = await page.screenshot()
			const name = `shots/${file.replace(/\.html$/, "")}__${w}x${h}.png`
			writeFileSync(new URL(`./${name}`, HERE), buf)
			const ev = await page.eval(PROBE)
			console.log(`${file} ${w}x${h}`, JSON.stringify(ev), `${buf.length}b`)
		}
	}
} finally {
	await browser.close()
}
