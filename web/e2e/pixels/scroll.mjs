#!/usr/bin/env node
/**
 * The shell's scroll — the seam a source guard cannot see: a real browser
 * laying out the shell's own stylesheets, and a scroller that either has
 * something to scroll or does not.
 *
 * Run it by hand, from the repo root:
 *
 *     node web/e2e/pixels/scroll.mjs
 *
 * **No stack, no dist, no build.** The document is assembled from the files
 * that own the layout — `common/optics/styles/water.css`,
 * `common/optics/styles/index.css`, `apps/talebox/shell.scss` and the `<style>`
 * block of the island that owns home's sheet — so the numbers below are about
 * *this tree's* rules and not about whatever a stack happens to be serving.
 * `shell.scss` is served as what it already is: CSS. It uses comment-only Sass
 * (`//` lines, which are stripped) and nesting, which every engine in this
 * lane's browserslist parses natively; there is no variable, mixin or import in
 * the file, so nothing is compiled and nothing can drift from the source. The
 * fixture checks its own CSS landed (the computed `#island`/`body`/`.doc`
 * properties) before it judges a scroll — a page whose stylesheet silently
 * failed to parse would otherwise pass every later line by telling the truth
 * about the wrong page.
 *
 * **What the owner reported** (2026-11-02): *the desktop talebox-app cannot
 * scroll at all* — connected, and the same build scrolling fine in Firefox.
 * The desktop app is webkit2gtk, so the suspects are the ones
 * `docs/ui/chrome.md` names: `100vh`, `height: 100%` chains, and a flex box's
 * default `min-height: auto`.
 *
 * **The shape under test**, in the two poses the shell has:
 *
 *   island   `#island` is `flex: 1; min-height: 0; overflow: hidden` inside
 *            `body{display:flex;height:100%;min-height:100dvh;overflow:hidden}`,
 *            and the island's own view scrolls its inner box — `.doc` for a
 *            document island (`index.css`), chunk's `.main`, vreji's `.room`,
 *            `main.tavla`: all of them `position: absolute; inset: 0;
 *            overflow: auto`. That box is *exactly as tall as the box it
 *            fills*, so it scrolls if and only if the box it fills is the
 *            screen — which is why the first checkpoint is `#island ===
 *            viewport` and not "`.doc` scrolls".
 *   home     `body[data-island="talebox"]` is `overflow-y: auto`: there the
 *            **document** scrolls, under the pinned machine, and the island is
 *            the sheet's own height (`flex: none`).
 *
 * Each pose is asked both ways — the box that must have range has it, and the
 * box that must not scroll does not — because "something scrolled" is also true
 * of a page where the wrong element did.
 *
 * **What it does not prove.** That the engine is the whole story. Chromium is
 * the lane's engine; webkit2gtk (the app's own engine, `webkit2gtk-4.1` 2.54
 * here) was driven by hand over the same documents, and the numbers match:
 * `#island` 800 of an 800px viewport, `.doc` 5169/800 with `scrollTop` moving
 * 300, home's document 1486/800 — with a real GTK wheel and a real smooth
 * (touchpad) scroll gesture both moving the right box. The one thing this file
 * cannot reach is the owner's own window: whether the bundle it *embeds*
 * carries these rules (`app build` — `app_dist` in `scripts/app.nu` mirrors
 * `web/dist` into `app/dist`, and `build.rs` re-embeds it).
 */
import { readFileSync } from "node:fs"
import { createServer } from "node:http"
import { resolve, dirname } from "node:path"
import { fileURLToPath } from "node:url"
import { launch, open_page } from "./cdp.mjs"

const HERE = dirname(fileURLToPath(import.meta.url))
const WEB = resolve(HERE, "../..")
const ROOT = resolve(WEB, "..")
const WIDTH = 1100 // the app's own window (`app/src-tauri/src/lib.rs`)
const HEIGHT = 800

/**
 * A stylesheet as the browser can read it: the file's `//` comment lines gone,
 * everything else byte for byte. Sass and CSS agree on the rest of this file —
 * it has no variable, mixin or import — and nesting is CSS now.
 */
