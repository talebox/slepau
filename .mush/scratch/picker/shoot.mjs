#!/usr/bin/env node
/**
 * **The shoot.** One built tree per pass (`harness.mjs`), one browser per
 * (pass, view), and the states the picker has to answer for, driven through
 * the repo's own CDP client (`web/e2e/pixels/cdp.mjs`) over `file://` only —
 * no server, no port.
 *
 * Every `/kurji/kurji/<id>` ask the page makes is answered here through CDP's
 * Fetch domain: a PNG at the record's own dims (a poster), an SVG for a
 * vector, a `202 + Retry-After` for one chosen id (the "not yet" path
 * `Media.svelte::on_error` reads), a bare `404` for another (the failure
 * path), and a `404` for the kinds the box cannot picture — all of it
 * modelled on `slepau/kurji/src/ends.rs`'s media door.
 *
 *   node shoot.mjs after  [--views=412x915,1280x900] [--states=…]
 *   node shoot.mjs before
 *
 * The `reserve` state is the reservation check: the poster bytes are held
 * ~700 ms, every tile's box is recorded the moment the grid exists and again
 * once the pictures are up, and the two lists are compared.
 */
import { createRequire } from "node:module"
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { dirname, join, resolve } from "node:path"
import { fileURLToPath } from "node:url"

import { LAKE_WORDS, MANIFEST, RECORDS, SEEDS } from "./src/fixture.js"

/** What the box's own substring rule must answer for `lake` over the library. */
const LAKE_HITS = RECORDS.filter((r) =>
	`${r.name} ${r.id}`.toLowerCase().includes(LAKE_WORDS.toLowerCase())
).length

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
const VIEWS = opt("views", "412x915,1280x900")
	.split(",")
	.map((s) => s.split("x").map(Number))
const ONLY = opt("states", "")
const DELAY = Number(opt("delay", "700"))

/** A view's own pose: a coarse pointer at 412 (a phone), a fine one at 1280.
 *  `--touch=1|0` overrides it, so one size can be shot in both poses. The
 *  pose is CSS (`@media (pointer: coarse)`), so it is emulated through CDP and
 *  then read back out of the page (`matchMedia`) — see `run()`. */
const TOUCH = opt("touch", "")
const touch_of = (v) => (TOUCH ? TOUCH === "1" : v[0] < 768)

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const log = (...a) => console.error(`[shoot:${pass}]`, ...a)

process.env.PIXELS_CHROME = join(HERE, "chrome-wrapper.sh")
const { launch, open_page } = await import(CDP)

// ── the bytes ────────────────────────────────────────────────────────────
const require = createRequire(join(WEB, "package.json"))
const sharp = require("sharp")
const cache = new Map()
/** A stand-in poster that tells the truth about itself: the record's own dims,
 *  a drawn border, and a vertical wash so the *top* and the *bottom* of the
 *  picture are telling apart — which is the only way a crop rule (`crop-top`)
 *  or an `object-fit` choice can be judged from a screenshot. */
const png = async (id, w, h, name) => {
	if (!cache.has(id)) {
		const label = String(name ?? id).replace(/&/g, "&amp;").replace(/</g, "&lt;")
		const fs = Math.max(9, Math.round(Math.min(w, h) / 9))
		const pad = Math.round(Math.min(w, h) / 18)
		const svg = `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" xmlns="http://www.w3.org/2000/svg">
			<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1">
				<stop offset="0" stop-color="#9fc0e0"/><stop offset="0.5" stop-color="#3c5a82"/><stop offset="1" stop-color="#16283c"/>
			</linearGradient></defs>
			<rect width="${w}" height="${h}" fill="url(#g)"/>
			<rect x="1" y="1" width="${w - 2}" height="${h - 2}" fill="none" stroke="#ffffff" stroke-width="${Math.max(2, pad)}" opacity="0.9"/>
			<text x="${pad * 2}" y="${pad * 2 + fs}" font-family="sans-serif" font-size="${fs}" fill="#ffffff">${label}</text>
			<text x="${pad * 2}" y="${h - pad * 2}" font-family="sans-serif" font-size="${fs}" fill="#ffffff">${w}×${h}</text>
		</svg>`
		cache.set(id, await sharp(Buffer.from(svg)).png().toBuffer())
	}
	return cache.get(id)
}
const svg_of = (w, h) =>
	Buffer.from(
		`<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" xmlns="http://www.w3.org/2000/svg"><rect width="${w}" height="${h}" fill="#7a5c2e"/><path d="M0 ${h * 0.7} L ${w * 0.35} ${h * 0.3} L ${w * 0.6} ${h * 0.6} L ${w} ${h * 0.25} L ${w} ${h} L 0 ${h} Z" fill="#e8dcc0"/></svg>`
	)

