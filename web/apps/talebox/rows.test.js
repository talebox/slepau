/**
 * **The row's own contract** — what one `ScreenRow.svelte` reads off the object
 * its caller hands it, and what a shape says about itself.
 *
 * 1. **The identity fold** — every shape's mark, that mark's ink and the lead of
 *    its faint line, read out of the component's own table and *evaluated*: a
 *    table is data, so a cell can check what the drawing will answer instead of
 *    trusting a hand-kept copy of it.
 * 2. **The builders** (`rows.js`, stage 2) — one assembler per shape, each
 *    carrying exactly the keys the component reads. A field a caller forgets is
 *    not an error: it is the literal word `undefined` on the glass, which the
 *    owner has hit twice (`line`; and `pending`/`clock` before it).
 *
 * **The key list is never typed here.** It is extracted from the component's own
 * source — every `row.<field>` in its markup and script, comments blanked first.
 * `grep -o 'row\.[a-z_]*'` is not quite the source of truth the brief wants: the
 * stylesheet's own comment says `.screen-row.idle`, and that reads as the field
 * `row.idle`, which the row never reads (a builder that carried it would fail
 * the superset rule below).
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { strip_comments } from "../../lint_islands.js";
import { HAND, SCREEN } from "../../common/comps/marks.js";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const ROW = read("./ScreenRow.svelte");

/** **the fields the row reads** — from the markup and the script, never a list here */
const fields_of = (src) =>
	[...new Set([...strip_comments(src).matchAll(/\brow\.([a-z_][a-z0-9_]*)/g)].map((m) => m[1]))].sort();

/** **the identity fold, evaluated** — the component's own table, with the two
 *  marks it names bound to `marks.js`' paths. Nothing else may be in it: an
 *  identifier the table needs that this does not bind is a throw, not a pass. */
function identity_of(src) {
	const at = src.indexOf("const IDENTITY = {");
	assert.ok(at > -1, "the component has one identity table");
	const block = src.slice(src.indexOf("{", at), src.indexOf("};", at) + 1);
	return new Function("HAND", "SCREEN", `return (${block});`)(HAND, SCREEN);
}

test("a shape owns its mark, its ink and its lead — and only the hand says This device", () => {
	const IDENTITY = identity_of(ROW);
	assert.deepEqual(
		Object.keys(IDENTITY).sort(),
		["bar", "panel", "read", "screen", "sound"],
		"one entry per shape the component draws",
	);
	// **this hand's own body**: the palm, in the row's muted ink
	assert.equal(IDENTITY.sound.mark, HAND, "this device wears the hand's mark");
	assert.equal(IDENTITY.sound.ink, "muted");
	assert.equal(IDENTITY.sound.lead, "This device");
	// **the screen this hand is on**: the screen's mark in the accent; a screen it
	// is not on: the same mark, unlit — and the picker and the strip are not the
	// hand, so they wear none (the bar carries its own door)
	assert.equal(IDENTITY.read.mark, SCREEN);
	assert.equal(IDENTITY.read.ink, "accent");
	assert.equal(IDENTITY.screen.mark, SCREEN);
	assert.equal(IDENTITY.screen.ink, "");
	for (const shape of ["panel", "bar"]) assert.equal(IDENTITY[shape].mark, null, `${shape} is not the hand`);
	// **the negative**: no other shape leads with the word, so a screen's row
	// cannot say it — and it is one word in the component's code, in the table:
	// never a prop a caller hands over, never a second spelling in a comment
	for (const shape of ["read", "screen", "panel", "bar"])
		assert.equal(IDENTITY[shape].lead, "", `${shape} says no This device`);
	assert.equal((strip_comments(ROW).match(/This device/g) ?? []).length, 1, "one word, in the table");
	assert.doesNotMatch(ROW, /export let (lead|device_word|this_device)/, "the lead is not a prop");
	// **and the table is the only thing that decides them**: the markup draws the
	// mark and its ink from `ident`, the faint line takes the lead, and the hand's
	// mark is in the low slot a detached screen's door wears its frame in
	assert.match(ROW, /\$: ident = identity\(shape\)/);
	assert.match(ROW, /<path d=\{ident\.mark\} \/>/);
	assert.match(ROW, /class:on=\{ident\.ink === "accent"\}/);
	assert.match(ROW, /class:muted=\{ident\.ink === "muted"\}/);
	assert.match(
		ROW,
		/\{#if ident\.mark && \(row\.attach \|\| ident\.ink === "muted"\)\}/,
		"the hand's slot — and a screen's mark only on its door",
	);
	assert.match(ROW, /\$: faint = \[ident\.lead, row\.line\]\.filter\(Boolean\)\.join\(WORDS_SEP\)/);
	assert.match(ROW, /<span title=\{faint\}>\{faint\}<\/span>/);
});
