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
		const row = document.querySelector(".row"), bar = document.querySelector(".bar")
		const kids = () => [...row.children].map(c => c.className.split(" ")[0] + ":" + c.getBoundingClientRect().height)
		const r = { base: [row.offsetHeight, kids()] }
		bar.style.alignSelf = "center"; void row.offsetHeight
		r.centered = [row.offsetHeight, kids()]
		bar.style.alignSelf = ""; void row.offsetHeight
		const rail = document.querySelector(".rail")
		rail.style.position = "static"; void row.offsetHeight
		r.railStatic = [row.offsetHeight, kids()]
		rail.style.position = ""
		// computed style of the row
		const cs = getComputedStyle(row)
		r.rowStyle = { minHeight: cs.minHeight, alignItems: cs.alignItems, height: cs.height, padding: cs.padding, lineHeight: cs.lineHeight, font: cs.fontSize }
		const bcs = getComputedStyle(bar)
		r.barStyle = { minHeight: bcs.minHeight, alignSelf: bcs.alignSelf, boxSizing: bcs.boxSizing, margin: bcs.margin, padding: bcs.padding }
		return r
	})()`)
	console.log(JSON.stringify(out, null, 1))
} finally { await browser.close() }
