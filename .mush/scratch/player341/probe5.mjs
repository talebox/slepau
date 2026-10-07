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
		const row = document.querySelector(".row")
		const r = { base: row.offsetHeight }
		const kids = [...row.children]
		for (const k of kids) { const d = k.style.display; k.style.display = "none"; void row.offsetHeight; r["hide:" + k.className.split(" ")[0]] = row.offsetHeight; k.style.display = d }
		// hide all but one
		for (const k of kids) { kids.forEach(x => x.style.display = x === k ? "" : "none"); void row.offsetHeight; r["only:" + k.className.split(" ")[0]] = row.offsetHeight; kids.forEach(x => x.style.display = "") }
		// set row align-items flex-start / stretch
		row.style.alignItems = "flex-start"; void row.offsetHeight; r.start = row.offsetHeight
		row.style.alignItems = "stretch"; void row.offsetHeight; r.stretchRow = row.offsetHeight
		row.style.alignItems = ""
		return r
	})()`)
	console.log(JSON.stringify(out, null, 1))
} finally { await browser.close() }
