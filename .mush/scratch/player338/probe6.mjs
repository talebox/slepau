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
		const kids = [...row.children]
		kids.forEach(x => x.style.display = x === kids[0] ? "" : "none"); void row.offsetHeight
		const m = kids[0], svg = m.querySelector("svg")
		const cs = getComputedStyle(m), s = getComputedStyle(svg)
		const r = { row: row.offsetHeight, mRect: m.getBoundingClientRect().height, mOffset: m.offsetHeight, mScrollH: m.scrollHeight, mHeight: cs.height, mMinH: cs.minHeight, mDisplay: cs.display, mBox: cs.boxSizing, mFont: cs.font, mLine: cs.lineHeight, svgRect: svg.getBoundingClientRect().height, svgDisp: s.display, svgH: s.height, svgVertAlign: s.verticalAlign }
		m.style.height = "20px"; void row.offsetHeight; r.m20row = row.offsetHeight
		m.style.height = "44px"; svg.style.display = "block"; void row.offsetHeight; r.svgBlock = row.offsetHeight
		svg.style.display = ""; void row.offsetHeight
		return r
	})()`)
	console.log(JSON.stringify(out, null, 1))
} finally { await browser.close() }
