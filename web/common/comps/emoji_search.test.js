/**
 * The picker's floor, held bare: `emoji_search.js` is the one place the
 * three-character rule lives, and `Emojis.svelte` only renders its answer.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import { MIN_QUERY, results } from "./emoji_search.js";

const hit = (emoji) => ({ emoji, name: emoji });

test("below the floor the list clears — and the trie is not even asked", () => {
	let asked = 0;
	const search = () => {
		asked++;
		return [hit("🐙")];
	};
	for (const dead of ["", "c", "ca"]) {
		const { rows, more } = results(dead, search);
		assert.deepEqual(rows, [], `${JSON.stringify(dead)} shows nothing`);
		assert.equal(more, false, `${JSON.stringify(dead)} says nothing more`);
	}
	assert.equal(MIN_QUERY, 3);
	assert.equal(asked, 0, "a query under the floor is not the trie's to answer");
});

test("at the floor the query is the trie's, and its answer is shown", () => {
	const asked = [];
	const search = (q) => {
		asked.push(q);
		return [hit("🐙"), hit("🐙")];
	};
	const { rows, more } = results("oct", search);
	assert.deepEqual(asked, ["oct"]);
	assert.equal(rows.length, 2);
	assert.equal(more, false);
});

test("past max the rows are capped and `more` says there are more", () => {
	const search = () => [hit("a"), hit("b"), hit("c")];
	const { rows, more } = results("abc", search, 2);
	assert.equal(rows.length, 2, "the picker keeps max rows");
	assert.equal(more, true, "…and knows the rest were dropped");
});

test("before the trie has loaded: nothing, and no throw", () => {
	assert.deepEqual(results("oct", null), { rows: [], more: false });
});