function css_text(file) {
	const out = []
	let in_block = false
	let quote = null
	for (const raw of readFileSync(file, "utf8").split("\n")) {
		let line = ""
		for (let i = 0; i < raw.length; i++) {
			const c = raw[i]
			if (in_block) {
				line += c
				if (c === "*" && raw[i + 1] === "/") {
					line += "/"
					i++
					in_block = false
				}
				continue
			}
			if (quote) {
				line += c
				if (c === "\\") line += raw[++i] ?? ""
				else if (c === quote) quote = null
				continue
			}
			if (c === '"' || c === "'") quote = c
			if (c === "/" && raw[i + 1] === "*") {
				in_block = true
				line += "/*"
				i++
				continue
			}
			if (c === "/" && raw[i + 1] === "/") break // the Sass comment
			line += c
		}
		out.push(line)
	}
	return out.join("\n")
}

/** The `<style>` block a Svelte component carries — the island's own rules. */
function svelte_style(file) {
	const text = readFileSync(file, "utf8")
	const at = text.lastIndexOf("<style>")
	if (at < 0) throw new Error(`${file} carries no <style> block`)
	return text.slice(at + "<style>".length, text.lastIndexOf("</style>"))
}

const WATER = css_text(resolve(WEB, "common/optics/styles/water.css"))
const INDEX = css_text(resolve(WEB, "common/optics/styles/index.css"))
const SHELL = css_text(resolve(WEB, "apps/talebox/shell.scss"))
const HOME = svelte_style(resolve(WEB, "apps/talebox/Home.svelte"))

const tall = Array.from({ length: 120 }, (_, i) => `<p>line ${i}</p>`).join("")
const strips = Array.from({ length: 14 }, (_, i) => `<div class="strip">strip ${i}</div>`).join("")

/** One document per pose, all of them in `shell.html`'s own shape: `#island`
 *  first and `#chrome` last, because that order is part of what the stylesheet
 *  answers (home's chrome is a flex item there, everywhere else a fixed layer). */
function document_for(pose) {
	const island = (inner) =>
		`<main id="island">${inner}</main><div id="chrome"></div>`
	const body = {
		"island-tall": island(`<div class="doc">${tall}</div>`),
		"island-short": island(`<div class="doc"><p>one line</p></div>`),
		home:
			`<main id="island"><div class="sheet">` +
			`<div class="pill" aria-hidden="true"></div><div class="strips">${strips}</div>` +
			`</div></main><div id="chrome"><div class="gears-box"></div></div>`,
	}[pose]
	const home = pose === "home" ? ` data-island="talebox"` : ""
	return `<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, height=device-height, initial-scale=1.0">
<style>${WATER}</style><style>${INDEX}</style><style>${SHELL}</style><style>${HOME}</style>
</head><body class="hue-scope"${home}>${body}</body></html>`
}

/** The pose's own scroller: home scrolls the document, an island its view. */
const SCROLLER = `document.body.dataset.island === 'talebox'
	? document.scrollingElement
	: document.querySelector('#island .doc')`

/** What the page says about itself. */
const MEASURE = `(() => {
	const cs = (el) => getComputedStyle(el)
	const box = (el) => el && ({ ch: el.clientHeight, sh: el.scrollHeight, top: el.scrollTop })
	const island = document.getElementById('island')
	const doc = document.scrollingElement
	const s = ${SCROLLER}
	return JSON.stringify({
		vp: { w: innerWidth, h: innerHeight },
		body: { ...box(document.body), overflow: cs(document.body).overflowY },
		island: { ...box(island), position: cs(island).position, overflow: cs(island).overflowY },
		page: { ch: doc.clientHeight, sh: doc.scrollHeight, top: doc.scrollTop },
		scrollerOn: s === doc ? 'document' : (s ? s.className : null),
		scroller: box(s),
	})
})()`

/** The same, after asking that scroller for `by` pixels. */
const SCROLL = (by) => `(() => {
	const s = ${SCROLLER}
	s.scrollTop = ${by}
	return JSON.stringify({ moved: s.scrollTop })
})()`

const checks = []
const check = (what, ok, detail) => {
	checks.push({ what, ok })
	console.log(`${ok ? "ok  " : "FAIL"} ${what}${detail ? ` — ${detail}` : ""}`)
}
const near = (a, b, slack = 2) => Math.abs(a - b) <= slack
const n = Math.round

