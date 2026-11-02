#!/usr/bin/env node
/**
 * **The chat's scroll, as frames** — what a page fill costs when the window it
 * re-slices is full of pictures.
 *
 * Run it by hand, from the repo root:
 *
 *     node web/e2e/pixels/jank.mjs
 *
 * **The report** (the owner, 2026-11-02): *on web firefox the jank is almost
 * unusable (… these are mostly hard scrolls through the touchpad, where I give
 * it a lot of speed)* — while the same chat on a phone scrolled *mostly ok*.
 * The video he recorded shows the mechanism plainly: the network panel fills
 * with `/kurji/…?type=image/webp&max=1000_2` requests for the whole capture,
 * with `NS_BINDING_ABORTED` on the ones whose row left the drawn window before
 * its bytes landed.
 *
 * **Why a fill is where to look.** The log draws a *window*, not the
 * conversation: `PAGE` (fifty) messages around the seam's key
 * (`lib/messages.js::around`), and a reader who reaches an edge makes the next
 * page land centred on the row under their eye (`Log.svelte::fill`). So a hard
 * scroll mounts half a window of message rows in one frame — and every one of
 * their pictures with it. Eager, each picture is fetched and decoded inside
 * that frame. On Chromium that is somebody else's thread and a decoded-image
 * cache; on Firefox an image is decoded on the main thread, so the scroll
 * stops under twenty-five of them.
 *
 * **What this measures.** A log of `PAGE` rows, each one picture in the band's
 * own markup and its own stylesheet (`apps/tavla/MediaBand.svelte`'s `<style>`,
 * and the inline style `lib/sizes.js::reserve_style` writes for the box),
 * scrolled 260 px a frame with a page fill every few frames that re-slices the
 * window exactly as `around` does — half the rows leave one end, a page lands
 * at the other, and the row under the eye is put back where it stood
 * (`hold_place` / `park_shift`'s arithmetic, read off the two boxes). The page
 * samples its own `requestAnimationFrame` intervals and `longtask` entries, and
 * the server counts the pictures really asked for and the page the ones really
 * decoded (a picture's `load`).
 *
 * Two spellings of the band's `<img>`, read off the component itself: the
 * element as it was, and the element as the tree has it now (`loading="lazy"`
 * and `decoding="async"` — the two attributes this lane is here to weigh). A
 * third row runs the same frames with the log's own per-scroll read (the
 * sticky day label's sweep of every `.msg` box, `Log.svelte::on_scroll`) turned
 * off, so the other candidate is measured rather than assumed.
 *
 * **What it cannot prove: Firefox.** Geckodriver is not installed on this
 * machine and the lane has no driver for it, so the engine that reported the
 * bug is not the engine measured here. Chromium decodes off the main thread and
 * keeps decoded pictures cached, which is why the owner's Chromium and Android
 * are *fine* — so the run is throttled (`JANK_THROTTLE`, 6× by default) to put
 * the same main-thread work (row churn, layout, script) back on the frame. The
 * number worth reading across engines is **the pictures a fill asks for and
 * decodes**; the frames are what that work costs here. The Firefox re-test is
 * the owner's: the video's own freezes are the "before", and a re-record of the
 * same gesture is the "after".
 *
 * The pictures are the lane's generated PNG (`seed.mjs`'s encoder, 1000×1000 —
 * the box's own `max=1000_2` rung in the field is a webp of the same pixels; a
 * decode is the same order of work either way), served from the same page's
 * origin under the app's own route spelling.
 */
import { createServer } from "node:http"
import { readFileSync } from "node:fs"
import { resolve, dirname } from "node:path"
import { fileURLToPath } from "node:url"

import { launch, open_page } from "./cdp.mjs"
import { sample_png } from "./seed.mjs"
import { band_url } from "../../apps/tavla/lib/media.js"
import { reserve_style } from "../../apps/tavla/lib/sizes.js"

const HERE = dirname(fileURLToPath(import.meta.url))
const BAND = readFileSync(resolve(HERE, "../../apps/tavla/MediaBand.svelte"), "utf8")

/** The band's own three pictures — what the component asks for, read off it. */
const PICTURES = [...BAND.matchAll(/<img\b[^>]*\/>/g)].map((m) => m[0])
const ASKS = {
	lazy: PICTURES.length > 0 && PICTURES.every((tag) => /loading="lazy"/.test(tag)),
	async: PICTURES.length > 0 && PICTURES.every((tag) => /decoding="async"/.test(tag)),
}

/** The band's `<style>` block as CSS: Svelte's `:global(…)` is not CSS, and the
 *  rules it wraps are the player's, which this page never draws — unwrap it. */
function band_sheet() {
	const at = BAND.lastIndexOf("<style>")
	const css = BAND.slice(at + "<style>".length, BAND.lastIndexOf("</style>"))
	return css.replace(/:global\(([^)]*)\)/g, "$1")
}

