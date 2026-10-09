#!/usr/bin/env node
/**
 * **The fixture harness for the phone's landing fix** (`4e5c3ce3`, whose base
 * is `df0ecde6`). No server, no port, no stack, no network: two throwaway
 * trees are extracted from this repo's own git objects under this directory,
 * each gets a throwaway entry (`web/apps/tavla/__open.html`) that mounts the
 * real island with the real sheet, parcel compiles it *inside the throwaway
 * tree*, the one html/js/css is inlined into a single standalone file, and
 * chromium is driven over it as a `file://` URL through
 * `web/e2e/pixels/cdp.mjs` (the house pattern; never `pixels/shoot.mjs`).
 *
 *   node .mush/scratch/tavla-open/open-shoot.mjs [build|shoot|all]
 *
 * The blob `localStorage` hands the island is a shim (one classic inline
 * script, so it is installed before any module evaluates), which is why the
 * socket never speaks and the cache seed is what the island draws:
 *
 *   ?c=babab_dabab   the link a notice's tap is — the blob's `current_id` null
 *   ?held=1          no query; the blob's `current_id` is the room, so a phone
 *                    is left holding a room whose screen is the list
 */
import { execSync } from "node:child_process"
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs"
import { dirname } from "node:path"
import { launch, open_page, png_size } from "../../../web/e2e/pixels/cdp.mjs"

const HERE = new URL(".", import.meta.url).pathname
const ROOT = new URL("../../../", import.meta.url).pathname
const WNODE = ROOT + "web/node_modules"

const ROOM = "babab_dabab"
const N1 = "babab-babab-babab-babab"
const N2 = "dabab-dabab-dabab-dabab"
const TITLE = "bob"

const REVS = [
	["before", "HEAD^"],
	["after", "HEAD"],
]

// ── the throwaway entry ────────────────────────────────────────────────
/** The classic bootstrap: the two globals `@utils/base.js` reads before a
 *  module can run, an in-memory `localStorage` (a `file://` page's own is an
 *  opaque origin's, and a browser may refuse it), the seed blob
 *  (`lib/storage.js`'s `SHAPE = 1`), a `fetch` that answers the two doors the
 *  island asks before it draws, and a `WebSocket` that never opens — so the
 *  cache is the only thing that can be on screen. */
const BOOT = `(function () {
	globalThis.SHELL = true
	globalThis.PREFIX = ""
	var ROOM = ${JSON.stringify(ROOM)}
	var store = new Map()
	try {
		Object.defineProperty(window, "localStorage", {
			configurable: true,
			get: function () {
				return {
					getItem: function (k) { return store.has(String(k)) ? store.get(String(k)) : null },
					setItem: function (k, v) { store.set(String(k), String(v)) },
					removeItem: function (k) { store.delete(String(k)) },
					clear: function () { store.clear() },
					key: function (i) { return Array.from(store.keys())[i] || null },
					get length() { return store.size },
				}
			},
		})
	} catch (e) { console.warn("tavla-open: no localStorage shim:", e) }
	// ?held=1 is the held-room page: no query to land on, the blob's own
	// current_id the room the list is left holding.
	var held = location.search.indexOf("held=1") >= 0
	var now = Math.floor(Date.now() / 1000)
	var blob = {
		v: 1,
		user: "alice",
		current_id: held ? ROOM : null,
		conversations: [{
			id: ROOM,
			title: ${JSON.stringify(TITLE)},
			members: ["alice", ${JSON.stringify(TITLE)}],
			assistant: false,
			unread: true,
			updated: now - 60,
			last: { name: ${JSON.stringify(TITLE)}, preview: "hello there", at: now - 60 },
		}],
		transcripts: {},
	}
	blob.transcripts[ROOM] = {
		seq: 2,
		messages: [
			{ node: ${JSON.stringify(N1)}, role: "user", content: "hello there", at: now - 120 },
			{ node: ${JSON.stringify(N2)}, role: "user", content: "hello there", at: now - 60 },
		],
	}
	try { localStorage.setItem("tavla:cache", JSON.stringify(blob)) } catch (e) {}
	window.__calls = []
	window.fetch = function (url, opts) {
		var u = String(url)
		window.__calls.push({ url: u, method: (opts && opts.method) || "GET" })
		var body = {}
		if (/\\/auth\\/user(\\?|$)/.test(u)) body = { user: "alice" }
		else if (/\\/auth\\/fed(\\?|$)/.test(u)) body = { members: [{ user: "alice" }, { user: ${JSON.stringify(TITLE)} }] }
		return Promise.resolve(new Response(JSON.stringify(body), {
			status: 200,
			headers: { "content-type": "application/json" },
		}))
	}
	function Sock() { this.readyState = 0 }
	Sock.prototype.addEventListener = function () {}
	Sock.prototype.removeEventListener = function () {}
	Sock.prototype.send = function () {}
	Sock.prototype.close = function () {}
	window.WebSocket = Sock
})()
`

