/**
 * One name, one identity (`identity.js`), held without a browser.
 *
 * The cells pin the two things the module exists for: **the same name always
 * draws the same hue, in range** — the disc, a bubble and the pane read it
 * here — and **the spelling that won is the disc's own** (`>>> 2`, so the hue
 * does not read the bits the mark already took), folded onto the wheel her band
 * leaves. The last cell is the one a live tree can lose: `UserImg.svelte` and
 * `fed_map.js` keep no copy of the hash, only a re-export of these three names.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { BOX_HUES, box_hue_of, fnv1a, hex_of, hue_of, mark_of, tint_of } from "./identity.js"

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8")

test("one name is one hue, and every hue is on the wheel", () => {
	// The same name, twice: the whole point of a hash for identity.
	assert.equal(hue_of("sara"), hue_of("sara"))
	assert.equal(mark_of("sara"), mark_of("sara"))
	// A person's name, a household's, a room's — all of them are hues.
	for (const name of ["", "sara", "bob", "home", "the cousin's", "anna, john and maria", "Chat with Lyra", "🌊 Sea shanties"]) {
		const h = hue_of(name)
		assert.ok(Number.isInteger(h) && h >= 0 && h < 360, `${JSON.stringify(name)} → ${h}`)
		const m = mark_of(name)
		assert.ok(Number.isInteger(m) && m >= 0 && m <= 3, `${JSON.stringify(name)} → ${m}`)
	}
	// Two names, two hues (the drift the merge was for: `>>> 0` put the low
	// bits back in the wheel, so names two apart by the mark shared a hue).
	assert.notEqual(hue_of("bob"), hue_of("sara"))
	// A missing name is the empty string's hash, never a throw.
	assert.equal(fnv1a(undefined), fnv1a(""))
	assert.equal(hue_of(null), hue_of(""))
})

test("the disc's own spelling won: the mark's bits are not read twice", () => {
	// `hue_of` is `(fnv1a >>> 2)` folded onto everybody's wheel, and the mark is
	// the two bits it skipped — one hash, two answers.
	for (const name of ["sara", "bob", "home", "the cousin's", ""]) {
		const m = (fnv1a(name) >>> 2) % 280
		assert.equal(hue_of(name), m < 230 ? m : m + 80, name)
		assert.equal(mark_of(name), (fnv1a(name) & 3), name)
	}
	// …and the loser is a *different* function: `fed_map.js`'s old
	// `(h >>> 0) % 360` disagrees with the disc for real names, which is the
	// drift the one home ends.
	const drifted = ["sara", "bob", "home", "milo", "the cousin's"].filter(
		(n) => hue_of(n) !== ((fnv1a(n) >>> 0) % 360)
	)
	assert.ok(drifted.length > 0, `the two spellings must differ somewhere: ${drifted.join(", ")}`)
	// The two low bits are the mark's, so a name's hue does not step with its
	// mark merely because both came out of one hash.
	assert.equal(fnv1a("sara") & 3, mark_of("sara"))
})

/**
 * **Her range is hers, and nobody else's** (the owner's ruling, 2026-10-04: *I
 * want her in the hue range 240 to 300, everything else from <230 and >310 is
 * everyone else's range*).
 *
 * The property, not the arithmetic: **no name takes a hue in the belt at all** —
 * not one that fell there and was moved out, but one the wheel cannot produce —
 * and **every box hue is inside her band**, for any name at all. A wheel only has
 * so many hues, so two names can share one; what none of them can do is wear her
 * colour.
 */
test("her band is hers: 240–300, and the wheel jumps it", () => {
	const names = [
		"",
		"sara",
		"bob",
		"milo",
		"rubend",
		"home",
		"the shed",
		"the cousin's",
		"anna, john and maria",
		"The Trio",
		"🐱 The Quatro :)",
		"🌊 Sea shanties",
		"🔤 Reversed Hello World",
		"Chat with Lyra",
	]
	for (const name of names) {
		const h = hue_of(name)
		assert.ok(Number.isInteger(h) && h >= 0 && h < 360, `${JSON.stringify(name)} → ${h}`)
		assert.ok(h <= 230 || h >= 310, `${JSON.stringify(name)} → ${h} is in her belt`)
		const b = box_hue_of(name)
		assert.ok(b >= BOX_HUES[0] && b <= BOX_HUES[1], `${JSON.stringify(name)} → ${b} is outside her band`)
	}
	// The fold is a jump, not a nudge: the hues her band and its margins take are
	// simply not on the wheel, so a name whose raw hash lands there comes out
	// somewhere else entirely — `milo`'s 261, which is dead centre of her band.
	const raw = (fnv1a("milo") >>> 2) % 360
	assert.ok(raw > BOX_HUES[0] && raw < BOX_HUES[1], `milo's own hash is inside her band: ${raw}`)
	assert.notEqual(hue_of("milo"), raw, "and no name wears a hue from in there")
	// The fold is a wheel of its own, not a patch on the old one: 80 of the old
	// wheel's hues are gone, so the names that drew them move — `sara`'s 348 is
	// 108 now — and what a name keeps is the *same* hue every time, never the old
	// one. Two names can therefore share a hue a little more often than they did
	// on 360, which is the price of a reserved band and not a bug.
	assert.notEqual(hue_of("sara"), (fnv1a("sara") >>> 2) % 360, "the wheel really is 280 wide")
})

