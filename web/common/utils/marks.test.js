/**
 * **The fixture cannot go stale while the web rule moves.**
 *
 * `marks.fixture.json` is a snapshot: per name, the hash, mark and hue
 * `identity.js` produced the day it was written, beside the sRGB a real
 * Chromium fold of the disc's own `oklch(...)` gave. The Rust module that
 * bakes a notification's face reads the same file and asserts its own answers
 * against it (`app/src-tauri/src/marks.rs`). This cell is the other half of
 * that pin: if `identity.js` moves — the hash, the mark, the wheel — the
 * fixture no longer matches and the Rust side is measuring a rule the web no
 * longer draws. Regenerate deliberately with
 * `node web/common/utils/marks_fixture.mjs`.
 *
 * The `rgb` is the engine's, and node has no engine: this cell does not
 * re-derive it, it only checks it is the shape the record carries. What it
 * pins is the web's own three numbers.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { fnv1a, mark_of, hue_of } from "./identity.js"

const fixture = JSON.parse(
	readFileSync(new URL("./marks.fixture.json", import.meta.url), "utf8")
)
const names = Object.entries(fixture.names)

test("identity.js still produces every fixture name's hash, mark and hue", () => {
	assert.ok(names.length >= 12, "a spread of names, not one")
	for (const [name, row] of names) {
		assert.equal(fnv1a(name), row.h, `fnv1a(${JSON.stringify(name)})`)
		assert.equal(mark_of(name), row.mark, `mark_of(${JSON.stringify(name)})`)
		assert.equal(hue_of(name), row.hue, `hue_of(${JSON.stringify(name)})`)
	}
})

test("every fixture rgb is a lowercase #rrggbb", () => {
	for (const [name, row] of names)
		assert.match(row.rgb, /^#[0-9a-f]{6}$/, `${JSON.stringify(name)} → ${row.rgb}`)
})

test("the spread really holds a non-BMP name and a non-ASCII one", () => {
	// The two spellings part exactly here, which is why they are in the file:
	// a byte-walking hash would disagree with these rows.
	const with_astral = names.filter(([n]) => [...n].some((c) => c.codePointAt(0) > 0xffff))
	assert.ok(with_astral.length >= 2, "non-BMP names are in the spread")
	assert.ok(
		names.some(([n]) => /[^\x00-\x7f]/.test(n) && !/[\u{10000}-\u{10ffff}]/u.test(n)),
		"and a non-ASCII one"
	)
})
