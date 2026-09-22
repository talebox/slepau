#!/usr/bin/env node
/**
 * feel — the latency and clunk driver behind `docs/ui/audit_feel.md`.
 *
 * **This file is audit scaffolding, not committed code.** It is the pixels
 * lane's harness (`cdp.mjs`, `seed.mjs`, `stack.nu`'s `--services`) grown the
 * instruments the audit needed: a `performance.now()` timer around real
 * gestures, Resource Timing per gesture, per-door latency measured from node,
 * and the clipping sweep at four widths. Its numbers land in the main
 * checkout's `.tmp/pixels/feel/<flow>/` beside PNGs, so a person can read the
 * pictures and re-run the numbers.
 *
 *   node web/e2e/pixels/feel.mjs --flow small --count 12  --keep-stack
 *   node web/e2e/pixels/feel.mjs --base http://chunk.localhost:8123 \
 *        --flow large --count 1077 --skip 12
 *
 * It builds the worktree's bundle, raises its own stack (auth, chunk, kurji,
 * lanli), logs in as alice, seeds through kurji's upload door, drives a real
 * headless chromium, writes `<checkpoint>-<size>.png` + `measurements.json`
 * per flow, and takes the stack down again (unless `--keep-stack`).
 */
import { spawnSync } from "node:child_process"
import { mkdirSync, writeFileSync } from "node:fs"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"
import { launch, open_page, png_size } from "./cdp.mjs"
import { WORD, login, seed } from "./feel_seed.mjs"

const ROOT = resolve(fileURLToPath(new URL("../../../", import.meta.url)))
/** The main checkout, so a reaped worktree cannot take the evidence. */
const MAIN = (() => {
	const r = spawnSync("git", ["rev-parse", "--git-common-dir"], { cwd: ROOT, encoding: "utf8" })
	const d = resolve(ROOT, (r.stdout || ".git").trim())
	return d.endsWith("/.git") ? dirname(d) : d
})()

const ROOM = "/app/kurji"
const DEFAULT_SIZES = "1600x1000,1100x800,390x844,320x844"
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

// ── the in-page instrument ──────────────────────────────────────────────
//
// `begin()` starts a clock and a MutationObserver; the settle is the moment
// of the **last** mutation before the tree went quiet for two frames — i.e.
// when the screen stopped changing, on the page's own clock. Frames and the
// worst inter-frame gap are counted for the same window (what a drag feels).

const FEEL_JS = `(() => {
	if (window.__feel) return true
	const f = {
		label: "", t0: 0, last: 0, quiet: null, obs: null, raf: 0,
		frames: 0, maxframe: 0, frame_t: 0, marks: {}, expr: null, from: null, changed: null,
		begin(label, expr) {
			this.label = label || ""
			this.t0 = performance.now()
			this.last = this.t0
			this.frame_t = this.t0
			this.quiet = null
			this.frames = 0
			this.maxframe = 0
			this.marks = {}
			this.changed = null
			this.expr = expr || null
			this.from = expr ? JSON.stringify(this.sample()) : null
			if (this.obs) this.obs.disconnect()
			this.obs = new MutationObserver(() => { this.last = performance.now() })
			this.obs.observe(document.body, { subtree: true, childList: true, attributes: true, characterData: true })
			const tick = () => {
				const now = performance.now()
				this.frames++
				const gap = now - this.frame_t
				if (gap > this.maxframe) this.maxframe = gap
				this.frame_t = now
				if (this.changed == null && this.expr && JSON.stringify(this.sample()) !== this.from) this.changed = now
				if (now - this.last > 40) { this.quiet = this.last; this.obs.disconnect(); this.obs = null; return }
				this.raf = requestAnimationFrame(tick)
			}
			this.raf = requestAnimationFrame(tick)
		},
		sample() {
			try { return eval(this.expr) } catch (e) { return null }
		},
		mark(name) { this.marks[name] = Math.round((performance.now() - this.t0) * 10) / 10 },
		result() {
			const r = (n) => (n == null ? null : Math.round(n * 10) / 10)
			return {
				settle_ms: r(this.quiet == null ? null : this.quiet - this.t0),
				changed_ms: r(this.changed == null ? null : this.changed - this.t0),
				frames: this.frames,
				max_frame_ms: r(this.maxframe),
				marks: this.marks,
			}
		},
	}
	window.__feel = f
	return true
})()`

