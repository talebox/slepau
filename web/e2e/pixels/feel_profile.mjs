// scratch (uncommitted): where a drag frame's milliseconds go, in the real room.
//   node web/e2e/pixels/feel_profile.mjs http://chunk.localhost:8123 [size]
import { launch, open_page } from "./cdp.mjs"
import { login } from "./feel_seed.mjs"

const BASE = process.argv[2] ?? "http://chunk.localhost:8123"
const SIZE = process.argv[3] ?? "1600x1000"
const [W, H] = SIZE.split("x").map(Number)
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

const token = await login(BASE, "alice", "alice-pass-1")
const browser = await launch({ profile: "/tmp/wt79-chrome-prof" })
const page = await open_page(browser)
await page.cmd("Network.setCookie", { name: "auth", value: token, url: BASE + "/", path: "/", secure: false })
await page.set_viewport({ width: W, height: H })
await page.goto(BASE + "/app/kurji")
await page.waitFor(`!!document.querySelector(".flow .element, .tip, .main .empty")`, "the room", 60000)
await page.settle(1200)

const facts = await page.eval(`(() => { window.__g = { frames: 0, max: 0, t: performance.now(), gaps: [] }
	const tick = () => { const n = performance.now(); const g = n - window.__g.t; window.__g.t = n; window.__g.frames++
		if (g > window.__g.max) window.__g.max = g; window.__g.gaps.push(Math.round(g * 10) / 10)
		requestAnimationFrame(tick) }
	requestAnimationFrame(tick); return true })()`)

// open the rail
await page.click(".tabs .lens.active .edit")
await page.waitFor(`!!document.querySelector(".rail .modes")`, "the rail", 15000)
await page.settle(400)
// type the word and let the settle land
await page.eval(`(() => { const el = document.querySelector(".rail .ask .qin"); el.focus(); return true })()`)
for (const ch of "guitar") {
	await page.cmd("Input.dispatchKeyEvent", { type: "keyDown", text: ch, unmodifiedText: ch, key: ch })
	await page.cmd("Input.dispatchKeyEvent", { type: "keyUp", key: ch })
	await sleep(40)
}
await sleep(1500)
// words -> bar
await page.click(".rail .corr .modes .m:nth-child(2)")
await page.waitFor(`!document.querySelector(".rail .corr .axis")?.classList.contains("off")`, "the bar", 10000)
await page.settle(500)

const counts = await page.eval(`(() => ({
	cells: document.querySelectorAll(".field .cell").length,
	nodes: document.querySelectorAll(".field *").length,
	media: document.querySelectorAll(".field .cell .near").length,
	facts: document.querySelector(".rail .head .count")?.textContent?.trim(),
	line: document.querySelector(".rail .corr .line")?.textContent?.trim(),
	axis: document.querySelector(".rail .corr .axis")?.getBoundingClientRect().width,
}))()`)
console.log("before drag:", JSON.stringify(counts))

// one drag, profiled
const at = await page.eval(`(() => { const r = document.querySelector(".rail .corr .axis").getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } })()`)
await page.cmd("Profiler.enable")
await page.cmd("Profiler.setSamplingInterval", { interval: 100 })
await page.cmd("Profiler.start")
await page.eval(`window.__g.frames = 0; window.__g.max = 0; window.__g.gaps = []; true`)
const y = at.y + at.h / 2
await page.cmd("Input.dispatchMouseEvent", { type: "mousePressed", x: at.x + at.w * 0.9, y, button: "left", buttons: 1, clickCount: 1 })
for (let i = 1; i <= 24; i++) {
	await page.cmd("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x + at.w * (0.9 - 0.85 * (i / 24)), y, button: "left", buttons: 1 })
	await sleep(16)
}
await page.cmd("Input.dispatchMouseEvent", { type: "mouseReleased", x: at.x + at.w * 0.05, y, button: "left", buttons: 0, clickCount: 1 })
const g = await page.eval(`window.__g`)
const { profile } = await page.cmd("Profiler.stop")
await sleep(300)
const after = await page.eval(`(() => ({
	cells: document.querySelectorAll(".field .cell").length,
	line: document.querySelector(".rail .corr .line")?.textContent?.trim(),
}))()`)
console.log(`drag: ${g.frames} frames, worst gap ${g.max}ms, gaps ${JSON.stringify(g.gaps.slice(-20))}`)
console.log("after drag:", JSON.stringify(after))

// aggregate self time by function
const byId = new Map()
for (const n of profile.nodes) byId.set(n.id, n)
const self = new Map()
const samples = profile.samples ?? []
const deltas = profile.timeDeltas ?? []
for (let i = 0; i < samples.length; i++) {
	const n = byId.get(samples[i])
	if (!n) continue
	const f = n.callFrame
	const key = `${f.functionName || "(anonymous)"} @ ${(f.url || "").replace(/^.*\//, "")}:${(f.lineNumber ?? 0) + 1}`
	self.set(key, (self.get(key) ?? 0) + (deltas[i] ?? 0))
}
const total = [...self.values()].reduce((a, b) => a + b, 0)
console.log(`profile: ${Math.round(total / 1000)}ms of samples across ${self.size} frames`)
for (const [k, v] of [...self.entries()].sort((a, b) => b[1] - a[1]).slice(0, 28))
	console.log(`  ${(v / 1000).toFixed(1).padStart(8)}ms  ${((v / total) * 100).toFixed(1).padStart(5)}%  ${k}`)

await browser.close()
