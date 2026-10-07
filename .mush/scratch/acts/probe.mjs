/** What the fixture's own font metrics are at each width — the pair-fit
 *  arithmetic depends on them, so they are measured, not assumed. */
import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL(".", import.meta.url).pathname
const b = await launch({ profile: `${HERE}chrome-profile-probe` })
try {
	const page = await open_page(b)
	for (const [w, h, touch] of [
		[360, 800, true],
		[412, 915, true],
		[412, 915, false],
		[600, 900, false],
		[1280, 900, false],
	]) {
		await page.set_viewport({ width: w, height: h, touch })
		await page.goto(`file://${HERE}z_chosen.html`)
		await page.settle(150)
		const m = await page.eval(`(() => {
			const acts = document.querySelector('.acts')
			const b = acts.querySelector('button')
			const cs = getComputedStyle(b)
			const probe = document.createElement('span')
			probe.style.cssText = 'position:absolute;white-space:pre;font:' + cs.font
			probe.textContent = 'Set password 🔑'
			document.body.append(probe)
			const pw = probe.getBoundingClientRect().width
			probe.remove()
			return {
				root_font: getComputedStyle(document.documentElement).fontSize,
				body_font: getComputedStyle(document.body).fontSize,
				btn_font: cs.fontSize + ' ' + cs.fontFamily.split(',')[0],
				pad: cs.paddingLeft + '/' + cs.paddingRight,
				probe: +pw.toFixed(1),
				acts: +acts.getBoundingClientRect().width.toFixed(1),
				dpr: devicePixelRatio,
			}
		})()`)
		console.log(w, touch ? "touch" : "desk ", JSON.stringify(m))
	}
} finally {
	await b.close()
}
