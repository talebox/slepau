/**
 * **The marks are drawn, never typed** (`@comps/marks.js`'s header) — and the
 * design names the four this line of slices adds (`docs/ui/rilti.md` §3):
 * `MORE` on a row's `⋯`, `LIST` on the *Playlists* place, `TICK` in the picker,
 * and `SEARCH` in the library's two fields (§3.2b, §3.8b). A glyph would be the
 * reader's font's, and this house has been bitten by a `＋` that drew as nothing
 * at all; so each is a path on the same 16×16 grid as the rest, with no text in
 * it.
 *
 * **The red proof this file was built with**: before §7's C2/C3/C14 these
 * exports did not exist and this file failed by import — the row had no verbs,
 * the places row had no marks, and the picker's tick was a colour.
 */
import test from "node:test";
import assert from "node:assert/strict";

import { LIST, MORE, SEARCH, TICK } from "../../common/comps/marks.js";

/** A drawn path: SVG path data, printable ASCII, and nothing a font could own. */
const drawn = (mark, name) => {
	assert.equal(typeof mark, "string", `${name} is path data`);
	assert.ok(mark.length > 20, `${name} is a path, not a dot (${mark.length} chars)`);
	assert.doesNotMatch(mark, /[^\x20-\x7e]/, `${name} carries no glyph`);
	assert.match(mark, /^M/, `${name} starts at a point`);
};

test("the ⋯ is three dots on the row's own grid", () => {
	drawn(MORE, "MORE");
	assert.equal(
		(MORE.match(/a1\.1 1\.1/g) ?? []).length,
		3,
		"three dots of r=1.1 (§3's `MORE`, three dots on a 16×16 grid)",
	);
});

test("the Playlists place gets a mark of its own", () => {
	drawn(LIST, "LIST");
	assert.equal((LIST.match(/h10v1\.6H3z/g) ?? []).length, 3, "three bars, 1.6px, 10 wide");
});

test("the picker's tick is a stroke, not a ✓ glyph", () => {
	drawn(TICK, "TICK");
	// a stroke has no closed outline: the path runs from the short arm to the
	// long one, and the surface draws it with `stroke-width: 2` and round caps
	assert.doesNotMatch(TICK, /z$/, "an open stroke");
	assert.match(TICK, /^M3\.6 8\.4 6\.4 11\.2 12\.4 4\.4$/, "the design's own path, verbatim");
});

test("the library's search mark is a lens, drawn (C13, C19)", () => {
	// `docs/ui/rilti.md` §3's fourth mark: the field's `⌕` is a glyph the
	// reader's font owns, so it is a circle and a handle — **stroked, not
	// filled** — and both fields draw this one path.
	drawn(SEARCH, "SEARCH");
	assert.match(
		SEARCH,
		/^M8 2\.6a4\.6 4\.6 0 1 0 0 9\.2 4\.6 4\.6 0 0 0 0-9\.2z/,
		"the design's own circle, verbatim",
	);
	assert.match(SEARCH, /M11 11l3 3$/, "…and its handle");
	assert.equal(SEARCH.match(/M/g)?.length, 2, "two strokes on one path");
});