/** Arm the boot clock: the first paint where a room tile (or a state) exists. */
const boot_js = (sel) => `(() => {
	window.__boot = { at: null, tries: 0, t0: performance.now() }
	const check = () => {
		if (document.querySelector(${JSON.stringify(sel)})) { window.__boot.at = performance.now(); return }
		if (++window.__boot.tries > 6000) return
		requestAnimationFrame(check)
	}
	requestAnimationFrame(check)
})()`

const BOOT_SEL = ".flow .element, .tip, .flow ~ .scroll-hint, .main .empty"

// ── the numbers a checkpoint is about (shoot.mjs's list, grown) ──────────

const NAMED = [
	".rail", ".drawer", ".split", ".gridwrap", ".main",
	".tabs", ".nav-row", ".tools", ".tabs .lens.active", ".tabs .lens.active .edit",
	".rail .head", ".rail .head .name", ".rail .head .pose", ".rail .head .close",
	".rail .ask", ".rail .ask .qin", ".rail .ask .tok", ".rail .ask .tok .tw", ".rail .ask .tok .tx", ".rail .sections", ".rail .scroll",
	".rail .corr", ".rail .corr .modes", ".rail .corr .m", ".rail .corr .m.on",
	".rail .corr .axis", ".rail .corr .cut", ".rail .corr .line",
	".modes", ".modes .shape", ".modes .clear",
	".flow", ".flow .element", ".flow .element .t-name", ".flow .element img",
	".lightbox", ".field-bar", ".field-bar .fb-line",
]

const measure_js = `(() => {
	const px = (n) => Math.round(n * 10) / 10
	const box = (el) => {
		const r = el.getBoundingClientRect()
		return { x: px(r.x), y: px(r.y), w: px(r.width), h: px(r.height), right: px(r.right), bottom: px(r.bottom) }
	}
	const th = (el) => (el.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 90)
	const doc = document.documentElement
	const named = {}
	for (const sel of ${JSON.stringify(NAMED)}) {
		const el = document.querySelector(sel)
		if (!el) continue
		const cs = getComputedStyle(el)
		named[sel] = { ...box(el), scrollW: el.scrollWidth, clientW: el.clientWidth,
			overflowX: cs.overflowX, textOverflow: cs.textOverflow, whiteSpace: cs.whiteSpace,
			fontSize: cs.fontSize, fontColor: cs.color, background: cs.backgroundColor,
			borderColor: cs.borderColor, opacity: cs.opacity, filter: cs.filter,
			height: cs.height, text: th(el) }
	}
	// Anything whose own words are wider than its box, minus the three honest
	// reasons (it scrolls, it ellipsises, it is a form control under a caret).
	const clips = []
	const svg_ns = "http://www.w3.org/2000/svg"
	for (const el of document.querySelectorAll("body *")) {
		if (el.namespaceURI === svg_ns) continue
		if (["INPUT", "TEXTAREA", "SELECT", "IMG", "CANVAS", "VIDEO"].includes(el.tagName)) continue
		if (el.clientWidth <= 0 || el.scrollWidth <= el.clientWidth + 1) continue
		const cs = getComputedStyle(el)
		const cls = [...el.classList].slice(0, 3).join(".")
		clips.push({ el: el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") + (cls ? "." + cls : ""),
			scrollW: el.scrollWidth, clientW: el.clientWidth, overflowX: cs.overflowX,
			textOverflow: cs.textOverflow, whiteSpace: cs.whiteSpace, h: px(el.getBoundingClientRect().height), text: th(el).slice(0, 60) })
	}
	return {
		viewport: { innerW: innerWidth, innerH: innerHeight, dpr: devicePixelRatio },
		doc: { clientW: doc.clientWidth, scrollW: doc.scrollWidth, overflowX: doc.scrollWidth - doc.clientWidth,
			clientH: doc.clientHeight, scrollH: doc.scrollHeight, overflowY: doc.scrollHeight - doc.clientHeight },
		named, clips,
	}
})()`

// ── page verbs ──────────────────────────────────────────────────────────

