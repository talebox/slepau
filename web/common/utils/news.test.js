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

/** One note as chunk's `views/notes` draws it: `modified`, seconds. */
const note = (id, modified) => ({ id, modified, title: id });

test("chunk's rows answer against the member's own place", () => {
	const rows = [note("c", 300), note("b", 200), note("a", 100)];
	// A note past the place is news; a note at it is one the member was
	// already shown (the place names the newest second they saw).
	assert.ok(any_unread(rows, 100), "anything after the place is news");
	assert.ok(any_unread(rows, 299), "…even one second of it");
	assert.ok(!any_unread(rows, 300), "caught up is quiet — the gear clears");
	assert.ok(!any_unread(rows, 999), "a place past them all is still quiet");
	assert.ok(!any_unread([], 100), "no notes is no news");
	assert.ok(!any_unread(null, 100));
});

test("a member who has never marked is told everything", () => {
	// The box answers `{place: null}` for a mark never written
	// (`slepau/chunk/src/db/mark.rs::DB::since` reads the same: everything is
	// new). No note at all is still nothing to say.
	assert.ok(any_unread([note("a", 1)], null), "a fresh install: every note is new");
	assert.ok(!any_unread([], null), "…but an empty well says nothing");
	assert.ok(!any_unread(null, null), "and no view is no news either");
	// Junk in the `modified` slot is not a new note, and not a throw.
	assert.ok(!any_unread([{ id: "a", modified: "nope" }], 5));
	assert.ok(any_unread([{ id: "a", modified: "nope" }], null), "…while a never-marked member still has it");
});

test("the boundary is one rule, box and client alike", () => {
	// The place names the newest second the member was shown; a note stamped
	// in that very second is one they saw, not news — tavla's `unread` keeps
	// the same rule, strictly after the watermark
	// (`slepau/tavla/src/conversation/view.rs::unread`), and so does the
	// box's own `GET /chunk/since` (`slepau/chunk/src/db/mark.rs::DB::since`
	// compares strictly past; its Rust cell `a_note_at_the_mark_is_not_past_it`
	// runs this same fixture through `DB::since`). One fixture, two readers,
	// one rule: a change to either cannot pass unnoticed in the other. The
	// price — a note in the mark's own second landing after the mark is taken
	// does not bold the gear — is the mirror of the inclusive reading, which
	// never converges.
	assert.ok(!any_unread([note("at", 100)], 100), "a note at the place is seen");
	assert.ok(
		any_unread([note("at", 100), note("past", 101)], 100),
		"a note past it is news"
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
	// chunk's own mark alike.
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
	assert.ok(BOLD > 1, "…and bold is heavier ink than the outline it repeats");
});
