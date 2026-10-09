/**
 * picbox — the per-frame probe for the one-picture tile of MediaBand.svelte.
 *
 * Drives `/usr/bin/chromium` headless over CDP (the plumbing is
 * `web/e2e/pixels/cdp.mjs`, reused wholesale: `--remote-debugging-port=0`, a
 * scratch profile, no server anywhere), loads `repro.html` from `file://`, and
 * advances the page **one frame at a time**: each `__step()` performs that
 * frame's DOM mutation, waits one rAF, then reads the layout. Every screenshot
 * therefore lands on a state that is stable, and the frame number in the table
 * is the frame number in the PNG.
 *
 * The bytes are the one thing the page cannot schedule for itself, and
 * `Fetch.requestPaused` **does** see `file://` subresources (measured — the
 * loader is held open and released on a chosen frame): exactly the app's shape,
 * where the row is painted while the box's answer, or the picture's bytes, are
 * still in flight.
 */
import { mkdirSync, writeFileSync, readFileSync } from "node:fs"
import { resolve } from "node:path"

import { launch, open_page } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL(".", import.meta.url).pathname
const FRAMES = 14
const PAGE = `file://${HERE}repro_fix.html`

const IMGS = {
	tall: { f: "img/portrait-tall.png", w: 562, h: 1000, note: "562×1000, aspect 0.562 — portrait, narrower than the column" },
	wide: { f: "img/portrait-wide.png", w: 1125, h: 2436, note: "1125×2436, aspect 0.462 — portrait, **wider than the column**" },
	land: { f: "img/landscape.png", w: 1000, h: 562, note: "1000×562 — landscape, the cap cannot bite" },
}

/**
 * One scenario per row.
 *
 * - `mode a` — `reserve_style` in the markup from the first paint (the answer
 *   known: the HEAD's `x-media-width`, or this device's memory).
 * - `mode b`, `n` — no inline style at first, written `n` frames later (the
 *   answer-arrives-late race).
 * - `mode c` — never written (the box answered nothing and the device
 *   remembers nothing).
 * - `drop` — MediaBand's own `landed`: the reservation is dropped the moment
 *   the bytes are here (`reserved` holds the id), so the drawn size is the
 *   image's own from then on. This is the app's real state machine.
 * - `insert_at` — the frame the tile is drawn on (`draw_of` holds a tile with
 *   no shape, so a cold row draws nothing first).
 * - `hold: true` — the picture's request is paused in the loader until the
 *   first frame boundary at/after `release_at`.
 */
