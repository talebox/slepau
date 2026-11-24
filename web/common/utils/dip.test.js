/**
 * **The face's in and out**, pinned where there is no browser to watch it.
 *
 * `dip` is one gesture shared by both poses and by every host that draws the
 * family's face (`@comps/Waveform`'s `in:`, and the four callers' `out:` on the
 * box they gave it). What a cell can hold: that it is a *short* dip in the ink
 * (opacity, and a hair of scale — never a colour of its own), that it is the
 * same in both directions, and that `prefers-reduced-motion` turns it into a
 * cut without any caller having to ask.
 */
import test from "node:test";
import assert from "node:assert/strict";

import { DIP_MS, dip, still } from "./dip.js";

const css = (t) => dip(null).css(t);

test("the dip is the ink's own: opacity up from nothing and a hair of scale", () => {
	const one = dip(null);
	assert.equal(one.duration, DIP_MS);
	assert.equal(typeof one.css, "function");
	// Svelte hands an outro the same css with the progress reversed, so the one
	// function must be a *whole* gesture from 0 to 1
	assert.match(css(0), /opacity:0(\.0+)?;/);
	assert.match(css(0), /transform:scale\(0\.9720?\)/);
	assert.match(css(1), /opacity:1;/);
	assert.match(css(1), /transform:scale\(1\.0000?\)/);
	// no ink of its own: the drawing's `currentColor` is the only colour involved
	assert.doesNotMatch(css(0.5), /color|#[0-9a-f]{3,6}|oklch|rgb/i);
	// the easing is total and monotone, so the face never overshoots
	assert.equal(one.easing(0), 0);
	assert.equal(one.easing(1), 1);
	let last = -1;
	for (let t = 0; t <= 1; t += 0.05) {
		const v = one.easing(t);
		assert.ok(v >= last && v <= 1, `easing is a breath, not a bounce (${t} → ${v})`);
		last = v;
	}
});

test("prefers-reduced-motion is a cut, not a different drawing", () => {
	const before = globalThis.matchMedia;
	try {
		globalThis.matchMedia = (query) => ({ matches: query.includes("prefers-reduced-motion") });
		assert.equal(still(), true);
		assert.equal(dip(null).duration, 0, "the face is simply there, or simply gone");
		globalThis.matchMedia = () => ({ matches: false });
		assert.equal(still(), false);
		assert.equal(dip(null).duration, DIP_MS);
		// a page with no `matchMedia` at all (a test, an old engine) is not a
		// reduced-motion page — the gesture runs
		delete globalThis.matchMedia;
		assert.equal(still(), false);
		assert.equal(dip(null).duration, DIP_MS);
		// …and one whose matchMedia throws is a cut, not a crash
		globalThis.matchMedia = () => {
			throw new Error("no");
		};
		assert.equal(still(), false);
	} finally {
		if (before === undefined) delete globalThis.matchMedia;
		else globalThis.matchMedia = before;
	}
});

test("a caller may shorten it, and the default is small", () => {
	assert.ok(DIP_MS > 0 && DIP_MS <= 250, `quick enough to not be a wait (${DIP_MS} ms)`);
	assert.equal(dip(null, { ms: 40 }).duration, 40);
});
