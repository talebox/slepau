/**
 * **The player a phone is shown** (`index.scss`, `.bubble.md video`). The
 * `(video/<id>)` embed's own `<video controls poster=…>`
 * (`common/utils/formatting.js::REGEX_VIDEO`, the byte twin of
 * `chunk/src/format.rs::embedded_media_uses_canonical_keys`) was never styled
 * by this sheet at all — water.css gives it only `max-width: 100%` — so on a
 * phone a *portrait* clip, laid at the column's width, stood taller than the
 * pane it was read in and the words under it fell off the screen (the owner's
 * report, 2026-10-07: *can we make the video player steal less of the screen on
 * a small width screen*).
 *
 * This cell pins the sheet's answer, and nothing of his taste: the player is
 * capped by a **share of the viewport's own height** (it is the pane the thumb
 * reaches, not the message) under the sheet's own phone line, with `contain` so
 * the picture is never cropped or stretched and the element's own dark ground
 * so the letterbox reads as the player rather than as a hole in the page. The
 * number itself (`$player-cap`) is his knob — what is pinned is that it leaves
 * **more than half the screen to the conversation**, and that a desk keeps the
 * player it had.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const scss = readFileSync(new URL("./index.scss", import.meta.url), "utf8")
const flat = (text) => text.replace(/\s+/g, " ")

/** A rule's own text, braces balanced from the selector's opening `{`. */
function rule(text, selector) {
	const at = text.indexOf(`${selector} {`)
	assert.ok(at > -1, `${selector} has a rule`)
	const from = at + selector.length + 1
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
 * **A sound's band is a picture's width.** `@comps/SoundPill` is one capsule
 * sized by its own contents (transport, wave, clock, save), so a band carrying
 * only a strip shrink-wrapped to that capsule (~14rem) and the pill collapsed
 * to a stub on the right of a column with room for a picture (owner,
 * 2026-11-02: *we reverted back with that 60 child to the small width audio
 * player*). The sheet states the width the row wants instead — the band's whole
 * share of the message column, capped by the `max-width` `.band` already wears
 * — and the capsule follows it. **Nothing may size the box off the wave again**:
 * the strip draws one column per two device pixels from its own width
 * (`Waveform.svelte::columns_used`), so a width taken back *from* that drawing
 * is the feedback loop `7889d42d` ended.
 */
test("a sound's band takes a picture's width, and the capsule fills it", () => {
	// The cap stays the band's own, in both shapes.
	const band = flat(rule(scss, ".band"))
	assert.match(band, /max-width: 75%;/)
	assert.match(band, /@media \(max-width: 40rem\) \{ max-width: 90%; \}/)

	// The row states the width; the cap above is what keeps it a band.
	assert.match(flat(rule(scss, ".band:has(.audio)")), /width: 100%;/)

	// …and every box between the band and the wave's ink is elastic.
	const media = readFileSync(new URL("./MediaBand.svelte", import.meta.url), "utf8")
	const player = flat(rule(media.split("<style>")[1], ".audio :global(.player)"))
	assert.match(player, /flex: 1 1 14rem;/, "the player grows into the band")
	assert.match(player, /min-width: 0;/, "and may shrink into a narrow one")

	const pill = readFileSync(new URL("../../common/comps/SoundPill.svelte", import.meta.url), "utf8")
	assert.match(flat(rule(pill.split("<style>")[1], ".pill")), /width: 100%;/)
})

test("a phone's video player is capped by the screen, and never cropped", () => {
	// **The knob is one number, and it is under half the screen**: a share of the
	// viewport's height, so the cap grows with the device rather than the message.
	const cap = Number(scss.match(/^\$player-cap:\s*([\d.]+);/m)?.[1])
	assert.ok(Number.isFinite(cap), "the cap is one named number")
	assert.ok(cap > 25 && cap < 50, `a player leaves more than half the screen (${cap})`)

	const player = flat(rule(scss, "video")).trim()
	// The cap is the viewport's own height: `dvh` (the screen as it stands, the
	// browser's own bars counted), with a `vh` line first for an engine without it.
	assert.match(player, /max-height: \$player-cap \* 1vh;/)
	assert.match(player, /max-height: \$player-cap \* 1dvh;/)
	// The box is the bubble's width, the picture sits whole inside it, and the
	// element's own ground is what the letterbox reads as.
	assert.match(player, /width: 100%;/)
	assert.match(player, /object-fit: contain;/)
	assert.match(player, /background: #[0-9a-fA-F]{3,8};/)
	// **Only a phone pays** — the sheet's own phone line, and every declaration
	// inside it: a desk keeps the player it had.
	assert.match(player, /^@media \(max-width: 40rem\) \{ .*\}$/)
})