const SCENARIOS = [
	// ── (a) the answer known, from the first paint ──────────────────────
	{ id: "a-wide-portrait", img: "wide", mode: "a", hold: true, release_at: 8 },
	{ id: "a-tall-portrait", img: "tall", mode: "a", hold: true, release_at: 8 },
	{ id: "a-landscape", img: "land", mode: "a", hold: true, release_at: 8 },
	// ── the app's real row: reserve dropped when the bytes land ─────────
	{ id: "ad-wide-portrait", img: "wide", mode: "a", drop: true, hold: true, release_at: 8 },
	{ id: "ad-tall-portrait", img: "tall", mode: "a", drop: true, hold: true, release_at: 8 },
	{ id: "ad-wide-portrait-quick", img: "wide", mode: "a", drop: true, hold: true, release_at: 0 },
	{ id: "ad-tall-portrait-quick", img: "tall", mode: "a", drop: true, hold: true, release_at: 0 },
	// the human's exact cold chat: nothing (the tile is held), then the tile on
	// the frame the answer arrives, then the bytes
	{ id: "cold-wide-portrait", img: "wide", mode: "a", drop: true, insert_at: 3, hold: true, release_at: 6 },
	{ id: "cold-tall-portrait", img: "tall", mode: "a", drop: true, insert_at: 3, hold: true, release_at: 6 },
	// ── (b) the answer lands late ───────────────────────────────────────
	{ id: "b1-wide-portrait", img: "wide", mode: "b", n: 1, hold: true, release_at: 0 },
	{ id: "b2-wide-portrait", img: "wide", mode: "b", n: 2, hold: true, release_at: 0 },
	{ id: "b5-wide-portrait", img: "wide", mode: "b", n: 5, hold: true, release_at: 0 },
	{ id: "b1-tall-portrait", img: "tall", mode: "b", n: 1, hold: true, release_at: 0 },
	{ id: "b5-tall-portrait", img: "tall", mode: "b", n: 5, hold: true, release_at: 0 },
	{ id: "b5-landscape", img: "land", mode: "b", n: 5, hold: true, release_at: 0 },
	// ── (c) no reservation at all, and the cache arms ───────────────────
	{ id: "c-wide-portrait", img: "wide", mode: "c", hold: true, release_at: 0 },
	{ id: "c-tall-portrait", img: "tall", mode: "c", hold: true, release_at: 0 },
	{ id: "ad-wide-portrait-memcache", img: "wide", mode: "a", drop: true, hold: false, warm: true },
	{ id: "ad-tall-portrait-memcache", img: "tall", mode: "a", drop: true, hold: false, warm: true },
	{ id: "ad-wide-portrait-blob", img: "wide", mode: "a", drop: true, hold: false, blob: true },
	{ id: "ad-tall-portrait-blob", img: "tall", mode: "a", drop: true, hold: false, blob: true },
	// ── the widths the chat really gives a picture ──────────────────────
	{ id: "ad-wide-portrait-user", img: "wide", shape: "user", mode: "a", drop: true, hold: true, release_at: 8 },
	{ id: "ad-wide-portrait-col390", img: "wide", col: 390, mode: "a", drop: true, hold: true, release_at: 8 },
	{ id: "b5-wide-portrait-user", img: "wide", shape: "user", mode: "b", n: 5, hold: true, release_at: 0 },
]

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

const browser = await launch({ profile: resolve(HERE, "profile") })
const page = await open_page(browser)
await page.set_viewport({ width: 1200, height: 900 })

let held = null
let hold_wanted = false
let released_at = null
let arrivals = []
browser.conn.on("Fetch.requestPaused", (p, s) => {
	if (s !== page.sessionId) return
	// Only a scenario that asks for it holds the picture open; every other
	// request (the page itself, and the arms that want the bytes at once) is
	// let straight through.
	if (hold_wanted && /\/img\//.test(p.request.url)) {
		held = p.requestId
		return
	}
	page.cmd("Fetch.continueRequest", { requestId: p.requestId }).catch(() => {})
})
browser.conn.on("Network.responseReceived", (p, s) => {
	if (s !== page.sessionId) return
	if (/\/img\/|^blob:/.test(p.response.url))
		arrivals.push({
			url: p.response.url.startsWith("blob:") ? "blob:" : p.response.url.split("/").pop(),
			status: p.response.status,
			mime: p.response.mimeType,
			fromDiskCache: !!p.response.fromDiskCache,
			fromMemoryCache: !!p.response.fromMemoryCache,
		})
})
await page.cmd("Fetch.enable", { patterns: [{ urlPattern: "*img/*" }] })

async function scenario(sc) {
	const im = IMGS[sc.img]
	const cfg = {
		img: im.f,
		w: im.w,
		h: im.h,
		col: sc.col ?? 768,
		shape: sc.shape ?? "assistant",
		mode: sc.mode,
		n: sc.n ?? 1,
		insert_at: sc.insert_at ?? 0,
		drop: !!sc.drop,
		blob: !!sc.blob,
		tag: sc.id,
	}
	const dir = resolve(HERE, "fix-frames", sc.id)
	mkdirSync(dir, { recursive: true })

	if (!sc.warm) await page.goto(PAGE)
	await page.eval(`window.__arm(${JSON.stringify(cfg)})`)
	if (sc.blob) await page.eval(`window.__blob(${JSON.stringify(readFileSync(resolve(HERE, im.f)).toString("base64"))})`)

	const col = await page.eval(
		`(() => { const r = document.getElementById("column").getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width } })()`
	)
	const clip = { x: Math.max(0, col.x - 6), y: Math.max(0, col.y - 2), width: col.w + 12, height: 400 }

	held = null
	hold_wanted = !!sc.hold
	released_at = null
	arrivals = []
	const frames = []
	const shots = []
	for (let f = 0; f < FRAMES; f++) {
		if (sc.hold && held && f >= (sc.release_at ?? 0)) {
			const id = held
			held = null
			released_at = f
			await page.cmd("Fetch.continueRequest", { requestId: id }).catch(() => {})
		}
		const rec = await page.eval(`window.__step()`)
		const name = `f${String(f).padStart(2, "0")}.png`
		writeFileSync(resolve(dir, name), await page.screenshot(clip))
		shots.push(name)
		frames.push({ ...rec.after, paint: rec.paint, insert: rec.insert ?? null })
	}

	return { id: sc.id, cfg, image: im.note, hold: !!sc.hold, release_at: sc.release_at ?? null, released_at, clip, responses: arrivals.slice(), shots, frames }
}

