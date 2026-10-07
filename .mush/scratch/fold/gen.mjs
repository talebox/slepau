// Fixtures for judging "the fold stands down in her 1:1" against today's fold.
// One HTML per question, `data-shot` on each row so shots.mjs can aim.
//
// Fidelity: real water.css + the real compiled index.scss (`tavla.css`), the real
// `.msg`/`.plate`/`.bubble`/`.clamp`/`.clamp-more` markup. What it does not do:
// run the real Svelte (the fold's `clamped`/`over`/`fit` classes and the button
// are written by hand), render markdown through `render_md_blocks`, or measure.
import { writeFileSync } from "node:fs"

const HERE = new URL("./", import.meta.url)
const OUT = (n) => new URL(`./${n}`, HERE)

const prose = Array.from(
	{ length: 26 },
	(_, i) =>
		`Paragraph ${i + 1}. The fold is a drawing rule, never a truncation of the bytes: ` +
		`what a message holds is the words it holds, and the clamp only decides how much ` +
		`of them is drawn before the rest waits behind a tap. A reader who wants the whole ` +
		`of it finds the mark and takes one step.`
).join("\n")

const code = Array.from({ length: 46 }, (_, i) => `let line_${i} = fold.height_at(step) * ${i};`).join("\n")

const md_prose = `<div class="bubble md">${prose
	.split("\n")
	.map((p) => `<p>${p}</p>`)
	.join("")}</div>`

const md_code = `<div class="bubble md"><p>Here is the rule, drawn as it is:</p><pre><code>${code}</code></pre><p>That is the whole of it.</p></div>`

const words = `<span class="words">${prose.replace(/\n/g, "\n")}</span>`

const BUTTON = `<button class="clamp-more" aria-expanded="false">Show more</button>`
const CAP = `style="--clamp-h:24rem;--clamp-fade:2rem"`

/** One row: `fold` false draws exactly what production draws for no candidate. */
const fold = (body, { fold, shot, plate = "", cls = "assistant", gap = 270 }) => `
<article class="msg ${cls}${plate}" data-shot="${shot}" style="--mark-h:${gap}">
	<div class="head"><span class="msg-line">10:42</span></div>
	${
		cls === "user"
			? `<div class="band"><div class="bubble">${body}</div><div class="gutter-act">⋯</div></div>`
			: `<div class="plate">${
					fold
						? `<div class="clamp clamped over" ${CAP}><div class="clamp-body">${body}</div>${BUTTON}</div>`
						: `<div class="clamp"><div class="clamp-body">${body}</div></div>`
				}<div class="gutter-act">⋯</div></div>`
	}
</article>`

/** My own message in her 1:1: the fold is inside the bubble. */
const mine_row = (body, { fold, shot }) => `
<article class="msg user mine" data-shot="${shot}" style="--mark-h:150">
	<div class="head"><span class="msg-line">10:43</span></div>
	<div class="band">
		<div class="bubble">${
			fold
				? `<div class="clamp clamped over" ${CAP}><div class="clamp-body">${body}</div>${BUTTON}</div>`
				: `<div class="clamp"><div class="clamp-body">${body}</div></div>`
		}</div>
		<div class="gutter-act">⋯</div>
	</div>
</article>`

// The four questions, in one page: her 1:1 prose and code, a room, a 1:1 with a
// person. `after` is the landed arm (her rows whole); `before` is today.
const four = (after) => `
<main class="tavla"><div class="chat-area"><div class="log">
${fold(md_prose, { fold: !after, shot: "prose" })}
${fold(md_code, { fold: !after, shot: "code" })}
${fold(md_prose, { fold: true, shot: "room", plate: " participant" })}
${fold(words, { fold: true, shot: "pair-mine", cls: "user other" })}
${fold(md_prose, { fold: true, shot: "pair", plate: " participant" })}
</div></div></main>`

// The tail question: her 1:1, four long answers. `landed` draws them all whole;
// `lenient` folds the older two and leaves the last two whole. `open` = all folded
// (today's fold, for reference).
const tail = (kind) => {
	const folded = (i) =>
		kind === "landed" ? false : kind === "lenient" ? i < 2 : true
	return `
<main class="tavla"><div class="chat-area"><div class="log">
${[0, 1, 2, 3].map((i) => fold(md_prose, { fold: folded(i), shot: `m${i + 1}` })).join("")}
</div></div></main>`
}

const page = (body) => `<!doctype html>
<html><head><meta charset="utf-8">
<link rel="stylesheet" href="../../../web/common/optics/styles/water.css">
<link rel="stylesheet" href="./tavla.css">
<style>body{margin:0}main.tavla{position:absolute;inset:0}</style>
</head><body>${body}</body></html>`

writeFileSync(OUT("before.html"), page(four(false)))
writeFileSync(OUT("after.html"), page(four(true)))
writeFileSync(OUT("landed.html"), page(tail("landed")))
writeFileSync(OUT("lenient.html"), page(tail("lenient")))
writeFileSync(OUT("open.html"), page(tail("open")))

console.log("wrote before.html after.html landed.html lenient.html open.html")
