/**
 * `Copy CSS` against the file it pastes into.
 *
 * `Hue.svelte` promises the artifact is "a diff, not a transcription" and
 * `docs/ui/plan.md` calls the playground's defaults "the locked values" — so
 * `export_css` at `DEFAULTS` must declare exactly what
 * `web/common/optics/styles/water.css` ships, both themes, token for token.
 * The test reads the shipped file itself: a palette retuned in water.css and
 * not in `hue.js` (or the reverse) is a red test, not a surprise paste.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { DEFAULTS, export_css } from "./hue.js";

const WATER = new URL("../../common/optics/styles/water.css", import.meta.url);
const shipped = readFileSync(WATER, "utf8");

/** The index of the quote that closes the string starting at `at`. */
function end_of_string(css, at) {
	const quote = css[at];
	for (let i = at + 1; i < css.length; i++) {
		if (css[i] === "\\") i++;
		else if (css[i] === quote) return i;
	}
	throw new Error(`unclosed string at ${at}`);
}

/** The text between the `{` at `open` and the `}` that closes it, with
 *  strings and comments stepped over so their braces/semicolons don't count. */
function body_at(css, open) {
	let depth = 0;
	for (let i = open; i < css.length; i++) {
		const c = css[i];
		if (c === '"' || c === "'") i = end_of_string(css, i);
		else if (c === "/" && css[i + 1] === "*") i = css.indexOf("*/", i) + 1;
		else if (c === "{") depth++;
		else if (c === "}" && --depth === 0) return css.slice(open + 1, i);
	}
	throw new Error(`unclosed block at ${open}`);
}

/** One block body -> { token: value }. Comments go, string values stay whole
 *  (`--select-arrow`'s data URI carries `;` and `:charset`). */
function declarations(body) {
	const out = {};
	let name = "";
	let value = "";
	let in_name = true;
	for (let i = 0; i < body.length; i++) {
		const c = body[i];
		if (c === "/" && body[i + 1] === "*") {
			i = body.indexOf("*/", i) + 1;
		} else if (in_name) {
			if (c === ":") {
				name = name.trim();
				in_name = false;
			} else name += c;
		} else if (c === ";") {
			out[name] = value.trim();
			name = "";
			value = "";
			in_name = true;
		} else if (c === '"' || c === "'") {
			const end = end_of_string(body, i);
			value += body.slice(i, end + 1);
			i = end;
		} else value += c;
	}
	return out;
}

/** Every `:root, .hue-scope { ... }` block in a sheet, in order. */
function palette_blocks(css) {
	const out = [];
	const re = /:root\s*,\s*\.hue-scope\s*\{/g;
	let m;
	while ((m = re.exec(css))) {
		const open = css.indexOf("{", m.index);
		out.push({ at: m.index, tokens: declarations(body_at(css, open)) });
	}
	return out;
}

/** `1.0` and `1` are the same declaration; the copy may spell either. */
function same_decl(got, want) {
	const numeric = /^-?\d+(\.\d+)?$/;
	const both =
		typeof got === "string" &&
		typeof want === "string" &&
		numeric.test(got) &&
		numeric.test(want);
	return both ? Number(got) === Number(want) : got === want;
}

function assert_same_block(got, want, theme) {
	assert.deepEqual(
		Object.keys(got).sort(),
		Object.keys(want).sort(),
		`${theme}: the copy declares the shipped token set`
	);
	for (const [name, value] of Object.entries(want))
		assert.ok(
			same_decl(got[name], value),
			`${theme}: ${name} — copy ${JSON.stringify(got[name])}, water.css ${JSON.stringify(value)}`
		);
}

test("Copy CSS is the shipped palette block, token for token, both themes", () => {
	const shipped_blocks = palette_blocks(shipped);
	assert.equal(shipped_blocks.length, 2, "water.css ships a light and a dark palette block");
	const media = shipped.indexOf("@media (prefers-color-scheme: dark)");
	assert.ok(shipped_blocks[1].at > media, "water.css's second palette block is the dark theme");

	const copy = export_css(DEFAULTS, {});
	const copied = palette_blocks(copy);
	assert.equal(copied.length, 2, "the copy declares the same two blocks");
	assert.ok(
		copied[1].at > copy.indexOf("@media (prefers-color-scheme: dark)"),
		"the copy's dark block is behind the same media query"
	);
	assert_same_block(copied[0].tokens, shipped_blocks[0].tokens, "light");
	assert_same_block(copied[1].tokens, shipped_blocks[1].tokens, "dark");
});

test("the fan is named, never a rule: the copy carries no class water.css lacks", () => {
	const offsets = { talebox: 0, chunk: -15, kurji: 30, samn: 60 };
	const copy = export_css(DEFAULTS, offsets);
	// The `.island-*` fan this used to emit read like CSS and would paste as
	// dead rules: no such class exists, and the offset is written on <body>
	// (`@stores/islands`) or in a door's own index.scss.
	assert.ok(!copy.includes(".island-"), "no invented island selector");
	const bare = copy.replace(/\/\*[\s\S]*?\*\//g, "");
	assert.equal(
		(bare.match(/\{/g) || []).length,
		3,
		"two palette blocks and the media query, nothing else"
	);
	for (const [name, off] of Object.entries(offsets))
		assert.ok(
			copy.includes(`${name} ${off > 0 ? "+" : ""}${off}`),
			`the fan names ${name} ${off}`
		);
	// …and the offset is the app's to write: the copy leaves the calc alone.
	assert.ok(copy.includes("--hue-offset: 0;"));
	assert.ok(!copy.includes("var(--hue-offset, 0)"));
	assert.ok(copy.includes("var(--h)"));
});
