// Shoot the player fixtures. No port, no server: cdp.mjs launches chromium
// with --remote-debugging-port=0 and a scratch profile under this dir.
//
// The four cases the owner's report turns on:
//   412fine / 412coarse — a phone (the previous child's cure must survive);
//   900pane             — a 900px window with the 340px inspector open: the
//                         stage is 560px, the reported cram (must wrap after);
//   1000pane            — the same, stage 660px, just past the line (one line);
//   1280                — a wide stage (940px), byte-identical before/after.
import { mkdirSync, writeFileSync } from "node:fs"
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const PROF = new URL("./chrome-profile", HERE).pathname
mkdirSync(new URL("./shots/", HERE), { recursive: true })

const SIZES = [
	{ name: "412fine", w: 412, h: 915, touch: false },
	{ name: "412coarse", w: 412, h: 915, touch: true },
	{ name: "900pane", w: 900, h: 900, touch: false },
	{ name: "1000pane", w: 1000, h: 900, touch: false },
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
					const at = (el) => { if (!el) return null; const r = el.getBoundingClientRect();
						return [Math.round(r.left), Math.round(r.top), Math.round(r.right), Math.round(r.bottom)] }
					const row = document.querySelector(".row")
					const stage = document.querySelector(".stage")
					return {
						pointer: matchMedia("(pointer: coarse)").matches ? "coarse" : "fine",
						stage: box(stage),
						player: box(document.querySelector(".player")),
						row: box(row),
						bar: box(document.querySelector(".bar")),
						vol: box(document.querySelector(".vol")),
						marks: [...document.querySelectorAll(".mark")].map((m) => box(m)[0]),
						big: at(document.querySelector(".big")),
						ring: at(document.querySelector(".ring")),
						say: at(document.querySelector(".say")),
						rows: new Set([...row.children].map((c) => Math.round(c.getBoundingClientRect().top))).size,
						stageH: Math.round(stage.getBoundingClientRect().height),
						videoH: Math.round(document.querySelector("video").getBoundingClientRect().height),
					}
				})()`)
				console.log(`${arm}__${clip}__${name}`, JSON.stringify(m), buf.length)
			}
		}
} finally {
	await browser.close()
}
