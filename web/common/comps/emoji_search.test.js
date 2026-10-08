/**
 * The picker's floor and cap, held bare: `emoji_search.js` is the one place
 * they live, and `Emojis.svelte` only renders its answer. The matching itself
 * is the index's, held against the real table in `emoji_db/parse.test.js`.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import { MIN_QUERY, results } from "./emoji_search.js";

const hit = (emoji) => ({ emoji, name: emoji });

test("below the floor the list clears — and nothing is even asked", () => {
	let asked = 0;
	const search = () => {
		asked++;
		return [hit("🐙")];
	};
	for (const dead of ["", "c", "ca", "  a  "]) {
		assert.deepEqual(results(dead, search), { rows: [] }, `${JSON.stringify(dead)} shows nothing`);
	}
	assert.equal(MIN_QUERY, 3);
	assert.equal(asked, 0, "a query under the floor is not the index's to answer");
});

test("at the floor the query is the index's, and its answer is shown", () => {
	const asked = [];
	const search = (q) => {
		asked.push(q);
		return [hit("🐙"), hit("😀")];
	};
	const { rows } = results("oct", search);
	assert.deepEqual(asked, ["oct"]);
	assert.equal(rows.length, 2);
});

test("past max the rows are capped, and no marker pretends there is more", () => {
	const search = () => [hit("a"), hit("b"), hit("c")];
	const out = results("abc", search, 2);
	assert.deepEqual(Object.keys(out), ["rows"], "the answer is rows alone");
	assert.equal(out.rows.length, 2, "the picker keeps max rows");
});

test("before the index has loaded: nothing, and no throw", () => {
	assert.deepEqual(results("oct", null), { rows: [] });
});
