/**
 * **Scratch judge for the paste rule's two screens.**
 *
 *   node .mush/scratch/paste_shots.mjs
 *
 * No server and no port: `web/e2e/pixels/cdp.mjs` launches chromium with
 * `--remote-debugging-port=0` and a scratch profile under `.mush/scratch/`,
 * and the fixtures are plain HTML files opened over `file://`.
 *
 * What is real and what is a mirror, said plainly:
 *
 * - the **state** is the real modules' — this script imports
 *   `apps/tavla/lib/attach.js` (the real tray, driven by a fake door, exactly
 *   as the cells drive it), `apps/chunk/comps/insert.js` (the note body's own
 *   renderer) and `common/clipboard.js` (the rule);
 * - the **sheets** are the real ones compiled here: `apps/tavla/index.scss`
 *   through sass, `pages/Edit.svelte`'s own `<style>` through the svelte
 *   compiler (its scope hashes stripped, so plain classes match);
 * - the **markup** is a scratch mirror of three templates
 *   (`FileChips.svelte`'s chip, `Composer.svelte`'s footer, `Edit.svelte`'s
 *   raw door, plus the note's own words, which are this fixture's). It is a
 *   picture, not a cell: nothing here pins the owner's composition, and a
 *   mirror can drift.
 */
import { readFileSync, writeFileSync, mkdirSync } from "node:fs"
import { createRequire } from "node:module"
import { fileURLToPath } from "node:url"

import { launch, open_page, png_size } from "../../web/e2e/pixels/cdp.mjs"

const HERE = new URL(".", import.meta.url)
const OUT = fileURLToPath(new URL("dist/", HERE))
const WEB = fileURLToPath(new URL("../../web/", HERE))
const require = createRequire(new URL("../../web/", HERE))

/** A sheet as the house compiles it: a `.scss` through sass, a `.svelte`'s
 *  own `<style>` through the svelte compiler (scope hashes stripped — plain
 *  classes are what the mirror's markup wears). */
const sheet = (rel, strip_scope = false) => {
	if (rel.endsWith(".css")) return readFileSync(WEB + rel, "utf8")
	if (rel.endsWith(".scss"))
		return require("sass").compileString(readFileSync(WEB + rel, "utf8"), {
			url: new URL("file://" + WEB + rel),
		}).css
	const css = require("svelte/compiler").compile(readFileSync(WEB + rel, "utf8"), {
		filename: rel,
		generate: "dom",
	}).css.code
	return strip_scope ? css.replace(/\.svelte-[a-z0-9]+/g, "") : css
}

const load = (rel) => import(new URL("../../web/" + rel, HERE))
const store_get = (store) => {
	let value
	store.subscribe((v) => (value = v))()
	return value
}
const beat = () => new Promise((r) => setTimeout(r, 0))

const { create_tray, pasted_file, give_back } = await load("apps/tavla/lib/attach.js")
const { insert_body } = await load("apps/chunk/comps/insert.js")

const ID = "hobab_dabab_kizuz_bogab"
/** A long paste — twenty lines, over the chat's guard (12). */
const WORDS = "so here is the whole of it, in one go:\n".repeat(20)

/** The tray as `store/tray.js` builds it, driven by a door that lands or
 *  refuses: the real `create_tray`, the real `pasted_file`. */
const with_tray = async (fails) => {
	const tray = create_tray((drops, report) => {
		for (const d of drops)
			report(d, fails ? null : { id: ID, name: d.file.name }, fails ? new Error("the box is full") : undefined)
		return Promise.resolve([])
	})
	const chips = await tray.add([pasted_file(WORDS)])
	await beat()
	return store_get(tray.files$)
}

const landed = await with_tray(false)
const failed = await with_tray(true)
const back = give_back(WORDS, failed)

/** The note's body after the same paste: the renderer's own answer for an
 *  over-budget record (`insert_body` — the named link), where the words used
 *  to land raw. */
const note_line = insert_body({ id: ID, meta: { type: "text/plain" } }, {
	name: "pasted.txt",
	bytes: Buffer.byteLength(WORDS),
})

// ── the markup, a mirror of the three templates ────────────────────────────

