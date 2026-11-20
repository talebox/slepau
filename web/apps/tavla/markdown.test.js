import { test } from "node:test"
import assert from "node:assert/strict"

import { chat_media, lex_blocks, picture_ask, render_md_blocks, tail_code } from "./lib/markdown.js"

const shape = (r) => r.tokens.map((t) => `${t.type}:${JSON.stringify(t.raw)}`)
const html = (blocks) => blocks.map((b) => b.html)

// ── Only the last block re-renders while a text grows ─────────────────
test("a growing document re-renders only its last block — the rest are the same objects", () => {
	const a = render_md_blocks({ text: "# Title\n\nFirst paragraph here.\n\n- one\n- two\n\nAnd a tail" })
	const b = render_md_blocks({ text: "# Title\n\nFirst paragraph here.\n\n- one\n- two\n\nAnd a tail that grew" })
	assert.equal(a.length, 4)
	assert.equal(b.length, 4)
	for (let i = 0; i < 3; i++) assert.equal(b[i], a[i], `block ${i} was rendered again`)
	assert.notEqual(b[3], a[3])
	assert.match(b[3].html, /tail that grew/)
	// The same text again: the very same blocks, whichever object asks.
	const c = render_md_blocks({ text: "# Title\n\nFirst paragraph here.\n\n- one\n- two\n\nAnd a tail that grew" })
	assert.equal(c, b)
})

test("identical prefixes yield identical keys — a block's key is where it starts", () => {
	const short = render_md_blocks({ text: "para one\n\npara two" })
	const long = render_md_blocks({ text: "para one\n\npara two\n\npara three" })
	assert.deepEqual(
		short.map((b) => b.key),
		long.slice(0, 2).map((b) => b.key),
	)
	assert.deepEqual(
		long.map((b) => b.key),
		[0, 10, 20],
	)
	// Keys are unique within a text.
	assert.equal(new Set(long.map((b) => b.key)).size, long.length)
})

test("a new block at the end leaves every earlier block's DOM alone — same key, same html", () => {
	const a = render_md_blocks({ text: "```js\nlet x = 1\n```" })
	const b = render_md_blocks({ text: "```js\nlet x = 1\n```\n\nThen" })
	assert.equal(b[0], a[0])
	assert.equal(b.length, 2)
	assert.match(b[1].html, /<p>Then<\/p>/)
})

// ── An open fence is a code block already ─────────────────────────────
test("an unterminated ``` fence renders as a code block while it is still open", () => {
	const open = render_md_blocks({ text: "Look:\n\n```py\nprint(1)\nprint(" })
	assert.equal(open.length, 2)
	assert.match(open[1].html, /^<pre><code class="language-py">/)
	assert.match(open[1].html, /print\(1\)/)
	// The closing fence lands: the same key, the same block kind — no jump.
	const closed = render_md_blocks({ text: "Look:\n\n```py\nprint(1)\nprint(2)\n```" })
	assert.equal(closed[1].key, open[1].key)
	assert.match(closed[1].html, /^<pre><code class="language-py">/)
	assert.equal(closed[0], open[0])
})

test("a fence cut mid-marker by the reveal is still a prefix that renders, and settles as code", () => {
	// The reveal shows a prefix: two backticks, then three, then the info
	// string — each a valid document on its own.
	const steps = ["text\n\n`", "text\n\n``", "text\n\n```", "text\n\n```rs", "text\n\n```rs\nfn"]
	let last
	for (const text of steps) {
		last = render_md_blocks({ text })
		assert.ok(last.length >= 1)
		assert.match(last[0].html, /<p>text<\/p>/)
	}
	assert.match(last[1].html, /^<pre><code class="language-rs">fn/)
})

