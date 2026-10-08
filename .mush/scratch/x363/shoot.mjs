#!/usr/bin/env node
/**
 * **The shoot.** One built tree per arm (`harness.mjs`), one browser per
 * (arm, size), and the surfaces the owner's change is about — the media
 * picker, the emoji picker, the history panel — opened by really clicking the
 * editor's own buttons and read back through the page's own readers.
 *
 * Every byte the page asks for comes over CDP's Fetch domain: a fabricated
 * kurji library (the picker harness's own `fixture.js`, reused) served as SVG
 * posters, `/chunk/history/{id}` and `/chunk/history/{id}/{n}` answered with
 * JSON, and everything else (`file://` incl.) continued. **No server, no
 * port.**
 *
 *   node shoot.mjs after  [--views=phone,desk] [--surfaces=media,emoji,history]
 *   node shoot.mjs before
 *
 * The pose is CSS (`@media (pointer: coarse)` in `Modal.svelte`) and JS
 * (`is_touch$`), so the pointer is emulated through CDP and then asked for in
 * the page's own words (`matchMedia`) — a pose that did not take is visible in
 * the log and in the JSON, never papered over.
 */
import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

import { MANIFEST } from "./src/fixture.js"

const HERE = dirname(fileURLToPath(import.meta.url))
const WORKSPACE = resolve(HERE, "../../..")
const WEB = join(WORKSPACE, "web")
const CDP = join(WEB, "e2e/pixels/cdp.mjs")
const SHOTS = join(HERE, "shots")

const args = process.argv.slice(2)
const pass = args[0] === "after" ? "after" : "before"
const opt = (name, dflt) => {
	const a = args.find((x) => x.startsWith(`--${name}=`))
	return a ? a.slice(name.length + 3) : dflt
}

const SIZES = {
	/** the phone: touch emulation on, and the page's own `is_touch$` must agree */
	phone: { w: 412, h: 915, touch: true },
	/** the desk: a fine pointer that hovers (Chromium must be launched with the
	 *  blink settings `launch({hover: true})` writes, or headless reports
	 *  `hover: none`) */
	desk: { w: 1280, h: 900, touch: false },
}
const VIEWS_WANTED = opt("views", "phone,desk").split(",").filter(Boolean)
const SURFACES = opt("surfaces", "media,emoji,history").split(",").filter(Boolean)

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const log = (...a) => console.error(`[shoot:${pass}]`, ...a)
const rd = (n) => (Number.isFinite(n) ? Math.round(n * 100) / 100 : n)

// The repo's own client, and the flag a `file://` page needs to fetch its own
// sibling assets (the emoji trie) — the picker harness's wrapper, kept.
process.env.PIXELS_CHROME = join(HERE, "chrome-wrapper.sh")
const { launch, open_page, png_size } = await import(CDP)

// ── the bytes: a fabricated kurji poster at the record's own dims ───────
const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;")
const svg_for = (id, m) => {
	const w = m.w || 480
	const h = m.h || 320
	const fs = Math.max(11, Math.round(Math.min(w, h) / 9))
	const pad = Math.round(Math.min(w, h) / 14)
	return Buffer.from(`<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" xmlns="http://www.w3.org/2000/svg">
		<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" stop-color="#9fc0e0"/><stop offset="0.5" stop-color="#3c5a82"/><stop offset="1" stop-color="#16283c"/>
		</linearGradient></defs>
		<rect width="${w}" height="${h}" fill="url(#g)"/>
		<rect x="1" y="1" width="${w - 2}" height="${h - 2}" fill="none" stroke="#ffffff" stroke-width="${Math.max(2, pad / 2)}" opacity="0.9"/>
		<text x="${pad}" y="${pad + fs}" font-family="sans-serif" font-size="${fs}" fill="#ffffff">${esc(m.name ?? id)}</text>
		<text x="${pad}" y="${h - pad}" font-family="sans-serif" font-size="${fs}" fill="#ffffff">${w}×${h}</text>
	</svg>`)
}

// ── the history the panel lists (`GET /chunk/history/{id}[/{n}]`) ───────
const now_s = Math.floor(Date.now() / 1000)
const STEPS = [
	{ n: 0, at: now_s - 90, by: "nina", title: "Trip", bytes: 44, modified: 1 },
	{ n: 1, at: now_s - 900, by: "john", title: "Trip", bytes: 31, modified: 2 },
	{ n: 2, at: now_s - 7200, by: "john", title: "Trip notes", bytes: 18, modified: 3 },
]
const STEP_TEXT = { 0: "# Trip\n\nPack socks\n", 1: "# Trip\n", 2: "# Trip notes\n" }

