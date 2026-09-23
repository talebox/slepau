/**
 * The quiet desk (docs/ui/interiors.md, "Show, don't tell").
 *
 * `Desk.svelte`'s quiet branch used to explain itself in a sentence —
 * "Boxes asking to join, and links about to lapse, land here." The words are
 * gone: under the verdict the desk now draws its first two bands *empty*,
 * each mark over its own dashed outline. These tests hold that shape — no
 * sentence, the bands' own real marks, no text in the branch but the verdict.
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src = readFileSync(new URL("./Desk.svelte", import.meta.url), "utf8")

/** The `{#if quiet}` branch, sliced from the markup. */
const quiet_of = (s) => {
	const start = s.indexOf("{#if quiet}")
	assert.ok(start >= 0, "the desk still has its quiet branch")
	const end = s.indexOf("{/if}", start)
	return s.slice(start, end + "{/if}".length)
}

/** The one `<svg>` wearing `cls`, as the facts a copy must share: its
 * viewBox, and every path's class and `d`. */
const mark_of = (s, cls) => {
	const at = s.indexOf(`class="${cls}"`)
	assert.ok(at >= 0, `no svg marked ${cls}`)
	const svg = s.slice(s.lastIndexOf("<svg", at), s.indexOf("</svg>", at))
	return {
		viewBox: /viewBox="([^"]*)"/.exec(svg)?.[1],
		paths: [...svg.matchAll(/<path\b[^>]*>/g)].map((m) => ({
			class: /class="([^"]*)"/.exec(m[0])?.[1],
			d: /d="([^"]*)"/.exec(m[0])?.[1],
		})),
	}
}

test("the hint sentence is gone, and the verdict is the branch's whole text", () => {
	assert.ok(!/Boxes asking to join/.test(src), "the hint sentence is gone")
	assert.ok(!/land here/.test(src), "and so is its tail")
	assert.match(src, /<b>Nobody's waiting on you\.<\/b>/, "the verdict stays")

	// Strip comments, svelte tags and elements off the branch: what is left
	// is every text node it paints, and there is exactly one.
	const quiet = quiet_of(src)
	const words = quiet
		.replace(/<!--[\s\S]*?-->/g, " ")
		.replace(/\{[^}]*\}/g, " ")
		.replace(/<[^>]*>/g, " ")
		.replace(/\s+/g, " ")
		.trim()
	assert.equal(words, "Nobody's waiting on you.")
})

test("the quiet desk draws its two bands empty, in place", () => {
	const quiet = quiet_of(src)
	// Exactly two bands, and they are in the desk's own order: the queue
	// first, the links second. (`idle-bands` is the wrapper, not a band.)
	const bands = [...quiet.matchAll(/class="(idle-band(?: [^"]*)?)"/g)].map(
		(m) => m[1]
	)
	assert.deepEqual(
		bands,
		["idle-band waiting", "idle-band"],
		"two bands, the waiting one first"
	)

	const wrapper = quiet.slice(quiet.indexOf('<div class="idle-bands"'))
	assert.match(
		quiet,
		/<div class="idle-bands" aria-hidden="true">/,
		"one wrapper, and it is only a picture"
	)
	assert.match(wrapper, /class="knock"/, "the waiting band's mark")
	assert.match(wrapper, /class="ticket"/, "the invites' mark")
	assert.ok(
		wrapper.indexOf('class="knock"') < wrapper.indexOf('class="ticket"'),
		"the marks keep the bands' order"
	)
})

test("no paragraph survives the quiet branch", () => {
	const quiet = quiet_of(src)
	// A bare `<p` would match the marks' own `<path>` elements, so this
	// asks for a real paragraph tag.
	assert.ok(!/<p[\s>]/.test(quiet), "the hint paragraph is gone")
	assert.ok(!/hint/.test(quiet), "and no hint its like took its place")
})

test("the empty bands wear the real bands' own marks, dashed and muted", () => {
	const quiet = quiet_of(src)
	// The idle knock is the Waiting band's knock, line for line; the idle
	// ticket is the Invites band's ticket. A copy that drifted is a lie.
	assert.deepEqual(mark_of(quiet, "knock"), mark_of(src, "knock"))
	assert.deepEqual(mark_of(quiet, "ticket"), mark_of(src, "ticket"))

	const css = src.slice(src.indexOf("<style>"))
	assert.match(css, /\.idle-band \{[\s\S]*?border: 1px dashed var\(--border\);/)
	assert.match(css, /\.idle-band svg \{\s*opacity: 0\.5;\s*\}/)
	// `.idle-band` must be declared before `.waiting`: same specificity, so
	// the waiting band's own warning edge has to win the left border.
	const band_rule = css.search(/\.idle-band\s*\{/)
	const waiting_rule = css.search(/\n\t\.waiting\s*\{/)
	assert.ok(band_rule >= 0 && waiting_rule >= 0, "both rules are there")
	assert.ok(
		band_rule < waiting_rule,
		"`.idle-band` comes first, so the warning edge keeps the border"
	)
	assert.match(css, /\n\t\.waiting \{\s*border-left: 4px solid var\(--tone-warn\);\s*\}/)
})

test("the desk still compiles, and no export goes unused", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "./Desk.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => `${w.code}: ${w.message}`).join("; ")
	)
})