async function bytes_for(id, manifest, method) {
	if (method === "HEAD") {
		return {
			code: 200,
			type: manifest.mode === "svg" ? "image/svg+xml" : "image/png",
			body: "",
			length: manifest.w * manifest.h,
		}
	}
	if (manifest.mode === "svg") {
		const b = svg_of(manifest.w, manifest.h)
		return { code: 200, type: "image/svg+xml", body: b.toString("base64") }
	}
	const b = await png(id, manifest.w, manifest.h, manifest.name)
	return { code: 200, type: "image/png", body: b.toString("base64") }
}

// ── one page, one pass ───────────────────────────────────────────────────
async function run(pass, view, states) {
	const [w, h] = view
	const touch = touch_of(view)
	const profile = join(HERE, "profiles", `${pass}-${w}x${h}`)
	rmSync(profile, { recursive: true, force: true })
	const browser = await launch({ profile })
	const page = await open_page(browser)

	/** Per-navigation state: how many GETs each id has taken, and the delay. */
	let cfg = { delay: 0, gets: new Map() }
	const answer = async (p, sid) => {
		if (sid !== page.sessionId) return
		const rid = p.requestId
		const url = p.request.url
		const path = (url.startsWith("file://") ? url.slice(7) : url).split(/[?#]/)[0]
		const m = /^\/kurji\/kurji\/([^/?#]+)/.exec(path)
		if (!m) {
			page.cmd("Fetch.continueRequest", { requestId: rid }).catch(() => {})
			return
		}
		const id = decodeURIComponent(m[1])
		const manifest = MANIFEST[id]
		const method = p.request.method
		const done = (r) =>
			page.cmd("Fetch.fulfillRequest", {
				requestId: rid,
				responseCode: r.code,
				responseHeaders: [
					...(r.type ? [{ name: "content-type", value: r.type }] : []),
					...(r.length ? [{ name: "content-length", value: String(r.length) }] : []),
					...(r.retry ? [{ name: "retry-after", value: String(r.retry) }] : []),
					{ name: "access-control-allow-origin", value: "*" },
				],
				body: r.body ?? "",
			})
		if (method === "GET") cfg.gets.set(id, (cfg.gets.get(id) ?? 0) + 1)
		try {
			// One id the door answers with "not yet": the first ask is a 202 the
			// client's own `retry_after` reads, the next is the picture.
			if (id === SEEDS.retry && (method === "HEAD" || (cfg.gets.get(id) ?? 0) < 2)) {
				await done({ code: 202, retry: 2 })
				return
			}
			// One id whose bytes are gone: a real 404 on a real picture.
			if (id === SEEDS.gone) {
				await done({ code: 404 })
				return
			}
			// A record the box cannot picture has no probe at all (`kind_of` →
			// `unknown`, `as_of` → `binary`), so its tile asks nothing; a 404 here
			// would be the harness's own mistake answering.
			if (!manifest || manifest.mode === "none") {
				await done({ code: 404 })
				return
			}
			if (method === "GET" && cfg.delay) await sleep(cfg.delay)
			await done(await bytes_for(id, manifest, method))
		} catch (e) {
			log("answer failed", path, e.message)
		}
	}
	page.conn.on("Fetch.requestPaused", (p, sid) => {
		answer(p, sid)
	})
	await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*", requestStage: "Request" }] })
	await page.set_viewport({ width: w, height: h, touch })
	// **The pose is CSS** (`@media (pointer: coarse)`, `Modal full`), so the
	// pointer is emulated outright and then asked for, in the page's own words:
	// a pose that did not take must not be papered over. `prefers-reduced-motion`
	// rides along because a re-set of the feature list replaces cdp.mjs's own.
	await page.cmd("Emulation.setEmulatedMedia", {
		features: [
			{ name: "prefers-reduced-motion", value: "reduce" },
			{ name: "pointer", value: touch ? "coarse" : "fine" },
			{ name: "hover", value: touch ? "none" : "hover" },
		],
	})

	const file = join(WORKSPACE, `.tmp/picker-trees/${pass}/web/apps/chunk/__harness__/dist/entry.html`)
	const url = `file://${file}`
	const tile_sel = pass === "after" ? ".tile" : ".element"

	async function until(expr, what, timeout = 15000, step = 25) {
		const end = Date.now() + timeout
		let last
		while (Date.now() < end) {
			try {
				last = await page.eval(expr)
				if (last) return last
			} catch {}
			await sleep(step)
		}
		throw new Error(`waited ${timeout}ms for ${what} (last: ${JSON.stringify(last)})`)
	}

	/** A navigation that does not wait for the load event (the bytes are ours
	 *  and may be held): the page's own `__ready` is the clock. */
	async function nav(delay = 0) {
		cfg = { delay, gets: new Map() }
		await page.cmd("Page.navigate", { url })
		await until("window.__ready === true", "mount")
		const pose = await page.eval(
			`({ coarse: matchMedia("(pointer: coarse)").matches, hover: matchMedia("(hover: hover)").matches })`
		)
		if (pose.coarse !== touch)
			log(`!! pose ${w}x${h}: wanted coarse=${touch}, the page reports ${JSON.stringify(pose)}`)
		pose_seen = pose
	}

	async function shot(state) {
		const out = join(SHOTS, `${pass}-${state}-${w}x${h}.png`)
		writeFileSync(out, await page.screenshot())
		return out
	}

	/** A click on the i-th tile that does not scroll the surface: a person
	 *  tapping a tile they can see does not recentre it. Only an off-screen
	 *  tile is brought in, by the smallest scroll (`block: nearest`). */
	async function click_tile(i, moved = false) {
		const at = await page.eval(
			`(() => { const el = document.querySelectorAll("${tile_sel}")[${i}]; if (!el) return null
				const r = el.getBoundingClientRect()
				return { x: r.x + r.width / 2, y: r.y + r.height / 2, w: r.width, h: r.height } })()`
		)
		if (!at) throw new Error(`no ${tile_sel}[${i}]`)
		if (at.y < 0 || at.y > h || at.x < 0 || at.x > w) {
			if (moved) throw new Error(`${tile_sel}[${i}] still off screen after a scroll`)
			await page.eval(
				`document.querySelectorAll("${tile_sel}")[${i}].scrollIntoView({ block: "nearest" })`
			)
			await sleep(120)
			return click_tile(i, true)
		}
		await page.click_at(at.x, at.y)
	}

	async function type(text) {
		// A real key entry: focus the field, then insert text through the input
		// domain (an `input` event, which is what `bind:value` listens for).
		await page.click_expr(`document.querySelector("input.words")`)
		await page.cmd("Input.insertText", { text })
		const got = await page.eval(`document.querySelector("input.words").value`)
		if (got !== text) throw new Error(`typed ${JSON.stringify(got)} for ${JSON.stringify(text)}`)
	}

	const shots = []
	const errors = []
	let pose_seen = null

	if (states.includes("open") || states.includes("selected")) {
		await nav(0)
		await until(`window.__tiles() > 0`, "the first page of tiles", 15000, 20)
		await sleep(350)
		if (states.includes("open")) shots.push(await shot("open"))
		if (opt("probe", "")) {
			const g = await page.eval(`(() => {
				const box = (s) => {
					const el = document.querySelector(s)
					if (!el) return null
					const r = el.getBoundingClientRect()
					const cs = getComputedStyle(el)
					return { x: +r.x.toFixed(1), y: +r.y.toFixed(1), w: +r.width.toFixed(2), h: +r.height.toFixed(2),
						cw: el.clientWidth, ch: el.clientHeight, sw: el.scrollWidth, sh: el.scrollHeight,
						cols: cs.gridTemplateColumns, rows: cs.gridAutoRows, ar: cs.aspectRatio, style: el.getAttribute("style") }
				}
				return { vw: innerWidth, vh: innerHeight, dpr: devicePixelRatio,
					root_font: getComputedStyle(document.documentElement).fontSize,
					screen: box(".screen"), modal: box(".modal"), picker: box(".picker"), views: box(".views"),
					tiles: box(".tiles"), acts: box(".acts"), tile0: box(".tile"), tile3: box(".tile:nth-of-type(4)"),
					pitch: (() => { const a = document.querySelectorAll(".tile"); return a[3] ? +(a[3].getBoundingClientRect().top - a[0].getBoundingClientRect().top).toFixed(2) : null })() }
			})()`)
			log(`geometry ${w}x${h} touch=${touch}:`, JSON.stringify(g, null, 1))
			log(`  >> tiles ${g.tiles.w}x${g.tiles.h} cols=${g.tiles.cols} rows=${g.tiles.rows} tile ${g.tile0.w}x${g.tile0.h} pitch=${g.pitch}`)
			log(`  >> views row h=${g.views?.h} scrollH=${g.views?.sh}${g.views && g.views.sh > g.views.h ? "  (clipped)" : "  (fits)"}`)
			if (opt("probe", "") === "3") {
				// The failing tile's own state word, sampled: does it settle, and on
				// what? (`tile_wait` is pure; this is what the DOM wears.)
				for (let i = 0; i < 12; i++) {
					const s = await page.eval(`(() => {
						const t = document.querySelectorAll(".tile")[9]
						return { t: Math.round(performance.now()), text: t.textContent.trim().slice(0, 40), cls: t.className }
					})()`)
					log(`  sample ${i}: ${JSON.stringify(s)}`)
					await sleep(250)
				}
			}
			if (opt("probe", "") === "2") {
				// What makes the phone's rows 68px while its tiles are 129: one
				// property at a time, measured, never guessed.
				const pitch_now = `(() => { const a = document.querySelectorAll(".tile"); return +(a[3].getBoundingClientRect().top - a[0].getBoundingClientRect().top).toFixed(2) })()`
				const tweak = async (what, css) => {
					await page.eval(`(() => { const s = document.getElementById("probe-x") ?? document.createElement("style"); s.id = "probe-x"; s.textContent = ${JSON.stringify(css)}; document.head.append(s) })()`)
					log(`  experiment ${what}: pitch=${await page.eval(pitch_now)}`)
				}
				await tweak("tiles height:auto", ".tiles{height:auto !important}")
				await tweak("+ grid-auto-rows:max-content", ".tiles{height:auto !important;grid-auto-rows:max-content}")
				await tweak("+ align-content:normal", ".tiles{grid-auto-rows:max-content;align-content:normal}")
				await tweak("tile min-height:0", ".tiles .tile{min-height:0}")
			}
		}
		if (states.includes("selected")) {
			await click_tile(0)
			await click_tile(2)
			await sleep(250)
			const n = await page.eval(`document.querySelectorAll("${tile_sel}.selected").length`)
			if (n !== 2) errors.push(`selected state: ${n} tiles wear .selected, wanted 2`)
			shots.push(await shot("selected"))
		}
	}

	if (pass === "after" && states.includes("search")) {
		await nav(0)
		await until(`window.__tiles() > 0`, "the first page of tiles")
		await type(LAKE_WORDS)
		const want = `${LAKE_HITS} shown`
		await until(
			`(document.querySelector(".acts .hint")?.textContent ?? "").trim() === ${JSON.stringify(want)}`,
			`the search answer (${want})`,
			8000
		)
		await sleep(500)
		shots.push(await shot("search"))
		log("search:", want)
	}

	if (pass === "after" && states.includes("nomatch")) {
		await nav(0)
		await until(`window.__tiles() > 0`, "the first page of tiles")
		await type("zzzznothing")
		// `.empty` also holds the pre-landing spinner, so the *sentence* is what
		// this waits for.
		await until(
			`(document.querySelector(".empty")?.textContent ?? "").includes("Nothing matches")`,
			"the empty sentence",
			8000
		)
		await sleep(250)
		shots.push(await shot("nomatch"))
	}

	if (pass === "after" && states.includes("caps")) {
		// The door folds the query's case (`socket.rs`'s `Sieve`), so a
		// capitalised word is the *same* question and owes the same six.
		await nav(0)
		await until(`window.__tiles() > 0`, "the first page of tiles")
		await type("Lake")
		const want = `${LAKE_HITS} shown`
		await until(
			`(document.querySelector(".acts .hint")?.textContent ?? "").trim() === ${JSON.stringify(want)}`,
			`the capitalised search's answer (${want})`,
			8000
		)
		await sleep(500)
		shots.push(await shot("caps"))
		log("caps:", want)
	}

	if (pass === "after" && states.includes("refused")) {
		await nav(0)
		await until(`window.__tiles() > 0`, "the first page of tiles")
		await type("boom")
		await until(`!!document.querySelector(".acts .hint.bad")`, "the door's refusal", 8000)
		await sleep(250)
		const left = await page.eval(`window.__tiles()`)
		log(`refused: ${left} tiles left in the grid (want 0)`)
		if (left !== 0) errors.push(`a refused reset left ${left} tiles on screen`)
		shots.push(await shot("refused"))
	}

	if (pass === "after" && states.includes("more")) {
		// The listing's second ask: the hand reaches the end of the page and the
		// cursor step fetches the next 30 — 61 records, so the second page is the
		// first 30 after the first (`at_end` only when a page is short).
		await nav(0)
		await until(`window.__tiles() > 0`, "the first page of tiles")
		await page.eval(`window.__scroll_bottom()`)
		await until(
			`(document.querySelector(".acts .hint")?.textContent ?? "").trim() === "60 shown"`,
			"the second page",
			8000
		)
		await page.eval(`window.__scroll_bottom()`)
		await sleep(500)
		shots.push(await shot("more"))
		log("more:", await page.eval(`document.querySelector(".acts .hint").textContent.trim()`))
	}

	if (pass === "after" && states.includes("view")) {
		await nav(0)
		await until(`window.__tiles() > 0`, "the first page of tiles")
		const tapped = await page.eval(`window.__chip("research")`)
		if (!tapped) errors.push("no 'research' chip to tap")
		await until(`(document.querySelector(".acts .hint")?.textContent ?? "").trim() === "4 shown"`, "the research view's page", 8000)
		await sleep(400)
		shots.push(await shot("view"))
		log("view:", await page.eval(`document.querySelector(".acts .hint").textContent.trim()`))
	}

	if (states.includes("settled")) {
		await nav(0)
		await until(`window.__tiles() > 0`, "the first page of tiles")
		await sleep(4000)
		const landed = await page.eval(`window.__landed()`)
		const tiles = await page.eval(`window.__tiles()`)
		log(`settled: ${landed}/${tiles} tiles with a picture up`)
		shots.push(await shot("settled"))
	}

	// ── the reservation check ───────────────────────────────────────────
	let reserve = null
	if (states.includes("reserve")) {
		await nav(DELAY)
		await until(`window.__tiles() > 0`, "the first page of tiles", 15000, 10)
		const a = {
			at: 0,
			landed: await page.eval(`window.__landed()`),
			boxes: await page.eval(`window.__boxes("${tile_sel}")`),
		}
		writeFileSync(join(SHOTS, `${pass}-reserve-${w}x${h}.png`), await page.screenshot())
		await until(`window.__landed() > 0`, "the first picture up", 15000, 20)
		await sleep(DELAY + 900)
		const b = {
			at: DELAY + 900,
			landed: await page.eval(`window.__landed()`),
			boxes: await page.eval(`window.__boxes("${tile_sel}")`),
		}
		const moved = []
		for (let i = 0; i < Math.max(a.boxes.length, b.boxes.length); i++) {
			const x = a.boxes[i]
			const y = b.boxes[i]
			if (!x || !y) {
				moved.push({ i, why: "appeared or vanished" })
				continue
			}
			if (x.w !== y.w || x.h !== y.h || x.top !== y.top) moved.push({ i, before: x, after: y })
		}
		reserve = { view: `${w}x${h}`, delay: DELAY, tiles: b.boxes.length, before: a, after: b, moved }
		log(`reserve ${w}x${h}: ${b.boxes.length} tiles, landed ${a.landed}→${b.landed}, ${moved.length} moved`)
	}

	const junk = (page.responses ?? [])
		.filter((r) => String(r.url).includes("/kurji/kurji/"))
		.map((r) => ({ url: r.url.replace(/^.*\/kurji\/kurji\//, ""), status: r.status }))
	browser.close()
	return { pass, view: `${w}x${h}`, touch, pose: pose_seen, shots, errors, reserve, responses: junk }
}

// ── main ─────────────────────────────────────────────────────────────────
mkdirSync(SHOTS, { recursive: true })
if (!existsSync(join(WORKSPACE, `.tmp/picker-trees/${pass}/web/apps/chunk/__harness__/dist/entry.html`)))
	throw new Error(`no build for ${pass} — run: node harness.mjs ${pass}`)

const ALL =
	pass === "after"
		? "open,selected,search,caps,nomatch,refused,view,more,settled,reserve"
		: "open,selected,settled,reserve"
const states = (ONLY || ALL).split(",").filter(Boolean)

const report = { pass, commit: null, at: new Date().toISOString(), runs: [] }
try {
	const { execFileSync } = await import("node:child_process")
	report.commit = execFileSync("git", ["rev-parse", "HEAD"], { cwd: WORKSPACE }).toString().trim()
} catch {}
for (const view of VIEWS) {
	const r = await run(pass, view, states)
	report.runs.push(r)
	log(`${r.view}: ${r.shots.length} shots${r.errors.length ? ` — ${r.errors.join("; ")}` : ""}`)
}
// A run of a state subset writes its own report, so the full run's is not lost.
const dest = join(HERE, ONLY ? `run-${pass}-${ONLY.replace(/,/g, "+")}.json` : `run-${pass}.json`)
writeFileSync(dest, JSON.stringify(report, null, 1))
log("wrote", dest)
console.log(dest)