// ── one (arm, size) ─────────────────────────────────────────────────────
async function run(size_name) {
	const size = SIZES[size_name]
	const { w, h, touch } = size
	const profile = join(HERE, "profiles", `${pass}-${size_name}`)
	rmSync(profile, { recursive: true, force: true })
	const browser = await launch({ profile, hover: !touch })
	const page = await open_page(browser)

	const requests = []
	const answer = async (p, sid) => {
		if (sid !== page.sessionId) return
		const rid = p.requestId
		const url = p.request.url
		const raw = url.startsWith("file://") ? url.slice(7) : url
		const path = raw.split(/[?#]/)[0]
		const method = p.request.method
		const rec = { at: Date.now(), method, url: raw, served: null }
		requests.push(rec)
		const done = (code, type, body) => {
			rec.served = code
			return page.cmd("Fetch.fulfillRequest", {
				requestId: rid,
				responseCode: code,
				responseHeaders: [
					...(type ? [{ name: "content-type", value: type }] : []),
					{ name: "access-control-allow-origin", value: "*" },
				],
				body: body ? Buffer.from(body).toString("base64") : "",
			})
		}
		try {
			const media = /^\/kurji\/kurji\/([^/?#]+)/.exec(path)
			if (media) {
				const id = decodeURIComponent(media[1])
				const m = MANIFEST[id]
				if (!m || m.mode === "none") return void (await done(404))
				if (method === "HEAD") return void (await done(200, "image/svg+xml"))
				return void (await done(200, "image/svg+xml", svg_for(id, m)))
			}
			const one = /^\/chunk\/history\/([^/?#]+)\/(\d+)$/.exec(path)
			if (one) {
				const n = Number(one[2])
				return void (await done(200, "application/json", JSON.stringify(STEP_TEXT[n] ?? "")))
			}
			const list = /^\/chunk\/history\/([^/?#]+)$/.exec(path)
			if (list) return void (await done(200, "application/json", JSON.stringify(STEPS)))
			return void (await page.cmd("Fetch.continueRequest", { requestId: rid }))
		} catch (e) {
			log("answer failed", path, e.message)
		}
	}
	page.conn.on("Fetch.requestPaused", (p, sid) => void answer(p, sid))
	await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*", requestStage: "Request" }] })
	await page.set_viewport({ width: w, height: h, touch })

	const url = `file://${join(WORKSPACE, `.tmp/x363/${pass}/web/apps/chunk/__harness__/dist/entry.html`)}`

	async function until(expr, what, timeout = 20000, step = 25) {
		const end = Date.now() + timeout
		let last
		while (Date.now() < end) {
			try {
				last = await page.eval(expr)
				if (last) return last
			} catch {}
			await sleep(step)
		}
		const errs = await page.eval("window.__errors ?? []").catch(() => [])
		throw new Error(`waited ${timeout}ms for ${what} (last: ${JSON.stringify(last)}; errors: ${JSON.stringify(errs)})`)
	}

	async function shot(name) {
		const out = join(SHOTS, `${pass}-${name}-${w}x${h}.png`)
		const buf = await page.screenshot()
		const px = png_size(buf)
		if (px.width !== w || px.height !== h)
			errors.push(`${size_name}/${name}: PNG is ${px.width}x${px.height}, wanted ${w}x${h}`)
		writeFileSync(out, buf)
		return out.split("/").pop()
	}

	/** A real tap: a touch pair under emulation, a mouse pair otherwise. */
	async function tap(x, y) {
		if (touch) {
			await page.cmd("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y }] })
			await page.cmd("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] })
			return
		}
		await page.cmd("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 })
		await page.cmd("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 })
	}

	async function nav() {
		await page.cmd("Page.navigate", { url })
		await until("window.__ready === true", "the page's own mount")
		await until("!!document.querySelector('.container > button.close')", "the editor's X")
		await sleep(250)
	}

	const records = []
	const errors = []

	for (const surface of SURFACES) {
		const started_at = Date.now()
		const rec = { pass, size: size_name, viewport: { w, h }, touch, surface, errors: [] }
		await nav()
		rec.world = await page.eval("window.__world()")
		rec.page_errors_on_mount = await page.eval("window.__errors ?? []")
		await page.eval(`window.__open(${JSON.stringify(surface)})`)
		await until(`window.__overlay(${JSON.stringify(surface)}) === true`, `${surface} open`)
		await sleep(900) // the listing's first page, the catalog, fonts, a transition

		rec.probe = await page.eval(`window.__probe(${JSON.stringify(surface)})`)
		rec.padding = await page.eval(`window.__padding(${JSON.stringify(surface)})`)
		rec.shot = await shot(surface)

		if (surface === "media") {
			// the selection rule, on real taps
			rec.insert_before = {
				disabled: rec.probe.insert_disabled,
				label: rec.probe.insert_label,
			}
			const t0 = await page.eval(`window.__box(".modal .tile")`)
			if (t0) {
				await tap(t0.cx, t0.cy)
				await sleep(300)
				rec.insert_after_tap = await page.eval(
					`({ disabled: document.querySelector(".modal .insert")?.disabled ?? null, label: document.querySelector(".modal .insert")?.textContent?.trim() ?? null, selected: document.querySelectorAll(".modal .tile.selected").length })`,
				)
				rec.tile_tapped = t0
				// the tap made a selection: put it back so the X's own state is naked
				await tap(t0.cx, t0.cy)
				await sleep(250)
				rec.selected_after_untap = await page.eval(
					`document.querySelectorAll(".modal .tile.selected").length`,
				)
			} else {
				errors.push(`${size_name}/media: no tile to tap`)
			}
			rec.berth = await page.eval("window.__berth()")
			rec.grid_end = await page.eval("window.__grid_end()")
			rec.grid_end_shot = await shot(`${surface}-gridend`)
		}

		if (surface === "media" && pass === "after" && touch) {
			// **The runtime flip**: the pointer changes under the page, no reload.
			const flip = { before: await page.eval("window.__flip()") }
			await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: false })
			await sleep(400)
			flip.off = await page.eval("window.__flip()")
			// the shot is taken **while the pointer is off**: the plate pose, and
			// the picker's own ×, back with no reload
			flip.shot = await shot(`${surface}-flipoff`)
			await page.cmd("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 })
			await sleep(400)
			flip.back = await page.eval("window.__flip()")
			rec.flip = flip
		}

		// ── the tap test: the editor's X, really tapped ─────────────────
		const t = { surface, hit_at_x_centre: null, tap1: null, tap2: null }
		const x0 = await page.eval("window.__x()")
		if (!x0?.box) {
			errors.push(`${size_name}/${surface}: no editor X`)
		} else {
			t.x = x0.box
			t.hit_at_x_centre = await page.eval(`window.__hit(${x0.box.cx}, ${x0.box.cy})`)
			t.hit_chain = await page.eval(`window.__hit_chain(${x0.box.cx}, ${x0.box.cy})`)
			t.under_x = await page.eval("window.__under_x()")
			t.state_before = await page.eval("window.__state()")
			await tap(x0.box.cx, x0.box.cy)
			await sleep(500)
			t.tap1 = {
				state: await page.eval("window.__state()"),
				at: await page.eval(`window.__hit(${x0.box.cx}, ${x0.box.cy})`),
				navigated: await page.eval("globalThis.__navigated ?? []"),
			}
			const x1 = await page.eval("window.__x()")
			if (x1?.box) {
				await tap(x1.box.cx, x1.box.cy)
				await sleep(500)
			}
			t.tap2 = {
				state: await page.eval("window.__state()"),
				at: await page.eval(`window.__hit(${x0.box.cx}, ${x0.box.cy})`),
				navigated: await page.eval("globalThis.__navigated ?? []"),
			}
			rec.tap = t
		}
		rec.requests = requests.filter((r) => r.at > started_at)
		writeFileSync(
			join(SHOTS, `${pass}-${surface}-${w}x${h}.json`),
			JSON.stringify({ ...rec, errors: undefined }, null, 2),
		)
		records.push(rec)
		log(
			`${size_name}/${surface}: x=${JSON.stringify(rec.probe.x && [rec.probe.x.left, rec.probe.x.right])} head_pr=${rec.probe.head_style?.paddingRight} hit=${t.hit_at_x_centre} tap1=${JSON.stringify(t.tap1?.state)} tap2=${JSON.stringify(t.tap2?.state)}`,
		)
	}

	const errs = await page.eval("window.__errors ?? []").catch(() => [])
	if (errs.length) errors.push(`${size_name}: page errors ${JSON.stringify(errs)}`)
	browser.close?.()
	try {
		browser.proc.kill("SIGKILL")
	} catch {}
	return { size: size_name, records, errors }
}

mkdirSync(SHOTS, { recursive: true })
const run_out = { pass, sizes: {}, errors: [] }
for (const v of VIEWS_WANTED) {
	if (!SIZES[v]) throw new Error(`unknown view ${v}`)
	log(`-- ${v} --`)
	const r = await run(v)
	run_out.sizes[v] = r.records
	run_out.errors.push(...r.errors)
}
const file = join(HERE, `run-${pass}.json`)
writeFileSync(file, JSON.stringify(run_out, null, 2))
log("wrote", file)
if (run_out.errors.length) log("ERRORS:", JSON.stringify(run_out.errors, null, 1))
