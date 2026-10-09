/** Drive the act: speak, hear, and a refusal — with the page measured while
 *  it happens, so "the act fits and the page still does not scroll" is a
 *  number and not a hope.
 *
 *   node .mush/scratch/act.mjs <dist-dir> <tag>
 */
import { launch, open_page } from "../../web/e2e/pixels/cdp.mjs"
import { writeFileSync, mkdirSync } from "node:fs"
import { resolve, dirname } from "node:path"
import { fileURLToPath } from "node:url"

const here = dirname(fileURLToPath(import.meta.url))
const out = resolve(here, process.argv[2] ?? "dist-after")
const tag = process.argv[3] ?? "act"
const shots = resolve(here, "shots")
mkdirSync(shots, { recursive: true })

const OVERFLOW = `(() => {
	const se = document.scrollingElement
	const panes = []
	for (const el of document.querySelectorAll("body *")) {
		if (el.scrollHeight > el.clientHeight + 1) {
			const c = String(el.className || "").slice(0, 32)
			if (c.includes("sr")) continue
			panes.push(c + " " + el.clientHeight + "/" + el.scrollHeight)
		}
	}
	return { over: se.scrollHeight - se.clientHeight, panes }
})()`

const set_input = (sel, value) => `(() => {
	const el = document.querySelector(${JSON.stringify(sel)})
	el.value = ${JSON.stringify(value)}
	el.dispatchEvent(new Event("input", { bubbles: true }))
	return el.value
})()`

const b = await launch({ profile: `${here}/chrome-profile-act` })
try {
	const page = await open_page(b)
	await page.set_viewport({ width: 1280, height: 800 })
	await page.goto(`file://${out}/probe.html`)
	await page.waitFor(`document.querySelectorAll("ul.roster li").length > 5`, "roster", 15000)

	// The act, desk: type, speak, and wait for the player to exist.
	await page.eval(set_input(".say textarea", "One short line, out loud."))
	await page.click(".act .go")
	await page.waitFor(`!!document.querySelector(".out audio")`, "the player", 60000)
	await page.settle(400)
	console.log("spoken (desk):", await page.eval(`document.querySelector(".out .note").textContent.trim()`))
	console.log("overflow:", JSON.stringify(await page.eval(OVERFLOW)))
	writeFileSync(`${shots}/${tag}-desk-spoken-1280x800.png`, await page.screenshot())

	// A refusal, shown as itself: an id the stage does not know.
	await page.eval(set_input(".pick input", "not-a-voice"))
	await page.click(".act .go")
	await page.waitFor(`!!document.querySelector(".refusal")`, "the refusal", 30000)
	await page.settle(300)
	console.log("refusal:", await page.eval(`document.querySelector(".refusal").textContent.replace(/\\s+/g," ").trim().slice(0,160)`))
	console.log("overflow:", JSON.stringify(await page.eval(OVERFLOW)))
	writeFileSync(`${shots}/${tag}-desk-refusal-1280x800.png`, await page.screenshot())

	// The other tab's own door: fetch one by id (afonso), which the roster
	// answers with its measured profile.
	await page.eval(set_input(".pick input", "S0"))
	await page.click_expr(`document.querySelectorAll("button[role=tab]")[0]`)
	await page.click_expr(`document.querySelector("details summary")`)
	await page.eval(set_input("details input", "afonso"))
	await page.click_expr(`[...document.querySelectorAll("button")].find((b) => b.textContent.trim() === "Fetch")`)
	await page.waitFor(`!!document.querySelector("details .note code")`, "the fetched profile", 15000)
	await page.settle(200)
	console.log("fetched:", await page.eval(`document.querySelector("details .note").textContent.replace(/\\s+/g," ").trim().slice(0,180)`))
	console.log("overflow:", JSON.stringify(await page.eval(OVERFLOW)))
	writeFileSync(`${shots}/${tag}-desk-fetch-1280x800.png`, await page.screenshot())

	// The phone: the same act, from the top.
	await page.set_viewport({ width: 412, height: 900, touch: true })
	await page.goto(`file://${out}/probe.html`)
	await page.waitFor(`document.querySelectorAll("ul.roster li").length > 5`, "roster", 15000)
	await page.eval(set_input(".say textarea", "One short line, out loud."))
	await page.click(".act .go")
	await page.waitFor(`!!document.querySelector(".out audio")`, "the player", 60000)
	await page.settle(400)
	const at = await page.eval(`(() => {
		const r = document.querySelector(".act .go").getBoundingClientRect()
		const t = document.querySelector("button[role=tab]").getBoundingClientRect()
		return { speak: [+r.width.toFixed(1), +r.height.toFixed(1)], speak_bottom: +r.bottom.toFixed(1), tab_h: +t.height.toFixed(1) }
	})()`)
	console.log("phone, Speak button:", JSON.stringify(at), "overflow:", JSON.stringify(await page.eval(OVERFLOW)))
	writeFileSync(`${shots}/${tag}-phone-spoken-412x900.png`, await page.screenshot())
} finally {
	await b.close()
}