test("the disc and the bubble read this module, and keep no copy", () => {
	// `UserImg.svelte` (the disc, and the playground's marks room, which
	// imports the three names from it) and `fed_map.js` (the map's households,
	// and `apps/auth/Federation.svelte`) are the two that used to spell their
	// own: each must re-export the names from here, and neither may own a
	// second hash.
	for (const [file, rel] of [
		["UserImg.svelte", "../comps/UserImg.svelte"],
		["fed_map.js", "./fed_map.js"],
	]) {
		const src = read(rel)
		assert.match(src, /identity/, `${file} reads the one module`)
		assert.match(src, /fnv1a/, `${file} re-exports the hash`)
		assert.match(src, /hue_of/, `${file} re-exports the hue`)
		assert.ok(!/0x01000193/.test(src), `${file} keeps no FNV-1a of its own`)
		assert.ok(!/%\s*360/.test(src), `${file} keeps no hue wheel of its own`)
	}
})

/**
 * **The one place a hue leaves the webview** (`tint_of`) — and the parse it
 * rests on (`hex_of`), the only arithmetic in the handoff.
 *
 * The fold is the engine's: a hue goes into a probe and the engine's own
 * answer comes back, in one of two shapes. `hex_of` is that answer's reader,
 * free of any DOM, so it is pinned bare here with the two serialisations the
 * same probe can produce — the 0–255 `rgb()` and the 0–1 float `color(srgb …)`
 * — and a stub `document`/`getComputedStyle` shows the probe road end to end.
 * With no DOM at all the honest answer is `null`, never a guessed hue.
 */
test("hex_of reads the engine's two answers as one lowercase hex", () => {
	// The same colour, Chromium's two serialisations (`Marks.svelte`'s disc and
	// the notification's tint must not disagree over a serialisation).
	assert.equal(hex_of("rgb(74, 192, 108)"), "#4ac06c")
	assert.equal(hex_of("color(srgb 0.289933 0.751801 0.424527)"), "#4ac06c")
	// …and the engine may spell either in any case it likes.
	assert.equal(hex_of("RGB(74, 192, 108)"), "#4ac06c")
	assert.equal(hex_of("Color(SRGB 0.289933 0.751801 0.424527)"), "#4ac06c")
	// The ends of the ramp are the ends, not one past them.
	assert.equal(hex_of("rgb(0, 0, 0)"), "#000000")
	assert.equal(hex_of("rgb(255, 255, 255)"), "#ffffff")
	// Anything that is not one of the two shapes is refused, not coerced.
	for (const bad of [
		"oklch(0.72 0.16 120)",
		"rgb(from oklch(0.72 0.16 120) r g b)",
		"nonsense",
		"rgb(a, b, c)",
		"",
		undefined,
		null,
	])
		assert.equal(hex_of(bad), null, `${JSON.stringify(bad)} is not an answer`)
})

test("with no DOM a hue's tint is honestly null, never a guess", () => {
	assert.equal(tint_of("milo"), null)
	assert.equal(tint_of(""), null)
})

test("the probe's folded answer is parsed into the hex the shell carries", () => {
	// A stub engine, not a DOM dependency: the point is that `tint_of` writes a
	// hue into a probe and reads the engine's own `color` back.
	const had = {
		document: globalThis.document,
		getComputedStyle: globalThis.getComputedStyle,
		CSS: globalThis.CSS,
	}
	let probe = null
	globalThis.CSS = { supports: () => true }
	globalThis.document = {
		createElement: () => ({ style: {}, remove() {} }),
		body: { appendChild: () => {} },
	}
	globalThis.getComputedStyle = (el) => {
		probe = el
		return { color: "rgb(74, 192, 108)" }
	}
	try {
		assert.equal(tint_of("milo"), "#4ac06c")
		assert.match(probe.style.color, /^rgb\(from oklch\(0\.72 0\.16 \d+\) r g b\)$/)
	} finally {
		for (const k of ["document", "getComputedStyle", "CSS"])
			if (had[k] === undefined) delete globalThis[k]
			else globalThis[k] = had[k]
	}
})
