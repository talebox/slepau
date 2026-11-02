import test from "node:test"
import assert from "node:assert"
import { FAMILIES, family_of, label_of } from "./file_icons.js"

test("a binary's family comes from the name first, then the mime", () => {
	// `application/octet-stream` says nothing; the extension still knows
	assert.equal(family_of("application/octet-stream", "site.tar.gz"), "archive")
	assert.equal(family_of("application/octet-stream", "app.wasm"), "program")
	assert.equal(family_of("application/zip", "no extension"), "archive")
	assert.equal(family_of("application/json", ""), "code")
	assert.equal(family_of("text/x-nonsense", ""), "text")
	assert.equal(family_of("font/woff2", ""), "font")
	// A sound is its own family, whichever road knows it: the mime, or the name
	// of a file the box could only sniff as `octet-stream`
	assert.equal(family_of("audio/x-wav", ""), "audio")
	assert.equal(family_of("audio/mpeg", "song"), "audio")
	assert.equal(family_of("application/octet-stream", "take.FLAC"), "audio")
	assert.equal(family_of("", "voice note.ogg"), "audio")
	// Unrecognized stays the plain file, and never throws on missing fields
	assert.equal(family_of("application/x-mystery", "blob"), "file")
	assert.equal(family_of(undefined, undefined), "file")
})

test("the chip is a short word, never a mime spec", () => {
	// The extension is what the user calls the file
	assert.equal(label_of("application/octet-stream", "notes.docx"), "docx")
	assert.equal(label_of("", "readme.md"), "md")
	assert.equal(label_of(undefined, "proxy.service"), "service")
	assert.equal(label_of("application/x-7z-compressed", "backup.7z"), "7z")
	// A numeric "extension" is not one
	assert.equal(label_of("application/zip", "backup.2024"), "zip")
	// No extension: the mime, cleaned — vendor ancestry collapsed to the word
	assert.equal(
		label_of(
			"application/vnd.openxmlformats-officedocument.wordprocessingml.document",
			"no extension",
		),
		"docx",
	)
	assert.equal(
		label_of(
			"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
			"",
		),
		"xlsx",
	)
	assert.equal(label_of("application/json", ""), "json")
	assert.equal(label_of("image/svg+xml", ""), "svg")
	assert.equal(label_of("application/x-gzip", ""), "gzip")
	// Anything still unreadable collapses to the plain file
	assert.equal(label_of("application/octet-stream", "blob"), "file")
	assert.equal(label_of("application/vnd.who.knows-what.this-is", ""), "file")
	assert.equal(label_of(undefined, undefined), "file")
})

test("every family is drawable", () => {
	for (const [name, f] of Object.entries(FAMILIES)) {
		assert.ok(Array.isArray(f.glyph), name)
		// The plain file is the one without a hue of its own
		if (name !== "file") assert.ok(f.hue >= 0 && f.hue < 360, name)
	}
})