const PAGE = 50
const FILL = Math.floor(PAGE / 2)
const WIDTH = 1100 // the app's own window (`app/src-tauri/src/lib.rs`)
const HEIGHT = 800
const STEP = 260 // a hard touchpad frame, not a wheel notch
const FRAMES = 240 // four seconds of it at 60Hz
const FILL_EVERY = Number(process.env.JANK_FILL ?? 8) // a fill needs a page off the box; 7.5/s is a hard scroll

// One 1000×1000 picture, the size the owner's chat is full of: the band asks
// the planner's `max=1000_2` rung off a record's own shape (`lib/media.js`).
const SHAPE = { w: 1000, h: 1000 }
const BYTES = sample_png(SHAPE.w, SHAPE.h)
const RESERVE = reserve_style(SHAPE, "22rem")

/** The page. `mode` is the band's own spelling (`after`), or the same element
 *  with the two attributes taken back off (`before`); `edge` is the log's own
 *  per-scroll read (`Log.svelte::on_scroll`, the sticky's sweep of every `.msg`
 *  box) on or off. */
const page_html = (mode, edge, run) => `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, height=device-height, initial-scale=1.0">
<style>
html, body { margin: 0; height: 100%; background: var(--background-body, #202b38); color: #ddd;
	font: 15px/1.4 system-ui, sans-serif; }
/* The log's own shape — \`index.scss\`'s rules, cut to the four that matter to a
   scroll: the scroller is the box, the column is shrink-to-fit, and anchoring
   is off (the app holds its own place; \`Log.svelte::fill\`). */
.log { position: absolute; inset: 0; overflow: auto; overflow-anchor: none; }
.msg { display: flex; flex-direction: column; align-items: flex-end; padding: 0.35rem 1.5rem; }
.bubble { max-width: 48rem; background: var(--background-alt, #2b3947); border-radius: 1rem;
	padding: 0.55rem 0.9rem; }
.band { min-width: 0; max-width: 48rem; }
.band-wrap { min-width: 0; }
</style>
<style>${band_sheet()}</style>
</head><body><section class="log"></section>
<script>
const MODE = ${JSON.stringify(mode)}
const EDGE = ${JSON.stringify(edge)}
const ASKS = ${JSON.stringify(ASKS)}
const RUN = ${run}
const PAGE = ${PAGE}, FILL = ${FILL}
const RESERVE = ${JSON.stringify(RESERVE)}
// The band's own rung (lib/media.js::band_url): the app's query spelling,
// one record id per row.
const QUERY = ${JSON.stringify(band_url("/kurji/_").split("?")[1])}
const log = document.querySelector(".log")
let made = 0
window.__landed = 0

/** The band's one picture, in the band's own markup — attributes at creation,
 *  never set after the bytes were already asked for. */
function row(i) {
	const attrs = MODE === "after"
		? (ASKS.lazy ? ' loading="lazy"' : "") + (ASKS.async ? ' decoding="async"' : "")
		: ""
	return \`<article class="msg" data-at="\${i}">
		<div class="bubble">message \${i} — \${"a line of the conversation, ".repeat(2 + (i % 4))}</div>
		<div class="band"><div class="band-wrap"><div class="media">
			<button class="tile one" aria-label="picture \${i}">
				<img src="/kurji/pic_\${i}_xxxx?\${QUERY}&run=\${RUN}" alt="" data-file="\${i}" style="\${RESERVE}"\${attrs}>
			</button>
		</div></div></div>
	</article>\`
}

for (let i = 0; i < PAGE; i++) log.insertAdjacentHTML("beforeend", row(made++))
for (const img of log.querySelectorAll("img"))
	img.addEventListener("load", () => (window.__landed += 1), { once: true })

/** The log's per-scroll read: the day of the message at the top edge. */
function edge_read() {
	const top = log.getBoundingClientRect().top
	const boxes = [...log.querySelectorAll(".msg")].map((el) => {
		const r = el.getBoundingClientRect()
		return { bottom: r.bottom, at: Number(el.dataset.at || 0) }
	})
	const at = boxes.findIndex((b) => b.bottom > top)
	const stood = [...log.querySelectorAll(".day-label")].some(
		(el) => el.getBoundingClientRect().bottom > top + 1
	)
	return at + stood
}

/** A page fill, exactly as \`Log.svelte::fill\` lands one: the row the eye is on
 *  is held (\`hold_place\`), the window re-centres on it (the top half leaves, a
 *  page lands below), and the row is put back where it stood (\`park_shift\`'s
 *  arithmetic, read off the two boxes). */
function fill() {
	const top = log.getBoundingClientRect().top
	const held = [...log.querySelectorAll(".msg")].find((el) => el.getBoundingClientRect().bottom > top)
	const before = held ? held.getBoundingClientRect().top : 0
	for (let n = 0; n < FILL; n++) {
		log.removeChild(log.firstElementChild)
		log.insertAdjacentHTML("beforeend", row(made++))
	}
	for (const img of log.querySelectorAll("img:not([data-seen])")) {
		img.dataset.seen = ""
		img.addEventListener("load", () => (window.__landed += 1), { once: true })
	}
	if (held) log.scrollTop += held.getBoundingClientRect().top - before
}

window.__run = (frames, step, fill_every) => new Promise((done) => {
	const deltas = []
	const longs = []
	let last = performance.now()
	let f = 0
	const po = new PerformanceObserver((list) => {
		for (const entry of list.getEntries()) longs.push(entry.duration)
	})
	try { po.observe({ entryTypes: ["longtask"] }) } catch {}
	function tick(now) {
		deltas.push(now - last)
		last = now
		if (EDGE) edge_read()
		if (fill_every && f % fill_every === 0 && f > 0) fill()
		log.scrollTop += step
		if (++f < frames) requestAnimationFrame(tick)
		else {
			po.disconnect()
			done({ deltas, longs, landed: window.__landed, rows: log.querySelectorAll(".msg").length })
		}
	}
	requestAnimationFrame(tick)
})
</script></body></html>`

