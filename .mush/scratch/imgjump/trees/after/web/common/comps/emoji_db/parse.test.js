/**
 * The index's rule, held against the real table (`emoji_index2.db`): the
 * query is the household's words — `@utils/match::words` — and **every word
 * must land**, exactly as a note's query must. `parse.js` is the trie; this
 * is what it answers.
 *
 * What is *not* held here is a layout: `Emojis.svelte`'s field, tabs and
 * cells are the owner's composition.
 */
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

import { build_search } from "./parse.js";

const bytes = readFileSync(new URL("./emoji_index2.db", import.meta.url));
const search = build_search(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));

const names = (query) => search(query).map((hit) => hit.name);
/** The answer as a set, for the questions order is not part of. */
const found = (query) => search(query).map((hit) => hit.emoji).sort();

test("the query is the household's words: case, punctuation and spacing fold", () => {
	assert.deepEqual(names("grin face"), names("grin-face"));
	assert.deepEqual(names("Grin.Face"), names("grin face"));
	assert.deepEqual(names("  GRIN   face "), names("grin face"));
});

test("every word must land — one word that lands nowhere clears the list", () => {
	assert.ok(names("grin").length > 0, "the word itself lands");
	assert.deepEqual(names("grin zzzzq"), [], "…but a second word that does not, does not");
	assert.deepEqual(names("zzzzq"), []);
});

test("a hit lands every word, and word order changes nothing", () => {
	const both = found("grin face");
	assert.ok(both.length > 0);
	for (const emoji of both) assert.ok(found("grin").includes(emoji), "every hit answers `grin` too");
	assert.deepEqual(found("face grin"), both, "both words, either order");
});

test("nothing asked is nothing answered", () => {
	assert.deepEqual(names(""), []);
	assert.deepEqual(names("   "), []);
});

test("the index answers fragments inside a word — emoji-specific, and named", () => {
	// The trie holds every substring of a tag, so `ake` finds `cake`; that is
	// a wider rule than `@utils/match::holds`, kept so `oct` reaches `october`
	// and `grin` reaches `grinning`. Held here so nobody has to wonder which.
	assert.ok(search("ake").some((hit) => hit.name.includes("cake")));
});