/** One chip, as `FileChips.svelte` draws it (`{url}` = landed). */
const chip = (f) => `<span class="file${f.state === "error" ? " error" : ""}${
	f.url ? "" : " plain"
}" title="${f.error || f.name}">${
	f.url ? `<a href="${f.url}" target="_blank" rel="noreferrer">` : ""
}<span class="file-name">${f.name}</span>${
	f.url ? "</a>" : ""
}${
	f.state === "error"
		? `<span class="failed" role="img" aria-label="${f.error}" title="${f.error}">!</span>`
		: ""
}<button title="Remove">✕</button></span>`

const composer = (files, words = "") => `<footer>
	${files.length ? `<div class="files">${files.map(chip).join("")}</div>` : ""}
	${words ? `<p class="tray-note">Pasted as a file — remove the chip to get the words back.</p>` : ""}
	<div class="composer-row">
		<button class="attach" title="Attach files" aria-label="Attach files">＋</button>
		<textarea rows="1" placeholder="Message…">${words}</textarea>
		<button class="send-btn" title="Send" aria-label="Send">➤</button>
	</div>
</footer>`

const page = (title, styles, body, extra = "") => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
${styles.map((s) => `<link rel="stylesheet" href="${s}">`).join("\n")}
${extra ? `<style>${extra}</style>` : ""}
<title>${title}</title>
</head>
<body>
${body}
</body>
</html>`

/** The fixture's own one rule: the transcript this composer sits under is not
 *  drawn here, so the pane's foot is where its foot is. */
const FOOT = `main.tavla .chat-area { justify-content: flex-end; }`

/** `Edit.svelte`'s raw door: the whole column is the textarea. */
const editor = (body) => `<div class="container"><div class="edit">
	<textarea class="textarea" spellcheck="false" autocapitalize="off">${body}</textarea>
</div></div>`

const NOTE = `# Wednesday

Walked through the whole plan this morning; the gist is in the file.

${note_line}
`

mkdirSync(OUT, { recursive: true })
writeFileSync(OUT + "water.css", sheet("common/optics/styles/water.css"))
writeFileSync(OUT + "index.css", sheet("common/optics/styles/index.css"))
writeFileSync(OUT + "tavla.css", sheet("apps/tavla/index.scss"))
writeFileSync(OUT + "edit.css", sheet("apps/chunk/pages/Edit.svelte", true))

const PAGES = [
	["tray", page("the tray holding a pasted-text chip", ["water.css", "index.css", "tavla.css"], `<main class="tavla"><div class="chat-area">${composer(landed)}</div></main>`, FOOT)],
	["returned", page("a paste the door refused", ["water.css", "index.css", "tavla.css"], `<main class="tavla"><div class="chat-area">${composer(failed, back.replace(/\n/g, "").slice(0, 60) + "…")}</div></main>`, FOOT)],
	["editor", page("chunk's editor after a long text paste", ["water.css", "index.css", "edit.css"], editor(NOTE))],
]

for (const [name, html] of PAGES) writeFileSync(`${OUT}${name}.html`, html)

// ── shoot ───────────────────────────────────────────────────────────────────

const browser = await launch({ profile: fileURLToPath(new URL("profile/", HERE)) })
try {
	for (const size of [
		{ width: 412, height: 915 },
		{ width: 1280, height: 900 },
	]) {
		const p = await open_page(browser)
		await p.set_viewport(size)
		// The house is dark: water.css and the island's own sheet both branch on
		// this, and a light shot would be judging a screen nobody sees.
		await p.cmd("Emulation.setEmulatedMedia", {
			features: [{ name: "prefers-color-scheme", value: "dark" }],
		})
		for (const [name] of PAGES) {
			await p.goto("file://" + OUT + name + ".html")
			await p.settle()
			const png = await p.screenshot()
			const at = `${OUT}${name}-${size.width}.png`
			writeFileSync(at, png)
			const box = await p.eval(`(() => {
				const chip = document.querySelector(".file .file-name")
				const box = document.querySelector("textarea")
				const r = chip?.getBoundingClientRect()
				return {
					chip: chip?.textContent ?? null,
					chip_box: r ? [Math.round(r.x), Math.round(r.y), Math.round(r.width), Math.round(r.height)] : null,
					box_words: box?.value?.length ?? 0,
					page: [document.documentElement.scrollWidth, document.documentElement.clientWidth],
				}
			})()`)
			console.log(
				`${at} ${png_size(png).width}x${png_size(png).height} ${JSON.stringify(box)}`
			)
		}
	}
} finally {
	await browser.close()
}
