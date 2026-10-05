/**
 * The candidates against the sheet they would replace.
 *
 * `/play/type` promises that the control is *the shipped rule* and that the
 * paste is a diff — so this file reads `web/common/optics/styles/index.css`
 * and holds `type.js` to it: `today` must be that file's own declaration,
 * evaluated, and the artifact's base line must be the same characters. The
 * rest are the candidates' arithmetic and the ladder the artifact needs,
 * because `dpr` lives in JS and CSS can only ask about it.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import {
	CANDIDATES,
	KNOBS,
	RAMP,
	TIERS,
	export_css,
	ladder,
	share,
	size,
} from "./type.js";

/** A dpr-3, 390 CSS px phone — the one the report came in on. */
const PHONE = { vw: 390, dpr: 3, coarse: true, hover: false };
/** A 162 ppi desk at 100%: 19px, and dpr 1 is what the browser reports. */
const DESK = { vw: 1600, dpr: 1, coarse: false, hover: true };
/** …and the same desk behind a retina panel — the proxy's own flaw. */
const RETINA = { vw: 1600, dpr: 2, coarse: false, hover: true };

/** The one line that governs the tree, read rather than retyped. */
const SHEET = new URL("../../common/optics/styles/index.css", import.meta.url);
const css = readFileSync(SHEET, "utf8");
const rule = /html\s*\{\s*font-size:\s*([^;]+);/.exec(css)?.[1]?.trim();

const near = (got, want) =>
	assert.ok(Math.abs(got - want) < 1e-9, `${got} ≠ ${want}`);

test("the control is index.css's own rule, evaluated", () => {
	assert.equal(rule, "min(15px + 0.25vw, 19px)", "index.css's html rule moved");
	// …and the same string is what the artifact declares as its base.
	const out = export_css("today");
	assert.ok(out.includes(`font-size: ${rule};`), out);

	const m = /^min\((\d+)px \+ ([\d.]+)vw, (\d+)px\)$/.exec(rule);
	assert.ok(m, `the rule's shape changed: ${rule}`);
	const [, floor, slope, cap] = m;
	const shipped = (vw) => Math.min(+floor + (+slope * vw) / 100, +cap);
	for (const vw of [320, 390, 768, 1440, 1600, 2560])
		near(size("today", { ...PHONE, vw }, KNOBS), shipped(vw));
	near(RAMP(390), 15.975); // the phone's ≈16px
	near(RAMP(1600), 19); // the desk's 19px
});

test("today: the ramp rises, then holds at the ceiling", () => {
	near(size("today", PHONE), 15.975);
	near(size("today", DESK), 19);
	near(size("today", { ...DESK, vw: 20_000 }), 19);
	assert.ok(
		size("today", { ...PHONE, vw: 200 }) > size("today", { ...PHONE, vw: 100 }),
	);
});

test("touch floor: a coarse pointer never reads the narrow end", () => {
	// the phone's ramp says 15.975; the floor says 17
	near(size("touch", PHONE), KNOBS.floor);
	// the floor is a floor, not a ceiling: a wide phone still gets the ramp
	near(size("touch", { ...PHONE, vw: 1600 }), 19);
	// a fine pointer is untouched, to the last decimal
	near(size("touch", DESK), size("today", DESK));
	// and the floor is a knob, not a constant
	near(size("touch", PHONE, { ...KNOBS, floor: 19 }), 19);
});

test("density share: the owner's idea, and the flaw it drags in", () => {
	near(size("share", { ...PHONE, dpr: 1 }), 15.975); // nothing to pay
	near(size("share", PHONE), 1.5 * 15.975);
	near(share(3), KNOBS.ceil); // dpr 3 wants ×2, the ceiling says ×1.5
	near(size("share", { ...PHONE, dpr: 6 }), KNOBS.ceil * 15.975);
	// **The flaw, pinned**: on a fine-pointer retina desk the ungated share
	// pays too — 28.5px where the desk already reads 19. That is why `both`
	// gates on the pointer and not only on dpr.
	near(size("share", RETINA), 28.5);
	assert.ok(size("share", RETINA) > size("today", RETINA));
});

test("touch + share: composed, and the gate is the point", () => {
	near(size("both", PHONE), 1.5 * 15.975); // the share wins over the 17px floor
	near(size("both", DESK), size("today", DESK)); // a fine pointer: untouched
	near(size("both", RETINA), 19); // the retina desk pays nothing
	// a coarse pointer at dpr 1 still gets the floor
	near(size("both", { ...PHONE, dpr: 1 }), KNOBS.floor);
	// and on a wide coarse screen the ceiling still scales it
	near(size("both", { ...PHONE, vw: 1600 }), KNOBS.ceil * 19);
});

test("every candidate is a sane size over the facts a browser reports", () => {
	for (const c of CANDIDATES)
		for (const dpr of [1, 1.25, 2, 2.625, 3, 4])
			for (const vw of [320, 390, 768, 1024, 1600, 2560]) {
				const px = size(c.key, { vw, dpr, coarse: true, hover: false }, KNOBS);
				assert.ok(Number.isFinite(px) && px > 8 && px < 40, `${c.key}: ${px}px`);
			}
});

test("hover is carried and read by nobody", () => {
	// `hover: none` and `pointer: coarse` name one primary pointer; the
	// candidates take the second. A candidate that starts reading this flips
	// this cell, and that is the moment to argue it (`type.js`'s header).
	for (const c of CANDIDATES)
		near(
			size(c.key, { ...PHONE, hover: true }, KNOBS),
			size(c.key, { ...PHONE, hover: false }, KNOBS),
		);
});

test("the ladder is the share, rung for rung", () => {
	const rows = ladder("both", KNOBS);
	assert.ok(rows.length > 0);
	for (const [dpr, mul] of rows) {
		near(mul, share(dpr, KNOBS));
		assert.ok(export_css("both").includes(`(min-resolution: ${dpr}dppx)`));
		assert.ok(export_css("both").includes(`* ${mul})`), `×${mul} missing`);
	}
	// ascending, so the cascade's last match is the highest tier
	assert.deepEqual(
		[...rows].map(([d]) => d),
		[...rows].map(([d]) => d).sort((a, b) => a - b),
	);
	// a candidate that pays no share needs no rungs, and gets none
	assert.deepEqual(ladder("today"), []);
	assert.deepEqual(ladder("touch"), []);
});

test("the artifact is pasteable, and each candidate emits its own part", () => {
	const today = export_css("today");
	assert.ok(!today.includes("@media"), "the control is one line, nothing else");
	assert.equal((today.match(/\{/g) ?? []).length, (today.match(/\}/g) ?? []).length);

	const touch = export_css("touch");
	assert.ok(touch.includes("@media (pointer: coarse)"));
	assert.ok(touch.includes(`max(${KNOBS.floor}px,`));

	const both = export_css("both");
	assert.ok(both.includes("@media (pointer: coarse) and (min-resolution:"));
	assert.ok(
		!export_css("share").includes("pointer"),
		"the ungated share has no pointer gate",
	);
	assert.equal((both.match(/\{/g) ?? []).length, (both.match(/\}/g) ?? []).length);
	// every rung is a tier a browser can actually report
	for (const [dpr] of ladder("both")) assert.ok(TIERS.includes(dpr), `${dpr}dppx`);
});
