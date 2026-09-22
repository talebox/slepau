// A one-off debug driver for the kurji-refused flow (deleted before the
// branch is finished). Prints what a real chromium sees at a URL.
import { launch, open_page } from "./cdp.mjs"

const BASE = process.argv[2]
const path = process.argv[3] ?? "/app/kurji"
const user = "alice"
const pass = "alice-pass-1"

const r = await fetch(`${BASE}/login`, {
	method: "POST",
	headers: { "content-type": "application/json" },
	body: JSON.stringify({ user, pass }),
})
if (!r.ok) throw new Error(`login: ${r.status} ${await r.text()}`)
const cookie = r.headers
	.getSetCookie()
	.map((c) => /^auth=([^;]+)/.exec(c))
	.find(Boolean)[1]

const browser = await launch({ profile: "/tmp/dbg-chrome" })
try {
	const page = await open_page(browser)
	await page.cmd("Network.setCookie", {
		name: "auth",
		value: cookie,
		url: BASE + "/",
		path: "/",
		secure: false,
	})
	await page.set_viewport({ width: 1600, height: 1000 })
	await page.goto(BASE + path)
	await new Promise((r) => setTimeout(r, 6000))
	console.log("URL:", await page.eval("location.href"))
	console.log("--- body ---")
	console.log(await page.eval("document.body.innerText.slice(0, 2000)"))
	console.log("--- main ---")
	console.log(await page.eval("document.querySelector('.main')?.outerHTML.slice(0, 2500) ?? '(no .main)'"))
} finally {
	await browser.close()
}
