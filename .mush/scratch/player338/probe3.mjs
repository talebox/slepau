import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const HERE = new URL("./", import.meta.url)
const browser = await launch({ profile: new URL("./chrome-profile", HERE).pathname })
const page = await open_page(browser)
try {
	await page.goto("file://" + new URL("./before-portrait.html", HERE).pathname)
	await page.cmd("Emulation.setDeviceMetricsOverride", { width: 412, height: 915, deviceScaleFactor: 1, mobile: false, screenWidth: 412, screenHeight: 915 })
	await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
	await page.settle(80)
	const out = await page.eval(`(() => {
		const bar = document.querySelector(".bar"), row = document.querySelector(".row")
		const h = () => [bar.getBoundingClientRect().height, row.getBoundingClientRect().height]
		const r = {}
		r.base = h()
		bar.style.minHeight = "10px"; r.barMin10 = h()
		bar.style.minHeight = ""; bar.style.alignSelf = "center"; r.barCenter = h()
		document.querySelector(".rail").style.display = "none"; r.railNone = h()
		document.querySelector(".rail").style.display = ""; bar.style.overflow = "hidden"; r.barHidden = h()
		bar.style.overflow = ""; 
		// is the head the culprit?
		document.querySelector(".head").style.display = "none"; r.headNone = h()
		document.querySelector(".head").style.display = ""
		// computed content box
		const cs = getComputedStyle(bar)
		r.padding = [cs.paddingTop, cs.paddingBottom]
		return r
	})()`)
	console.log(JSON.stringify(out, null, 1))
} finally { await browser.close() }
