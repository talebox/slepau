/**
 * The bold gear's rule, held without a browser (`utils/news.js`): an island
 * with anything unread wears it, and the weight is one number both surfaces
 * draw at.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { BOLD, any_unread } from "./news.js";

const row = (id, unread) => ({ id, unread, title: id });

test("an island with anything unread has something to say", () => {
	assert.ok(any_unread([row("a", false), row("b", true)]), "one unread room is news");
	assert.ok(any_unread([row("a", true)]), "and one alone is still news");
	// Any row, not the first and not the last: the list is a set of rooms, and
	// the mark is about all of them.
	const rows = [row("a", true), row("b", false), row("c", true)];
	assert.ok(any_unread(rows), "…wherever it stands in the list");
});

test("nothing unread, nothing said", () => {
	assert.ok(!any_unread([row("a", false), row("b", false)]), "read is quiet");
	assert.ok(!any_unread([]), "no rooms is no news");
	// A view that never arrived is not a reason to wear a mark; a gear that
	// bolds because a fetch failed is a gear that lies.
	assert.ok(!any_unread(null));
	assert.ok(!any_unread(undefined));
	assert.ok(!any_unread("nope"));
	assert.ok(!any_unread([{ id: "a" }, null]), "a row with no flag says nothing");
});

test("both surfaces draw the bold at the one number, from one reading", () => {
	// A source guard, in `shell.test.js`'s idiom: the two files that draw a
	// gear take the weight from here, so a retune cannot land on home's hero
	// and miss the island's corner.
	for (const f of ["../comps/Gears.svelte", "../comps/Machine.svelte"]) {
		const src = readFileSync(new URL(f, import.meta.url), "utf8");
		assert.match(
			src,
			/import \{[^}]*\bBOLD\b[^}]*\} from "@utils\/news"/,
			`${f} draws a gear with news at \`BOLD\``
		);
	}
	// …and one reading feeds both: the shell hands the same names to home's
	// hero and to the machine's corner gear, so the two cannot disagree about
	// which island has something to say.
	const shell = readFileSync(
		new URL("../../apps/talebox/Shell.svelte", import.meta.url),
		"utf8"
	);
	assert.equal((shell.match(/\{says\}/g) ?? []).length, 2, "hero and machine both take `says`");
	assert.match(shell, /\$: says = \$unread \? \["tavla"\] : \[\]/, "from one view");
	assert.ok(BOLD > 1, "…and bold is heavier ink than the outline it repeats");
});