/** A port of this lane's own: 18000–18999, so it is never the owner's dev lane
 *  (4000–4008) nor the box's door (8000). */
async function listen(server) {
	for (let tries = 0; tries < 30; tries++) {
		const port = 18000 + ((process.pid + tries * 37) % 900)
		try {
			await new Promise((ok, no) => {
				server.once("error", no)
				server.listen(port, "127.0.0.1", ok)
			})
			return port
		} catch {
			/* taken by a sibling — the next one, never a retry of the same */
		}
	}
	throw new Error("no free port in 18000–18999")
}

let served = 0
const server = createServer((req, res) => {
	const u = new URL(req.url, "http://x")
	if (u.pathname.startsWith("/kurji/")) {
		served++
		res.writeHead(200, { "content-type": "image/png", "cache-control": "public, max-age=600" })
		return void res.end(BYTES)
	}
	if (u.pathname === "/") {
		res.writeHead(200, { "content-type": "text/html; charset=utf-8" })
		return void res.end(
			page_html(
				u.searchParams.get("mode") ?? "after",
				u.searchParams.get("edge") !== "0",
				Number(u.searchParams.get("run")) || 0
			)
		)
	}
	res.writeHead(404).end()
})
const port = await listen(server)
const base = `http://127.0.0.1:${port}`
let runs = 0

const stat = (out, fetched) => {
	const d = out.deltas.slice(5).sort((a, b) => a - b)
	return {
		mean: d.reduce((a, b) => a + b, 0) / d.length,
		p95: d[Math.floor(d.length * 0.95)],
		worst: d[d.length - 1],
		over: d.filter((x) => x > 16.7).length,
		frames: d.length,
		landed: out.landed,
		fetched,
	}
}

/** One scenario: a fresh page and a fresh set of record urls (a page load has
 *  its own — and a warm one would load every lazy picture Chromium already
 *  holds, which is not the measure), `frames` of scroll, and the numbers it
 *  left. */
async function run(page, mode, edge) {
	const before = served
	await page.goto(`${base}/?mode=${mode}&edge=${edge ? 1 : 0}&run=${++runs}`)
	await page.eval("new Promise((r) => setTimeout(r, 800))")
	// What the window's own mount cost: the fifty pictures a page fill lands.
	const mount = JSON.parse(
		await page.eval(`JSON.stringify({
			done: [...document.querySelectorAll("img")].filter((i) => i.naturalWidth > 0).length,
			total: document.querySelectorAll("img").length,
		})`)
	)
	const out = await page.eval(`window.__run(${FRAMES}, ${STEP}, ${FILL_EVERY})`)
	return { ...stat(out, served - before), mount }
}

const throttle = Number(process.env.JANK_THROTTLE ?? 6)
console.log(
	`the band's own spelling (MediaBand.svelte): lazy ${ASKS.lazy}, async ${ASKS.async}; ` +
		`chromium throttled ${throttle}×, ${FRAMES} frames, a page fill every ${FILL_EVERY}`
)
if (!ASKS.lazy || !ASKS.async)
	console.log("!! the component no longer carries the two attributes — the 'after' row is the 'before' row")

const browser = await launch({ profile: resolve(HERE, "../../../.tmp/jank-profile") })
try {
	const page = await open_page(browser)
	await page.set_viewport({ width: WIDTH, height: HEIGHT })
	await page.cmd("Emulation.setCPUThrottlingRate", { rate: throttle })
	const rows = [
		["before  eager, edge on", await run(page, "before", true)],
		["before  eager, edge off", await run(page, "before", false)],
		["after   lazy+async, edge on", await run(page, "after", true)],
	]
	for (const [name, r] of rows)
		console.log(
			`${name.padEnd(28)} mean ${r.mean.toFixed(1).padStart(5)}ms  p95 ${r.p95.toFixed(1).padStart(5)}ms  ` +
				`worst ${String(r.worst).padStart(4)}ms  over 16.7ms ${String(r.over).padStart(3)}/${r.frames}  ` +
				`pictures fetched ${String(r.fetched).padStart(4)}  decoded ${String(r.landed).padStart(3)}  ` +
				`mounted window ${r.mount.done}/${r.mount.total} decoded`
		)
} finally {
	browser.close()
	server.close()
}
