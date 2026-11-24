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
import { readFileSync } from "node:fs";

import { ask_of, cold_of, now_s, PICKS, picks_of, quiet_of, tz_offset_of } from "./suggest.js";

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
	// Two halves of one clock: the second and the offset it is read at, so the
	// box buckets the day and the hour where the member is, never in UTC.
	assert.deepEqual(ask_of(shelf, 1_700_001_000, {}, PICKS, 0), {
		now: 1_700_001_000,
		tz_offset: 0,
		seed: {},
		limit: PICKS,
		albums: shelf,
	});
	assert.equal(
		ask_of(shelf, 1_700_001_000).tz_offset,
		new Date().getTimezoneOffset(),
		"the ask reads the device's own offset when the caller does not say",
	);
	assert.equal(
		ask_of(shelf, 1_700_001_000, {}, PICKS, -120).tz_offset,
		-120,
		"a member two hours east sends -120, `getTimezoneOffset()`'s own sign",
	);
	assert.equal(
		tz_offset_of(() => ({ getTimezoneOffset: () => -330 })),
		-330,
		"…and it is the clock's, injectable for a fixed test",
	);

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

	// **The screen asks again when the music starts** (the owner, 2026-11-28).
	// A queue *departure* (`last$`) was the only cue, so pressing play left the
	// rail stale and the seed's `playing` brake (−1000, *it's on now*) never
	// suppressed anything. The queue's own `key` is the album on the bar, so a
	// start re-asks too — and a step inside one album (`key` unchanged) does
	// not.
	const index = readFileSync(new URL("./Index.svelte", import.meta.url), "utf8");
	assert.ok(
		index.includes("$last$ !== ranked.last || $queue$?.key !== ranked.key"),
		"both cues ask: a departure and an album on the bar",
	);
	assert.ok(
		index.includes("ranked = { last: $last$, key: $queue$?.key };"),
		"…and the cue is remembered as the pair it is",
	);
	assert.ok(
		!index.includes("$last$ !== ranked)"),
		"the departure-only cue is gone",
	);
	// **…and only the newest answer draws** (the owner's own list, 2026-11-28):
	// a start and a departure can be milliseconds apart — pressing play on the
	// rail's lead is both — and two asks come back in whatever order the wire and
	// the rank finish, so the slower one used to draw the rail from the history it
	// asked before the press.
	assert.ok(index.includes("const mine = ++asking"), "each ask takes a turn's number");
	assert.ok(
		index.includes("if (mine !== asking) return;"),
		"a slower answer lands and draws nothing",
	);
	assert.ok(
		index.indexOf("++asking") < index.indexOf('fetchJson("/rilti/suggest"'),
		"the number is taken when the ask goes out, not when it lands",
	);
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
	// …and a torn answer is never *nothing stands out* either: it is
	// unanswered, and the tab says the box didn't answer instead.
	assert.equal(quiet_of(undefined), false);
	assert.equal(quiet_of({}), false);
	assert.equal(quiet_of({ picks: [] }), false, "an old box says nothing, not quiet");
});

test("cold is the box's word, and a torn answer never claims it", () => {
	// The one thing the picks cannot say: with a thin history the ranker is
	// still answering from the library's shape, and the lede has to admit it.
	assert.equal(cold_of({ cold: true, picks: [] }), true);
	assert.equal(cold_of({ cold: false, picks: [] }), false);
	assert.equal(cold_of({ picks: [] }), false, "an old box says nothing, not cold");
	assert.equal(cold_of(undefined), false);

	// **Nothing stands out is the box's other word** (a rail can be empty:
	// `rank.rs::spread` only offers a positive score). The tab draws it in its
	// own voice, near the cold lede's words, instead of an empty list that
	// reads as a bug.
	assert.equal(quiet_of({ quiet: true, picks: [] }), true);
	assert.equal(quiet_of({ quiet: false, picks: [] }), false);

	const play = readFileSync(new URL("./Play.svelte", import.meta.url), "utf8");
	assert.match(play, /export let quiet = false;/, "the flag is what draws it");
	assert.match(
		play,
		/<p class="said">Nothing stands out right now — no record has earned the next play\.<\/p>/,
		"the empty rail says *nothing stands out*, in the tab's own voice",
	);
	assert.match(
		play,
		/\{:else if quiet\}/,
		"…and only the box's word draws it, never an empty `picks`",
	);
});
