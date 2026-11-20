/**
 * The play report, held without a DOM or a socket (`report.js` is pure).
 *
 * The queue decides what plays (`@stores/queue`); this file decides what the
 * family hears about it: one fact per track start, how it ended, and where
 * the hand left it.
 */
import test from "node:test";
import assert from "node:assert/strict";

import { fact_of, ms_of, plays } from "./report.js";

const one = { id: "babab_dabad", title: "First" };
const two = { id: "babab_dabab", title: "Second" };

/** A reporter that keeps what it was handed, with a clock a test owns. */
function reporter() {
	const sent = [];
	const at = plays((fact) => sent.push(fact), () => 1_700_000_000);
	return { sent, ...at };
}

test("a play is reported once per track start", () => {
	const { sent, started, left } = reporter();

	started(one);
	started(one); // a re-render, not a second listen
	assert.equal(sent.length, 0, "a start alone is not a fact yet");

	const first = left({ position: 213.4 }, "done");
	assert.equal(sent.length, 1, "the departure is the one fact");
	assert.deepEqual(first, {
		id: "babab_dabad",
		at: 1_700_000_000,
		heard_ms: 213400,
		ended: "done",
	});

	// The next track is its own listen, and its own fact.
	started(two);
	left({ position: 0 }, "skip");
	assert.equal(sent.length, 2, "one fact per track start, not per second");
	assert.equal(sent[1].id, "babab_dabab");
});

test("a skip carries the position it was left at", () => {
	const { started, left } = reporter();

	started(one);
	const skip = left({ position: 20.04 }, "skip");
	assert.equal(skip.ended, "skip");
	assert.equal(skip.heard_ms, 20040, "where the hand landed on the bar");
});

test("a track that ran out is its own word, at its whole length", () => {
	const { started, left } = reporter();
	started(one);

	const done = left({ position: 213.4, duration: 213.4 }, "done");
	assert.equal(done.ended, "done");
	assert.equal(done.heard_ms, 213400);
});

test("a departure with no start behind it reports nothing", () => {
	const { sent, left } = reporter();
	assert.equal(left({ position: 20 }, "skip"), null);
	assert.equal(sent.length, 0, "never a fabricated play");
});

test("the fact is the body the door takes, in whole milliseconds", () => {
	assert.deepEqual(fact_of(one, 1_700_000_000, ms_of(20.04), "skip"), {
		id: "babab_dabad",
		at: 1_700_000_000,
		heard_ms: 20040,
		ended: "skip",
	});
	assert.equal(ms_of(undefined), 0);
	assert.equal(ms_of(-3), 0, "no negative position ever rides a fact");
});