const out = []
for (const sc of SCENARIOS) {
	let rec
	if (sc.warm) {
		// A second pass in the same document: whatever the browser kept is what
		// this one rides. (`file://` is never written to the disk cache — the
		// response log below says so per row.)
		const first = await scenario({ ...sc, warm: true })
		rec = await scenario({ ...sc, warm: false })
		rec.pass = 2
		rec.responses = first.responses.concat(rec.responses)
		await page.goto(PAGE)
	} else rec = await scenario(sc)
	out.push(rec)
	process.stderr.write(`· ${sc.id}\n`)
}

await sleep(50)
writeFileSync(resolve(HERE, "fix-frames.json"), JSON.stringify(out, null, 1))

// ── the table ────────────────────────────────────────────────────────
const pad = (s, n) => String(s ?? "").padEnd(n)
const num = (s, n) => String(s ?? "").padStart(n)

/** The picture's own quotient for that frame: the bytes' if they are here,
 *  the reservation's while they are not. */
const own_ratio = (r, cfg) => (r.nat_w > 0 && r.nat_h > 0 ? r.nat_w / r.nat_h : r.w > 0 && r.h > 0 && r.inline ? cfg.w / cfg.h : r.w > 0 && r.h > 0 ? r.w / r.h : 0)

let md = `# picbox — the one-picture tile, frame by frame

Chromium headless over CDP, \`file://\` only, no server. Each row is one moment of
one animation frame of one scenario: the mutation of that frame, one rAF, a
task turn — and the PNG beside it is that same state (the PNG is
\`fix-frames/<scenario>/f<NN>.png\`).

- \`mode a\` = the fixed \`reserve_style\` (\`width: min(<w>px, calc(22rem * <w> / <h>));\n  aspect-ratio: auto <w> / <h>\`), the tile's own height cap carried back through
  the ratio — in the markup from the first paint; \`mode b\` = written \`n\` frames later;
  \`mode c\` = never written.
- \`drop\` = the app's own \`landed\`: the reservation is dropped the moment the
  bytes are here, so the size drawn afterwards is the image's own.
- \`hold\`/\`released_at\` = the picture's request is paused in the loader
  (\`Fetch.requestPaused\` sees \`file://\`) and released on that frame.
- \`insert_at\` = the frame the tile is drawn on — a cold row draws nothing at
  all until the box answers (\`lib/media_band.js::draw_of\`).

\\* marks a frame whose box fills the media width **and** whose quotient is not
the picture's own — the flash. \~ marks a frame whose quotient is wrong without
filling the width (the same independent clamps, on a picture narrower than the
column). (A picture that legitimately fills the width — a landscape wider than
the column, once loaded — carries the right quotient and so no mark.)

Three rows per frame, three moments: 'Ni' = at insertion, before the first
layout flush; 'Np' = inside that frame's rAF callback (what Blink is about to
render — a load event is a task and cannot run here); 'N' = after that frame's
task turn, which is where a queued load (and MediaBand's landed, in the
microtask after it) takes effect. **The PNG is row 'N'.**

Images (copies, under \`img/\`):
`
for (const [k, v] of Object.entries(IMGS)) md += `- \`${k}\` = \`${v.f}\` — ${v.note}\n`
md += `\nThe column is 768px (\`index.scss\`'s \`$column: 48rem\`); \`shape=user\` puts the\npicture in a \`.band { max-width: 75% }\` (576px). \`max-height: 22rem\` = 352px\n(\`html { font-size: 16px }\`).\n`

