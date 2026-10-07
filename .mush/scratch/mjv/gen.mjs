// Fixtures for judging: a video record rendered as an image in a chat answer.
// The html is the REAL renderer's (`web/apps/tavla/lib/markdown.js`), fed the
// answer's exact bytes; only the img's `src` differs between the two pages,
// and in `after.html` that one src is stood in for by the real first frame
// (`still.webp`) because `/kurji` is unreachable on file://.
import { writeFileSync } from "node:fs"
import { render_md_blocks } from "../../../web/apps/tavla/lib/markdown.js"

const HERE = new URL("./", import.meta.url)
const ROUTE = "/kurji/rosip_mupir_jizig_damon"
const STILL = `${ROUTE}?type=image/webp&max=1000_2&ss=1`

// The answer exactly as it was emitted (the image src is the record's own url).
const before_md = `Found one:

**\`mp4_3_Living_With_Michael_Jackson_The_Martin_Bashir_Interview_(part5).mp4\`**
![Living With Michael Jackson – The Martin Bashir Interview (part 5)](${ROUTE})

It's the Martin Bashir documentary, part 5. The librarian's caption only describes a frame — two men in a crowd — so it's indexed mostly on the filename, which is why "music video" turned up nothing.

Want me to search for other parts of this interview, or for concert/live footage instead?`

const after_md = before_md.replace(`](${ROUTE})`, `](${STILL})`)

const html_of = (md) => render_md_blocks({ text: md }).map((b) => b.html).join("")

const row = (html) => `<article class="msg assistant"><div class="head"><span class="msg-line">16:52</span></div>
  <div class="plate"><div class="bubble md">${html}</div></div></article>`

const page = (body) => `<!doctype html>
<html><head><meta charset="utf-8">
<link rel="stylesheet" href="../../../web/common/optics/styles/water.css">
<link rel="stylesheet" href="./tavla.css">
<style>body{margin:0}main.tavla{position:absolute;inset:0}</style>
</head><body><main class="tavla"><div class="chat-area"><div class="log">
${body}
</div></div></main></body></html>`

const before_html = html_of(before_md)
// The landed cure, as marked emits it…
let after_html = html_of(after_md)
// …with the one unreachable src stood in for, beside a note saying so.
const n = (after_html.match(/src="\/kurji\/rosip_mupir_jizig_damon\?[^"]*"/g) || []).length
if (n !== 1) throw new Error(`expected one /kurji img src, found ${n}`)
after_html = after_html
	.replace(/src="\/kurji\/rosip_mupir_jizig_damon\?[^"]*"/, `src="./still.webp"`)
	.replace(/(<img src="\.\/still\.webp"[^>]*>)/, `$1<!-- stands in for ${STILL} (kurji unreachable on file://) -->`)

// Everything but that img's src is the same bytes: prove it.
const strip = (h) => h.replace(/src="[^"]*"/g, "X").replace(/<!--[\s\S]*?-->/g, "")
if (strip(before_html) !== strip(after_html)) throw new Error("before/after differ beyond the img")

writeFileSync(new URL("./before.html", HERE), page(row(before_html)))
writeFileSync(new URL("./after.html", HERE), page(row(after_html)))
console.log("wrote before.html after.html")
console.log("before img:", before_html.match(/<img[^>]*>/)?.[0])
console.log("after  img:", after_html.match(/<img[^>]*>/)?.[0], after_html.match(/<!--[\s\S]*?-->/) ? "…comment" : "")
