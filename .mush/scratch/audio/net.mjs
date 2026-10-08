import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"
const HERE = new URL(".", import.meta.url).pathname
const browser = await launch({ profile: `${HERE}chrome-net` })
const page = await open_page(browser)
await page.goto(`file://${HERE}dist/harness_audio.html`)
await page.settle(500)
for (const url of ["http://tarak:4040/healthz", "http://tarak:4040/v1/audio/voices"]) {
	try {
		const r = await page.eval(`fetch(${JSON.stringify(url)}).then(r => r.status + ' ' + r.headers.get('content-type')).catch(e => 'ERR ' + e.message)`)
		console.log(url, "->", r)
	} catch (e) { console.log(url, "threw", e.message) }
}
await browser.close()