const summary = []
for (const sc of out) {
	const media = sc.frames.find((r) => r.w > 0)?.media_w ?? sc.cfg.col
	const flash = []
	const skewed = []
	const paint_bad = []
	const paint_flash = []
	md += `\n## ${sc.id}\n\n`
	md += `\`${sc.cfg.img.split("/").pop()}\` ${sc.cfg.w}×${sc.cfg.h} · mode=${sc.cfg.mode} n=${sc.cfg.n} · col=${sc.cfg.col} shape=${sc.cfg.shape}` +
		` · ${sc.cfg.insert_at ? `inserted at frame ${sc.cfg.insert_at}` : "inserted at frame 0"}` +
		` · ${sc.hold ? `bytes held, released at frame ${sc.released_at}` : sc.cfg.blob ? "bytes resident (blob:)" : "bytes not held"} · media ${media}px\n\n`
	md += `| frame | box w×h | box/media | box quotient | own quotient | inline style | nat | loaded |\n|---|---|---|---|---|---|---|---|\n`
	for (const r of sc.frames) {
		const fill = media ? r.w / media : 0
		const own = own_ratio(r, sc.cfg)
		const mine = r.w > 0 && r.h > 0 ? r.w / r.h : 0
		const distorted = own > 0 && mine > 0 && Math.abs(mine / own - 1) > 0.02
		const bad = distorted && fill > 0.98
		if (distorted) skewed.push(r.frame)
		if (bad) flash.push(r.frame)
		md += `| ${num(r.frame, 2)}${bad ? " \\*" : distorted ? " ~" : ""} | ${num(r.w.toFixed(1), 7)}×${num(r.h.toFixed(1), 6)} | ${fill.toFixed(3)} | ${mine ? mine.toFixed(3) : "—"} | ${own ? own.toFixed(3) : "—"} | \`${r.inline || "—"}\` | ${r.nat_w}×${r.nat_h} | ${r.complete} |\n`
		for (const [tag, row] of [
			["i", r.insert],
			["p", r.paint],
		]) {
			if (!row) continue
			const rf = media ? row.w / media : 0
			if (tag === "p" && own > 0 && row.w > 0 && row.h > 0) {
				const pm = row.w / row.h
				if (Math.abs(pm / own - 1) > 0.02) {
					paint_bad.push(r.frame)
					if (rf > 0.98) paint_flash.push(r.frame)
				}
			}
			md += `| ${num(r.frame, 2)}${tag} | ${num(row.w.toFixed(1), 7)}×${num(row.h.toFixed(1), 6)} | ${rf.toFixed(3)} | ${row.w > 0 ? (row.w / row.h).toFixed(3) : "—"} | ${own ? own.toFixed(3) : "—"} | \`${row.inline || "—"}\` | ${row.nat_w}×${row.nat_h} | ${row.complete} |\n`
		}
	}
	md += `\nPNGs: \`fix-frames/${sc.id}/\` (f00…f13)`
	if (sc.responses.length) md += ` · responses: ${JSON.stringify(sc.responses.slice(0, 4))}`
	md += `\n`
	summary.push({
		id: sc.id,
		media,
		flash: flash.join(", ") || "—",
		skewed: skewed.join(", ") || "—",
		paint_flash: paint_flash.join(", ") || "—",
		paint_bad: paint_bad.join(", ") || "—",
		released_at: sc.released_at,
	})
}

let head = `\n## Every scenario at a glance\n\n| scenario | media px | **PNG** rows that flash (fill the media, wrong quotient) | **paint** rows that flash | any wrong quotient (PNG / paint) | bytes released |\n|---|---|---|---|---|---|\n`
for (const s of summary)
	head += `| ${s.id} | ${s.media} | ${s.flash} | ${s.paint_flash} | ${s.skewed} / ${s.paint_bad} | ${s.released_at ?? "—"} |\n`

writeFileSync(resolve(HERE, "fix-report.md"), md.slice(0, md.indexOf("\n## ")) + head + md.slice(md.indexOf("\n## ")))
console.log("wrote fix-frames.json + fix-report.md")
await browser.close()