async function main() {
	const docs = new Map(
		["island-tall", "island-short", "home"].map((p) => [`/${p}`, document_for(p)])
	)
	const server = createServer((req, res) => {
		const page = docs.get(new URL(req.url, "http://x").pathname)
		if (!page) return void res.writeHead(404).end()
		res.writeHead(200, { "content-type": "text/html; charset=utf-8" })
		res.end(page)
	})
	await new Promise((r) => server.listen(0, "127.0.0.1", r))
	const base = `http://127.0.0.1:${server.address().port}`

	const browser = await launch({ profile: resolve(ROOT, ".tmp/pixels/scroll-profile") })
	try {
		const page = await open_page(browser)
		await page.set_viewport({ width: WIDTH, height: HEIGHT })
		const load = async (name) => {
			await page.goto(`${base}/${name}`)
			return JSON.parse(await page.eval(MEASURE))
		}
		const scroll = async (by) => JSON.parse(await page.eval(SCROLL(by)))

		// ── the fixture is the shell ────────────────────────────────────────
		// Before any scroll is judged: the stylesheets really landed, and this
		// is the shell's shape rather than a paragraph that happens to scroll.
		{
			const m = await load("island-tall")
			check(
				"the island pose is the shell's (water.css, index.css and shell.scss all applied)",
				m.body.overflow === "hidden" &&
					m.island.position === "relative" &&
					m.island.overflow === "hidden" &&
					m.scrollerOn === "doc",
				`body overflow ${m.body.overflow}, #island ${m.island.position}/${m.island.overflow}, ` +
					`scroller ${m.scrollerOn}`
			)
			// The bounded box every `inset: 0` scroller in every island fills.
			check(
				"the island is the viewport, not its content",
				near(m.island.ch, m.vp.h),
				`#island ${n(m.island.ch)}px in ${m.vp.h}px`
			)
			check(
				"…and the page under an island does not scroll: the island scrolls inside itself",
				near(m.page.sh, m.page.ch),
				`document ${m.page.sh}/${m.page.ch}`
			)
		}

		// ── a tall page: the island's own box is the scroller ───────────────
		{
			const m = await load("island-tall")
			const s = await scroll(300)
			check(
				"a tall document island: `.doc` overflows its box",
				m.scroller.sh > m.scroller.ch + 100,
				`.doc ${m.scroller.sh}/${m.scroller.ch}`
			)
			check("…and setting scrollTop moves it", near(s.moved, 300), `asked 300, got ${n(s.moved)}`)
			check(
				"…while the page under it stayed put",
				near(m.page.top, 0),
				`document scrollTop ${n(m.page.top)}`
			)
		}

		// ── a short page: no range, and none smuggled in ────────────────────
		{
			const m = await load("island-short")
			const s = await scroll(300)
			check(
				"a short page: `.doc` has no range, and does not scroll",
				near(m.scroller.sh, m.scroller.ch) && s.moved === 0,
				`.doc ${m.scroller.sh}/${m.scroller.ch}, asked 300, got ${n(s.moved)}`
			)
		}

		// ── home: the document is the scroller ──────────────────────────────
		{
			const m = await load("home")
			const s = await scroll(200)
			check(
				"home: the island is the machine plus the sheet, and the document is the scroller",
				m.scrollerOn === "document" && m.island.ch > m.vp.h && m.page.sh > m.page.ch + 100,
				`#island ${n(m.island.ch)}px in ${m.vp.h}px, document ${m.page.sh}/${m.page.ch}`
			)
			check(
				"…and scrolling the document pulls the sheet up over the machine",
				near(s.moved, 200),
				`asked 200, got ${n(s.moved)}`
			)
		}
	} finally {
		browser.close()
		server.close()
	}

	const failed = checks.filter((c) => !c.ok)
	console.log(`\n${checks.length - failed.length}/${checks.length} green`)
	if (failed.length) {
		console.log(`red: ${failed.map((c) => c.what).join("; ")}`)
		process.exitCode = 1
	}
}

main().catch((err) => {
	console.error(err)
	process.exitCode = 1
})
