// scratch (uncommitted): one letter into the ask, at several pane sizes, with
// the browser's own split (script / layout / style / task) around it.
//   node web/e2e/pixels/feel_metrics.mjs http://chunk.localhost:8123 [label]
import { launch, open_page } from "./cdp.mjs"
import { login } from "./feel_seed.mjs"

const BASE = process.argv[2] ?? "http://chunk.localhost:8123"
const LABEL = process.argv[3] ?? "run"
const SIZES = [
	[1600, 1000],
	[1600, 400],
	[1100, 800],
	[390, 844],
]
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
			if (n - t0 < 900) requestAnimationFrame(tick)
		}
		requestAnimationFrame(tick)
	} }
	return true })()`

const token = await login(BASE, "alice", "alice-pass-1")
const browser = await launch({ profile: `/tmp/wt79-metrics-${LABEL}` })
const page = await open_page(browser)
await page.cmd("Network.setCookie", { name: "auth", value: token, url: BASE + "/", path: "/", secure: false })
await page.cmd("Performance.enable")
await page.set_viewport({ width: 1600, height: 1000 })
await page.goto(BASE + "/app/kurji")
await page.waitFor(`!!document.querySelector(".flow .element, .tip, .main .empty")`, "the room", 60000)
await page.settle(800)
await page.click(".tabs .lens.active .edit")
await page.waitFor(`!!document.querySelector(".split")`, "the split", 15000)
await page.settle(600)

const COUNT = `document.querySelector(".rail .head .count")?.textContent?.trim() ?? ""`
const read = (expr) => page.eval(`JSON.stringify(${expr})`).then((s) => s ?? "null")
const metrics = async () => {
	const m = await page.cmd("Performance.getMetrics")
	const o = Object.fromEntries(m.metrics.map((x) => [x.name, x.value]))
	return { Script: o.ScriptDuration, Layout: o.LayoutDuration, Style: o.RecalcStyleDuration, Task: o.TaskDuration, Layouts: o.LayoutCount }
}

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

for (const [W, H] of SIZES) {
	await page.set_viewport({ width: W, height: H })
	await page.settle(700)
	await quiet()
	await page.settle(500)
	const state = await page.eval(`(() => ({
		cells: document.querySelectorAll(".field .cell").length,
		nodes: document.querySelectorAll(".field *").length,
		gridH: Math.round(document.querySelector(".field .cells")?.getBoundingClientRect().height ?? 0),
		pane: Math.round((document.querySelector(".gridwrap, .main")?.clientHeight) ?? 0),
	}))()`)
	const trials = []
	for (let i = 0; i < 3; i++) {
		await page.eval(`(() => { const el = document.querySelector(".rail .ask .qin"); el.focus(); el.value = ""; el.dispatchEvent(new Event("input", { bubbles: true })); return true })()`)
		await page.settle(350)
		const m0 = await metrics()
		const from = await read(COUNT)
		await page.eval(`${GAPS}; window.__g.begin(${JSON.stringify(COUNT)}, ${JSON.stringify(from)})`)
		await page.cmd("Input.dispatchKeyEvent", { type: "keyDown", text: "g", unmodifiedText: "g", key: "g" })
		await page.cmd("Input.dispatchKeyEvent", { type: "keyUp", key: "g" })
		await page.settle(950)
		const g = await page.eval(`({ max: Math.round(window.__g.max * 10) / 10, frames: window.__g.frames, changed: window.__g.changed })`)
		const m1 = await metrics()
		trials.push({
			max: g.max,
			changed: g.changed,
			script: Math.round((m1.Script - m0.Script) * 1000),
			layout: Math.round((m1.Layout - m0.Layout) * 1000),
			style: Math.round((m1.Style - m0.Style) * 1000),
			task: Math.round((m1.Task - m0.Task) * 1000),
			layouts: m1.Layouts - m0.Layouts,
		})
	}
	console.log(`[${LABEL} ${W}x${H}] cells ${state.cells} nodes ${state.nodes} grid ${state.gridH} pane ${state.pane}`)
	console.log(`   letter trials:`, JSON.stringify(trials))
}
await browser.close()
