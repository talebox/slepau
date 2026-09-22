#!/usr/bin/env node
/**
 * Pixels — the first piece of lane 3 (docs/app_testing.md §Lane 3).
 *
 * Run it by hand, from the repo root:
 *
 *   node web/e2e/pixels/shoot.mjs
 *   node web/e2e/pixels/shoot.mjs --out /home/rubend/p/talebox/.tmp/pixels
 *   node web/e2e/pixels/shoot.mjs --base http://chunk.localhost:8123   # a stack already up
 *
 * It builds the worktree's bundle into `web/dist` (the dist the stack lane
 * renders, not the dev lane's `dist_watch`), raises its own `stack up` on the
 * stack lane's ports, logs in, drives the shell with a real headless chromium
 * over CDP (web/e2e/pixels/cdp.mjs), and writes, per checkpoint per size:
 *
 *   <out>/<flow>/<checkpoint>-<w>x<h>.png
 *
 * beside a `measurements.json` holding the numbers the shots are about — the
 * document's `scrollWidth` vs `clientWidth`, and the bounding rect of every
 * control the checkpoint names. The stack it raised is taken down again, even
 * when the run fails; a stack that outlives this script is a bug.
 *
 * ── What this is not — plainly ─────────────────────────────────────────
 *
 * - **No assertions.** Nothing here fails a build. A layout defect arrives as
 *   a picture and a number, and a person reads it. Layout facts asserted in
 *   code (`clear.right <= rail.right`, no unexpected clip) are lane 3's next
 *   step, not this one.
 * - **No baseline comparison.** No golden PNGs and no pixel diff: font and AA
 *   drift across machines makes that gate cry wolf before it catches anything.
 *   `docs/app_testing.md` §Lane 3 keeps that as the later, known path.
 * - **Not wired into a `test pixels` lane.** `scripts/test.nu` does not know
 *   this exists; a person types the command above. The lane entry lands when
 *   the facts above are assertions rather than a page of numbers.
 *
 * The sizes default to 1600x1000 and 390x844 (`--sizes` overrides); the flow
 * defaults to `kurji-room`. The room needs no data: an empty lane answers with
 * its own empty states, and the chrome under test is drawn either way.
 *
 * `--flow kurji-refused` is the other flow: the same stack, the same login,
 * and then **the kurji service is killed mid-run** (`<stack>/logs/kurji.pid`)
 * so every door of it answers through nginx as a proxy 502. That is the one
 * way this lane can show a *failure* state — a refused read, a refused pull —
 * and the shape the failure vocabulary is about (`docs/ui/audit_kurji.md` §3).
 * Its checkpoints, per size:
 *
 *   view-gone      (first size only, the door still alive) a bogus view id:
 *                  the door's own 404, which must keep saying "gone"
 *   view-refused   the same id with the door dead: it may still be there
 *   pull-refused   the library itself: the sentence and the retry
 *   shelf-refused  the shelf: the same, over dash counts instead of `…`
 */
