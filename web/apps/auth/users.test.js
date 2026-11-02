/**
 * The foot of the people list (docs/ui/plan.md, "Show, don't tell").
 *
 * `Users.svelte`'s foot used to read "Scroll for more 👇" under a spinner
 * that mounted only while fetching. The instruction is gone: one foot, kept
 * mounted while another page is possible — its mount is what the observer
 * fetches with — and the spinner is the whole of it. These tests hold that
 * shape: one watched element, the watch re-armed on each fetch so a page that
 * lands in view still asks for the next, the observer still wired to `more()`,
 * and the motion still honest when motion is unwanted.
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src = readFileSync(new URL("./Users.svelte", import.meta.url), "utf8")

/** The `{#if !done && !offline}` foot, sliced from the markup. Offline is
 *  not a wait (`docs/offline.md`): a read that came back with no box must not
 *  leave this spinner as the page's last word. */
const foot_of = (s) => {
	const start = s.indexOf("{#if !done && !offline}")
	assert.ok(start >= 0, "the list still has a foot")
	const end = s.indexOf("{/if}", start)
	return s.slice(start, end + "{/if}".length)
}

/** A function's source, braces matched — the observer lives in there. */
const fn_of = (s, name) => {
	const at = s.indexOf(`function ${name}(`)
	assert.ok(at >= 0, `no ${name} function`)
	const start = s.indexOf("{", at)
	let depth = 0
	let i = start
	for (; i < s.length; i++) {
		if (s[i] === "{") depth++
		else if (s[i] === "}" && --depth === 0) break
	}
	return s.slice(start, i + 1)
}

test("the instruction is gone; the spinner is the whole foot", () => {
	assert.ok(!src.includes("Scroll for more"), "the instruction is gone")
	const foot = foot_of(src)
	assert.ok(!foot.includes("{:else}"), "one foot, not two branches")
	// The foot is a wait, so it is never the last word offline: the read that
	// found no box says its one sentence and this stops mounting.
	assert.match(src, /\{#if offline\}\s*<Offline \/>\s*\{\/if\}/)
	assert.match(
		foot,
		/\{#key fetching_more\}/,
		"the watch re-arms on each fetch: a page landing while the foot is on screen asks for the next"
	)

	// Exactly one foot, and it is the element the action watches.
	assert.equal([...foot.matchAll(/class="scroll-hint"/g)].length, 1)
	const at = foot.indexOf("<div")
	const tag = foot.slice(at, foot.indexOf(">", at) + 1)
	assert.match(tag, /class="scroll-hint"/)
	assert.match(tag, /use:watch_end/, "the observer keeps its element mounted")

	// …and the spinner is inside that very element.
	const children = foot.slice(at, foot.indexOf("</div>", at))
	assert.equal([...children.matchAll(/<Loading\b/g)].length, 1)
	assert.match(children, /size="48px"/)
})

test("watch_end still watches with an observer, and still asks for more", () => {
	const watch = fn_of(src, "watch_end")
	assert.match(watch, /new IntersectionObserver\(/)
	assert.match(watch, /io\.observe\(node\)/)
	assert.match(watch, /more\(\)/)

	const more = fn_of(src, "more")
	// **No page before the list exists.** The watched foot is mounted before
	// the first answer lands and an empty list puts it on screen, so the
	// observer asks for more in the same breath as the first load — reading
	// the last row of an `items` that is still `undefined` was the
	// `TypeError` that killed the page before it ever drew.
	assert.match(
		more,
		/if \(items === undefined \|\| done \|\| fetching_more\) return/,
		"the guard: no page before the list, none past the end, none twice"
	)
	assert.match(more, /refresh\(true\)/)
	// …and a fetch that fails re-arms the watch rather than leaving the
	// spinner as a dead end.
	assert.match(more, /\.finally\(/, "a failed page clears the flag")
})

test("the foot keeps the padding that puts the trigger at the end", () => {
	// The observer must only fire once a person has run out of list: the
	// foot's own 20vh of padding is what holds the trigger there.
	assert.match(src, /\.scroll-hint \{[\s\S]*?padding-block: 20vh;/)
})

test("reduced motion keeps the mark and loses only the spin", () => {
	// A still glyph is still the loading mark; someone who asked for no
	// motion keeps the mark, not a spin.
	assert.match(src, /@media \(prefers-reduced-motion: reduce\)/)
	assert.match(src, /\.scroll-hint :global\(\.loading\) \{\s*animation: none;/)
})

test("the list still compiles", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "./Users.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => `${w.code}: ${w.message}`).join("; ")
	)
})
