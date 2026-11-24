/**
 * What's next, held without a socket or a DOM (`suggest.js` is pure).
 *
 * The rank is the box's; this file only pins the ask the door takes and the
 * answer the rail reads — and the reason the first pick survives a reload: the
 * same shelf and the same hour ask the same question, because nothing is
 * stored to go stale.
 */
import test from "node:test";
import assert from "node:assert/strict";

import { ask_of, cold_of, now_s, PICKS, picks_of } from "./suggest.js";

const shelf = [
	{
		key: '["Lady Gaga","The Fame"]',
		artist: "Lady Gaga",
		title: "The Fame",
		cover: "babab_dabab",
		tracks: [{ id: "babab_dabad", title: "First" }],
	},
];

test("the ask carries the shelf, the device's clock and the seed", () => {
	assert.deepEqual(ask_of(shelf, 1_700_001_000), {
		now: 1_700_001_000,
		seed: {},
		limit: PICKS,
		albums: shelf,
	});

	// What the device knows and the box cannot: the track on the bar.
	assert.deepEqual(ask_of(shelf, 1_700_001_000, { playing: "babab_dabad" }).seed, {
		playing: "babab_dabad",
	});
	// …and the one that just left it. Both are track ids, never album keys.
	assert.deepEqual(
		ask_of(shelf, 1_700_001_000, { playing: "babab_dabad", ended: "babab_dadaf" }).seed,
		{ playing: "babab_dabad", ended: "babab_dadaf" },
	);
});

test("the same shelf in the same hour asks the same question twice", () => {
	// The reload claim, from this side: the ask is a pure function of what the
	// screen holds, so asking again after a reload is the same ask — and the
	// box's rank is a pure function of that and the member's history.
	const reloaded = ask_of(shelf, 1_700_001_000);
	assert.deepEqual(reloaded, ask_of(shelf, 1_700_001_000));
	assert.equal(reloaded.now, 1_700_001_000, "nothing about the pick is stored");
});

test("the device's clock is unix seconds, injectable", () => {
	assert.equal(now_s(() => 1_700_001_123_456), 1_700_001_123);
});

test("the rail is a set, not a scroll: five offers", () => {
	// A rail of one or two could not show what the ranker is for — the set's
	// own rule puts a stranger between two of one artist's records, and that
	// needs a third row to be visible at all.
	assert.equal(PICKS, 5);
	assert.equal(ask_of(shelf, 0).limit, PICKS);
	assert.equal(ask_of(shelf, 0, {}, 2).limit, 2, "a caller may ask for fewer");
});

test("a pick is the shelf's album plus its reason line", () => {
	const pick = {
		...shelf[0],
		score: 142,
		why: "you finish this one",
	};
	assert.deepEqual(picks_of({ picks: [pick] }), [pick]);
	assert.equal(picks_of({ picks: [pick] })[0].why, "you finish this one");
});

test("a torn answer is no picks, never a crash", () => {
	assert.deepEqual(picks_of({}), []);
	assert.deepEqual(picks_of(undefined), []);
	assert.deepEqual(picks_of({ picks: "nope" }), []);
});

test("cold is the box's word, and a torn answer never claims it", () => {
	// The one thing the picks cannot say: with no plays the ranker answers
	// from the library's shape, and the lede has to admit it.
	assert.equal(cold_of({ cold: true, picks: [] }), true);
	assert.equal(cold_of({ cold: false, picks: [] }), false);
	assert.equal(cold_of({ picks: [] }), false, "an old box says nothing, not cold");
	assert.equal(cold_of(undefined), false);
});
