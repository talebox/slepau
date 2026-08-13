import test from "node:test"
import assert from "node:assert"
import { FAMILIES, family_of } from "./file_icons.js"

test("a binary's family comes from the name first, then the mime", () => {
	// `application/octet-stream` says nothing; the extension still knows
	assert.equal(family_of("application/octet-stream", "site.tar.gz"), "archive")
	assert.equal(family_of("application/octet-stream", "app.wasm"), "program")
	assert.equal(family_of("application/zip", "no extension"), "archive")
	assert.equal(family_of("application/json", ""), "code")
	assert.equal(family_of("text/x-nonsense", ""), "text")
	assert.equal(family_of("font/woff2", ""), "font")
	// Unrecognized stays the plain file, and never throws on missing fields
	assert.equal(family_of("application/x-mystery", "blob"), "file")
	assert.equal(family_of(undefined, undefined), "file")
})

test("every family is drawable", () => {
	for (const [name, f] of Object.entries(FAMILIES)) {
		assert.ok(Array.isArray(f.glyph), name)
		// The plain file is the one without a hue of its own
		if (name !== "file") assert.ok(f.hue >= 0 && f.hue < 360, name)
	}
})
