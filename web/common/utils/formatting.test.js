/**
 * The note renderer. `utils.js` reads the shared regexes from the env at
 * load, the way Parcel bakes them in, so `config/regex.toml` goes in first.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const toml = readFileSync(new URL("../../../config/regex.toml", import.meta.url), "utf8")
// Both quote styles. The table writes patterns as TOML literal strings and
// the human-readable hints as basic ones, and a name this pass skips is not
// an error anywhere downstream — `new RegExp(undefined)` is `/undefined/`,
// which quietly matches nothing this suite feeds it.
for (const [, name, value] of toml.matchAll(/^(\w+) = ['"](.*)['"]$/gm))
	process.env[`REGEX_${name}`] ??= value
for (const name of ["PROQUINT"])
	if (!process.env[`REGEX_${name}`]) throw new Error(`config/regex.toml: no ${name}`)

const { bodyToHtml, bodyTransform, mdToHtml } = await import("./formatting.js")

test("a GitHub-style table renders as a table", () => {
	const html = mdToHtml("| Name | Age |\n| --- | ---: |\n| Ann | 3 |\n")
	for (const tag of ["<table>", "<thead>", "<th>Name</th>", "<tbody>", "<td>Ann</td>"])
		assert.ok(html.includes(tag), html)
	// Not a pipe-riddled paragraph
	assert.ok(!html.includes("<p>| Name"), html)
})

test("a mermaid fence is left for the client to draw, escaped", () => {
	const html = mdToHtml("```mermaid\ngraph TD; A-->B\n```\n")
	assert.equal(html, '<pre class="mermaid">graph TD; A--&gt;B\n</pre>\n')
	// The info string's first word is the language, like every other fence
	assert.ok(mdToHtml("```mermaid extra\nA\n```\n").startsWith('<pre class="mermaid">'))
	// Any other fence is still a code block
	assert.ok(mdToHtml("```js\nlet a\n```\n").includes('<pre><code class="language-js">let a\n</code></pre>'))
	assert.ok(mdToHtml("```\nplain\n```\n").includes("<pre><code>plain\n</code></pre>"))
})

/**
 * **An audio embed is a player, not a download link.** The url is the **bare**
 * `/kurji/kurji/<id>` — the record's own default, which for a container a
 * browser decodes is the original itself (`db::DEFAULT_VERSION`), so there is
 * no build to hold for and no *definite* key (which the door never answers
 * with another file's bytes, but must hold or `202` until its own artifact
 * lands — a dead end for a `<audio>` with no upgrade latch). `formatting.js`
 * carries the full why, and this exact string is the one `format.rs`'s
 * `embedded_media_uses_canonical_keys` asserts — the twins pinned by one
 * sentence on both sides of the wire.
 */
test("an audio embed becomes a player", () => {
	const id = "babab_babab_babab_babab"
	const url = `/kurji/kurji/${id}`
	assert.equal(
		bodyTransform(`(audio/${id})`),
		`<audio controls> <source src="${url}" /> ` +
			`Your browser doesn't support HTML audio. Click to download ` +
			`<a href="${url}">${id}</a> instead. </audio>`
	)
	// A mention, not a whole-line rule: the element lands in the middle of
	// somebody's sentence, like the image and video embeds before it
	const prose = bodyToHtml(`hear (audio/${id}) now`)
	assert.ok(prose.includes("hear <audio controls>"), prose)
	assert.ok(prose.includes("</audio> now"), prose)
	// A shape that is no embed stays prose: five-letter groups are an id, and
	// a short one is nobody's media — `!(…)` around one is punctuation
	assert.equal(bodyTransform("!(audio/bob)"), "!(audio/bob)")
	assert.equal(bodyTransform("(audio/bob)"), "(audio/bob)")
})

/**
 * **The video embed, pinned the same way.** It is the other half of the
 * sentence `format.rs`'s `embedded_media_uses_canonical_keys` asserts: the url
 * is kurji's stored default version, spelled as a codec *family*, and the
 * poster is the pre-warmed frame 0. `formatting.js`'s template continuations
 * start at column 0 so these bytes are the Rust twin's, tab for tab — a
 * comment above the template carries why.
 */
