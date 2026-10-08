/**
 * The recents rule, held without a browser: `emoji_recent.js` is pure, and
 * the store it is handed in a test is the same two methods `localStorage`
 * shows — so "device state" is provable here and not from a DOM.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import { KEY, KEEP, read, push, load, remember } from "./emoji_recent.js";

/** A store in memory, the shape `localStorage` shows. */
const box_of = (seeded = {}) => {
	const box = new Map(Object.entries(seeded));
	return {
		box,
		getItem: (k) => (box.has(k) ? box.get(k) : null),
		setItem: (k, v) => box.set(k, String(v)),
	};
};

test("read: a JSON array of strings, or none — garbage is empty, never a throw", () => {
	assert.deepEqual(read(null), []);
	assert.deepEqual(read(""), []);
	assert.deepEqual(read("{not json"), []);
	assert.deepEqual(read('{"a":1}'), [], "an object is not a list");
	assert.deepEqual(read('["🐙","😀"]'), ["🐙", "😀"]);
	assert.deepEqual(read('[1,"a",null]'), ["a"], "a non-string is not an emoji");
});

test("push: the pick is first, once, and the row is capped", () => {
	assert.deepEqual(push(["a", "b"], "b"), ["b", "a"], "a repeat moves to the front");
	assert.deepEqual(push(["a", "b"], "c"), ["c", "a", "b"]);
	const many = Array.from({ length: KEEP }, (_, i) => `e${i}`);
	const next = push(many, "x");
	assert.equal(next.length, KEEP);
	assert.equal(next[0], "x");
	assert.equal(next.includes(`e${KEEP - 1}`), false, "the oldest fell off");
});

test("a store that refuses to be touched is no recents, not a throw", () => {
	const hostile = {
		getItem() {
			throw new Error("closed");
		},
		setItem() {
			throw new Error("closed");
		},
	};
	assert.deepEqual(load(hostile), []);
	assert.deepEqual(remember("🐙", hostile), ["🐙"], "the pick still answers");
});

test("remember is device state: load reads back what it wrote", () => {
	const store = box_of();
	assert.deepEqual(remember("🐙", store), ["🐙"]);
	assert.deepEqual(remember("😀", store), ["😀", "🐙"]);
	assert.deepEqual(load(store), ["😀", "🐙"], "a fresh read is the same list");
	assert.equal(store.box.get(KEY), JSON.stringify(["😀", "🐙"]));
});

test("load with no store at all (a test, a sandboxed frame) is empty", () => {
	assert.deepEqual(load(undefined), []);
	assert.deepEqual(load(null), []);
});
