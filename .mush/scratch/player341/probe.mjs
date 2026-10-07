// Containment's own cost (the brief's watch-list), read from the two arms.
//
// (1) The container the row is judged by is the player itself.
// (2) The picture's overlay marks still anchor where they did — the shoot
//     reports `.big`/`.ring`/`.say` rects; this checks the container's
//     computed type and name beside them.
// (3) The room's scroller still scrolls. At 412 the real detail room scrolls
//     the `.lightbox` with the stage sticky and the sheet below it (the
//     fixture carries a 160vh inspector there), so `scrollTop` is asked to
//     move and the sticky stage asked to hold its top.
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL("./", import.meta.url)
const browser = await launch({ profile: new URL("./chrome-profile", HERE).pathname })
const page = await open_page(browser)
const SIZE = { width: 412, height: 915, deviceScaleFactor: 1, mobile: false, screenWidth: 412, screenHeight: 915 }
const DESK = { width: 900, height: 900, deviceScaleFactor: 1, mobile: false, screenWidth: 900, screenHeight: 900 }
try {
	for (const arm of ["before", "after"]) {
		await page.goto("file://" + new URL(`./${arm}-portrait.html`, HERE).pathname)
		await page.cmd("Emulation.setDeviceMetricsOverride", SIZE)
		await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: false, maxTouchPoints: 1 })
		const scroll = await page.eval(`(() => {
			const lb = document.querySelector(".lightbox")
			const before = { sh: lb.scrollHeight, ch: lb.clientHeight }
			lb.scrollTop = 300
			const moved = lb.scrollTop
			const stage = document.querySelector(".stage").getBoundingClientRect()
			lb.scrollTop = 0
			return { scrollHeight: before.sh, clientHeight: before.ch, moved, stickyTop: Math.round(stage.top) }
		})()`)
		console.log("scroll", arm, JSON.stringify(scroll))

		await page.goto("file://" + new URL(`./${arm}-portrait.html`, HERE).pathname)
		await page.cmd("Emulation.setDeviceMetricsOverride", DESK)
		const box = await page.eval(`(() => {
			const player = document.querySelector(".player")
			const cs = getComputedStyle(player)
			const row = document.querySelector(".row")
			return {
				containerType: cs.containerType,
				containerName: cs.containerName,
				stage: Math.round(document.querySelector(".stage").getBoundingClientRect().width),
				rowH: Math.round(row.getBoundingClientRect().height),
				barH: Math.round(document.querySelector(".bar").getBoundingClientRect().width),
			}
		})()`)
		console.log("container", arm, JSON.stringify(box))
	}
} finally {
	await browser.close()
}
