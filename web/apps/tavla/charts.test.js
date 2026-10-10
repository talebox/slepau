/**
 * **A chart is a record now — and the chat keeps the look it had** (the owner's
 * ask, 2026-10-04: *the charts should be uploaded as an svg to kurji which should
 * be able to render them/show them correctly and allow downloads of said svg
 * regardless*).
 *
 * Where a chart used to be a file in tavla's own data dir (`/tavla/charts/…`: no
 * record, no date, no stage, and two client hacks standing in for a record),
 * `gen_chart` now hands the SVG to kurji the way `gen_image` hands a picture
 * (`slepau/tavla/src/tools/kurji.rs`, pinned from that side). Three things follow
 * on this side, and the cells below are those three: the picture she wrote into
 * her words *is* the drawing (`<img>` → inlined `<svg>`, so it follows the page's
 * theme, which is the whole reason `inline_charts` exists), the drawing is a thing
 * you open (the same tap every other picture gets — `lib/open_pictures.js`), and
 * what a download keeps is the record's own SVG, not a render of it.
 *
 * The seam worth knowing: **a record cannot be asked what it is.** Kurji's own
 * read of an untyped svg is `text/plain` (it sniffs magic bytes, and an svg is
 * text), so no type door can tell a chart from a photograph — the witness that
 * says "this picture is a drawing" is the *call* that drew it
 * (`lib/work.js::chart_ids_of`), and what it hands the chat is a record id.
 *
 * And a chart wears no corner mark either: what keeps the SVG is kurji's own
 * Inspector, on the stage the tap opens (the owner's word, 2026-10-04: *yes the
 * export should leave as well — a download button on the viewer is already
 * available*), so the action that dressed it is gone from the tree
 * (`pictures.test.js` holds the removal).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { chart_svg_url } from "./lib/media.js"
import { chart_ids_of } from "./lib/work.js"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const scss = read("./index.scss")
const assistant = read("./AssistantMessage.svelte")
const inline = read("./lib/inline_charts.js")
const pictures = read("./lib/open_pictures.js")

function rule(text, selector) {
	// A selector may head a list (`svg.chart, img.chart`), so a match is found by
	// its own `{` rather than by the literal `selector {`.
	const solo = text.indexOf(`${selector} {`)
	const at = solo > -1 ? solo : text.indexOf(`${selector},`)
	assert.ok(at > -1, `${selector} has a rule`)
	const from = solo > -1 ? solo + selector.length + 1 : text.indexOf("{", at) // the selector's own `{`
	let depth = 0
	for (let i = from; i < text.length; i++) {
		if (text[i] === "{") depth++
		else if (text[i] === "}") {
			depth--
			if (depth === 0) return text.slice(from + 1, i)
		}
	}
	assert.fail(`${selector}'s rule closes`)
}

/**
 * **Which pictures are drawings, and where their own bytes live.** Two homes,
 * because the box has drawn charts in two: the old route, whose name *is* an
 * svg, and a record, whose id the call that drew it names. The bytes wanted are
 * always the original — the bare route serves the planner's raster, which is the
 * drawing rendered to a picture.
 */
test("a chart's src, and where its own bytes live", () => {
	const kept = new Set(["hobab_dabab_kizuz_bogab"])
	const cases = [
		// The road before charts were records: the name says it.
		["/tavla/charts/tapil_javad.svg", kept, "/tavla/charts/tapil_javad.svg"],
		// A raster export was never inlined — there is nothing to inline.
		["/tavla/charts/tapil_javad.png", kept, null],
		// A record kurji kept, whatever version the message drew: the *original*
		// is the SVG, so `raw` and no planner rung.
		["/kurji/hobab_dabab_kizuz_bogab", kept, "/kurji/hobab_dabab_kizuz_bogab?raw=true"],
		[
			"/kurji/hobab_dabab_kizuz_bogab?type=image/webp&max=1000_2",
			kept,
			"/kurji/hobab_dabab_kizuz_bogab?raw=true",
		],
		// Everything else a message draws is not a drawing: a picture this message
		// did not draw, a picture at all, a foreign hotlink, nothing.
		["/kurji/abc", kept, null],
		["/kurji/abc", new Set(), null],
		["/kurji/abc", undefined, null],
		["https://example.com/cat.svg", kept, null],
		["", kept, null],
	]
	for (const [src, ids, want] of cases) {
		assert.equal(chart_svg_url(src, ids), want, `${src || "(empty)"} → ${want}`)
	}
})

/**
 * **The call that drew a chart is the one witness that can say so** — and the id
 * it names is the *record's*, not the box's own short name for the file
 * (`gen_chart` mints `tavla_chart_<proquint>.svg`; kurji mints the record, from
 * the bytes). A fallback to tavla's own route names no record at all, and an
 * image call is not a chart.
 */
