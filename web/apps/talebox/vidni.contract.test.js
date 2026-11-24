/**
 * **The pixel walk's contract, derived** (`docs/vidni.md` §5, §7.3) — not a
 * typed list of names, but the names read out of the walk itself.
 *
 * `web/e2e/pixels/vidni.mjs` is a 7 800-line walk that names this pose's
 * elements in one browser sentence after another: every `data-vidni-*` it reads
 * and every class it queries is what a person sees, and a refactor that renames
 * one fails that lane twenty minutes later. So this cell asks the walk what it
 * asks the page, and then asks the source the same question. A rename in the
 * split fails here, by name, in `npm test`.
 *
 * The pose's side is derived too: `Vidni.svelte` plus the local `.svelte`
 * components it mounts, transitively. A token that survives in a neighbouring
 * island (Home's `.go`, Shell's `.veil`) is not evidence the room still draws
 * it, so it does not count.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { strip_comments } from "../../lint_islands.js";

const here = dirname(fileURLToPath(import.meta.url));
const walk = readFileSync(join(here, "../../e2e/pixels/vidni.mjs"), "utf8");

/** `Vidni.svelte` and the local `.svelte` files it mounts, comments blanked. */
function pose_sources(entry) {
	const sources = [];
	const seen = new Set();
	const load = (abs) => {
		if (seen.has(abs)) return;
		seen.add(abs);
		const text = readFileSync(abs, "utf8");
		sources.push(strip_comments(text));
		for (const m of text.matchAll(/from\s+"(\.\/[\w.-]+\.svelte)"/g)) load(join(dirname(abs), m[1]));
	};
	load(entry);
	return sources.join("\n");
}
const pose = pose_sources(join(here, "Vidni.svelte"));

// **the attributes**: literal `data-vidni-*`, plus the camelCase `dataset.vidniX`
// reads (which the DOM spells with dashes).
const attributes = new Set(walk.match(/data-vidni-[a-z-]+/g) ?? []);
for (const m of walk.matchAll(/dataset\.vidni([A-Za-z]+)/g)) {
	const kebab = m[1].replace(/[A-Z]/g, (c, i) => (i ? "-" : "") + c.toLowerCase());
	attributes.add(`data-vidni-${kebab}`);
}

// **the classes**: the walk scopes this pose's selectors to `.vidni` (and reads
// its data attributes), so those lines are where the classes are named. The
// sheet's helper reads `.close` off the `[data-vidni-sheet]` element on lines
// that do not repeat `.vidni`; that block is the sheet's own scope.
const classes = new Set();
const SELECTOR_LINE = /(\.vidni[ \[]|data-vidni)/;
const CLASS = /(?<=[\s"'`(,=:])\.([a-zA-Z][\w-]*)/g;
const lines = walk.split("\n");
const add_from = (text) => {
	for (const m of text.matchAll(CLASS)) classes.add(m[1]);
};
for (const line of lines) if (SELECTOR_LINE.test(line)) add_from(line);
const sheet_at = lines.findIndex((l) => l.includes("data-vidni-sheet"));
if (sheet_at >= 0) for (const l of lines.slice(sheet_at, sheet_at + 20)) add_from(l);

test("every data-vidni-* the pixel walk reads is still drawn by the pose", () => {
	// a floor, so a broken extraction fails loudly instead of passing empty
	assert.ok(attributes.size >= 7, `derived only ${attributes.size} data-vidni-* names`);
	for (const name of [...attributes].sort())
		assert.ok(pose.includes(name), `${name} is read by web/e2e/pixels/vidni.mjs and no pose file carries it`);
});

test("every class the pixel walk queries is still drawn by the pose", () => {
	assert.ok(classes.size >= 10, `derived only ${classes.size} class names`);
	for (const name of [...classes].sort()) {
		// a class is drawn if it is in a class attribute, a Svelte `class:`
		// directive, or the stylesheet's own selector
		const drawn = new RegExp(`(?:class="[^"]*\\b${name}\\b|class:${name}\\b|\\.${name}\\b)`);
		assert.match(
			pose,
			drawn,
			`.${name} is queried by web/e2e/pixels/vidni.mjs and no pose file draws it`
		);
	}
});
