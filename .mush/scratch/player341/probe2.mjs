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
			const bar = document.querySelector(".bar"), row = document.querySelector(".row")
			const cs = getComputedStyle(bar)
			return { bar: bar.getBoundingClientRect().height, offset: bar.offsetHeight, min: cs.minHeight, align: cs.alignSelf, row: row.getBoundingClientRect().height, rowMin: getComputedStyle(row).minHeight, rail: getComputedStyle(document.querySelector(".rail")).height, railH: cs.getPropertyValue("--rail-h"), font: getComputedStyle(document.body).fontSize }
		})()`))
	}
} finally { await browser.close() }
