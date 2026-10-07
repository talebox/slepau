// Fixtures for judging "the player's row is judged by the pane, not the
// window" against today's component. One HTML per arm (`before` = HEAD's
// Player.svelte, `after` = the working tree's), each in the real detail-stage
// box (`Details.svelte`: at a desk the lightbox is a grid, 1fr + the 340px
// inspector, so the stage is the window less the right-hand panel).
//
// Fidelity: the **real** Player.svelte and Scrub.svelte run through the same
// svelte/compiler the build uses (a fixed cssHash per component, so the two
// arms share class names), the real compiled CSS, a hand-replayed markup that
// carries the picture's overlay marks (`.big`, `.ring`, `.say`) so the
// containment's own cost can be read, a real `<video>` with a local poster,
// and the stage's own variables. What it does not do: mount Svelte, load a
// storyboard sheet, or reach the server.
import { readFileSync, writeFileSync } from "node:fs"
import { execFileSync } from "node:child_process"
import { createRequire } from "node:module"

const HERE = new URL("./", import.meta.url)
const ROOT = new URL("../../../", HERE)
const WEB = new URL("web/", ROOT)
const require = createRequire(new URL("web/package.json", ROOT))
const { compile } = require("svelte/compiler")

const P = "svelte-p1" // Player.svelte's scope class
const S = "svelte-s1" // Scrub.svelte's scope class

const css_of = (source, filename, hash) =>
	compile(source, { filename, cssHash: () => hash }).css.code

const head = (source) =>
	execFileSync("git", ["show", `HEAD:web/apps/kurji/${source}`], {
		cwd: ROOT.pathname,
		encoding: "utf8",
	})

const svg = (inner) =>
	`<svg class="${P}" viewBox="0 0 24 24" aria-hidden="true">${inner}</svg>`
const play = svg('<path d="M8 5.5v13l11-6.5z"/>')
const mute = svg(
	'<path d="M5 9.4h3.1L13 5.9v12.2l-4.9-3.5H5z"/>' +
		'<path d="M16.4 9.2a4.4 4.4 0 0 1 0 5.6M19 6.9a7.9 7.9 0 0 1 0 10.2" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/>'
)
const full = svg(
	'<path d="M4.5 9.5v-5h5M19.5 14.5v5h-5M4.5 14.5v5h5M19.5 9.5v-5h-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>'
)

// The real Player.svelte template, with each element's scope class spelled out,
// and the picture's overlay marks drawn so their anchoring can be measured.
const player = (poster) => `
<div class="player ${P}">
	<div class="screen ${P}">
		<video class="${P}" poster="${poster}" title="walk-clip.mp4" preload="none" playsinline webkit-playsinline tabindex="0"></video>
		<button class="big ${P}" title="Play" aria-label="Play">${play}</button>
		<span class="ring ${P}" aria-hidden="true"></span>
		<p class="say ${P}" title="reason">This video wouldn't play — hover for why.</p>
	</div>
	<div class="row ${P}">
		<button class="mark ${P}" title="Play" aria-label="Play">${play}</button>
		<div class="bar ${S}" role="slider" tabindex="0" aria-label="Seek" aria-valuemin="0" aria-valuemax="559" aria-valuenow="0" title="Drag to seek — hover to preview">
			<span class="rail ${S}" aria-hidden="true"><span class="scrim ${S}" style="left:37%"></span></span>
			<span class="head ${S}" style="left:calc(var(--rail-inset, 8px) + 0.37 * (100% - 2 * var(--rail-inset, 8px)))" aria-hidden="true"></span>
		</div>
		<span class="clock ${P}">0:00 / 9:19</span>
		<button class="mark ${P}" title="Mute" aria-label="Mute">${mute}</button>
		<input class="vol ${P}" type="range" min="0" max="1" step="0.05" value="0.7" title="Volume" aria-label="Volume">
		<button class="mark ${P}" title="Full screen" aria-label="Full screen">${full}</button>
	</div>
</div>`

// The stage the player stands in (`Details.svelte`): fixed, black, a phone's
// height less the sheet's peek, and — past 900px — a grid whose second column
// is the 340px inspector, so the stage takes what the right-hand panel leaves.
const stage = (inner) => `
<div class="lightbox">
	<div class="stage">${inner}</div>
	<div class="inspector"></div>
</div>`

const page = (css, clip) => `<!doctype html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<link rel="stylesheet" href="../../../web/common/optics/styles/water.css">
<style>
html,body{margin:0;background:#111}
.lightbox{position:fixed;inset:0;z-index:2;color-scheme:dark;background:#000;
	--background-body:#000;--background-alt:#1c1c1c;--text-main:#e3e3e3;--text-bright:#fff;
	--text-muted:#9a9a9a;--border:#3a3a3a;--selection:#888;--focus:#ffffffa6}
.stage{position:relative;display:grid;grid-template-rows:minmax(0,1fr);min-height:0;background:#000}
.inspector{background:#1c1c1c}
@media (min-width:900px){.lightbox{display:grid;grid-template-columns:minmax(0,1fr) 340px;grid-template-rows:minmax(0,1fr)}}
@media (max-width:899px){.lightbox{overflow-y:auto;overscroll-behavior:contain}.inspector{height:160vh}.stage{position:sticky;top:0;height:calc(100vh - 128px);height:calc(100dvh - 128px)}}
</style>
<style>${css}</style>
</head><body>${stage(player(clip))}</body></html>`

const scrub = readFileSync(new URL("apps/kurji/Scrub.svelte", WEB), "utf8")
const scrub_css = css_of(scrub, "Scrub.svelte", S)

const arms = {
	before: css_of(head("Player.svelte"), "Player.svelte", P) + scrub_css,
	after:
		css_of(readFileSync(new URL("apps/kurji/Player.svelte", WEB), "utf8"), "Player.svelte", P) +
		scrub_css,
}

const CLIPS = { portrait: "./poster-portrait.png", landscape: "./poster-landscape.png" }
for (const [arm, css] of Object.entries(arms))
	for (const [name, poster] of Object.entries(CLIPS))
		writeFileSync(new URL(`${arm}-${name}.html`, HERE), page(css, poster))

console.log("wrote", Object.keys(arms).flatMap((a) => Object.keys(CLIPS).map((c) => `${a}-${c}.html`)).join(" "))
