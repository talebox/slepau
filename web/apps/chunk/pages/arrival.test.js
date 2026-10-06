/**
 * **Arriving is not an entrance.** The two listings `/trash` and
 * `/history/:id` land *after* the page is on screen: the trash asks the box
 * for `views/trash` on mount, and the history's first list is an HTTP read, so
 * the block that owns the rows is created a frame or two after first paint.
 * With `transition:slide` that block swap is an **intro**, and the shipped
 * build plays it — the page unfolds its whole listing on every visit, the
 * header sitting over 400ms of rows growing out of nothing.
 *
 * Two facts decide the fix — both say the source, not the compiler, is where
 * to say it:
 *
 * - the build compiles components with Svelte **3.59.2**
 *   (`parcel-transformer-svelte-v4` carries its own compiler,
 *   `web/yarn.lock`), whose compiled `i(local)` runs an element's intro
 *   whether or not the block is being inserted (Svelte 4 added the `if
 *   (local)` guard, so under 4 the same source would not unfold);
 * - so the arrival must be said in the source: the row wears `out:slide` and
 *   nothing wears `in:`/`transition:` on the way in.
 *
 * What keeps its slide: the history **panel** (`transition:slide`) — opening
 * a step is the reader's own click, and an opening that isn't the reader's is
 * the bug this pins. The same holds for a row *leaving* (Restore): `out:` is
 * still an outro, and that one is the reader's act.
 *
 * Measured, in headless chromium against the real components and the real
 * chunk store (2026-10-06): with `transition:slide` the first `.entry` spent
 * 16 of 43 frames between 0 and 53px; with `out:slide`, 0 of 44. The panel
 * slides in both builds (32 of 44 frames under 20px).
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { compile } from "svelte/compiler";

const source = (name) =>
	readFileSync(new URL(`./${name}`, import.meta.url), "utf8");
/** The component as the build compiles it (dom, no SSR) */
const compiled = (name) => {
	const { js } = compile(source(name), { generate: "dom", filename: name });
	return js.code;
};
/** How many times the compiler *reached for* a transition factory (a
 *  bidirectional one is called twice, once per direction — so this counts
 *  calls, never transitions) */
const uses = (code, factory) =>
	(code.match(new RegExp(`create_${factory}\\(`, "g")) ?? []).length;

test("the trash's rows arrive assembled, and only a Restore slides", () => {
	const src = source("Trash.svelte");
	assert.match(src, /<div class="entry fr fac" out:slide>/, "the row is `out:`");
	assert.equal((src.match(/transition:slide/g) ?? []).length, 0, "no bidirectionals");
	assert.ok(!/in:slide/.test(src), "nothing in the page enters sliding");
	const code = compiled("Trash.svelte");
	assert.equal(uses(code, "out_transition"), 1, "one outro: the row leaving");
	assert.equal(uses(code, "bidirectional_transition"), 0, "no intro to unfold the page");
	assert.equal(uses(code, "in_transition"), 0, "no intro at all");
});

test("a history step arrives assembled; the panel it opens still unfolds", () => {
	const src = source("History.svelte");
	assert.match(src, /<div class="step" out:slide>/, "the step is `out:`");
	assert.equal(
		(src.match(/transition:slide/g) ?? []).length,
		1,
		"exactly one: the panel, below",
	);
	assert.match(
		src,
		/<div class="panel" transition:slide>/,
		"the reader's own click keeps its slide",
	);
	const code = compiled("History.svelte");
	assert.equal(uses(code, "out_transition"), 1, "one outro: the step leaving");
	assert.ok(
		uses(code, "bidirectional_transition") > 0,
		"the panel the reader opened still slides",
	);
	assert.equal(uses(code, "in_transition"), 0, "nothing enters on its own");
});

/**
 * **Two more listings whose block lands after the page is on screen**, and the
 * same fix, modifier and all: the conflicts inbox's cards arrive with
 * `views/conflicts` over the socket and the graph's nodes with `views/graph`,
 * so a bidirectional `transition:` unfolded each of them on every visit
 * (measured on the graph: 16 of 48 frames with the tallest node under its full
 * height; 0 of 48 after).
 *
 * The shape is the trash's (`Trash.svelte`) — and `|local` is what keeps the
 * other half of the bug from coming back: a bare `out:` holds this page's DOM
 * until the slide ends, over the page arriving beside it. So `out:slide|local`
 * on the row (no intro on arrival, no outro for the *page*) and
 * `transition:slide|local` on a panel the reader opens by click (the click
 * still slides it; an open panel does not hold the page).
 */
test("a conflicts card arrives assembled; its panels still unfold", () => {
	const src = source("Conflicts.svelte");
	assert.match(
		src,
		/<div class="entry" out:slide\|local>/,
		"the card is a local `out:`",
	);
	assert.equal(
		(src.match(/transition:slide/g) ?? []).length,
		2,
		"two, both below: the copies block and the diff panel",
	);
	assert.match(
		src,
		/<div class="copies" transition:slide\|local>/,
		"a group's click keeps its slide — and its teardown does not",
	);
	assert.match(
		src,
		/<div class="panel" transition:slide\|local>/,
		"a copy's click likewise",
	);
	assert.ok(!/in:slide/.test(src), "nothing in the page enters sliding");
	// Every `out:` and every `transition:` here carries the modifier: a bare one
	// holds this page's DOM until its outro ends, over the page arriving beside
	// it (the owner's *every row of trash leaving as well as well's coming in*).
	assert.equal(
		(src.match(/out:slide(?!\|)/g) ?? []).length,
		0,
		"no bare `out:` in the file",
	);
	assert.equal(
		(src.match(/transition:slide(?!\|)/g) ?? []).length,
		0,
		"…and no bare `transition:`",
	);
	const code = compiled("Conflicts.svelte");
	assert.equal(uses(code, "out_transition"), 1, "one outro: a resolved pile");
	assert.equal(
		uses(code, "bidirectional_transition"),
		4,
		"the two panels the reader opens, each reached in both directions",
	);
	assert.equal(uses(code, "in_transition"), 0, "nothing enters on its own");
});

test("a graph node arrives assembled; a dealt node slides away", () => {
	const src = source("Graph.svelte");
	assert.match(src, /out:slide\|local/, "the node is a local `out:`");
	assert.equal(
		(src.match(/transition:slide/g) ?? []).length,
		0,
		"no bidirectional on the nodes",
	);
	assert.match(src, /animate:flip/, "a node moving between turns animates");
	assert.equal(
		(src.match(/out:slide(?!\|)/g) ?? []).length,
		0,
		"no bare `out:` in the file either",
	);
	const code = compiled("Graph.svelte");
	assert.equal(uses(code, "out_transition"), 1, "one outro: a node leaving");
	assert.equal(
		uses(code, "bidirectional_transition"),
		0,
		"no intro to unfold the map",
	);
	assert.equal(uses(code, "in_transition"), 0, "nothing enters on its own");
});