const OPEN_HTML = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>tavla island, fixture</title>
</head>
<body>
<!-- The shell's own frame: the island is mounted full-bleed (apps/talebox/
     shell.js gives an island its pane; App.svelte's main.tavla is what the
     sheet nests under). -->
<div id="island" style="position:fixed;inset:0;overflow:hidden"></div>
<script>${BOOT.replace(/<\/script>/gi, "<\\/script>")}</script>
<script type="module" src="./__open.js"></script>
</body>
</html>
`

const OPEN_JS = `import Index from "./Index.svelte" /* eslint-disable-line */
new Index({ target: document.getElementById("island") })
`

// ── the build ─────────────────────────────────────────────────────────
function build(rev, ref) {
	const sha = execSync(`git -C ${ROOT} rev-parse ${ref}`).toString().trim()
	console.log(`   ${rev} = ${ref} = ${sha}`)
	const tree = `${HERE}tree-${rev}`
	const dist = `${HERE}dist-${rev}`
	rmSync(tree, { recursive: true, force: true })
	rmSync(dist, { recursive: true, force: true })
	mkdirSync(tree, { recursive: true })
	execSync(`git -C ${ROOT} archive ${sha} | tar -x -C ${tree}`)
	symlinkSync(WNODE, `${tree}/web/node_modules`)
	writeFileSync(`${tree}/web/apps/tavla/__open.html`, OPEN_HTML)
	writeFileSync(`${tree}/web/apps/tavla/__open.js`, OPEN_JS)

	// The entry is not a named target in that package.json, and with `targets`
	// declared Parcel builds *only* named ones — measured: the bare entry and
	// `--dist-dir` both wrote nothing at all ("Built in 348ms", empty dist).
	// So the recipe's fallback is the road: a throwaway `__open` target whose
	// `distDir` is under HERE. (`tree-*/web/dist_watch` is a throwaway tree's
	// own, never the workspace's.)
	const pkg_path = `${tree}/web/package.json`
	const pkg = JSON.parse(readFileSync(pkg_path, "utf8"))
	pkg.targets.__open = { source: "apps/tavla/__open.html", distDir: dist, publicUrl: "./" }
	writeFileSync(pkg_path, JSON.stringify(pkg, null, 2))
	execSync(`./node_modules/.bin/parcel build --target __open --no-source-maps`, {
		cwd: `${tree}/web`,
		stdio: ["ignore", "inherit", "inherit"],
	})
	const files = existsSync(dist) ? readdirSync(dist) : []
	const html_name = files.find((f) => f.endsWith(".html"))
	const js_name = files.find((f) => f.endsWith(".js"))
	const css_name = files.find((f) => f.endsWith(".css"))
	if (!html_name || !js_name || !css_name)
		throw new Error(`dist-${rev} is not html+js+css: ${JSON.stringify(files)}`)
	const stray = files.filter((f) => f.endsWith(".js") && f !== js_name)
	console.log(
		`   dist-${rev}: ${html_name}, ${js_name}, ${css_name}` +
			(stray.length ? ` — beside the entry's chunk: ${stray.join(", ")} (a lazy chunk; see EVIDENCE.md)` : "")
	)
	const html = inline(`${dist}/${html_name}`, rev)
	return { sha, dist, files, html }
}

/** One standalone html: every asset inlined, because a `file://` page fetches
 *  nothing beside itself (an external module script is a CORS refusal). */
