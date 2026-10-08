/**
 * The scratch fixture for `/x/` (mush #349): the *real* `resolve.js`,
 * `Resolve.svelte` and tavla's `InlineChat.svelte`, served out of this
 * worktree, with tavla's store stubbed at the network — a chat card needs a
 * chat list, and the store behind one opens a socket to a box that isn't
 * here. Nothing under `web/` is written; everything lands in `.mush/scratch/`.
 *
 *   node .mush/scratch/shoot.mjs
 */
import { createServer } from "node:http"
import { mkdirSync, readFileSync, writeFileSync } from "node:fs"
import { extname, join, normalize, resolve } from "node:path"
import { fileURLToPath, pathToFileURL } from "node:url"

const HERE = fileURLToPath(new URL(".", import.meta.url))
const ROOT = resolve(HERE, "../..")
const WEB = join(ROOT, "web")
const DIST = join(HERE, "dist")
mkdirSync(DIST, { recursive: true })

const { compile } = await import(
	pathToFileURL(join(WEB, "node_modules/svelte/src/compiler/index.js")).href
)
const { launch, open_page, png_size } = await import(
	pathToFileURL(join(WEB, "e2e/pixels/cdp.mjs")).href
)

/** A component, compiled the way Parcel would, into the scratch dist. */
function compile_svelte(rel, out) {
	const src = readFileSync(join(WEB, rel), "utf8")
	const { js } = compile(src, { filename: rel, generate: "dom" })
	writeFileSync(join(DIST, out), js.code)
}
compile_svelte("common/comps/Resolve.svelte", "Resolve.js")
compile_svelte("apps/tavla/InlineChat.svelte", "InlineChat.js")

/** tavla's store, stubbed: the one chat the card is asked for. */
const STORE = `import { writable } from "svelte/store"
export const conversations = writable([{ id: "babab_dabab", title: "the kitchen thread" }])
export const conversations_arrived = writable(true)
`
writeFileSync(join(DIST, "store.js"), STORE)

const proquint = /^PROQUINT = '(.*)'$/m.exec(
	readFileSync(join(ROOT, "config/regex.toml"), "utf8"),
)[1]

const CONV = "babab_dabab"
const PHOTO = "todis_binap_samip_kiput"

const PAGE = `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<style>
	:root {
		--background-body: #fff; --background: #fff; --background-alt: #f0f0f0;
		--border: #dcdcdc; --text-main: #363636; --text-bright: #000;
		--text-muted: #70777f; --selection: #cfe8ff;
	}
	body { margin: 0; padding: 1.25em; font: 1rem/1.5 system-ui, sans-serif;
		color: var(--text-main); background: var(--background-body); }
	h2 { font-size: .8em; letter-spacing: .05em; text-transform: uppercase;
		color: var(--text-muted); margin: 1.5em 0 .4em; }
	.note { max-width: 60ch; }
	.hits { max-width: 40rem; }
	.hit { display: block; padding: .5em .75em; border-radius: 8px; color: var(--text-bright);
		text-decoration: none; border: 1px solid transparent; }
	.title { display: block; }
	.where { display: block; font-size: .8em; color: var(--text-muted);
		white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
	.went { margin: .35em 0 0; font-size: .8em; color: var(--text-muted);
		font-family: ui-monospace, monospace; }
</style>
<script>/* the shell's own page: the shape app_href reads (SHELL-4 is a shell claim) */
window.SHELL = {};
window.process = { env: { REGEX_PROQUINT: ${JSON.stringify(proquint)} } }</script>
<script type="importmap">${JSON.stringify({
	imports: {
		svelte: "/node_modules/svelte/src/runtime/index.js",
		"svelte/internal": "/node_modules/svelte/src/runtime/internal/index.js",
		"svelte/internal/disclose-version":
			"/node_modules/svelte/src/runtime/internal/disclose-version/index.js",
		"svelte/store": "/node_modules/svelte/src/runtime/store/index.js",
		"@stores/registry": "/web/common/stores/registry.js",
		"@utils/resolve": "/web/common/utils/resolve.js",
		"@utils/base": "/web/common/utils/base.js",
		"@utils/standing": "/web/common/utils/standing.js",
	},
})}</script>
</head>
<body>
	<section class="note" id="note">
		<h2>a note's body</h2>
		<p>A link to a chat — <a href="/x/${CONV}">the kitchen thread</a> — and one
		to a photo, <a href="/x/${PHOTO}">the picnic</a>.</p>
		<p class="went" data-for="note"></p>
	</section>
	<section class="hits" id="hits">
		<h2>the overlay's rows, as they are drawn</h2>
		<a class="hit" href="/x/${CONV}" data-app="tavla"
			><span class="title">the kitchen thread</span
			><span class="where">matched “kitchen”</span></a
		>
		<a class="hit" href="/x/${PHOTO}" data-app="kurji"
			><span class="title">the picnic</span
			><span class="where">matched “picnic”</span></a
		>
	</section>
	<p class="went" data-for="hits"></p>
<script type="module">
	import { INLINE, kinds_of, parse_x, provide_inline, resolve_links } from "@utils/resolve"
	import { REGISTRY } from "@stores/registry"
	import Resolve from "/scratch/dist/Resolve.js"
	window.__stage = "imports ok"
	window.__probe = {
		pro: typeof process,
		reg: typeof process === "object" ? process.env.REGEX_PROQUINT : null,
		px: parse_x("/x/babab_dabab"),
		kinds: kinds_of("babab_dabab", "tavla", REGISTRY),
		names: REGISTRY.map((e) => e.name + ":" + JSON.stringify(e.inline)),
	}
	// What the seam apps/tavla/island.js does: default as Inline
	provide_inline({
		tavla: () => import("/scratch/dist/InlineChat.js").then((m) => ({ Inline: m.default })),
	})
	window.__probe.keys = Object.keys(INLINE)
	resolve_links(document.getElementById("note"), Resolve)
	resolve_links(document.getElementById("hits"), Resolve)
	window.__probe.keys2 = Object.keys(INLINE)
	window.__probe.inline = "pending"
	import("/scratch/dist/InlineChat.js").then(
		(m) => (window.__probe.inline = "keys " + Object.keys(m).join(",")),
		(e) => (window.__probe.inline = "ERR " + e.message),
	)
	window.__stage = "dressed"
	// Where each link went, once the resolution has had its say — the part of
	// SHELL-4 a picture of a card cannot carry on its own.
	setTimeout(() => {
		for (const where of document.querySelectorAll(".went")) {
			const id = where.dataset.for
			const links = [...document.getElementById(id).querySelectorAll("a")]
			where.textContent = links
				.map((a) => a.getAttribute("href"))
				.join("  ·  ")
		}
		window.__ready = true
	}, 1800)
</script>
</body>
</html>
`
writeFileSync(join(DIST, "page.html"), PAGE)

