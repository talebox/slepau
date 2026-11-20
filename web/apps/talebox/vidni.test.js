/**
 * **The screen's stage, without a browser** (`docs/vidni.md` §3): what is
 * playing decides idle vs a sound, a change of record makes a new layer, and
 * the stage never holds more than two. `Vidni.svelte` owns the pixels; these
 * are its rules, so a broken pose fails without a chromium in the room.
 */
import { test } from "node:test";
import assert from "node:assert/strict";

import { FADE, item_of, next_layers, state_of } from "./vidni.js";

test("nothing playing is idle, and only a held sound is a sound", () => {
	assert.deepEqual(state_of({ src: "", id: "" }), { mode: "idle", item: null });
	assert.deepEqual(state_of(undefined), { mode: "idle", item: null });
	const state = state_of({ src: "/kurji/kurji/babab", id: "babab", kind: "audio", title: "a" });
	assert.equal(state.mode, "sound");
	assert.equal(state.item.key, "babab");
	assert.equal(state.item.title, "a");
});

test("one record's several spellings are one layer, and its cover is the record's rung", () => {
	const a = item_of({ src: "/kurji/kurji/babab", id: "babab", kind: "audio" });
	// the record's own picture rung (`@utils/media::POSTER_Q`)
	assert.equal(a.cover, "/kurji/kurji/babab?type=image/webp&max=500_2");
	// a whole URL a caller already holds is not joined to anything
	assert.equal(
		item_of({ src: "/x", id: "babab", artwork: "http://box/kurji/kurji/babab?raw=1" }).cover,
		"http://box/kurji/kurji/babab?raw=1",
	);
	// a body nothing names is its own key
	assert.equal(item_of({ src: "blob:abc" }).key, "blob:abc");
});

test("a change of record is a new layer; a pause is the same layer refreshed", () => {
	const a = state_of({ src: "/a", id: "a", kind: "audio" });
	const first = next_layers([], a);
	assert.deepEqual(first.layers.map((l) => l.key), ["a"]);
	assert.equal(first.added, "a");

	// the same record again — playing flips, the title arrives: same layer
	const again = next_layers(first.layers, state_of({ src: "/a", id: "a", playing: true }));
	assert.equal(again.added, null);
	assert.equal(again.layers.length, 1);
	assert.equal(again.layers[0].item.playing, true);

	// a different record: the top one leaves, the new one arrives
	const b = next_layers(again.layers, state_of({ src: "/b", id: "b" }));
	assert.equal(b.added, "b");
	assert.deepEqual(
		b.layers.map((l) => `${l.key}:${l.leaving ? "leaving" : "top"}`),
		["a:leaving", "b:top"],
	);

	// …and a third record while `a` is still fading keeps at most two
	const c = next_layers(b.layers, state_of({ src: "/c", id: "c" }));
	assert.equal(c.layers.length, 2);
	assert.deepEqual(c.layers.map((l) => l.key), ["b", "c"]);
});

test("stopping empties the stage, so the gear is what is left", () => {
	const a = next_layers([], state_of({ src: "/a", id: "a" }));
	assert.deepEqual(next_layers(a.layers, state_of({ src: "" })), { layers: [], added: null });
});

test("the fade is two seconds", () => {
	assert.equal(FADE, 2000);
});