// ── The incremental lex is the full lex, for every block kind ─────────
const atoms = [
	"# Heading one",
	"## Heading *two* with `code`",
	"Setext\n===",
	"A paragraph with **bold**, _em_, ~~gone~~ and a [link](http://x.y).",
	"Lazy\ncontinuation\nlines",
	"- one\n- two\n  - nested\n- three",
	"- loose one\n\n- loose two",
	"1. first\n2. second\n3. third",
	"- [ ] todo\n- [x] done",
	"```js\nconst a = 1\nconsole.log(a)\n```",
	"~~~\ntilde fence\n~~~",
	"    indented code\n    more code",
	"| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |",
	"text right above\n| a | b |\n|---|---|\n| 1 | 2 |",
	"> quoted\n> more\n\n> another quote",
	"> lazy\nquote",
	"<div>\nhtml block\n\n</div>",
	"---",
	"***",
	"Term with a trailing space \nand a hard break  \nhere",
	"Emoji 😀 and unicode — ok",
	"![chart](/tavla/charts/x.svg)",
	"para\n- list right after",
	"- item\n\n  continued paragraph in the item",
	"1. a\n\nb\n2. c",
	"",
]
const seps = ["\n", "\n\n", "\n\n\n", "  \n"]

/** mulberry32: a small seeded PRNG, so the property is the same every run. */
function rng(seed) {
	return () => {
		seed = (seed + 0x6d2b79f5) | 0
		let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296
	}
}

test("growing a document a few characters at a time lexes exactly like lexing it whole, every block kind", () => {
	const rand = rng(7)
	const pick = (arr) => arr[Math.floor(rand() * arr.length)]
	let checked = 0
	for (let doc = 0; doc < 40; doc++) {
		const n = 3 + Math.floor(rand() * 6)
		let full = ""
		for (let i = 0; i < n; i++) full += (i ? pick(seps) : "") + pick(atoms)
		let prev
		for (let at = 0; at < full.length; ) {
			at = Math.min(full.length, at + 1 + Math.floor(rand() * 5))
			const text = full.slice(0, at)
			const inc = lex_blocks(text, prev)
			const whole = lex_blocks(text)
			assert.deepEqual(shape(inc), shape(whole), `tokens differ at ${JSON.stringify(text)}`)
			assert.deepEqual(html(inc.blocks), html(whole.blocks), `html differs at ${JSON.stringify(text)}`)
			assert.deepEqual(
				inc.blocks.map((b) => b.key),
				whole.blocks.map((b) => b.key),
			)
			// Every block's key is where its raw starts, and raws add up to the text.
			let off = 0
			for (const t of inc.tokens) {
				const b = inc.blocks.find((x) => x.key === off)
				if (t.type !== "space") assert.equal(b?.raw, t.raw)
				off += t.raw.length
			}
			assert.equal(off, text.length)
			prev = inc
			checked++
		}
	}
	assert.ok(checked > 1000, `only ${checked} steps`)
})

test("a link definition reaches across blocks, so a text with one is lexed whole", () => {
	const a = lex_blocks("See [the docs][d] for more.\n\nMore text")
	const b = lex_blocks("See [the docs][d] for more.\n\nMore text\n\n[d]: http://docs.example", a)
	assert.match(b.blocks[0].html, /<a href="http:\/\/docs.example"/)
	// And once it has one, growing further keeps resolving it.
	const c = lex_blocks("See [the docs][d] for more.\n\nMore text\n\n[d]: http://docs.example\n\nTail", b)
	assert.match(c.blocks[0].html, /<a href="http:\/\/docs.example"/)
	assert.match(c.blocks[c.blocks.length - 1].html, /Tail/)
})

test("CRLF text lexes with honest offsets", () => {
	const r = lex_blocks("one\r\n\r\ntwo\r\nthree")
	assert.deepEqual(
		r.blocks.map((b) => b.key),
		[0, 5],
	)
	assert.equal(r.text, "one\n\ntwo\nthree")
})

// ── A fence is drawn, not re-injected ────────────────────────────
//
// While a fence is being written, the reveal sweeps **the code's own text** and the
// template draws the block (`AssistantMessage.svelte`'s `<pre><code>{shown}</code>`)
// instead of re-injecting its html every frame — the stutter and then the jump the
// owner reported (2026-10-03: *the whole thing just stutters*, then *it still jumps
// on every update to the codeblock*). So what `tail_code` answers with has to be
// marked's own block, piece for piece: the offset the lexer keys it by, the class
// word its renderer takes from the info string, and the text it puts inside
// `<code>` — the lines between the fences, dedented by the fence's own indent, the
// closing fence line left out, no trailing newline.
const marked_tail = (text) => {
	const r = lex_blocks(text)
	const token = r.tokens.filter((t) => t.type !== "space").pop()
	const block = r.blocks[r.blocks.length - 1]
	if (!token || token.type !== "code" || !block) return null
	return {
		at: block.key,
		lang: /<code class="language-([^"]*)"/.exec(block.html)?.[1] ?? "",
		text: token.text,
	}
}

