/**
 * The quiet desk (docs/ui/auth.md, "The empty verdict"; docs/ui/plan.md,
 * "Show, don't tell").
 *
 * `Desk.svelte`'s quiet branch has been through three shapes. It began as a
 * sentence — "Boxes asking to join, and links about to lapse, land here." —
 * which was cut for a *wordless* picture: the desk's first two bands drawn
 * empty, each mark over its own dashed outline. That looked like a page that
 * hadn't finished loading ("a symbol nobody can read is noise in another
 * costume"), so the bands gained words — the mark a band wears when it is
 * full, the name those rows hang under, and one quiet line answering for it.
 * The owner's ruling, looking at that: a lot of talk to say nothing was
 * happening. So the branch is the verdict alone. These tests hold it — the
 * sentence, and no other words in the branch at all.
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

test("the desk's answer is the verdict, and every word in the branch is wanted", () => {
	assert.ok(!/Boxes asking to join/.test(src), "the old hint sentence stays gone")
	assert.ok(!/land here/.test(src), "and so does its tail")
	assert.match(src, /<b>Nobody's waiting on you\.<\/b>/, "the verdict stays")

	// Strip comments, svelte tags and elements off the branch: what is left is
	// every text node it paints — the one sentence, and nothing after it.
	const quiet = quiet_of(src)
	const words = quiet
		.replace(/<!--[\s\S]*?-->/g, " ")
		.replace(/\{[^}]*\}/g, " ")
		.replace(/<[^>]*>/g, " ")
		.replace(/\s+/g, " ")
		.trim()
	assert.equal(words, "Nobody's waiting on you.", "one sentence, and that is all of it")

	// The rows that used to spell the emptiness out — two bands, each named,
	// each answering — and their styles are gone, not hidden.
	assert.ok(
		!/idle-band|band-name|band-said/.test(src),
		"no empty-band markup or style survives"
	)
})

test("the desk still compiles, and no export goes unused", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "./Desk.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => `${w.code}: ${w.message}`).join("; ")
	)
})
