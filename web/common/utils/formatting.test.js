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
 * **An audio embed is a player, not a download link.** The url is kurji's own
 * audio default (`db::DEFAULT_VERSION`), spelled the way `plan::build` fills
 * it in. Buried in `formatting.js` is why the bare `/kurji/kurji/<id>` won't
 * do here, and this exact string is the one `format.rs`'s
 * `embedded_media_uses_canonical_keys` asserts — the twins pinned by one
 * sentence on both sides of the wire.
 */
test("an audio embed becomes a player", () => {
	const id = "babab_babab_babab_babab"
	const url = `/kurji/kurji/${id}?type=audio/mp4&c_a=aac&b_a=256k`
	assert.equal(
		bodyTransform(`(audio/${id})`),
		`<audio controls> <source src="${url}" type="audio/mp4" /> ` +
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
