// Fixture generator for judging the fold's mark. Writes one HTML per
// (candidate x dom-variant) under this dir; shoot.mjs screenshots them.
//
// Fidelity: real water.css + the real compiled index.scss, real `.msg` /
// `.plate` / `.bubble` / `.clamp` markup. What it gets wrong: the head row is a
// stub clock (no MsgSlot), no `.log` scroll, the fold's `over`/`fit` classes are
// hardcoded (no measurement), and markdown is hand-written rather than rendered
// by `render_md_blocks`.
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

// ── the message bodies ────────────────────────────────────────────────

const md_prose = `<div class="bubble md">${prose
	.split("\n")
	.map((p) => `<p>${p}</p>`)
	.join("")}</div>`

const md_code = `<div class="bubble md"><p>Here is the rule, drawn as it is:</p><pre><code>${code}</code></pre><p>That is the whole of it.</p></div>`

const words = `<span class="words">${prose.replace(/\n/g, "\n")}</span>`

/** One assistant answer. `participant` gives a room's voice plate. */
const answer = (body, { participant = false, mark = "" } = {}) => `
<article class="msg assistant${participant ? " participant" : ""}" style="--mark-h:270">
	<div class="head"><span class="msg-line">10:42</span></div>
	<div class="plate">
		<div class="clamp clamped over" style="--clamp-h:24rem;--clamp-fade:2rem">
			<div class="clamp-body">${body}</div>
			${mark}
		</div>
		<div class="gutter-act">⋯</div>
	</div>
</article>`

/** My own message. `wrap` says which element holds the fold. */
const mine = (body, { wrap = "clamp", mark = "" } = {}) =>
	wrap === "bubble"
		? `
<article class="msg user mine" style="--mark-h:150">
	<div class="head"><span class="msg-line">10:43</span></div>
	<div class="band">
		<div class="bubble"><div class="clamp clamped over" style="--clamp-h:24rem;--clamp-fade:2rem"><div class="clamp-body">${body}</div>${mark}</div></div>
		<div class="gutter-act">⋯</div>
	</div>
</article>`
		: `
<article class="msg user mine" style="--mark-h:150">
	<div class="head"><span class="msg-line">10:43</span></div>
	<div class="band">
		<div class="clamp clamped over" style="--clamp-h:24rem;--clamp-fade:2rem"><div class="clamp-body"><div class="bubble">${body}</div></div>${mark}</div>
		<div class="gutter-act">⋯</div>
	</div>
</article>`

// ── the mark candidates ───────────────────────────────────────────────

const button = `<button class="clamp-more" aria-expanded="false">Show more</button>`

// Everything the base sheet's `.clamp-more` sets is spelled again here, so a
// candidate is the whole rule and no `position: absolute` leaks through.
const base = `
.clamp{position:relative}
.clamp-more{margin:0;border:none;border-radius:0.3rem;color:inherit;font-size:0.78rem;line-height:1.5;cursor:pointer}
.clamp-more:hover,.clamp-more:focus-visible{background:var(--button-hover,#25313f)}`

const chip =
	base +
	`
.clamp-more{position:absolute;bottom:0.2rem;left:0.45rem;right:auto;padding:0.1rem 0.45rem;background:var(--background-alt,#1a242f)}
.msg.user .clamp-more{left:auto;right:0.45rem}`

const line =
	base +
	`
.clamp-more{position:static;left:auto;right:auto;bottom:auto;align-self:flex-start;padding:0.1rem 0.4rem;background:none;opacity:0.7}
.clamp-more:hover,.clamp-more:focus-visible{opacity:1;background:var(--background-alt,#1a242f)}
.msg.user .clamp-more{align-self:flex-end}`

// The rejected design 2: over the cut, no ground — the mark prints on the line.
const over =
	base +
	`
.clamp-more{position:absolute;bottom:0.2rem;left:0.45rem;right:auto;padding:0.1rem 0.45rem;background:none;opacity:0.7}
.msg.user .clamp-more{left:auto;right:0.45rem}`

// The quiet line, but with a lane: the body is cut a lane shorter and the mark
// sits in that lane at the box's own bottom edge.
const lane =
	base +
	`
.clamp.clamped .clamp-body{max-height:calc(var(--clamp-h) - 1.6rem)}
.clamp-more{position:absolute;bottom:0;left:0.15rem;right:auto;padding:0.1rem 0.4rem;background:none;opacity:0.7}
.clamp-more:hover,.clamp-more:focus-visible{opacity:1;background:var(--background-alt,#1a242f)}
.msg.user .clamp-more{left:auto;right:0.15rem}`

// A footer: a hairline over a quiet, full-ink label, the message's own bottom.
const footer =
	base +
	`
.clamp-more{position:static;left:auto;right:auto;bottom:auto;display:block;width:100%;box-sizing:border-box;padding:0.35rem 0.15rem 0.15rem;border-top:1px solid var(--border,#526980);border-radius:0;background:none;opacity:0.75;text-align:left}
.clamp-more:hover,.clamp-more:focus-visible{opacity:1;background:var(--background-alt,#1a242f)}
.msg.user .clamp-more{text-align:right}`

const candidates = { chip, line, lane, footer, over }

// ── assemble ──────────────────────────────────────────────────────────

const contexts = (dom, mark) => `
<main class="tavla"><div class="chat-area"><div class="log">
${answer(md_prose, { mark })}
${answer(md_prose, { participant: true, mark })}
${answer(md_code, { mark })}
${mine(words, { wrap: dom, mark })}
</div></div></main>`

const page = (css, body) => `<!doctype html>
<html><head><meta charset="utf-8">
<link rel="stylesheet" href="../../../web/common/optics/styles/water.css">
<link rel="stylesheet" href="./tavla.css">
<style>body{margin:0}main.tavla{position:absolute;inset:0}
${css.replace(/(^|\n)([.#])/g, "$1main.tavla $2")}</style>
</head><body>${body}</body></html>`

for (const [name, css] of Object.entries(candidates)) {
	// The chip candidate is the landed one: clamp-wraps for my message.
	const dom = name === "chip" ? "clamp" : "bubble"
	writeFileSync(OUT(`cand-${name}.html`), page(css, contexts(dom, button)))
}

writeFileSync(OUT("final.html"), page("", contexts("bubble", button)))

// A pair that isolates the DOM question on the winning look: the quiet line,
// with the bubble wrapping the fold vs the fold wrapping the bubble.
writeFileSync(OUT("dom-bubble-wrap.html"), page(line, contexts("bubble", button)))
writeFileSync(OUT("dom-clamp-wrap.html"), page(line, contexts("clamp", button)))

console.log("wrote", Object.keys(candidates).map((n) => `cand-${n}.html`).join(", "), "dom-bubble-wrap.html dom-clamp-wrap.html")