test("the chart a call drew, read off the call", () => {
	const said = (name, result) => ({ kind: "tools", tools: [{ name, result, done: true }] })
	const m = {
		parts: [
			{ kind: "reasoning", text: "a chart of it" },
			said(
				"gen_chart",
				'{"url":"/kurji/hobab_dabab_kizuz_bogab"}'
			),
			said("gen_image", '[{"url":"/kurji/abc"}]'),
			{ kind: "text", text: "here it is" },
		],
	}
	assert.deepEqual([...chart_ids_of(m)], ["hobab_dabab_kizuz_bogab"])

	// Kurji refused: the box wrote the chart on its own route, and the url *there*
	// is an svg by its own name — nothing here to say, `chart_svg_url` has it.
	assert.deepEqual(
		[...chart_ids_of({ parts: [said("gen_chart", '{"url":"/tavla/charts/tavla_chart_lipug_mutap.svg"}')] })],
		[]
	)
	// A result still arriving, a result that is not JSON, a message with parts of
	// no such kind: no claim to make, and no throw.
	assert.deepEqual([...chart_ids_of({ parts: [said("gen_chart", undefined)] })], [])
	assert.deepEqual([...chart_ids_of({ parts: [said("gen_chart", "not json")] })], [])
	assert.deepEqual([...chart_ids_of({ parts: [{ kind: "reasoning", text: "hmm" }] })], [])
	assert.deepEqual([...chart_ids_of({})], [])
})

/**
 * **The drawing is inlined where it stands**, and the record rides along: the
 * swap is what makes a chart follow the page's theme (its chrome is
 * `currentColor` and its own bytes cannot know the page), and `data-record` is
 * what makes the tap a stage rather than nothing.
 */
test("a chart is inlined, and it knows which record it is", () => {
	assert.match(inline, /import \{ chart_svg_url, record_id \} from "\.\/media\.js"/)
	// The rule is one pure expression in `lib/media.js` (the cell above) — never
	// restated here, and never a guess at a type kurji cannot give.
	assert.match(inline, /chart_svg_url\(src, charts\)/)
	assert.ok(
		!/image\/svg\+xml/.test(inline),
		"no mime oracle: kurji answers `text/plain` for an untyped svg, and a guess is not a rule"
	)
	// The original bytes, the swap, and the record the drawing came from.
	assert.match(inline, /svg\.dataset\.record = id/)
	assert.match(inline, /svg\.classList\.add\("chart"\)/)
	assert.match(inline, /img\.replaceWith\(svg\)/)

	// The set comes from the message's own calls, and the action is handed it —
	// `update` too, because the result can land a frame after the picture does.
	assert.match(assistant, /import \{ chart_ids_of \} from "\.\/lib\/work\.js"/)
	assert.match(assistant, /\$: charts = chart_ids_of\(msg\)/)
	assert.match(assistant, /use:inline_charts=\{charts\}/)
	assert.match(inline, /export function inline_charts\(node, charts = new Set\(\)\)/)
	assert.match(inline, /update: \(next\) =>/)
	assert.match(inline, /stop\.destroy\(\)/, "and the observer is still unwound with the node")
})

/**
 * **A chart's shape is the drawing's own, and the box is asked nothing.** A
 * record chart is an svg, and kurji probes an svg as a vector with no measured
 * sides (`kurji/src/db/probe.rs::SourceKind::Vector`; `ends.rs` writes
 * `x-media-width`/`-height` only `if let Some((w, h)) = dims`), so no `HEAD`
 * ever answers a shape for the ids this action handles — the ask was one wasted
 * `HEAD` per chart per session and a reservation that could never come. The one
 * witness is the bytes this action already fetches (`lib/chart_shape.js`),
 * remembered so the next open reserves before any fetch.
 */
test("a chart's shape is the drawing's own, never a box's HEAD", () => {
	assert.ok(!/\bkinds\b|dims_of/.test(inline), "the action asks the box nothing")
	assert.match(inline, /reserve\(img, size_of\(key\)\)/, "the device's memory is the one witness")
	assert.match(inline, /remember\(key, shape\.w, shape\.h\)/, "and the bytes that land teach it")
})

/**
 * **The drawing is a thing you open** (the owner's ask, 2026-10-04: pictures open
 * in kurji's viewer *like everyone else's*): an inlined chart is no longer an
 * `<img>`, so the walk reads the id it carries, and the message's album holds it
 * where it is drawn.
 */
test("an inlined chart opens kurji's stage like every other picture", () => {
	assert.match(pictures, /target\.closest\("img, svg\[data-record\]"\)/)
	assert.match(pictures, /el\.dataset\?\.record \?\? record_id\(src_of\(el\)\)/)
	assert.match(
		pictures,
		/querySelectorAll\("img, svg\[data-record\], \.media\[data-album\]"\)/,
		"the album is the message's own pictures, the drawings among them — and a band's declaration, expanded in place"
	)
	// The hand knows before the tap — and only where the drawing *is* a record: a
	// chart on tavla's own route keeps the plain cursor, like a foreign hotlink.
	const chart = rule(scss, "svg.chart")
	assert.match(chart, /cursor: pointer;/)
	assert.match(chart, /\[data-record\] \{/)
})

/**
 * **The ink is the page's where a page is there to say** — the bytes carry a
 * fallback `color` on their root for kurji's grid, the stage and a download
 * (`gen_chart.rs::CHROME_INK`), and that fallback is a presentation attribute so
 * this rule wins over it here. Without it a chart would keep the box's mid grey
 * in either theme, which is the look this whole action exists to keep.
 */
test("the chat's own ink wins over the bytes' fallback", () => {
	assert.match(rule(scss, "svg.chart"), /color: var\(--text-main\);/)
})
