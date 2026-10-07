import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const HERE = new URL("./", import.meta.url)
const browser = await launch({ profile: new URL("./chrome-profile", HERE).pathname })
const page = await open_page(browser)
try {
	await page.goto("file://" + new URL("./before-portrait.html", HERE).pathname)
	await page.cmd("Emulation.setDeviceMetricsOverride", { width: 412, height: 915, deviceScaleFactor: 1, mobile: false, screenWidth: 412, screenHeight: 915 })
	await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
	await page.settle(80)
	console.log(await page.eval(`(() => {
		const m = document.querySelector(".mark"), cs = getComputedStyle(m)
		return { margin: cs.margin, marginTop: cs.marginTop, marginBottom: cs.marginBottom, padding: cs.padding, border: cs.borderWidth, box: cs.boxSizing, height: cs.height }
	})()`))
} finally { await browser.close() }
