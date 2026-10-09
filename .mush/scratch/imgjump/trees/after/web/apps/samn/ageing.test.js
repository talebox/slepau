import test from "node:test";
import assert from "node:assert";

import { QUIET_AFTER, age_s, create_clock, is_quiet } from "./ageing.js";

/** A node that last spoke at 14:03. */
const LAST = 1_700_000_000;
const at = (d) => LAST + d;

test("the dot ages: the same node is live at +1s and quiet at +5m1s", () => {
	assert.equal(is_quiet(LAST, at(1)), false);
	assert.equal(is_quiet(LAST, at(299)), false);
	assert.equal(
		is_quiet(LAST, at(QUIET_AFTER)),
		false,
		"five minutes is the last live second — the dot has always turned after it",
	);
	assert.equal(is_quiet(LAST, at(QUIET_AFTER + 1)), true);
	assert.equal(is_quiet(LAST, at(3600)), true, "an hour quiet is quiet");
});

test("the answer is a function of now, so a frozen clock is a failing case", () => {
	// What `setInterval(update(), 1000)` (Node.svelte:37) produced: one `now`,
	// read at mount, and the same answer for the card's whole life.
	const sweep = [0, 60, 240, 300, 301, 7200].map((d) => is_quiet(LAST, at(d)));
	assert.deepEqual(sweep, [false, false, false, false, true, true]);
});

test("a node whose word we have never had has no age to draw", () => {
	assert.equal(age_s(undefined, at(60_000)), undefined);
	assert.equal(age_s(0, at(60_000)), undefined, "0 is the view's 'never heard from'");
	assert.equal(is_quiet(undefined, at(60_000)), false);
	assert.equal(is_quiet(0, at(60_000)), false);
});

test("a last word in the future is this second, never a negative age", () => {
	// One clock is the box's and one is the browser's; a skewed `last` ahead of
	// `now` must not read as a fresh-looking negative age.
	assert.equal(age_s(at(30), at(0)), 0);
	assert.equal(is_quiet(at(30), at(0)), false);
});

test("the clock ticks: the timer is handed the tick, and every beat re-reads now", () => {
	let now_ms = LAST * 1000;
	const readings = [];
	let handler;
	let delay;
	let cleared;
	const clock = create_clock({
		now: () => now_ms,
		set_interval: (h, d) => {
			handler = h;
			delay = d;
			return 7;
		},
		clear_interval: (id) => (cleared = id),
		on_tick: (s) => readings.push(s),
	});
	clock.start();
	assert.equal(delay, 1000, "one beat a second");
	assert.equal(
		typeof handler,
		"function",
		"the timer is handed the tick — not the tick's return value (Node.svelte:37)",
	);
	assert.deepEqual(readings, [LAST], "starting reads the clock once, on the spot");
	now_ms += 1000;
	handler();
	now_ms += 1000;
	handler();
	assert.deepEqual(readings, [LAST, LAST + 1, LAST + 2], "each beat is a fresh second");
	clock.stop();
	assert.equal(cleared, 7, "the card's clock is cleared when it goes");
});