async function begin(page, label, expr) {
	await page.eval(`${FEEL_JS}; window.__feel.begin(${JSON.stringify(label)}, ${expr ? JSON.stringify(expr) : "null"})`)
	await page.eval(`performance.setResourceTimingBufferSize(4000); performance.clearResourceTimings(); true`)
}
async function result(page, { timeout = 3000 } = {}) {
	const until = Date.now() + timeout
	for (;;) {
		const r = await page.eval(`window.__feel.result()`)
		if (r?.settle_ms != null || Date.now() > until) return r
		if (r?.changed_ms != null && Date.now() > until - timeout + 600) return r
		await sleep(40)
	}
}
/** The resource entries since the last `begin` — the asks one gesture made. */
async function asks(page) {
	return page.eval(`performance.getEntriesByType("resource").map((e) => ({
		path: (() => { try { const u = new URL(e.name); return u.pathname + u.search } catch { return e.name } })(),
		init: e.initiatorType, start: Math.round(e.startTime * 10) / 10, ms: Math.round(e.duration * 10) / 10,
		bytes: e.transferSize, body: e.encodedBodySize, status: e.responseStatus ?? null }))`)
}
/** One gesture: arm, do it, wait for the tree to go quiet, collect the asks. */
async function gesture(page, label, fn, opts = {}) {
	await begin(page, label, opts.expr)
	await fn()
	const r = await result(page, opts)
	return { ...r, asks: await asks(page) }
}
async function type_char(page, ch) {
	await page.cmd("Input.dispatchKeyEvent", { type: "keyDown", text: ch, unmodifiedText: ch, key: ch })
	await page.cmd("Input.dispatchKeyEvent", { type: "keyUp", key: ch })
}
async function drag(page, sel, from, to, steps = 12) {
	const at = await page.eval(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return null
		const r = el.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height } })()`)
	if (!at) throw new Error(`drag: no ${sel}`)
	const y = at.y + at.h / 2
	await page.cmd("Input.dispatchMouseEvent", { type: "mousePressed", x: at.x + at.w * from, y, button: "left", buttons: 1, clickCount: 1 })
	for (let i = 1; i <= steps; i++) {
		await page.cmd("Input.dispatchMouseEvent", { type: "mouseMoved", x: at.x + at.w * (from + ((to - from) * i) / steps), y, button: "left", buttons: 1 })
		await sleep(16)
	}
	await page.cmd("Input.dispatchMouseEvent", { type: "mouseReleased", x: at.x + at.w * to, y, button: "left", buttons: 0, clickCount: 1 })
}

// ── the doors, timed from node ──────────────────────────────────────────

async function door(base, path, { method = "GET", body, token, n = 5, gap = 0 } = {}) {
	const out = []
	for (let i = 0; i < n; i++) {
		const t0 = performance.now()
		let status = 0
		let bytes = 0
		try {
			const r = await fetch(base + path, {
				method,
				headers: { cookie: `auth=${token}`, ...(body ? { "content-type": "application/json" } : {}) },
				...(body ? { body: JSON.stringify(body) } : {}),
			})
			status = r.status
			const t = await r.text()
			bytes = t.length
		} catch (e) {
			status = -1
		}
		out.push({ status, ms: Math.round((performance.now() - t0) * 10) / 10, bytes })
		if (gap) await sleep(gap)
	}
	const ok = out.filter((o) => o.status === 200)
	const ms = ok.map((o) => o.ms).sort((a, b) => a - b)
	const by = ok.map((o) => o.bytes).sort((a, b) => a - b)
	return {
		n, statuses: [...new Set(out.map((o) => o.status))],
		ms_med: ms.length ? ms[Math.floor(ms.length / 2)] : null,
		ms_min: ms[0] ?? null, ms_max: ms[ms.length - 1] ?? null,
		bytes_med: by.length ? by[Math.floor(by.length / 2)] : null,
		raw: out,
	}
}

// ── nu: build, stack up/down ────────────────────────────────────────────

const nu_str = (s) => {
	if (s.includes("'")) throw new Error(`cannot hand a quote to nu: ${s}`)
	return `'${s}'`
}
function nu(script, what) {
	const r = spawnSync("nu", ["-c", script], { cwd: ROOT, encoding: "utf8", maxBuffer: 256 * 1024 * 1024 })
	if (r.status !== 0) throw new Error(`${what} failed (${r.status}):\n${r.stdout ?? ""}\n${r.stderr ?? ""}`)
	return r.stdout
}
function build_web() {
	const out = nu("source scripts/source.nu\nbuild web", "build web")
	console.log(`[feel] ${out.trim().split("\n").slice(-2).join(" | ")}`)
}
function stack_up(dir, label, seedstr, services) {
	const out = nu(
		[
			"source scripts/source.nu",
			`stack up --dir ${nu_str(dir)} --label ${nu_str(label)} --seed ${nu_str(seedstr)} --services ${nu_str(services)}`,
			"| to json -r",
		].join("\n"),
		"stack up"
	)
	return JSON.parse(out.trim().split("\n").filter((l) => l.trim()).pop())
}
function stack_down(dir) {
	nu(`source scripts/source.nu\nstack down --dir ${nu_str(dir)}`, "stack down")
}

// ── the flow ────────────────────────────────────────────────────────────

async function shoot(page, dir, checkpoint, size, t) {
	const m = await page.eval(measure_js)
	const png = await page.screenshot()
	png_size(png)
	writeFileSync(join(dir, `${checkpoint}-${size.name}.png`), png)
	const clips = m.clips.filter((c) => c.textOverflow !== "ellipsis" && !["auto", "scroll"].includes(c.overflowX))
	const visible = clips.filter((c) => c.h > 0)
	t[`${checkpoint}-${size.name}`] = { ...m, clips_n: visible.length }
	console.log(
		`[feel]   ${checkpoint}-${size.name}: doc ${m.doc.scrollW}/${m.doc.clientW}; clips ${visible.length}` +
			(visible.length ? ": " + visible.slice(0, 4).map((c) => `${c.el}(${c.scrollW}>${c.clientW}) "${c.text.slice(0, 26)}"`).join(" | ") : "")
	)
	return visible
}

async function drive(page, size, dir, t) {
	const clips_seen = {}
	await page.set_viewport(size)
	await page.goto(BASE + ROOM)
	// ── boot: to the first tile (or the room's own state)
	await page.waitFor(`!!window.__boot && (window.__boot.at != null || window.__boot.tries > 5900)`, "the room's first paint", 90000)
	const boot = await page.eval(`(() => { const n = performance.getEntriesByType("navigation")[0] || {}
		const b = window.__boot || {}
		return { tiles_ms: b.at, dcl: n.domContentLoadedEventEnd, load: n.loadEventEnd, ttfb: n.responseStart,
			domInteractive: n.domInteractive, res: performance.getEntriesByType("resource").length } })()`)
	const boot_asks = await asks(page)
	t.boot = { ...boot, asks: boot_asks }
	console.log(`[feel]   boot-${size.name}: grid at ${Math.round(boot.tiles_ms)}ms (dcl ${Math.round(boot.dcl)} load ${Math.round(boot.load)}), ${boot_asks.length} resources`)
	await page.settle(400)
	clips_seen.browse = await shoot(page, dir, "browse", size, t)

	// ── into the lightbox from browse (the walk): a tile of the flow
	if (await page.eval(`!!document.querySelector(".flow .element.clickable")`)) {
		await page.eval(`(() => { window.__walk = { t0: performance.now(), at: null }
			const tick = () => { if (document.querySelector(".lightbox")) { window.__walk.at = performance.now(); return }
				if (performance.now() - window.__walk.t0 > 20000) return
				requestAnimationFrame(tick) }
			requestAnimationFrame(tick)
			performance.clearResourceTimings()
			return true })()`)
		await page.click(".flow .element.clickable")
		await page.waitFor(`window.__walk.at != null || performance.now() - window.__walk.t0 > 20000`, "the lightbox", 22000)
		const walk_ms = await page.eval(`Math.round((window.__walk.at - window.__walk.t0) * 10) / 10`)
		const walk_asks = await asks(page)
		t.walk = { ms: walk_ms, asks: walk_asks }
		console.log(`[feel]   walk-${size.name}: lightbox at ${walk_ms}ms, ${walk_asks.length} asks — ${walk_asks.slice(0, 5).map((a) => `${a.path.split("?")[0]}(${a.ms}ms)`).join(", ")}`)
		await page.settle(600)
		await shoot(page, dir, "walk", size, t)
		await page.eval(`window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); true`)
		await sleep(500)
		await shoot(page, dir, "back", size, t)
	}

	// ── switch a tab (a different card)
	const tab_sel = ".tabs .lens:not(.plus)"
	const has_tab = await page.eval(`document.querySelectorAll(${JSON.stringify(tab_sel)}).length > 1`)
	if (has_tab) {
		t.tab = await gesture(page, "tab", () => page.eval(`(() => { const els = document.querySelectorAll(".tabs .lens"); const el = [...els].find((e) => !e.classList.contains("active")); el.click(); return true })()`), { expr: `document.querySelector(".tabs .lens.active")?.textContent?.trim()` })
		console.log(`[feel]   tab-${size.name}: ${t.tab.settle_ms}ms, ${t.tab.asks.length} asks`)
		await page.settle(400)
		await shoot(page, dir, "tab", size, t)
		await page.eval(`history.back(); true`)
		await page.waitFor(`!!document.querySelector(".tabs .lens.active")`, "the library back", 10000)
		await page.settle(400)
	}

	// ── open the rail (the pencil)
	t.rail_open = await gesture(page, "rail", () => page.click(".tabs .lens.active .edit"), { expr: `!!document.querySelector(".rail .modes")` })
	await page.waitFor(`!!document.querySelector(".rail .modes")`, "the rail", 15000)
	console.log(`[feel]   rail-${size.name}: ${t.rail_open.settle_ms}ms, ${t.rail_open.asks.length} asks`)
	await page.settle(500)
	clips_seen.rail = await shoot(page, dir, "rail", size, t)

	// ── type one letter (the local path only: the settle is 300ms later)
	await page.eval(`(() => { const el = document.querySelector(".rail .ask .qin"); el.focus(); el.value = ""; el.dispatchEvent(new Event("input", { bubbles: true })); return true })()`)
	await page.settle(400)
	t.type1 = await gesture(page, "type1", () => type_char(page, "g"), { expr: `document.querySelector(".rail .head .count")?.textContent?.trim()` })
	t.type1.value = await page.eval(`document.querySelector(".rail .ask .qin").value`)
	console.log(`[feel]   type1-${size.name}: ${t.type1.settle_ms}ms, ${t.type1.asks.length} asks, ${t.type1.frames} frames (value '${t.type1.value}')`)
	await page.settle(400)
	await shoot(page, dir, "type1", size, t)

	// ── type the word, then let the settle land (the members ask)
	await page.eval(`(() => { const el = document.querySelector(".rail .ask .qin"); el.value = ""; el.dispatchEvent(new Event("input", { bubbles: true })); el.focus(); return true })()`)
	await begin(page, "settle", `document.querySelector(".rail .head .count")?.textContent?.trim()`)
	for (const ch of WORD) {
		await type_char(page, ch)
		await sleep(35)
	}
	await page.eval(`window.__feel.mark("last_key")`)
	const settle = await result(page, { timeout: 20000 })
	t.typed = { ...settle, asks: await asks(page), line: await page.eval(`document.querySelector(".rail .corr .line")?.textContent?.trim() ?? null`) }
	console.log(
		`[feel]   typed-${size.name}: quiet ${settle.settle_ms}ms after the first key ` +
			`(${settle.marks.last_key}ms after the last): ${t.typed.asks.length} asks — ` +
			t.typed.asks.map((a) => `${a.path.split("?")[0]}(${a.ms}ms)`).join(", ") + ` line "${t.typed.line}"`
	)
	await page.settle(600)
	clips_seen.typed = await shoot(page, dir, "typed", size, t)

	// ── words -> bar (local: the set already landed)
	t.bar = await gesture(page, "bar", () => page.click(".rail .corr .modes .m:nth-child(2)"), { expr: `!document.querySelector(".rail .corr .axis")?.classList.contains("off")` })
	await page.waitFor(`!!document.querySelector(".rail .corr .axis:not(.off)")`, "the bar side", 10000)
	console.log(`[feel]   bar-${size.name}: ${t.bar.settle_ms}ms, ${t.bar.asks.length} asks`)
	await page.settle(400)
	clips_seen.bar = await shoot(page, dir, "bar", size, t)

	// ── drag the cut (no requests may leave; the grid behind is populated)
	t.drag = await gesture(page, "drag", () => drag(page, ".rail .corr .axis", 0.9, 0.05), { timeout: 5000, expr: `document.querySelector(".rail .corr .cut")?.style.left` })
	t.drag.line = await page.eval(`document.querySelector(".rail .corr .line")?.textContent?.trim() ?? null`)
	console.log(`[feel]   drag-${size.name}: ${t.drag.settle_ms}ms settle, ${t.drag.frames} frames, worst gap ${t.drag.max_frame_ms}ms, ${t.drag.asks.length} asks, line "${t.drag.line}"`)
	await shoot(page, dir, "cut", size, t)

	// ── keep a second word: the ask row with chips + the `and…` placeholder
	// (the owner's own pose: `guitar | cheese × | and…`)
	const enter = async () => {
		for (const type of ["keyDown", "keyUp"])
			await page.cmd("Input.dispatchKeyEvent", { type, key: "Enter", code: "Enter", windowsVirtualKeyCode: 13, nativeVirtualKeyCode: 13 })
	}
	await page.eval(`document.querySelector(".rail .ask .qin").focus(); true`)
	await enter()
	await page.settle(200)
	for (const ch of "cheese") {
		await type_char(page, ch)
		await sleep(30)
	}
	await enter()
	await page.settle(800)
	t.ask3 = { asks: await asks(page), terms: await page.eval(`[...document.querySelectorAll(".rail .ask .tok")].map((e) => e.textContent.trim())`) }
	console.log(`[feel]   ask3-${size.name}: terms ${JSON.stringify(t.ask3.terms)}, ${t.ask3.asks.length} asks`)
	clips_seen.ask3 = await shoot(page, dir, "ask3", size, t)

	// ── the rail closed again
	t.rail_close = await gesture(page, "rail_close", () => page.click(".tabs .lens.active .edit"), { expr: `!document.querySelector(".rail")` })
	console.log(`[feel]   rail_close-${size.name}: ${t.rail_close.settle_ms}ms, ${t.rail_close.asks.length} asks`)
	await page.settle(300)

	// ── the field pose (phones only)
	if (size.phone && (await page.eval(`!!document.querySelector(".rail .head .pose")`))) {
		await page.click(".tabs .lens.active .edit")
		await page.settle(300)
		t.field = await gesture(page, "field", () => page.click(".rail .head .pose"), { expr: `!!document.querySelector(".field-bar")` })
		await page.settle(400)
		clips_seen.field = await shoot(page, dir, "field", size, t)
		console.log(`[feel]   field-${size.name}: ${t.field.settle_ms}ms`)
	}
	t.clips = clips_seen
}

// ── arguments, stack, run ───────────────────────────────────────────────

function args(argv) {
	const out = { flow: "small", sizes: DEFAULT_SIZES, user: "alice", pass: "alice-pass-1", services: "auth,chunk,kurji,lanli" }
	for (let i = 0; i < argv.length; i++) {
		const a = argv[i]
		const take = () => argv[++i]
		if (a === "--flow") out.flow = take()
		else if (a === "--sizes") out.sizes = take()
		else if (a === "--count") out.count = +take()
		else if (a === "--skip") out.skip = +take()
		else if (a === "--out") out.out = resolve(take())
		else if (a === "--base") out.base = take()
		else if (a === "--dir") out.dir = take()
		else if (a === "--user") out.user = take()
		else if (a === "--pass") out.pass = take()
		else if (a === "--keep-stack") out.keep = true
		else if (a === "--motion") out.motion = true
		else if (a === "--help") {
			console.log("usage: node web/e2e/pixels/feel.mjs [--flow small] [--count 12] [--skip 0]\n" +
				"       [--sizes 1600x1000,1100x800,390x844,320x844] [--out dir] [--base url]\n" +
				"       [--dir stack-home] [--user alice] [--pass …] [--keep-stack]")
			process.exit(0)
		} else throw new Error(`unknown argument: ${a}`)
	}
	out.out = out.out || join(MAIN, ".tmp/pixels/feel")
	out.sizes_parsed = out.sizes.split(",").map((s) => {
		const m = /^(\d+)x(\d+)$/.exec(s.trim())
		if (!m) throw new Error(`--sizes wants WxH pairs, got '${s}'`)
		return { name: `${m[1]}x${m[2]}`, width: +m[1], height: +m[2], phone: +m[1] <= 56 * 16 }
	})
	return out
}

const opts = args(process.argv.slice(2))
let BASE = opts.base
let stack = null
let browser = null
const dir = join(opts.out, opts.flow)
mkdirSync(dir, { recursive: true })
const measurements = {
	flow: opts.flow, base: null, started: new Date().toISOString(),
	count: opts.count ?? null, skip: opts.skip ?? 0, sizes: opts.sizes, shots: {}, doors: {}, corpus: null,
}

try {
	if (!BASE) {
		build_web()
		const home = opts.dir || join(ROOT, ".tmp/pixels/feel-stack")
		console.log(`[feel] stack up (${home})…`)
		stack = stack_up(home, "feel", `${opts.user}:${opts.pass}`, opts.services)
		BASE = stack.node
		console.log(`[feel] stack up at ${BASE} (shift dir ${stack.dir})`)
	}
	measurements.base = BASE
	const token = await login(BASE, opts.user, opts.pass)
	console.log(`[feel] logged in as ${opts.user}`)

	if (opts.count) {
		const summary = await seed({ base: BASE, token, count: opts.count, skip: opts.skip, log: (l) => console.log(`[feel] ${l}`) })
		measurements.corpus = summary
		console.log(`[feel] corpus: ${summary.records} landed this run, ${summary.facts} facts, ${summary.vectors} vectors, ${summary.scored} scored for '${WORD}'`)
	}

	// the doors, timed from node (the server's own cost at this corpus size)
	// a record with no picture: the shelf's poster ask on it is the known 400
	const facts_page = await fetch(`${BASE}/kurji/facts/mine?limit=5000`, { headers: { cookie: `auth=${token}` } }).then((r) => r.json())
	const md_id = (facts_page?.rows ?? []).find((r) => String(r.name ?? "").endsWith(".md"))?.id ?? null
	measurements.doors = {
		facts_mine: await door(BASE, "/kurji/facts/mine?limit=5000", { token, n: 5 }),
		marks: await door(BASE, "/lanli/marks", { token, n: 5, gap: 100 }),
		places: await door(BASE, "/kurji/facts/places?limit=5000", { token, n: 5 }),
		stats: await door(BASE, "/lanli/stats", { token, n: 5, gap: 150 }),
		members: await door(BASE, "/lanli/members", {
			token, method: "POST", n: 4, gap: 300,
			body: { filters: [{ near: { seed: { type: "word", value: WORD }, threshold: 0 } }] },
		}),
	}
	if (md_id) measurements.doors.poster_no_picture = await door(BASE, `/kurji/kurji/${md_id}?type=image/webp&max=500_2`, { token, n: 3, gap: 100 })
	const pic_id = (facts_page?.rows ?? []).find((r) => String(r.name ?? "").endsWith(".png"))?.id ?? null
	if (pic_id) measurements.doors.poster_picture = await door(BASE, `/kurji/kurji/${pic_id}?type=image/webp&max=500_2`, { token, n: 3, gap: 100 })
	console.log(`[feel] doors: ${JSON.stringify(Object.fromEntries(Object.entries(measurements.doors).map(([k, v]) => [k, `${v.statuses} ${v.ms_med}ms ${v.bytes_med}B`])))}`)

	browser = await launch({ profile: join(ROOT, ".tmp/pixels/.chrome-profile") })
	const page = await open_page(browser)
	await page.cmd("Network.setCookie", { name: "auth", value: token, url: BASE + "/", path: "/", secure: false })
	await page.cmd("Page.addScriptToEvaluateOnNewDocument", { source: FEEL_JS })
	await page.cmd("Page.addScriptToEvaluateOnNewDocument", { source: boot_js(BOOT_SEL) })
	if (opts.motion) {
		// the owner's own box does not run reduced motion: transitions on
		await page.cmd("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] })
		console.log("[feel] motion on (no reduced-motion emulation)")
	}

	for (const size of opts.sizes_parsed) {
		const t = {}
		try {
			await drive(page, size, dir, t)
		} catch (e) {
			t.error = String(e.message || e)
			console.error(`[feel]   ! ${size.name}: ${t.error}`)
		}
		measurements.shots[size.name] = t
	}

	measurements.finished = new Date().toISOString()
	writeFileSync(join(dir, "measurements.json"), JSON.stringify(measurements, null, "\t") + "\n")
	console.log(`[feel] numbers: ${join(dir, "measurements.json")}`)
} finally {
	if (browser) await browser.close()
	if (stack && !opts.keep) {
		console.log("[feel] stack down")
		try {
			stack_down(stack.dir)
		} catch (e) {
			console.error(`[feel] stack down failed — a lane may still be up:\n${e.message}`)
			process.exitCode = 1
		}
	} else if (stack && opts.keep) {
		console.log(`[feel] --keep-stack: ${BASE} is still up (dir ${stack.dir})`)
	}
}