function inline(src, rev) {
	let html = readFileSync(src, "utf8")
	const at = dirname(src) + "/"
	const read = (href) => readFileSync(at + href.replace(/^\.\//, "").split("?")[0], "utf8")
	html = html.replace(/<link[^>]*rel=modulepreload[^>]*>\s*/g, "")
	// Parcel's own html is minified: attributes arrive unquoted (`href=x.css`).
	const attr = (tag, name) =>
		new RegExp(`${name}=(?:"([^"]*)"|'([^']*)'|([^\\s>]+))`).exec(tag)?.slice(1).find((v) => v !== undefined)
	html = html.replace(/<link[^>]*rel=("stylesheet"|'stylesheet'|stylesheet)[^>]*>/g, (tag) => {
		const href = attr(tag, "href")
		return `<style>\n${read(href)}\n</style>`
	})
	let scripts = 0
	html = html.replace(/<script([^>]*)><\/script>/g, (tag, inner) => {
		const href = attr(inner, "src")
		if (!href || !/\.js(\?|$)/.test(href)) return tag
		scripts++
		const js = read(href)
		const c = chunks(js, `${rev}: ${href}`)
		if (c.dyn) console.log(`   NOTE: ${c.dyn} dynamic import site(s) in ${href}; chunks named: ${JSON.stringify(c.files)}`)
		const module = /type=("module"|'module'|module)/.test(inner)
		return `<script${module ? ' type="module"' : ""}>\n${js}\n</script>`
	})
	// The classic bootstrap must be in the page, ahead of the module. Parcel
	// inlines a classic `<script>` it was handed; if this build's did not, it
	// goes in by hand rather than silently measuring a page with no seed.
	const module_at = html.indexOf('type="module"')
	if (module_at < 0) throw new Error(`${rev}: no module script in ${src}`)
	if (!/SHELL/.test(html.slice(0, module_at)))
		html = html.replace(
			'<script type="module"',
			`<script>${BOOT.replace(/<\/script>/gi, "<\\/script>")}</script>\n<script type="module"`
		)
	const out = `${HERE}open-${rev}.html`
	writeFileSync(out, html)
	console.log(`   inlined ${scripts} script(s) -> ${out} (${html.length} bytes)`)
	return out
}

/** **The build's chunks.** A `file://` page fetches nothing beside itself (an
 *  opaque origin), so a bundle that asks a second file for the code it needs
 *  is a bundle the fixture cannot drive. A *bare static* import left in the
 *  output would be exactly that and is a hard stop. A **dynamic** one is a
 *  lazy road: this build has exactly one, kurji's `stage.js`
 *  (`Gallery.svelte`'s `import("../kurji/stage.js")`, fired only by opening a
 *  picture), and the shot loop proves it is never asked for — the js request
 *  log beside each shot, and `window.__errors`, are the evidence. Said, never
 *  quietly assumed. */
function chunks(js, what) {
	const stat = /^\s*import\s*["']/m.exec(js)
	if (stat)
		throw new Error(`${what}: a bare static import is left in the bundle (${JSON.stringify(stat[0])})`)
	const dyn = [...js.matchAll(/\bimport\s*\(/g)].length
	const files = [...new Set([...js.matchAll(/["']([\w.\-/]+\.js)["']/g)].map((m) => m[1]))]
	return { dyn, files }
}

// ── the shoot ─────────────────────────────────────────────────────────
const MEASURE = `(() => {
	const ca = document.querySelector(".chat-area")
	const h1 = document.querySelector(".chat-area header h1")
	const rows = [...document.querySelectorAll(".conv-item")]
	const mid = document.elementFromPoint(Math.floor(innerWidth / 2), Math.floor(innerHeight / 2))
	const calls = window.__calls || []
	return {
		coarse: matchMedia("(pointer: coarse)").matches,
		fine: matchMedia("(pointer: fine)").matches,
		innerWidth: innerWidth,
		innerHeight: innerHeight,
		hasFocus: document.hasFocus(),
		hidden: document.hidden,
		list_front: !!document.querySelector("main.tavla.list-front"),
		chat_visibility: ca ? getComputedStyle(ca).visibility : null,
		msg_count: document.querySelectorAll(".log .msg").length,
		log_visible: (() => { const l = document.querySelector(".log"); return l ? !!l.checkVisibility({ visibilityProperty: true }) : null })(),
		visible_msg_count: [...document.querySelectorAll(".log .msg")].filter((el) => el.checkVisibility({ visibilityProperty: true })).length,
		header_h1: h1 ? h1.textContent.trim() : null,
		conv_items: rows.map((el) => el.className),
		active_count: document.querySelectorAll(".conv-item.active").length,
		conv_dot_count: document.querySelectorAll(".conv-item .conv-dot").length,
		seen_calls: calls.filter((c) => /\\/seen$/.test(c.url)).map((c) => c.method + " " + c.url),
		call_count: calls.length,
		centre_el: mid ? mid.tagName.toLowerCase() + (mid.className ? "." + String(mid.className).trim().replace(/\\s+/g, ".") : "") : null,
		errors: window.__errors || [],
		main_class: document.querySelector("main.tavla") ? document.querySelector("main.tavla").className : null,
	}
})()`

const PAGES = [
	["link", `?c=${ROOM}`],
	["list", "?held=1"],
]
const SIZES = [
	["1280x800", 1280, 800, false],
	["412x900", 412, 900, true],
]

async function shoot(rev) {
	const shots = []
	const browser = await launch({ profile: `${HERE}chrome-profile` })
	try {
		for (const [page_name, search] of PAGES)
			for (const [size, width, height, touch] of SIZES) {
				const page = await open_page(browser)
				await page.set_viewport({ width, height, touch })
				await page.cmd("Page.bringToFront")
				let focused = await page.eval("document.hasFocus()")
				let emulated = false
				if (!focused) {
					// Headless without a hand on it: focus emulation is the only
					// way `in_front()` (`lib/read.js`) can be true. Said, never
					// silent — the read-mark claim depends on it.
					await page.cmd("Emulation.setFocusEmulationEnabled", { enabled: true })
					emulated = true
				}
				await page.goto(`file://${HERE}open-${rev}.html${search}`)
				await page.settle(1600)
				const m = await page.eval(MEASURE)
				// The one thing a `file://` page cannot do: fetch beside itself. The
				// build carries kurji's lazy `stage` chunk (`Gallery.svelte`'s
				// `import("../kurji/stage.js")`, fired only by opening a picture);
				// this says whether anything ever asked for it.
				const stray = page.requests
					.filter((r) => /\.js(\?|$)/.test(r.url))
					.map((r) => `${r.method} ${r.url} -> ${r.status}`)
				const shot = await page.screenshot()
				const png = `${HERE}${rev}-${page_name}-${size}.png`
				writeFileSync(png, shot)
				const px = png_size(shot)
				shots.push({ rev, page: page_name, search, size, emulated, png, px, actions: page.actions ?? [], stray, m })
				console.log(
					`\n## ${rev} ${page_name} ${size} ${search} -> ${rev}-${page_name}-${size}.png (${px.width}x${px.height})`
				)
				console.log(
					`   coarse=${m.coarse} viewport=${m.innerWidth}x${m.innerHeight} focus=${m.hasFocus} hidden=${m.hidden}` +
						` (bringToFront alone: ${focused}${emulated ? ", focus emulation on" : ""})`
				)
				console.log(
					`   main.tavla = ${JSON.stringify(m.main_class)}; list-front=${m.list_front}; chat-area.visibility=${m.chat_visibility}; centre=${m.centre_el}`
				)
				console.log(
					`   .log .msg=${m.msg_count} (visibly drawn: ${m.log_visible}, visible rows: ${m.visible_msg_count}); h1=${JSON.stringify(m.header_h1)}; .conv-item=${m.conv_items.length} (active ${m.active_count}); .conv-dot=${m.conv_dot_count}`
				)
				console.log(`   conv-item classes: ${JSON.stringify(m.conv_items)}`)
				console.log(`   fetch calls=${m.call_count}; /seen = ${JSON.stringify(m.seen_calls)}`)
				if (m.errors.length) console.log(`   page errors: ${JSON.stringify(m.errors)}`)
				console.log(`   requests for a .js beside the page: ${JSON.stringify(stray)}`)
				await page.cmd("Target.closeTarget", { targetId: page.targetId }).catch(() => {})
			}
	} finally {
		await browser.close()
	}
	return shots
}

// ── the claims ────────────────────────────────────────────────────────
const at = (shots, rev, page_name, size) =>
	shots.find((s) => s.rev === rev && s.page === page_name && s.size === size)

function claims(shots) {
	const out = []
	const say = (claim, ok, detail) => out.push({ claim, ok, detail })
	let s

	s = at(shots, "before", "link", "412x900")
	say(
		"before+phone+link: list-front present",
		s?.m.list_front === true,
		`list-front=${s?.m.list_front}`
	)
	say("before+phone+link: a .conv-item.active", (s?.m.active_count ?? 0) >= 1, `active=${s?.m.active_count}`)
	say("before+phone+link: chat-area hidden", s?.m.chat_visibility === "hidden", `visibility=${s?.m.chat_visibility}`)
	say("before+phone+link: .log .msg = 0", s?.m.msg_count === 0, `msg=${s?.m.msg_count} (checkVisibility=${s?.m.log_visible}, centre=${s?.m.centre_el})`)
	say(
		"before+phone+link: no message is visibly drawn (0 on a screen whose chat stands down)",
		s?.m.visible_msg_count === 0,
		`visible rows=${s?.m.visible_msg_count} of ${s?.m.msg_count} in the DOM; .chat-area visibility=${s?.m.chat_visibility}; centre=${s?.m.centre_el}`
	)
	s = at(shots, "after", "link", "412x900")
	say("after+phone+link: list-front absent", s?.m.list_front === false, `list-front=${s?.m.list_front}`)
	say("after+phone+link: chat-area visible", s?.m.chat_visibility === "visible", `visibility=${s?.m.chat_visibility}`)
	say("after+phone+link: .log .msg >= 2", (s?.m.msg_count ?? 0) >= 2, `msg=${s?.m.msg_count}`)
	say("after+phone+link: h1 is the room's title", s?.m.header_h1 === TITLE, `h1=${JSON.stringify(s?.m.header_h1)}`)

	s = at(shots, "before", "list", "412x900")
	say("before+phone+held: list-front present", s?.m.list_front === true, `list-front=${s?.m.list_front}`)
	say("before+phone+held: the room's row is .active", (s?.m.active_count ?? 0) >= 1, `active=${s?.m.active_count} ${JSON.stringify(s?.m.conv_items)}`)
	say("before+phone+held: its unread dot is absent", s?.m.conv_dot_count === 0, `dots=${s?.m.conv_dot_count}`)
	say(
		"before+phone+held: a /seen POST for the room",
		(s?.m.seen_calls ?? []).some((c) => c.includes(`/tavla/conversations/${ROOM}/seen`)),
		`seen=${JSON.stringify(s?.m.seen_calls)}`
	)

	s = at(shots, "after", "list", "412x900")
	say("after+phone+held: list-front present", s?.m.list_front === true, `list-front=${s?.m.list_front}`)
	say("after+phone+held: no .conv-item.active", s?.m.active_count === 0, `active=${s?.m.active_count}`)
	say("after+phone+held: the room's unread dot is present", (s?.m.conv_dot_count ?? 0) >= 1, `dots=${s?.m.conv_dot_count}`)
	say("after+phone+held: no /seen POST", (s?.m.seen_calls ?? []).length === 0, `seen=${JSON.stringify(s?.m.seen_calls)}`)

	for (const rev of ["before", "after"]) {
		s = at(shots, rev, "link", "1280x800")
		say(
			`desk+link (${rev}): the conversation is drawn`,
			s?.m.chat_visibility === "visible" && (s?.m.msg_count ?? 0) >= 2 && s?.m.header_h1 === TITLE,
			`visibility=${s?.m.chat_visibility} msg=${s?.m.msg_count} h1=${JSON.stringify(s?.m.header_h1)}`
		)
	}
	for (const s of shots)
		say(
			`${s.rev}+${s.page}+${s.size}: no file fetched beside the page`,
			s.stray.length === 0 && s.m.errors.length === 0,
			`sibling js requests=${JSON.stringify(s.stray)} errors=${JSON.stringify(s.m.errors)}`
		)
	return out
}

// ── run ───────────────────────────────────────────────────────────────
const which = process.argv[2] ?? "all"
const built = []
if (which === "build" || which === "all") {
	for (const [rev, ref] of REVS) {
		console.log(`\n== building ${rev} (${ref}) ==`)
		built.push({ rev, ref, ...build(rev, ref) })
	}
	writeFileSync(`${HERE}built.json`, JSON.stringify(built.map(({ rev, ref, sha }) => ({ rev, ref, sha })), null, 2))
}
if (which === "shoot" || which === "all") {
	if (!existsSync(`${HERE}open-before.html`) || !existsSync(`${HERE}open-after.html`))
		throw new Error("no inlined html: run `build` first")
	const shots = []
	for (const [rev] of REVS) {
		console.log(`\n== shooting ${rev} ==`)
		shots.push(...(await shoot(rev)))
	}
	const rows = claims(shots)
	console.log("\n== claims ==")
	for (const c of rows) console.log(`  ${c.ok ? "PASS" : "FAIL"}  ${c.claim}  [${c.detail}]`)
	writeFileSync(
		`${HERE}shots.json`,
		JSON.stringify(
			{
				at: new Date().toISOString(),
				built: existsSync(`${HERE}built.json`)
					? JSON.parse(readFileSync(`${HERE}built.json`, "utf8"))
					: null,
				shots,
				claims: rows,
			},
			null,
			2
		)
	)
	console.log(`\nshots.json written (${shots.length} shots, ${rows.filter((c) => c.ok).length}/${rows.length} claims pass)`)
}
