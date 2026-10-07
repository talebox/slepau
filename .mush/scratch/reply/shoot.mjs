// Shoot every fixture here at 412x915 and 1280x900, one PNG per message
// context, and print the row geometry so the air can be read as numbers too.
// No server, no fixed port (`web/e2e/pixels/cdp.mjs`: chromium with
// --remote-debugging-port=0 and a scratch profile).
import { mkdirSync, writeFileSync, readdirSync } from "node:fs"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const PROF = new URL("./chrome-profile", HERE).pathname
mkdirSync(new URL("./shots/", HERE), { recursive: true })

const CTX = ["answer", "other", "answer2", "own", "own-nohead", "gone"]
const SIZES = [
	{ w: 412, h: 915, touch: true },
	{ w: 1280, h: 900, touch: false },
]

const files = readdirSync(HERE).filter((f) => f.endsWith(".html"))
const only = process.argv.slice(2)
const picked = only.length ? files.filter((f) => only.some((o) => f.includes(o))) : files

const RECTS = `(() => {
	const out = []
	for (const m of document.querySelectorAll(".msg")) {
		const r = (sel) => {
			const el = m.querySelector(sel)
			if (!el) return null
			const b = el.getBoundingClientRect()
			return { top: Math.round(b.top), bottom: Math.round(b.bottom), left: Math.round(b.left), right: Math.round(b.right) }
		}
		out.push({
			shot: m.dataset.shot,
			slot: r(".time-slot"),
			bar: r(".reply-bar"),
			band: r(".band"),
			gutter: r(".gutter-act"),
		})
	}
	return out
})()`

const browser = await launch({ profile: PROF })
const page = await open_page(browser)
try {
	for (const file of picked) {
		const base = file.replace(/\.html$/, "")
		await page.goto("file://" + new URL(`./${file}`, HERE).pathname)
		for (const { w, h, touch } of SIZES) {
			await page.set_viewport({ width: w, height: h, touch })
			await page.eval(`document.querySelectorAll(".msg").length`)
			console.log(`\n== ${base} @ ${w}x${h}`)
			const rects = await page.eval(RECTS)
			for (const row of rects) {
				const g = (a, b) => (a && b ? b.top - a.bottom : "-")
				console.log(
					`  ${row.shot.padEnd(12)} slot→bar ${String(g(row.slot, row.bar)).padStart(4)}  bar→band ${String(g(row.bar, row.band)).padStart(4)}`,
					JSON.stringify({ bar: row.bar, band: row.band })
				)
			}
			for (let i = 0; i < CTX.length; i++) {
				await page.eval(`(() => {
					const log = document.querySelector(".log")
					const m = document.querySelectorAll(".msg")[${i}]
					if (!log || !m) return false
					log.scrollTop += m.getBoundingClientRect().top - log.getBoundingClientRect().top - 40
					return Math.round(log.scrollTop)
				})()`)
				await page.settle(120)
				const buf = await page.screenshot()
				const name = `shots/${base}__${w}x${h}__${CTX[i]}.png`
				writeFileSync(new URL(`./${name}`, HERE), buf)
			}
			// The hand on the mark: the `⋯` at full ink, against the bar above it.
			await page.eval(`document.querySelectorAll(".gutter-act").forEach((e) => (e.style.opacity = "0.6"))`)
			await page.settle(120)
			const hovered = await page.screenshot()
			writeFileSync(new URL(`./shots/${base}__${w}x${h}__hover.png`, HERE), hovered)
		}
	}
} finally {
	await browser.close()
}