import { spawnSync } from "node:child_process"
import { mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { join, resolve } from "node:path"
import { fileURLToPath } from "node:url"
import { launch, open_page, png_size } from "./cdp.mjs"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

const ROOT = resolve(fileURLToPath(new URL("../../../", import.meta.url)))

/** The shell's own route for the kurji island (`island_prefix`, @utils/base). */
const ROOM = "/app/kurji"

/**
 * The sizes this harness shoots. 1600x1000 is a desktop window and 390x844 a
 * phone; the room's own phone shape starts at 56em (896px) and the bar stacks
 * at 40em (640px), so 390 exercises both. `--sizes 360x800,1280x800` shoots
 * any other pair — the doc's older matrix, a bug's own window.
 */
const DEFAULT_SIZES = "1600x1000,390x844"

/**
 * The elements a checkpoint's numbers are about, by the selectors the app
 * itself uses. Everything present is measured; absent ones are skipped, so
 * one list serves all three checkpoints.
 *
 * `.modes` / `.shape` / `.clear` are `Rail.svelte`'s modes row — the fix that
 * gave `.shape` `flex: 1 1 auto; min-width: 0; max-width: 12em` and left
 * `clear` fixed. `.nav-row` and its children are `Tabs.svelte`'s one bar
 * grammar. `.split` / `.drawer` / `.field-bar` are `Room.svelte`'s phone
 * shape: two full-screen poses of the builder at ≤56em.
 */
const NAMED = [
	".rail",
	".drawer",
	".modes",
	".modes .seg.tiny",
	".modes .shape",
	".modes .clear",
	// the Words strip's row: the two modes, the bar, its cut and its line
	".rail .corr",
	".rail .corr .modes",
	".rail .corr .m.on",
	".rail .corr .axis",
	".rail .corr .cut",
	".rail .corr .tick",
	".rail .corr .line",
	".nav-row",
	".tabs",
	".tools",
	".tabs .lens.active",
	".tabs .lens.active .edit",
	".tabs .lens.active .edit svg",
	".tools .tool",
	".tools .places",
	".split",
	".gridwrap",
	".field-bar",
	".field-bar .fb-line",
	".rail .head",
	".rail .head .name",
	".rail .line.sentence",
]

const measure_js = `(() => {
	const px = (n) => Math.round(n * 10) / 10
	const box = (el) => {
		const r = el.getBoundingClientRect()
		return { x: px(r.x), y: px(r.y), w: px(r.width), h: px(r.height), right: px(r.right), bottom: px(r.bottom) }
	}
	const th = (el) => (el.textContent || "").trim().replace(/\\s+/g, " ").slice(0, 80)
	const doc = document.documentElement
	const named = {}
	for (const sel of ${JSON.stringify(NAMED)}) {
		const el = document.querySelector(sel)
		if (!el) continue
		const cs = getComputedStyle(el)
		named[sel] = {
			...box(el),
			scrollW: el.scrollWidth,
			clientW: el.clientWidth,
			overflowX: cs.overflowX,
			textOverflow: cs.textOverflow,
			// the bar's one grammar is a claim about type, not just boxes
			fontSize: cs.fontSize,
			lineHeight: cs.lineHeight,
			fontWeight: cs.fontWeight,
			// the pencil is *drawn* (an <svg> path), not the ✎ dingbat — so an
			// svg child plus empty text is the evidence, in numbers
			svgChildren: el.querySelectorAll("svg").length,
			text: th(el),
		}
	}
	// Any element whose own content is wider than its box — minus the three
	// honest reasons: it scrolls, it ellipsises, or it is a form control whose
	// text scrolls under the caret. What is left is a clip, and a clip is the
	// defect this lane exists to catch.
	const clips = []
	const svg_ns = "http://www.w3.org/2000/svg"
	for (const el of document.querySelectorAll("body *")) {
		if (el.namespaceURI === svg_ns) continue
		if (["INPUT", "TEXTAREA", "SELECT", "IMG", "CANVAS", "VIDEO"].includes(el.tagName)) continue
		if (el.clientWidth <= 0 || el.scrollWidth <= el.clientWidth + 1) continue
		const cs = getComputedStyle(el)
		const cls = [...el.classList].slice(0, 3).join(".")
		clips.push({
			el: el.tagName.toLowerCase() + (el.id ? "#" + el.id : "") + (cls ? "." + cls : ""),
			scrollW: el.scrollWidth,
			clientW: el.clientWidth,
			overflowX: cs.overflowX,
			textOverflow: cs.textOverflow,
			text: th(el).slice(0, 40),
		})
	}
	return {
		viewport: { innerW: innerWidth, innerH: innerHeight, dpr: devicePixelRatio },
		doc: {
			clientW: doc.clientWidth,
			scrollW: doc.scrollWidth,
			overflowX: doc.scrollWidth - doc.clientWidth,
			clientH: doc.clientHeight,
			scrollH: doc.scrollHeight,
			overflowY: doc.scrollHeight - doc.clientHeight,
		},
		named,
		clips,
	}
})()`

// ── the flow ────────────────────────────────────────────────────────────

/**
 * kurji's room, driven once per size. Each size reloads the page, so every
 * size starts from the same state (browse, rail closed) and a pose only one
 * size has is only shot there.
 *
 *   browse  the Library as it lands: the bar's one grammar over the flow
 *   rail    the pencil opened the builder: the rail with its modes row
 *   typed   a word typed into the ask: the Words row in `words` mode,
 *           the bar greyed and inert (`docs/room.md` §4)
 *   bar     the same word on the bar side: the cut, the density, the line
 *   field   (≤56em) the rail's ▤ switched poses: the field with its one-line bar
 *
 * A size where the rail is at its narrowest (`--sizes 1100x800`: the grid
 * column's `clamp(18.5em, 23vw, 21em)` floor, ~351px) is the one the modes-row
 * defect lived at — 23vw only reaches the floor below ~1528px, so 1600 alone
 * never tests it.
 */
async function drive(page, size, shoot) {
	await page.set_viewport(size)
	await page.goto(BASE + ROOM)
	await page.waitFor(
		`!!document.querySelector(".main .toolbar") && !!document.querySelector(".main :is(.flow, .tip)")`,
		"the room's first sweep"
	)
	await page.settle()
	await shoot("browse", size)

	await page.click(".tabs .lens.active .edit") // the pencil: browse -> build
	await page.waitFor(`!!document.querySelector(".rail .modes")`, "the rail to open")
	await page.settle()
	await shoot("rail", size)

	// A word typed: the tail is a condition the moment it exists, and the
	// words strip's row appears with the bar greyed under `words`.
	const WORD = "guitar"
	await page.eval(`(() => {
		const el = document.querySelector(".rail .ask .qin")
		el.focus()
		el.value = ${JSON.stringify(WORD)}
		el.dispatchEvent(new Event("input", { bubbles: true }))
		return true
	})()`)
	await page.waitFor(`document.querySelector(".rail .corr .line")?.textContent?.trim() !== "type a word to see where it lands"`, "the words row for the typed tail")
	await page.settle()
	await shoot("typed", size)

	// The bar side: same word, the correlation asked once and cut locally.
	await page.click(".rail .corr .m + .m")
	await page.waitFor(`!!document.querySelector(".rail .corr .axis:not(.off)")`, "the bar side")
	await page.settle(600) // let the ~300 ms settling ask land
	await shoot("bar", size)

	if (size.phone) {
		await page.click(".rail .head .pose") // the rail's ▤: pane -> field
		await page.waitFor(
			`document.querySelector(".split")?.classList.contains("phone-field") && !!document.querySelector(".field-bar")`,
			"the field pose"
		)
		await page.settle()
		await shoot("field", size)
	}
}

let door_dead = false

/** Take one service of a raised stack out from under the app: its pid file
 * is `<stack dir>/logs/<name>.pid` (`scripts/stack.nu`'s `spawn_service`).
 * SIGKILL on purpose — this is a throwaway lane, and the point is a door
 * that is *gone*, not one shutting down politely. */
function kill_service(dir, name) {
	const pid = Number(readFileSync(join(dir, "logs", `${name}.pid`), "utf8").trim())
	process.kill(pid, "SIGKILL")
}

/**
 * The refused flow: what the read side says when the box isn't answering.
 * `view-gone` is shot first, with the door still up and a view id that never
 * existed — the contrast is the whole point (a 404 is a deletion; a 502 is
 * weather). Then the door dies and the same walk is taken again.
 */
async function drive_refused(page, size, shoot) {
	await page.set_viewport(size)
	// Four quints — a well-formed id (`common/src/proquint.rs`) that belongs
	// to nobody. An id that doesn't *parse* is a 400, not a 404, and those
	// are two different screens.
	const missing = `${BASE}${ROOM}/v/babad_babad_babad_babad`

	if (!door_dead) {
		// A live door, a view that isn't there: gone, and nothing else.
		await page.goto(missing)
		await wait_for(page, `document.querySelector(".main .tip")?.textContent?.includes("gone")`, "a live door's own 404 (the gone tip)")
		await page.settle()
		await shoot("view-gone", size)

		console.log("[pixels] killing the stack's kurji service — every read of it is a proxy 502 now")
		kill_service(stack.dir, "kurji")
		door_dead = true
		await sleep(500)
	}

	// The same view id, the same room: the read failed, so the screen must
	// say the view is still there rather than claim it was deleted.
	await page.goto(missing)
	await wait_for(page, `document.querySelector(".main .tip")?.textContent?.includes("Couldn't load this view")`, "the refused view tip")
	await page.settle()
	await shoot("view-refused", size)

	// The library's own pull, with nothing on screen to fall back on.
	await page.goto(BASE + ROOM)
	await wait_for(page, `document.querySelector(".main .tip")?.textContent?.includes("Couldn't load the library")`, "the refused pull tip")
	await page.settle()
	await shoot("pull-refused", size)

	// The shelf: the same sentence over dash counts, never `…` forever.
	await page.goto(`${BASE}${ROOM}/views`)
	await wait_for(page, `document.querySelector(".main .tip")?.textContent?.includes("Couldn't load the library")`, "the shelf's refused pull tip")
	await page.settle()
	await shoot("shelf-refused", size)
}

/** A checkpoint's wait, with the page's own words on a timeout — a flow that
 * didn't reach its state is otherwise a bare "false" and a stack of frames. */
async function wait_for(page, expression, what) {
	try {
		await page.waitFor(expression, what)
	} catch (e) {
		const seen = await page.eval(`document.body.innerText.slice(0, 600)`).catch(() => "(no body)")
		throw new Error(`${e.message}\n--- what the page said:\n${seen}`)
	}
}

// ── the stack, and the login ────────────────────────────────────────────

/** A single-quoted nushell string; paths we build never hold a quote. */
const nu_str = (s) => {
	if (s.includes("'")) throw new Error(`cannot hand a quote to nu: ${s}`)
	return `'${s}'`
}

function nu(script, what) {
	const r = spawnSync("nu", ["-c", script], {
		cwd: ROOT,
		encoding: "utf8",
		maxBuffer: 256 * 1024 * 1024,
	})
	if (r.status !== 0)
		throw new Error(`${what} failed (${r.status}):\n${r.stdout ?? ""}\n${r.stderr ?? ""}`)
	return r.stdout
}

function build_web() {
	const out = nu(
		"source scripts/source.nu\nbuild web",
		"build web (the bundle the stack lane serves)"
	)
	const tail = out.trim().split("\n").slice(-3).join("\n")
	console.log(`[pixels] ${tail}`)
}

function stack_up(dir, label, seed) {
	const out = nu(
		[
			"source scripts/source.nu",
			`stack up --dir ${nu_str(dir)} --label ${nu_str(label)} --seed ${nu_str(seed)}`,
			"| to json -r",
		].join("\n"),
		"stack up"
	)
	const last = out.trim().split("\n").filter((l) => l.trim()).pop()
	return JSON.parse(last)
}

function stack_down(dir) {
	nu(`source scripts/source.nu\nstack down --dir ${nu_str(dir)}`, "stack down")
}

async function login(base, user, pass) {
	const r = await fetch(`${base}/login`, {
		method: "POST",
		headers: { "content-type": "application/json" },
		body: JSON.stringify({ user, pass }),
	})
	const body = await r.text()
	if (!r.ok) throw new Error(`login ${user} at ${base}: ${r.status} ${body}`)
	const cookie = r.headers
		.getSetCookie()
		.map((c) => /^auth=([^;]+)/.exec(c))
		.find(Boolean)
	if (!cookie) throw new Error(`login ${user} set no auth cookie: ${body}`)
	return cookie[1]
}

// ── arguments ───────────────────────────────────────────────────────────

function args(argv) {
	const out = { flow: "kurji-room", sizes: DEFAULT_SIZES, user: "alice", pass: "alice-pass-1" }
	for (let i = 0; i < argv.length; i++) {
		const a = argv[i]
		const take = () => argv[++i]
		if (a === "--flow") out.flow = take()
		else if (a === "--sizes") out.sizes = take()
		else if (a === "--out") out.out = resolve(take())
		else if (a === "--base") out.base = take()
		else if (a === "--user") out.user = take()
		else if (a === "--pass") out.pass = take()
		else if (a === "--keep-stack") out.keep = true
		else if (a === "--help") {
			console.log(
				"usage: node web/e2e/pixels/shoot.mjs [--flow kurji-room] [--sizes 1600x1000,390x844]\n" +
					"       [--out <dir>] [--base <url>] [--user alice] [--pass …] [--keep-stack]"
			)
			process.exit(0)
		} else throw new Error(`unknown argument: ${a}`)
	}
	if (!out.out) out.out = join(ROOT, ".tmp/pixels")
	out.sizes_parsed = out.sizes.split(",").map((s) => {
		const m = /^(\d+)x(\d+)$/.exec(s.trim())
		if (!m) throw new Error(`--sizes wants WxH pairs, got '${s}'`)
		const width = +m[1]
		return { name: `${m[1]}x${m[2]}`, width, height: +m[2], phone: width <= 56 * 16 }
	})
	return out
}

const opts = args(process.argv.slice(2))
const LOGIN_USER = opts.user
const LOGIN_PASS = opts.pass

// ── the run ─────────────────────────────────────────────────────────────

let BASE = opts.base
let stack = null
let browser = null
const measurements = { flow: opts.flow, base: null, started: new Date().toISOString(), shots: {} }

try {
	if (!BASE) {
		build_web()
		const dir = join(ROOT, ".tmp/pixels/stack")
		console.log(`[pixels] stack up (${dir})…`)
		stack = stack_up(dir, "pixels", `${opts.user}:${opts.pass}`)
		BASE = stack.node
		console.log(`[pixels] stack up at ${BASE} (shift dir ${stack.dir})`)
	}
	measurements.base = BASE

	const token = await login(BASE, LOGIN_USER, LOGIN_PASS)
	console.log(`[pixels] logged in as ${LOGIN_USER} (the lane's own user)`)

	const profile = join(ROOT, ".tmp/pixels/.chrome-profile")
	browser = await launch({ profile })
	const page = await open_page(browser)
	await page.cmd("Network.setCookie", {
		name: "auth",
		value: token,
		url: BASE + "/",
		path: "/",
		secure: false,
	})

	const shot_dir = join(opts.out, opts.flow)
	mkdirSync(shot_dir, { recursive: true })
	console.log(`[pixels] flow ${opts.flow}: ${opts.sizes_parsed.map((s) => s.name).join(", ")}`)
	console.log(`[pixels] writing ${shot_dir}/<checkpoint>-<w>x<h>.png`)

	async function shoot(checkpoint, size) {
		const m = await page.eval(measure_js)
		const png = await page.screenshot()
		const got = png_size(png)
		if (got.width !== size.width || got.height !== size.height)
			console.warn(
				`[pixels]   ! ${checkpoint}-${size.name}: PNG is ${got.width}x${got.height}`
			)
		writeFileSync(join(shot_dir, `${checkpoint}-${size.name}.png`), png)
		const at = (k) => m.named[k]
		measurements.shots[`${checkpoint}-${size.name}`] = { png: got, ...m }
		const clips = m.clips.filter(
			(c) => c.textOverflow !== "ellipsis" && !["auto", "scroll"].includes(c.overflowX)
		)
		console.log(
			`[pixels]   ${checkpoint}-${size.name}: ` +
				`doc ${m.doc.scrollW}/${m.doc.clientW} (overflow ${m.doc.overflowX}); ` +
				`modes ${at(".modes")?.scrollW ?? "–"}/${at(".modes")?.clientW ?? "–"}; ` +
				`clear.right ${at(".modes .clear")?.right ?? "–"} vs rail.right ${at(".rail")?.right ?? "–"}; ` +
				`corr ${at(".rail .corr .m.on")?.text ?? "–"} cut.x ${at(".rail .corr .cut")?.x ?? "–"} ` +
				`line “${at(".rail .corr .line")?.text ?? "–"}”; ` +
				`unexpected clips ${clips.length}`
		)
	}

	for (const size of opts.sizes_parsed) {
		if (opts.flow === "kurji-refused") await drive_refused(page, size, shoot)
		else await drive(page, size, shoot)
	}

	measurements.finished = new Date().toISOString()
	writeFileSync(join(shot_dir, "measurements.json"), JSON.stringify(measurements, null, "\t") + "\n")
	console.log(`[pixels] numbers: ${join(shot_dir, "measurements.json")}`)
	console.log(
		"[pixels] done — no assertions were made, nothing was compared to a baseline; " +
			"the pictures and the numbers are the deliverable."
	)
} finally {
	if (browser) await browser.close()
	if (stack && !opts.keep) {
		console.log("[pixels] stack down")
		try {
			stack_down(stack.dir)
		} catch (e) {
			console.error(`[pixels] stack down failed — a lane may still be up:\n${e.message}`)
			process.exitCode = 1
		}
	} else if (stack && opts.keep) {
		console.log(`[pixels] --keep-stack: ${stack.node} is still up; take it down with ` +
			`nu -c 'source scripts/source.nu; stack down --dir ${stack.dir}'`)
	}
}
