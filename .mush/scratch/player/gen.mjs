// Fixtures for judging "the player steals less of the screen" against today's
// sheet. One HTML per arm and clip (`before-*` = land's sheet, `after-*` = the
// change), the *real* formatting.js video markup with local media standing in
// for the /kurji/kurji/… urls, inside the real `.msg`/`.plate`/`.bubble.md`
// shape. The clip's row stands first and a long tail of prose follows it, so a
// shot aims it at the scrollport's own top and the two arms stay comparable.
//
// Fidelity: real water.css + the real compiled index.scss (`tavla-*.css`), the
// real markup `common/utils/formatting.js::REGEX_VIDEO` emits (only the poster
// and source urls are local files). What it does not do: run the real Svelte,
// render through markdown-it, or reach kurji.
import { writeFileSync } from "node:fs"

const OUT = (n) => new URL(`./${n}`, import.meta.url)

// formatting.js's own bytes, with the two urls pointed at local files.
const player = (id, poster, src) =>
	`<video controls poster="${poster}"> <source src="${src}" type="video/mp4" /> ` +
	`Your browser doesn't support HTML video. Click to download ` +
	`<a href="${src}">${id}</a> instead. </video>`

const prose = (n) =>
	Array.from(
		{ length: n },
		(_, i) =>
			`<p>Paragraph ${i + 1}. A message with a clip in it is still a message: the words ` +
			`around the player are what the fold and the plate are for, and the player is ` +
			`just the widest thing in them.</p>`
	).join("")

/** Her answer in her 1:1: no plate, the bubble runs the column. */
const answer = (inner) => `
<article class="msg assistant" data-shot="clip">
	<div class="head"><span class="msg-line">10:42</span></div>
	<div class="plate">
		<div class="clamp"><div class="clamp-body"><div class="bubble md">${inner}</div></div></div>
		<div class="gutter-act">⋯</div>
	</div>
</article>`

const CLIPS = {
	portrait: player("portrait", "./poster-portrait.png", "./portrait.mp4"),
	landscape: player("landscape", "./poster-landscape.png", "./landscape.mp4"),
}

const page = (clip, arm) => `<!doctype html>
<html><head><meta charset="utf-8">
<link rel="stylesheet" href="../../../web/common/optics/styles/water.css">
<link rel="stylesheet" href="./tavla-${arm}.css">
<style>body{margin:0}main.tavla{position:absolute;inset:0}</style>
</head><body><main class="tavla"><div class="chat-area"><div class="log">${answer(
	CLIPS[clip] + prose(12)
)}</div></div></main></body></html>`

for (const clip of Object.keys(CLIPS))
	for (const arm of ["before", "after"]) writeFileSync(OUT(`${arm}-${clip}.html`), page(clip, arm))
console.log("wrote", Object.keys(CLIPS).flatMap((c) => ["before", "after"].map((a) => `${a}-${c}.html`)).join(" "))
