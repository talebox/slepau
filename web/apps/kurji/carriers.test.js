import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"
import { strip_comments } from "../../lint_islands.js"

// The carriers wave: the words these rows shed, and the form that took
// their place (`docs/ui/plan.md` §The vocabulary rows 2, 6, 10, 11). `node --test`
// can't mount a Svelte component (no parcel, no DOM), so each screen's
// half is pinned as source — the markup and the call shape are the
// surface (`views.test.js`/`attic.test.js` idiom). Comments are blanked
// first (the island lint's own `strip_comments`), so a note *about* an
// old word doesn't read as the word.

const src_of = (f) => readFileSync(new URL(f, import.meta.url), "utf8")
const clean = (f) => strip_comments(src_of(f))

const room_src = clean("./Room.svelte")
const rail_src = clean("./Rail.svelte")
const empty_src = clean("./Empty.svelte")

// ── row 2: a wait is the count's own `…`, not a sentence ────────────────

test("the room's settling count is the wait's carrier — the prose line is gone", () => {
	// `Still asking — words · kind — nothing left out meanwhile.` left the
	// screen; the head's own `…` pulses in its place, and only a refusal
	// keeps a sentence — the box's own, verbatim (`rail.js`'s
	// `settling_line`, pinned in `rail.test.js`).
	assert.ok(!/Still asking/.test(room_src), "no prose line over the grid while dimensions settle")
	assert.match(
		room_src,
		/class:pulse=\{settling\.length\}/,
		"the count is its own element and pulses while the sweep settles",
	)
	assert.match(
		room_src,
		/\{head_parts_r\.said\} · <span class="count" class:pulse=\{settling\.length\}>\{head_parts_r\.n\}<\/span>\{head_parts_r\.kept_out\}\{head_parts_r\.crossing\}/,
		"said · the pulsing count · the fence's clause · the box's crossing count — the one line, spelled as before",
	)
	assert.match(
		room_src,
		/\.count\.pulse \{\s*animation: count-pulse 1\.4s ease-in-out infinite;/,
		"the pulse is the animation",
	)
	assert.match(room_src, /@keyframes count-pulse \{\s*50% \{\s*opacity: 0\.3;\s*\}\s*\}/)
	assert.match(
		room_src,
		/@media \(prefers-reduced-motion: reduce\) \{\s*\.count\.pulse \{\s*animation: none;\s*\}\s*\}/,
		"the `…` still sits there, without motion",
	)
	assert.match(
		room_src,
		/\$: settling_sentence = settling_line\(settling, swept\?\.why\)/,
		"the box's sentence is derived once, from the one rule",
	)
	assert.match(room_src, /\{#if settling_sentence\}/, "and rendered only when the box has words")
})

// ── row 6: the empty card's furniture carries the invitation ────────────

test("the empty card's furniture carries the invitation; the plus is its own name", () => {
	// Room's view empty sheds the sentence + 🗂️: the dashed drop-zone, the
	// drag hint and the plus already say *drop one here* / *add*.
	assert.match(empty_src, /export let title = "";/, "a caller may leave the words out")
	assert.match(empty_src, /export let emoji = "";/)
	assert.match(
		empty_src,
		/\{#if title \|\| emoji\}\s*<span>\{title\}\{#if title && emoji\} <br \/>\{\/if\}\{emoji\}<\/span>/,
		"the sentence renders only when a caller gives one; the `<br />` stays for both",
	)
	assert.ok(!/Add one/.test(empty_src), "the visible words left the plus button")
	assert.match(empty_src, /aria-label="Add files"/, "the button's name is its aria-label now")
	assert.match(empty_src, /<svg\s+aria-hidden="true"/, "the plus is decorative; the button is named")
	assert.match(
		room_src,
		/<Empty drag=\{true\} \{on_add\} \/>/,
		"the view empty wears the furniture whole — no title, no emoji",
	)
	assert.ok(!/Nothing in this view yet/.test(room_src), "the card's sentence is gone with it")
	// The refusal-shaped empties keep their words — a card can't draw them.
	assert.match(room_src, /No results for "\{question\.q\}"\./)
	assert.match(
		room_src,
		/<Empty title="Nothing matches this question — loosen it a little\." emoji="🗂️" \/>/,
	)
})

// ── row 10: the fold's state is the control ─────────────────────────────

test("the strip's fold is a chevron whose state is the class, its name the h3's word", () => {
	// `open`/`fold` left the two disclosure buttons. The `.up` class already
	// carried the state; the chevron rotates with it, and the `h3`'s visible
	// word is the accessible name (`aria-expanded` carries the state).
	assert.ok(
		!/>\{open\.(people|places) \? "fold" : "open"\}</.test(rail_src),
		"no disclosure button spells its state any more",
	)
	assert.equal(
		(rail_src.match(/class="chev"/g) ?? []).length,
		2,
		"both strips get the chevron",
	)
	assert.match(rail_src, /class:up=\{open\.people\}/, "the state class is still the state")
	assert.match(rail_src, /class:up=\{open\.places\}/)
	assert.match(rail_src, /aria-expanded=\{open\.people\}/)
	assert.match(rail_src, /aria-expanded=\{open\.places\}/)
	assert.match(rail_src, /aria-label="People"/, "the h3's word is the button's name")
	assert.match(rail_src, /aria-label="Places"/)
	assert.match(
		rail_src,
		/\.fold \.chev \{\s*display: block;\s*width: 1em;\s*height: 1em;\s*transition: transform 0\.15s ease;\s*\}/,
	)
	assert.match(
		rail_src,
		/\.fold:not\(\.up\) \.chev \{\s*transform: rotate\(-90deg\);\s*\}/,
		"closed points right, open points down",
	)
	assert.match(
		rail_src,
		/@media \(prefers-reduced-motion: reduce\) \{\s*\.fold \.chev \{\s*transition: none;\s*\}\s*\}/,
		"the rotation still flips, it just doesn't animate",
	)
	assert.match(rail_src, /on:click=\{\(\) => flip\("people"\)\}/, "the button still flips the fold")
	assert.match(rail_src, /on:click=\{\(\) => flip\("places"\)\}/)
})

// ── row 11: the browse foot fades instead of instructing ────────────────

test("the browse foot fades instead of instructing, still gated on more_left", () => {
	// The hyphen rule + `Scroll for more 👇` left. Nothing is fetching there
	// — the extra items are in hand and `maybe_grow` widens the window — so
	// the soft fade softens the half-visible row at the fold: static, so
	// nothing to gate on reduced motion.
	assert.ok(!/Scroll for more/.test(room_src))
	assert.ok(!/------/.test(room_src), "the hyphen rule is gone too")
	assert.match(
		room_src,
		/\{#if more_left > 0\}\s*<div class="foot-fade" aria-hidden="true"><\/div>\s*\{\/if\}/,
		"the fade is the whole foot, still gated on more_left",
	)
	assert.match(
		room_src,
		/\.foot-fade \{\s*position: sticky;\s*bottom: 0;\s*height: 3\.5em;\s*margin-top: -3\.5em;\s*pointer-events: none;\s*background: linear-gradient\(to bottom, transparent, var\(--background\)\);\s*\}/,
		"sticky to the scroller's foot, its own height, over the page's ground",
	)
	assert.match(room_src, /maybe_grow\(\)/, "the honest grow is untouched")
})

// ── a hovered word's number says what it counts ─────────────────────────

test("a hovered word's number counts the rest of the question, not 'these'", () => {
	// `music 1 of these` read as a claim about the grid, even when the strip's
	// words had to AND and the grid was empty. Every slab's count is scoped to
	// the question *without* its own dimension, so the footer says that; which
	// way its words compose is the strip legend's word above it.
	assert.match(clean("./Detents.svelte"), /of the rest/)
	assert.ok(!/of these/.test(clean("./Detents.svelte")), "the ambiguous phrase left the row")
})

// ── the carriers still compile ──────────────────────────────────────────

test("the carriers' components still compile", () => {
	for (const f of ["./Room.svelte", "./Rail.svelte", "./Empty.svelte"]) {
		const { warnings } = compile(src_of(f), { generate: "dom", filename: f })
		assert.ok(
			!warnings.some((w) => w.code === "unused-export-let"),
			`${f}: ${warnings.map((w) => w.message).join("; ")}`,
		)
	}
})