test("the fence a text ends with is marked's own block, piece for piece", () => {
	for (const text of [
		"prose first.\n\n```js\nlet a = 1\n",
		"```rs title=x\nlet a = 1;\n\ntail line\n",
		"```\nplain, and no lang\n```\n",
		"~~~py\nprint(1)\n",
		"  ```sh\n    indented content\n    more\n  ```\n",
		"prose\n\n```md\ninline `code` and <tags>\n```\n",
	])
		assert.deepEqual(tail_code(text), marked_tail(text), `not marked's own block: ${JSON.stringify(text)}`)
})

test("and a text with anything else at its tail has no fence", () => {
	assert.equal(tail_code(""), null, "no text, no fence")
	assert.equal(tail_code("Just a paragraph, and it is not code."), null)
	assert.equal(tail_code("```js\nlet a = 1\n```\n\nAnd now some prose after it."), null)
	assert.equal(tail_code("one `inline` span is not a fence"), null)
	assert.equal(
		tail_code("prose\n\n    ```\n    indented four\n    ```\n"),
		null,
		"four spaces is an indented code block to marked, not a fence — and a box writes fences"
	)
})

// ── The growing part takes one slot; the transcript's blocks stay put ─
test("a streaming answer doesn't crowd the saved messages out of the cache", () => {
	const saved = []
	for (let i = 0; i < 40; i++)
		saved.push(render_md_blocks({ text: `Saved answer number ${i}\n\nwith a second paragraph.` }))
	// Three hundred frames of one growing answer.
	let text = ""
	for (let f = 0; f < 300; f++) {
		text += f % 30 === 29 ? "\n\n" : "word "
		render_md_blocks({ text })
	}
	for (let i = 0; i < 40; i++) {
		const again = render_md_blocks({ text: `Saved answer number ${i}\n\nwith a second paragraph.` })
		assert.equal(again, saved[i], `saved answer ${i} was rendered again`)
	}
})

// ── A message's pictures: the app's own origin, and never a video ─────
test("a picture keeps its <img> and is asked for the way the app asks for bytes", () => {
	globalThis.__talebox__ = { media_origin: "http://127.0.0.1:9/m/s3cret" }
	try {
		const [only] = render_md_blocks({ text: "![a view](/kurji/abc)" })
		assert.match(
			only.html,
			/src="http:\/\/127\.0\.0\.1:9\/m\/s3cret\/kurji\/abc\?type=image\/webp&max=1000_2"/,
			"the node path rides the media origin, asking for the picture"
		)
	} finally {
		delete globalThis.__talebox__
	}
})

// **The bug this rule is for** (measured 2026-11-16): a bare record route
// answers whatever the record is — an mp4 for a video — and WebKitGTK starts a
// video pipeline inside the `<img>`, which filled the desktop app's web process
// at ~900 MB/s until the cgroup killed it. The ask must name a picture.
test("a record's bare route is asked for a picture, never for the record itself", () => {
	assert.equal(picture_ask("/kurji/rosip_mupir_jizig_damon"), "/kurji/rosip_mupir_jizig_damon?type=image/webp&max=1000_2")
	// An author's own version is their ask, and a path that is no record at all
	// is not kurji's to interpret.
	assert.equal(picture_ask("/kurji/abc?raw=true"), "/kurji/abc?raw=true")
	assert.equal(picture_ask("/tavla/charts/x.svg"), "/tavla/charts/x.svg")
	assert.equal(picture_ask("https://example.test/a.png"), "https://example.test/a.png")
})

test("a moving picture or a sound is a link, never an <img>", () => {
	for (const src of ["mp4_3_living.mp4", "/kurji/abc.webm", "/kurji/song.flac", "/kurji/clip.mov"]) {
		const [block] = render_md_blocks({ text: `![](<${src}>)` })
		assert.ok(!/<img/i.test(block.html), `${src} stayed an <img>: ${block.html}`)
	}
})

test("a picture with no src is not drawn at all", () => {
	assert.equal(chat_media('<p><img alt="nothing" /></p>'), "<p></p>")
})