test("a video embed becomes a player", () => {
	const id = "babab_babab_babab_babab"
	const url = `/kurji/kurji/${id}?type=video/mp4&c_v=h264&c_a=aac&b_v=2M&b_a=128k`
	assert.equal(
		bodyTransform(`(video/${id})`),
		`<video controls poster="/kurji/kurji/${id}?type=image/webp&max=1000_2&ss=1"> ` +
			`<source src="${url}" type="video/mp4" /> ` +
			`Your browser doesn't support HTML video. Click to download ` +
			`<a href="${url}">${id}</a> instead. </video>`
	)
	// A mention, not a whole-line rule: the element lands in the middle of
	// somebody's sentence, like the audio embed beside it
	const prose = bodyToHtml(`watch (video/${id}) now`)
	assert.ok(prose.includes("watch <video controls poster="), prose)
	assert.ok(prose.includes("</video> now"), prose)
	// A shape that is no embed stays prose: five-letter groups are an id
	assert.equal(bodyTransform("(video/bob)"), "(video/bob)")
})

/**
 * **And the image embed's indentation is bytes too.** Its line breaks are the
 * markup — `<img` with one attribute per line — and the JS template's tabs are
 * the Rust raw string's: one per line, two inside `srcset`. It is the same
 * drift the video branch had, one tab over: the surrounding code's indentation
 * leaked into the output and the twins disagreed.
 */
test("an image embed is the same bytes on both sides", () => {
	const id = "babab_babab_babab_babab"
	assert.equal(
		bodyTransform(`(image/${id})`),
		`<img
	style="display: block"
	src="/kurji/kurji/${id}?max=1000x"
	srcset="
		/kurji/kurji/${id}?max=500x   500w,
		/kurji/kurji/${id}?max=1000x 1000w,
		/kurji/kurji/${id}?max=2000x 2000w
	"
	sizes="(min-width:800px) 800px, 100vw"
/>`
	)
})

test("raw html passes through, as it always has", () => {
	// The media embeds in `bodyTransform` are html; the renderer must keep
	// carrying it. Not a loosening — the CommonMark renderer before did too.
	assert.ok(mdToHtml("a <b>bold</b> line\n").includes("<b>bold</b>"))
	const img = bodyToHtml("(image/babab_babab_babab_babab)")
	assert.ok(img.includes("<img"), img)
	assert.ok(img.includes("/kurji/kurji/babab_babab_babab_babab?max=1000x"), img)
	const video = bodyToHtml("(video/babab_babab_babab_babab)")
	assert.equal(video.match(/<source/g).length, 1, video)
})

/**
 * **What lands is the body.** Line 1 is the title and the block is metadata:
 * both are fields a view carries and neither is prose, so neither is here to
 * be tidied away — the caller hands this a body (`docs/notes.md`).
 */
test("every body transform still lands", () => {
	const body = [
		"- [ ] pack",
		"- [x] book",
		"see (chunk/lusab_balib) and (media/babab_babab_babab_babab)",
		"",
		"sock, then",
		"deadline: friday",
		"",
	].join("\n")
	const html = bodyToHtml(body)
	assert.ok(html.includes("&#x2610; pack"), html)
	assert.ok(html.includes("&#x2612; book"), html)
	assert.ok(html.includes("(/chunk/page/lusab_balib)"), html)
	assert.ok(html.includes("(/kurji/kurji/babab_babab_babab_babab)"), html)
	// A prop-shaped line is prose in a body: v2's block is a region of the
	// *value*, and a body has no regions — the server's truer rule was the
	// blank line above it, which only the value can see.
	assert.ok(html.includes("deadline: friday"), html)
	// `# ` deeper in a note is an ordinary markdown heading, not a title
	assert.ok(bodyToHtml("## Second\n").includes("<h2>Second</h2>"))
	// The editor's own rewrite happens on the transformed text, before parsing
	assert.ok(bodyTransform(body).includes("(chunk/lusab_balib)"))
})
