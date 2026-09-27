/**
 * The quiet desk (docs/ui/auth.md, "The empty verdict"; docs/ui/plan.md,
 * "Show, don't tell").
 *
 * `Desk.svelte`'s quiet branch has been through two shapes. It began as a
 * sentence — "Boxes asking to join, and links about to lapse, land here." —
 * which was cut for a *wordless* picture: the desk's first two bands drawn
 * empty, each mark over its own dashed outline. That looked like a page that
 * hadn't finished loading: two dashed boxes with a glyph floating in each and
 * nothing to read, which is the doctrine's own failure case ("a symbol nobody
 * can read is noise in another costume"). The owner's ruling, looking at it.
 *
 * So the bands keep their shape and gain their words: the mark a band wears
 * when it is full, the name those rows hang under, and one quiet line
 * answering for it. These tests hold that — the two bands, in the desk's
 * order, the real marks (a copy that drifted is a lie), the names and the
 * lines, and no other prose in the branch.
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

test("the desk's answer is the verdict, and every word in the branch is wanted", () => {
	assert.ok(!/Boxes asking to join/.test(src), "the old hint sentence stays gone")
	assert.ok(!/land here/.test(src), "and so does its tail")
	assert.match(src, /<b>Nobody's waiting on you\.<\/b>/, "the verdict stays")

	// Strip comments, svelte tags and elements off the branch: what is left is
	// every text node it paints. Four of them, and each one is a thing a
	// person has to read: the answer, then the two bands by name and by what
	// they are not holding.
	const quiet = quiet_of(src)
	const words = quiet
		.replace(/<!--[\s\S]*?-->/g, " ")
		.replace(/\{[^}]*\}/g, " ")
		.replace(/<[^>]*>/g, " ")
		.replace(/\s+/g, " ")
		.trim()
	assert.equal(
		words,
		"Nobody's waiting on you. Waiting nobody's knocking Invites no live links"
	)
	assert.ok(!/<p[\s>]/.test(quiet), "no paragraph — the bands answer in their own rows")
})

test("the quiet desk draws its two bands empty, in place, each under its own name", () => {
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
	assert.ok(
		!/aria-hidden/.test(wrapper.slice(0, wrapper.indexOf(">"))),
		"the bands are read, not hidden — they carry words now"
	)
	assert.match(wrapper, /class="knock"/, "the waiting band's mark")
	assert.match(wrapper, /class="ticket"/, "the invites' mark")
	assert.ok(
		wrapper.indexOf('class="knock"') < wrapper.indexOf('class="ticket"'),
		"the marks keep the bands' order"
	)

	// Each band is named the way the full band is named, and answers for
	// itself — name, then the line, in that band's own row.
	assert.match(
		quiet,
		/<span class="band-name">Waiting<\/span>\s*<span class="band-said">nobody's knocking<\/span>/,
		"the waiting band says it is not knocking"
	)
	assert.match(
		quiet,
		/<span class="band-name">Invites<\/span>\s*<span class="band-said">no live links<\/span>/,
		"the invites band says there are no live links"
	)
})

test("the empty bands wear the real bands' own marks, at rest in a quiet row", () => {
	const quiet = quiet_of(src)
	// The idle knock is the Waiting band's knock, line for line; the idle
	// ticket is the Invites band's ticket. A copy that drifted is a lie.
	assert.deepEqual(mark_of(quiet, "knock"), mark_of(src, "knock"))
	assert.deepEqual(mark_of(quiet, "ticket"), mark_of(src, "ticket"))

	const css = src.slice(src.indexOf("<style>"))
	// Solid, not dashed: an outline with nothing in it is a placeholder, and
	// these rows have something to say.
	assert.match(css, /\.idle-band \{[\s\S]*?border: 1px solid var\(--border\);/)
	assert.ok(!/dashed var\(--border\)/.test(css), "the dashes are gone")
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
