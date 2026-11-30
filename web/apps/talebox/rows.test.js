/**
 * **The row's own contract** — what one `ScreenRow.svelte` reads off the object
 * its caller hands it, and what a shape says about itself.
 *
 * 1. **The identity fold** — every shape's mark, that mark's ink and the lead of
 *    its faint line, read out of the component's own table and *evaluated*: a
 *    table is data, so a cell can check what the drawing will answer instead of
 *    trusting a hand-kept copy of it.
 * 2. **The builders** (`rows.js`) — one assembler per shape, each carrying
 *    exactly the keys the component reads. A field a caller forgets is not an
 *    error: it is the literal word `undefined` on the glass, which the owner has
 *    hit twice (`line`; and `pending`/`clock` before it).
 *
 * **The key list is never typed here.** It is extracted from the component's own
 * source — every `row.<field>` in its markup and script, comments blanked first.
 * A plain `grep -o 'row\.[a-z_]*'` over the raw file is not quite the source of
 * truth: the stylesheet's own comment says `.screen-row.idle`, and that reads as
 * the field `row.idle`, which the row never reads (a builder that carried it
 * would fail the superset rule below).
 */
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { strip_comments } from "../../lint_islands.js";
import { HAND, SCREEN } from "../../common/comps/marks.js";
import * as shapes from "./rows.js";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const ROW = read("./ScreenRow.svelte");

/** **every `row.<field>` in the component's own source** — comments blanked first,
 *  so a CSS class (`.screen-row.idle`) is not read as a field */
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

/** **the identity fold, evaluated** — the component's own arrow over that table,
 *  with the two marks it names bound to their paths. The count a surface passes
 *  (`many`) is an input of the fold, so a cell can ask what a lone row answers
 *  instead of trusting the condition was spelled right. */
function fold_of(src) {
	const IDENTITY = identity_of(src);
	const at = src.indexOf("const identity = ");
	assert.ok(at > -1, "the component has one identity fold");
	const body = src.slice(at, src.indexOf("$: ident = ", at));
	return new Function("IDENTITY", "HAND", "SCREEN", `${body}\nreturn identity;`)(IDENTITY, HAND, SCREEN);
}

/** **the door's glyph, evaluated** — the component's own arrow (`door_mark`), with
 *  the two marks bound to `marks.js`'s paths, so a cell asks what a row answers
 *  instead of matching a condition as text. */
function glyph_of(src) {
	const at = src.indexOf("const door_mark = ");
	assert.ok(at > -1, "the component has one door-glyph fold");
	const body = src.slice(at, src.indexOf("$: door_glyph = ", at));
	return new Function("HAND", "SCREEN", `${body}\nreturn door_mark;`)(HAND, SCREEN);
}

/** **the fields the row reads** — the component's own, never a list here */
const FIELDS = fields_of(ROW);
/** **one builder per shape**, named for the shape it draws, never for a caller */
const BUILDERS = Object.entries(shapes).filter(([name]) => name.startsWith("row_of_"));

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
	assert.match(ROW, /\$: ident = identity\(shape, many\)/);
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

test("a lone row wears no palm: the hand's mark needs a row to tell apart", () => {
	// **an identity, not a badge** (the owner, 2026-12-03: *"that icon for the hand
	// should only appear when there's more than 1 row"*): with one row nothing can
	// be mistaken for this body, so the count is the *caller's* fact (`many`) and
	// the fold is evaluated here, not matched as text — the table is data and so is
	// the arrow that reads it.
	const IDENTITY = identity_of(ROW);
	const identity = fold_of(ROW);
	assert.equal(identity("sound", true).mark, HAND, "beside a screen's row, the palm says which body this is");
	assert.equal(identity("sound", false).mark, null, "alone, the palm has nothing to tell apart");
	assert.equal(identity("sound", false).lead, "This device", "the words stay: the owner asked about the icon");
	// every other mark is a door's (or none), so the count never touches it — and
	// an unknown shape is the screen's it always was
	for (const shape of ["read", "screen", "panel", "bar"])
		for (const many of [true, false]) assert.deepEqual(identity(shape, many), IDENTITY[shape]);
	assert.deepEqual(identity("unknown", false), IDENTITY.screen);
	// a caller that names no count keeps today's mark; `Screens.svelte` hands this
	// hand's row the count it really draws
	assert.match(ROW, /export let many = true/);
});

