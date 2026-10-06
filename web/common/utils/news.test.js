/**
 * The bold gear's rule, held without a browser (`utils/news.js`): an island
 * with anything unread wears it, and the weight is one number both surfaces
 * draw at. Every row answers for itself — the box's own `unread`, the one
 * shape both islands' listings now share.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { BOLD, any_unread, has_news } from "./news.js";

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
	// Junk in the flag slot is not a new row either.
	assert.ok(!any_unread([{ id: "a", unread: "nope" }]));
});

test("a row answers for itself, whoever folded the watermark in", () => {
	// The boundary is the row's own id, not a second the client compares by:
	// chunk's note rows (`views/notes`) and tavla's conversation rows
	// (`conversations`) both arrive with the box's own flag
	// (`slepau/tavla/src/conversation/view.rs::unread`,
	// `slepau/chunk/src/db/mark.rs`), and the client reads that and nothing
	// else. No `place` beside the list, no second argument.
	assert.equal(has_news(row("a", true)), true);
	assert.equal(has_news(row("a", false)), false);
	assert.equal(has_news(row("a")), false, "an absent flag is quiet, not new");
	assert.equal(has_news(null), false);
	assert.equal(has_news(undefined), false);
	// A parent row's flag means "this or anything below it", so a bold parent
	// is news even when the parent's own words are old.
	assert.ok(
		any_unread([{ id: "parent", unread: true }, { id: "others", unread: false }]),
		"a parent with news below it is news"
	);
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
	// One expression, both islands, from the one seam — tavla's list and
	// chunk's own listing alike.
	assert.match(shell, /\$: says = \[/, "one list of names");
	assert.match(shell, /\.\.\.\(\$unread \? \["tavla"\] : \[\]\)/, "tavla's news");
	assert.match(shell, /\.\.\.\(\$chunk_unread \? \["chunk"\] : \[\]\)/, "chunk's news");
	// …and chunk's reading is the fold, not a second notion of "has news".
	const chunk_store = readFileSync(
		new URL("../../apps/chunk/store.js", import.meta.url),
		"utf8"
	);
	assert.match(
		chunk_store,
		/import \{ any_unread \} from "@utils\/news"/,
		"chunk folds with the one seam"
	);
	// …and the listing is the only thing it folds: no mark, no second number,
	// no client-side watermark beside it.
	assert.match(chunk_store, /export const unread\$ = derived\(notes\$, /);
	assert.ok(BOLD > 1, "…and bold is heavier ink than the outline it repeats");
});
