// The reply bar, judged in the real markup and the real compiled sheet.
//
// Two orders: `bar-first` (what the tree draws today: the bar above the facts
// row) and `facts-first` (the owner's ask: after the clock, directly above the
// body). `node gen.mjs before` / `node gen.mjs after` writes the two HTML files
// from the *same* markup, so the only difference between the shots is the order
// (plus, after the change, the sheet the `shoot.mjs` run links).
import { writeFileSync } from "node:fs"

const HERE = new URL("./", import.meta.url)
const OUT = (n) => new URL(`./${n}`, HERE)

const variant = process.argv[2] === "after" ? "facts-first" : "bar-first"

const mark = (size) => `<span class="mark" style="width:${size}px;height:${size}px"></span>`

const bar = ({ gone = false, box = false, author = "Lyra", preview }) =>
	gone
		? `<span class="reply-bar gone" title="The message this replied to is gone." aria-label="The message this replied to is gone." role="img"><span class="gone-mark" aria-hidden="true">↩</span></span>`
		: `<button class="reply-bar" title="Go to the message this replies to." aria-label="Go to the message this replies to.">
				<span class="reply-author">${box ? mark(13) : mark(13)}<span>${author}</span></span>
				<span class="preview">${preview}</span>
			</button>`

const clock = (who) => `<span class="msg-slot time-slot">${
	who ? `<span class="who">${mark(16)}<span>${who}</span></span>` : ""
}<time class="at" datetime="2026-10-07T12:33:00-04:00" title="Oct 7, 2026 at 12:33 PM — 4 min ago">12:33 PM</time></span>`

const band = (words) =>
	`<div class="band"><div class="bubble"><span class="words">${words}</span></div><button class="gutter-act">⋯</button></div>`

/** One of my own messages in her 1:1 (the clock row, then the words). */
const own = ({ preview, gone = false, head = true }) => {
	const facts = head ? clock("") : ""
	const barh = bar({ gone, box: true, author: "Lyra", preview })
	return `<article class="msg user mine" data-shot="own${head ? "" : "-nohead"}" style="--mark-h:150">
	${variant === "bar-first" ? barh + facts : facts + barh}
	${band("round two — the fuse thing, yes. I'll take the porch light apart this evening and see.")}
</article>`
}

/** A room's other voice: her name and the clock in one row, then the words. */
const other = ({ preview, gone = false }) => {
	const facts = clock("sara")
	const barh = bar({ gone, author: "sara", preview })
	return `<article class="msg user other" data-shot="other" style="--mark-h:210">
	${variant === "bar-first" ? barh + facts : facts + barh}
	${band("the boat one is from 2019 — the lake was up over the path that year.")}
</article>`
}

const answer = (words) =>
	`<article class="msg assistant" data-shot="answer"><div class="head">${clock("")}</div><div class="plate"><div class="bubble md"><p>${words}</p></div><button class="gutter-act">⋯</button></div></article>`

const LONG =
	"Vibe check — round two Updated. You've clawed through the whole of it, and the bar should ellipsize rather than cut the message it names."

const filler = (i) =>
	answer(`Filler ${i}: the porch light was on a timer, and the fuse was fine all along.`)

const html = `<!doctype html>
<html><head><meta charset="utf-8">
<link rel="stylesheet" href="../../../web/common/optics/styles/water.css">
<link rel="stylesheet" href="./${variant === "bar-first" ? "before" : "after"}.css">
<style>
body { margin: 0 }
main.tavla { position: absolute; inset: 0 }
.msg .mark { display: inline-block; border-radius: 50%; background: currentColor; opacity: 0.55; }
.chat-area { display: flex; flex-direction: column; height: 100% }
.log { flex: 1; overflow-y: auto }
</style>
</head><body>
<main class="tavla"><div class="chat-area"><div class="log">
${filler(1)}
${other({ preview: LONG })}
${filler(2)}
${own({ preview: "the lake one is from 2019" })}
${own({ preview: LONG, head: false })}
${own({ preview: "", gone: true })}
${filler(3)}
${filler(4)}
${filler(5)}
${filler(6)}
${filler(7)}
${filler(8)}
</div></div></main></body></html>
`

writeFileSync(OUT(variant === "bar-first" ? "before.html" : "after.html"), html)
console.log("wrote", variant === "bar-first" ? "before.html" : "after.html")
