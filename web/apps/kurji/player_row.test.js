/**
 * **The room's own player's row, on a narrow pane** (`Player.svelte`'s own
 * `<style>`). The owner's report, 2026-10-07: *the timestamps X/Y volume and
 * expand buttons don't leave much space for the finger to scroll/seek on the
 * video*. The one-line row (`flex`, `gap: 4px`) gave the strip what the marks
 * and the clock left — 100px of a 9:19 timeline at 412 on a fine pointer, and
 * 248px on a 900px desk whose 340px inspector leaves the stage 560px — so the
 * fix is a width line under which the strip is handed a line of its own.
 *
 * **The line is the player's own width, not the window's** (the day's
 * follow-up: *the desktop one, with the right side stealing space, looks
 * crammed in comparison*). `container-type: inline-size` on the player makes
 * it the container a `@container` reads, so a desk pane the right-hand panel
 * narrowed is cured the same as a phone — the one case a viewport query cannot
 * see.
 *
 * This cell pins the layout rule and the number, and nothing of which controls
 * the row draws: a wide pane keeps the one-line rule, a narrow one wraps the
 * row (`flex-wrap`) and gives the strip the whole line (`order: -1`,
 * `flex-basis: 100%`). The width is the knob — it is a *narrow* pane (the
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

test("the player's row is judged by the pane's own width, and the strip takes a whole line", () => {
	// A wide pane keeps the strip sharing the one line: `flex: 1` is what is
	// left after the marks, and the base rule is outside every query.
	assert.match(flat(rule(style, ".row :global(.bar)")), /flex: 1;/)

	// **The pane is the player's own box.** `container-type: inline-size` is
	// what makes `@container` measure the stage, not the window, and the name
	// is what the query below asks for.
	assert.match(
		flat(rule(style, ".player")),
		/container-type: inline-size; container-name: player;/
	)

	// **One width line, and it is a narrow pane.** The house's own sheet line
	// is 56em (`Rail.svelte`), so the knob sits under it and above a pane too
	// narrow to draw anything on (30em).
	const at = style.search(/@container player \(max-width: ([\d.]+)em\) \{/)
	assert.ok(at > -1, "the row has a width line")
	const line = Number(style.match(/@container player \(max-width: ([\d.]+)em\) \{/)[1])
	assert.ok(line >= 30 && line <= 56, `the line is a narrow pane (${line}em)`)

	const small = braces(style, at + style.slice(at).indexOf("{"))
	// The row wraps, and the strip — `order: -1` first, a `100%` basis — takes
	// the whole of that line, so the marks fall under it.
	assert.match(flat(rule(small, ".row")), /flex-wrap: wrap;/)
	const strip = flat(rule(small, ".row :global(.bar)"))
	assert.match(strip, /order: -1;/)
	assert.match(strip, /flex-basis: 100%;/)
})
