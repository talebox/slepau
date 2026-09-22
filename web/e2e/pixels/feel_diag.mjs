// scratch (uncommitted): dump the field/rail state after the profiler's setup.
import { launch, open_page } from "./cdp.mjs"
import { login } from "./feel_seed.mjs"

const BASE = process.argv[2] ?? "http://chunk.localhost:8123"
const token = await login(BASE, "alice", "alice-pass-1")
const browser = await launch({ profile: "/tmp/wt79-chrome-diag" })
const page = await open_page(browser)
await page.cmd("Network.setCookie", { name: "auth", value: token, url: BASE + "/", path: "/", secure: false })
await page.set_viewport({ width: Number(process.argv[3] ?? 1600), height: Number(process.argv[4] ?? 1000) })
await page.goto(BASE + "/app/kurji")
await page.waitFor(`!!document.querySelector(".flow .element, .tip, .main .empty")`, "the room", 60000)
await page.settle(1000)
const dump = async (label) =>
	console.log(label, await page.eval(`(() => {
		const q = (s) => document.querySelector(s)
		const gw = q(".gridwrap")
		return {
			split: [...document.querySelectorAll(".split")].map((e) => e.className).join("|"),
			field: !!q(".field"), cells: document.querySelectorAll(".field .cell").length,
			fieldW: q(".field")?.clientWidth ?? null,
			gwDisplay: gw ? getComputedStyle(gw).display : null,
			gwW: gw?.clientWidth ?? null, gwH: gw?.clientHeight ?? null,
			cols: getComputedStyle(q(".field .cells") ?? document.body).getPropertyValue("--cols") || null,
			more: q(".field .more")?.textContent?.trim().slice(0, 40) ?? null,
			head: q(".rail .head .count")?.textContent?.trim() ?? null,
			qin: q(".rail .ask .qin")?.value ?? null,
			line: q(".rail .corr .line")?.textContent?.trim() ?? null,
		} })()`))
await dump("browse:")
await page.click(".tabs .lens.active .edit")
await page.waitFor(`!!document.querySelector(".rail .modes")`, "the rail", 15000)
await page.settle(600)
await dump("rail open:")
if (process.argv[5] === "resize") {
	await page.set_viewport({ width: 390, height: 844 })
	await page.settle(900)
	await dump("resized:")
}
await page.eval(`(() => { const el = document.querySelector(".rail .ask .qin"); el.focus(); return true })()`)
for (const ch of "guitar") {
	await page.cmd("Input.dispatchKeyEvent", { type: "keyDown", text: ch, unmodifiedText: ch, key: ch })
	await page.cmd("Input.dispatchKeyEvent", { type: "keyUp", key: ch })
	await new Promise((r) => setTimeout(r, 60))
}
await page.settle(1500)
await dump("typed:")
await page.click(".rail .corr .modes .m:nth-child(2)")
await page.settle(1500)
await dump("bar:")
const png = await page.screenshot()
;(await import("node:fs")).writeFileSync(".tmp/diag.png", png)
await browser.close()