test("a row wears one of the two marks, never both: the palm keeps the ink", () => {
	// **the owner, 2026-12-05** — *"on my phone just now I saw both cast + hand
	// superimposed"*: the hand's own row drew the palm at the card's top centre
	// (`identity`, the slot a detached screen's door wears its frame in) and the
	// door's screen at its end (`row.door`), two glyphs on one card, a glyph's
	// width apart. The palm is the identity the owner asked for — the only thing
	// telling this body's row from a screen's — so it keeps the ink; the door keeps
	// its box and its word and gives up the drawing.
	const identity = fold_of(ROW);
	const glyph = glyph_of(ROW);
	assert.equal(glyph(identity("sound", true).mark), null, "the row wearing the palm draws no door glyph");
	// …but a lone row wears no palm, and there the door still draws the screen's
	// (`1e1528ae`: the mark a palmless row is owed is the one it casts through)
	assert.equal(glyph(identity("sound", false).mark), SCREEN, "a lone palmless row keeps the screen's");
	assert.equal(glyph(identity("screen", true).mark), SCREEN, "a screen's row is a door and draws it");
	assert.equal(glyph(identity("read", true).mark), SCREEN, "…and so is the release at the screen this hand is on");
	for (const shape of ["panel", "bar"]) assert.equal(glyph(identity(shape, true).mark), SCREEN, shape);
	assert.equal(glyph(HAND), null, "the palm itself is the answer, wherever it came from");
	// **the press and its word stay** — the glyph is the only thing the rule takes,
	// and `row.door` (`cue.js::cast_door_of`'s answer) is still what draws the door
	const door = ROW.slice(ROW.lastIndexOf("{#if row.door}"), ROW.indexOf("</button>", ROW.lastIndexOf("{#if row.door}")));
	assert.match(door, /\{#if door_glyph\}<svg[\s\S]*?<path d=\{door_glyph\} \/>/, "the glyph is the fold's, and it can be none");
	assert.match(door, /aria-label=\{row\.door\}/, "the press keeps its word");
	assert.match(door, /title=\{row\.door\}/);
	assert.match(door, /dispatch\("door"\)/, "and its press");
	// the palm is still drawn, and still only where `identity` allows it
	assert.match(ROW, /\{#if ident\.mark && \(row\.attach \|\| ident\.ink === "muted"\)\}/, "the palm is the identity mark");
});

test("the hand's mark is drawn on the screen's own grid, never typed", () => {
	// `marks.js`'s header: a glyph belongs to the reader's font, so every mark is
	// path data in `currentColor`; the hand's mark is **two subpaths** on `SCREEN`'s
	// 16×16 viewBox — the body and its window, wound opposite ways so the window is
	// a fill's hole — a glyph would be the reader's, not ours
	assert.equal(typeof HAND, "string", "a mark is path data");
	assert.ok(HAND.length > 20, "a path, not a dot");
	assert.doesNotMatch(HAND, /[^\x20-\x7e]/, "no glyph");
	assert.match(HAND, /^M/, "starts at a point");
	assert.equal((HAND.match(/M/g) ?? []).length, 2, "a device: its body and its window");
});

test("rows.js has one builder per shape, and each is named for the shape", () => {
	assert.deepEqual(
		BUILDERS.map(([name]) => name).sort(),
		["row_of_bar", "row_of_panel", "row_of_read", "row_of_screen", "row_of_sound"],
		"the five shapes `ScreenRow` draws, one builder each",
	);
	for (const [name, build] of BUILDERS) assert.equal(typeof build, "function", `${name} is a builder`);
});

// **one cell per builder**: its output must be *exactly* the keys the row reads.
// A missing key is the literal `undefined` on the glass; a key the row never
// reads is a fact nobody draws — both are failures, and neither is a taste.
for (const [name, build] of BUILDERS) {
	test(`${name} carries exactly the keys the row reads`, () => {
		const row = build();
		assert.deepEqual(Object.keys(row).sort(), FIELDS, `${name}: the row's keys, no more and no fewer`);
		for (const [key, value] of Object.entries(row))
			assert.notStrictEqual(value, undefined, `${name}.${key} has an explicit empty word`);
	});
}

test("the builders together are the row's key list, exactly", () => {
	// **the union is the contract's other half**: every field the component reads
	// is built by some shape, and no builder invents one between them
	const union = [...new Set(BUILDERS.flatMap(([, build]) => Object.keys(build())))].sort();
	assert.deepEqual(union, FIELDS, "every key the row reads is built, and none beyond it");
});