const TYPES = {
	".js": "text/javascript", ".mjs": "text/javascript", ".html": "text/html",
	".css": "text/css", ".json": "application/json", ".svg": "image/svg+xml",
	".png": "image/png", ".map": "application/json",
}

const serve = (res, file) => {
	// Svelte keeps the source's specifier, and the source is extensionless
	// (`./store`) — Parcel resolves that; a bare static server has to.
	for (const f of [file, `${file}.js`]) {
		try {
			const body = readFileSync(f)
			res.writeHead(200, { "content-type": TYPES[extname(f)] ?? "text/plain" })
			return res.end(body)
		} catch {
			// try the next spelling
		}
	}
	res.writeHead(404).end("no")
}

const server = createServer((req, res) => {
	const url = new URL(req.url, "http://localhost")
	const path = decodeURIComponent(url.pathname)
	if (path.startsWith("/web/")) return serve(res, join(WEB, normalize(path.slice(5))))
	if (path.startsWith("/node_modules/"))
		return serve(res, join(WEB, normalize(path.slice(1))))
	if (path.startsWith("/scratch/")) return serve(res, join(HERE, normalize(path.slice(9))))
	res.writeHead(404).end("no")
})

const port = await new Promise((r) => server.listen(0, "127.0.0.1", () => r(server.address().port)))
const url = `http://127.0.0.1:${port}/scratch/dist/page.html`
console.log("serving", url)

const browser = await launch({ profile: join(HERE, "profile") })
try {
	const page = await open_page(browser)
	await page.goto(url)
	await page.settle(600)
	console.log("diagnostic:", JSON.stringify(await page.eval(`({
			err: window.__errors,
			stage: window.__stage,
			probe: window.__probe,
			dressed: document.querySelectorAll("a[data-resolve]").length,
			hits: document.getElementById("hits").innerHTML,
			hrefs: [...document.querySelectorAll("a")].map((a) => a.getAttribute("href")),
			kinds: [...document.querySelectorAll("[data-kind]")].map((e) => e.dataset.kind),
	})`)))
	console.log(
		"bad responses:",
		page.responses.filter((r) => r.status >= 400).map((r) => r.status + " " + r.url),
	)
	await page.waitFor("window.__ready === true", "the resolution to settle")
	await page.settle(300)
	console.log("page errors:", await page.eval("window.__errors"))
	console.log("note hrefs:", await page.eval(`document.querySelector(".went[data-for=note]").textContent`))
	console.log("hits hrefs:", await page.eval(`document.querySelector(".went[data-for=hits]").textContent`))
	for (const [width, height] of [
		[412, 915],
		[1280, 900],
	]) {
		await page.set_viewport({ width, height })
		await page.settle(300)
		const png = await page.screenshot()
		const at = join(HERE, `x-${width}.png`)
		writeFileSync(at, png)
		console.log(at, JSON.stringify(png_size(png)))
	}
} finally {
	await browser.close()
	server.close()
}
