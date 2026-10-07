/**
 * **The room's own player's row, on a small screen** (`Player.svelte`'s own
 * `<style>`). The owner's report, 2026-10-07: *the timestamps X/Y volume and
 * expand buttons don't leave much space for the finger to scroll/seek on the
 * video*. The one-line row (`flex`, `gap: 4px`) gave the strip what the marks
 * and the clock left — 100px of a 9:19 timeline at 412 on a fine pointer, and
 * 164px with a thumb's 44px marks — so the fix is a width line under which the
 * strip is handed a line of its own.
 *
 * This cell pins the layout rule and the number, and nothing of which controls
 * the row draws: a desk keeps the one-line rule, a small screen wraps the row
 * (`flex-wrap`) and gives the strip the whole line (`order: -1`,
 * `flex-basis: 100%`). The width is the knob — it is a *small* screen (the
 * house's own sheet line is 56em, `Rail.svelte`) and not a desk.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const svelte = readFileSync(new URL("./Player.svelte", import.meta.url), "utf8")
const style = svelte.slice(svelte.indexOf("<style>"), svelte.indexOf("</style>"))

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

test("the player's row wraps on a small screen, and the strip takes a whole line", () => {
	// A desk keeps the strip sharing the one line: `flex: 1` is what is left
	// after the marks, and the base rule is outside every width query.
	assert.match(flat(rule(style, ".row :global(.bar)")), /flex: 1;/)

	// **One width line, and it is a small screen.** The house's own sheet line
	// is 56em (`Rail.svelte`), so the knob sits under it and above a pane too
	// narrow to draw anything on (30em).
	const at = style.search(/@media \(max-width: ([\d.]+)em\) \{/)
	assert.ok(at > -1, "the row has a width line")
	const line = Number(style.match(/@media \(max-width: ([\d.]+)em\) \{/)[1])
	assert.ok(line >= 30 && line <= 56, `the line is a small screen (${line}em)`)

	const small = braces(style, at + style.slice(at).indexOf("{"))
	// The row wraps, and the strip — `order: -1` first, a `100%` basis — takes
	// the whole of that line, so the marks fall under it.
	assert.match(flat(rule(small, ".row")), /flex-wrap: wrap;/)
	const strip = flat(rule(small, ".row :global(.bar)"))
	assert.match(strip, /order: -1;/)
	assert.match(strip, /flex-basis: 100%;/)
})
