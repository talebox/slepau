// scratch (uncommitted): the harness's own gestures, measured after the room
// is quiet — one letter into the ask, one cut drag — plus the field's mounted
// cells, so a before/after is about the gesture and not about the pictures.
//   node web/e2e/pixels/feel_gesture.mjs http://chunk.localhost:8123 1600x1000 [label]
import { launch, open_page } from "./cdp.mjs"
import { login } from "./feel_seed.mjs"

const BASE = process.argv[2] ?? "http://chunk.localhost:8123"
const SIZE = process.argv[3] ?? "1600x1000"
const LABEL = process.argv[4] ?? "run"
const [W, H] = SIZE.split("x").map(Number)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

const GAPS = `(() => {
	window.__g = { frames: 0, max: 0, changed: null, begin(expr, from) {
		const f = window.__g
		f.frames = 0; f.max = 0; f.changed = null
		const t0 = performance.now()
		let last = t0
		const tick = () => {
			const n = performance.now()
			if (n - last > f.max) f.max = n - last
			last = n
			f.frames++
			if (f.changed == null && expr && JSON.stringify(eval(expr)) !== from)
				f.changed = Math.round((n - t0) * 10) / 10
			if (n - t0 < 800) requestAnimationFrame(tick)
		}
		requestAnimationFrame(tick)
	} }
	return true })()`

const read = (expr) => page.eval(`JSON.stringify(${expr})`).then((s) => s ?? "null")
const begin = async (expr) => page.eval(`${GAPS}; window.__g.begin(${JSON.stringify(expr)}, ${JSON.stringify(await read(expr))})`)
const gaps = () => page.eval(`({ max: Math.round(window.__g.max * 10) / 10, frames: window.__g.frames, changed: window.__g.changed })`)

const token = await login(BASE, "alice", "alice-pass-1")
const browser = await launch({ profile: `/tmp/wt79-gesture-${LABEL}` })
const page = await open_page(browser)
await page.cmd("Network.setCookie", { name: "auth", value: token, url: BASE + "/", path: "/", secure: false })
await page.set_viewport({ width: W, height: H })
await page.goto(BASE + "/app/kurji")
await page.waitFor(`!!document.querySelector(".flow .element, .tip, .main .empty")`, "the room", 60000)
await page.settle(1000)

// open the rail (build mode: the field is up)
await page.click(".tabs .lens.active .edit")
await page.waitFor(`!!document.querySelector(".split")`, "the split", 15000)
await page.settle(500)
// let the pictures go quiet — the gestures are measured on a settled room
const quiet = async (ms = 60000) => {
	const until = Date.now() + ms
	let last = -1
	let stable = 0
	for (;;) {
		const n = await page.eval(`performance.getEntriesByType("resource").length`)
		if (n === last) stable++
		else stable = 0
		last = n
		if (stable >= 8) return n
		if (Date.now() > until) return n
		await sleep(250)
	}
}
const resources = await quiet()
await page.settle(800)
const CELLS = `document.querySelectorAll(".field .cell").length`
const state = async () =>
	page.eval(`(() => ({
		cells: document.querySelectorAll(".field .cell").length,
		nodes: document.querySelectorAll(".field *").length,
		grid: (() => { const g = document.querySelector(".field .cells"); return g ? { h: Math.round(g.getBoundingClientRect().height), scrollH: g.scrollHeight } : null })(),
		pane: (() => { const g = document.querySelector(".gridwrap, .main"); return g ? { h: Math.round(g.clientHeight), scrollH: g.scrollHeight } : null })(),
		line: document.querySelector(".rail .head .count")?.textContent?.trim() ?? null,
	}))()`)
console.log(`[${LABEL} ${SIZE}] resources ${resources}; state`, JSON.stringify(await state()))

// ── one letter into the ask, five times, on a settled field ─────────────
const letters = []
for (let i = 0; i < 5; i++) {
	await page.eval(`(() => { const el = document.querySelector(".rail .ask .qin"); el.focus(); el.value = ""; el.dispatchEvent(new Event("input", { bubbles: true })); return true })()`)
	await page.settle(350)
	await begin(CELLS)
	await page.cmd("Input.dispatchKeyEvent", { type: "keyDown", text: "g", unmodifiedText: "g", key: "g" })
	await page.cmd("Input.dispatchKeyEvent", { type: "keyUp", key: "g" })
	await page.settle(900)
	letters.push(await gaps())
}
console.log(`[${LABEL} ${SIZE}] one letter:`, JSON.stringify(letters))

// ── the bar, then a long drag ───────────────────────────────────────────
await page.eval(`(() => { const el = document.querySelector(".rail .ask .qin"); el.focus(); el.value = ""; el.dispatchEvent(new Event("input", { bubbles: true })); return true })()`)
for (const ch of "guitar") {
	await page.cmd("Input.dispatchKeyEvent", { type: "keyDown", text: ch, unmodifiedText: ch, key: ch })
	await page.cmd("Input.dispatchKeyEvent", { type: "keyUp", key: ch })
	await sleep(45)
}
await sleep(1500)
await page.click(".rail .corr .modes .m:nth-child(2)")
await page.waitFor(`!document.querySelector(".rail .corr .axis")?.classList.contains("off")`, "the bar", 10000)
await page.settle(1500)
console.log(`[${LABEL} ${SIZE}] bar state`, JSON.stringify(await state()))

const CUT = `document.querySelector(".rail .corr .cut")?.style.left`
const at = await page.eval(`(() => { const r = document.querySelector(".rail .corr .axis").getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } })()`)
const drags = []
for (let round = 0; round < 3; round++) {
	const y = at.y + at.h / 2
	const from = round % 2 ? 0.05 : 0.9
	const to = round % 2 ? 0.9 : 0.05
	await begin(CUT)
	await page.cmd("Input.dispatchMouseEvent", { type: "mousePressed", x: at.x + at.w * from, y, button: "left", buttons: 1, clickCount: 1 })
	for (let i = 1; i <= 40; i++) {
		await page.cmd("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x + at.w * (from + ((to - from) * i) / 40), y, button: "left", buttons: 1 })
		await sleep(16)
	}
	await page.cmd("Input.dispatchMouseEvent", { type: "mouseReleased", x: at.x + at.w * to, y, button: "left", buttons: 0, clickCount: 1 })
	await page.settle(900)
	drags.push(await gaps())
}
console.log(`[${LABEL} ${SIZE}] drag:`, JSON.stringify(drags))
console.log(`[${LABEL} ${SIZE}] after drag`, JSON.stringify(await state()))
const png = await page.screenshot()
;(await import("node:fs")).writeFileSync(`/home/rubend/p/talebox/.tmp/pixels/wt79-${LABEL}-${SIZE}.png`, png)
await browser.close()
