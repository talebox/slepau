import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const HERE = new URL("./", import.meta.url)
const browser = await launch({ profile: new URL("./chrome-profile", HERE).pathname })
const page = await open_page(browser)
try {
	await page.goto("file://" + new URL("./before-portrait.html", HERE).pathname)
	for (const touch of [false, true]) {
		await page.cmd("Emulation.setDeviceMetricsOverride", { width: 412, height: 915, deviceScaleFactor: 1, mobile: false, screenWidth: 412, screenHeight: 915 })
		await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: touch, maxTouchPoints: touch ? 5 : 1 })
		await page.settle(80)
		console.log(touch ? "coarse" : "fine", await page.eval(`(() => {
			const r = document.querySelector(".row")
			return [...r.children].map(c => c.className.split(" ")[0] + ":" + Math.round(c.getBoundingClientRect().height))
		})()`))
	}
} finally { await browser.close() }
