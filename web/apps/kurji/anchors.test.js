import { test } from "node:test"
import assert from "node:assert/strict"
import { ANCHOR_HUE, ANCHOR_KEYS, MIXED_CSS, anchor_css, name_hue } from "./anchors.js"

// The basis is ten phrases in the binary (`slepau/lanli/src/near.rs`),
// embedded by the model that rides along — the same floats on every box,
// forever. The legend here is the other half of that promise: the same
// key wears the same hue wherever it is drawn.
test("the ten anchors are lanli's own, each with a hue for good", () => {
	assert.equal(ANCHOR_KEYS.length, 10)
	assert.deepEqual(ANCHOR_KEYS, [
		"finances",
		"document",
		"code",
		"music",
		"backups",
		"whatsapp",
		"screenshots",
		"trips",
		"camera",
		"family",
	])
	assert.equal(new Set(Object.values(ANCHOR_HUE)).size, 10, "no two share a hue")
})

test("hue is the anchor and chroma is how dominant", () => {
	assert.equal(anchor_css("music", 1, 55), "hsl(128 70% 55%)")
	assert.equal(anchor_css("music", 0, 55), "hsl(128 8% 55%)", "a mixed thing goes grey")
	assert.equal(anchor_css("music", 0.5, 55), "hsl(128 39% 55%)")
})

// Blending two anchor hues lands on a third anchor's hue, so a key this
// build can't read draws nothing rather than borrowing someone else's.
test("an anchor this build doesn't know has no colour of its own", () => {
	assert.equal(anchor_css("hologram", 1), undefined)
	assert.equal(anchor_css(undefined, 1), undefined)
	assert.equal(MIXED_CSS, "hsl(0 0% 55%)")
})

test("a name's hue is stable, and the same everywhere", () => {
	assert.equal(name_hue("rosa"), name_hue("rosa"))
	assert.notEqual(name_hue("rosa"), name_hue("mum"))
	assert.ok(name_hue("") >= 0 && name_hue("") < 360)
	assert.ok(Number.isInteger(name_hue("a-very-long-name-with-unicode-ñ")))
})
