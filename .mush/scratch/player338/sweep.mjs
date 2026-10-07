import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const HERE = new URL("./", import.meta.url)
const browser = await launch({ profile: new URL("./chrome-profile", HERE).pathname })
const page = await open_page(browser)
try {
	for (const touch of [false, true]) {
		await page.goto("file://" + new URL("./after-portrait.html", HERE).pathname)
		for (const w of [320, 360, 480, 560, 639, 640, 641, 768, 900, 1024, 1280]) {
			await page.cmd("Emulation.setDeviceMetricsOverride", { width: w, height: 900, deviceScaleFactor: 1, mobile: false, screenWidth: w, screenHeight: 900 })
			await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: touch, maxTouchPoints: touch ? 5 : 1 })
			await page.settle(60)
			const m = await page.eval(`(() => {
				const r = (s) => { const e = document.querySelector(s); if (!e) return null; const b = e.getBoundingClientRect(); return [Math.round(b.width), Math.round(b.height)] }
				const row = document.querySelector(".row")
				const over = [...row.children].some(c => { const b = c.getBoundingClientRect(); return b.right > row.getBoundingClientRect().right + 0.5 })
				return { row: r(".row"), bar: r(".bar"), vol: r(".vol"), clock: r(".clock"), over }
			})()`)
			console.log((touch ? "coarse" : "fine  "), String(w).padStart(4), JSON.stringify(m))
		}
	}
} finally { await browser.close() }
