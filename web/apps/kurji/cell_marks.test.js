/**
 * **A field cell's own chrome** — the owner's report, 2026-11-02: in the
 * tree's loose group the audio and video cells were *"ugly — play button
 * takes up entire cell and playtime is huge"* (a 48px circle and its 22px
 * triangle in a measured 42×42 cell, with a 36×19 duration chip over it),
 * and a transparent SVG *"sits on the cell's own kind-hue plate"* where the
 * browse flow had already stopped drawing its ground under a landed picture.
 *
 * Two rules carry the fix, and both are about a box's own width rather than
 * the window's:
 *
 * - the play mark is a **fraction of its cell** (62%, capped at the old 48px,
 *   the triangle 46% of that capped at 22px) — a large cell is unchanged;
 * - the **words** (duration, pages, filename, the document's button) are
 *   dropped in a **container query** against the cell: `Field.svelte`'s
 *   `.cell` is the container, so a 34–46px cell has none of them, while a
 *   shelf or the stage — which sets no container — keeps every word. A
 *   `@container` with no query container ancestor never matches, which is
 *   exactly why `Details.svelte` is safe.
 *
 * The third rule is the transparent picture: a cell's kind plate and glyph
 * are the *placeholder*, and `img.shown` is the latch both picture roads
 * keep (`Media`'s grid `<img>`, `Thumb`'s `.look`). The browse flow's own
 * fix (`Room.svelte`'s `:has(img.shown) .own`) is the precedent this pins.
 *
 * Pure text — the house's habit for a layout rule that has no function to
 * call (`player_row.test.js` is the shape this copies).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const src_of = (f) => readFileSync(new URL(f, import.meta.url), "utf8")
const style_of = (f) => {
	const s = src_of(f)
	return s.slice(s.indexOf("<style>"), s.indexOf("</style>"))
}
const media = style_of("./Media.svelte")
const field = style_of("./Field.svelte")
const details = style_of("./Details.svelte")

const flat = (text) => text.replace(/\s+/g, " ")

/** A rule's own text, braces balanced from the selector's opening `{`. */
function rule(text, selector) {
	const at = text.indexOf(`${selector} {`)
	assert.ok(at > -1, `${selector} has a rule`)
	return braces(text, at + selector.length + 1)
}

/** The text inside the braces that open at `from`. */
function braces(text, from) {
	let depth = 0
	for (let i = from; i < text.length; i++) {
		if (text[i] === "{") depth++
		else if (text[i] === "}") {
			depth--
			if (depth === 0) return text.slice(from + 1, i)
		}
	}
	assert.fail("the rule closes")
}

test("the play mark is a fraction of its cell, capped at the stage's old size", () => {
	const glyph = flat(rule(media, ".play-glyph"))
	assert.match(glyph, /width: 62%;/)
	assert.match(glyph, /max-width: 48px;/)
	assert.match(glyph, /aspect-ratio: 1;/)
	assert.doesNotMatch(glyph, /height:/, "no fixed height: the aspect ratio is the height")

	// The triangle is the same fraction of the circle, and the same cap.
	const svg = flat(rule(media, ".play-glyph svg"))
	assert.match(svg, /width: 46%;/)
	assert.match(svg, /max-width: 22px;/)
	assert.match(svg, /height: auto;/)
	assert.doesNotMatch(svg, /(?:^|[\s;])width: 22px;/, "the old fixed 22px is gone")
})

test("a field cell is the container the words are measured against", () => {
	assert.match(flat(rule(field, ".cell")), /container-type: inline-size;/)

	// One width line, under the browse flow's smallest cell and over the
	// field's largest — a cell that cannot carry the words drops them.
	const at = media.search(/@container \(max-width: 96px\) \{/)
	assert.ok(at > -1, "the tile has a container width line")
	const query = braces(media, at + media.slice(at).indexOf("{"))
	for (const word of [".badge", ".pages-badge", ".filename", ".doc-pill"]) {
		assert.match(flat(query), new RegExp(`${word.replace(".", "\\.")}[^{]*\\{ display: none; \\}`), `${word} is dropped`)
	}

	// Large cells keep the words: the rules are outside the query, never
	// deleted. This is what the shelf and the stage read.
	assert.match(flat(rule(media, ".badge")), /position: absolute;/)
	assert.match(flat(rule(media, ".filename")), /position: absolute;/)
})

test("the stage sets no container, so the grid's width line can never match it", () => {
	assert.doesNotMatch(details, /container-type:/)
	assert.doesNotMatch(details, /@container/)
	// …while the picture's road still carries `Media`'s query. A container
	// query with no container ancestor is false, which is the guarantee.
	assert.match(media, /@container \(max-width: 96px\)/)
})

test("a landed picture takes the cell's kind plate and its mark with it", () => {
	// The plate goes transparent and the glyph (and, for `other`, the
	// extension word) are hidden — the same latch the browse flow reads.
	const plate = flat(rule(field, ":global(.field .cell:has(img.shown))"))
	assert.match(plate, /background: transparent;/)
	const marks = flat(field)
	assert.match(marks, /:global\(\.field \.cell:has\(img\.shown\)\) \.glyph,/)
	assert.match(marks, /:global\(\.field \.cell:has\(img\.shown\)\) \.ext \{ visibility: hidden;/)

	// The precedent: the browse flow already hides its `.own` ground under
	// the same latch, so a transparent drawing reads the same in both.
	assert.match(
		flat(src_of("./Room.svelte")),
		/:global\(\.element:has\(img\.shown\) \.own\) \{ visibility: hidden;/,
	)
})
