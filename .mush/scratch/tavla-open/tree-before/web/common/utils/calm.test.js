import { test } from "node:test";
import assert from "node:assert/strict";
import { CALM, calm_start, calm_step } from "./calm.js";

/**
 * `CALM` is a tuning surface — how long a cover holds is a feel question, and
 * it is meant to be turned. So nothing here may hardcode one: every case is
 * derived from the knobs, or asserts a property that has to hold whatever they
 * are set to.
 */
const good = CALM.dt / 2;
const bad = CALM.dt * 3;
/** frames until the wait ends, or null if it never did */
const run = (dts) => {
	const c = calm_start();
	for (let i = 0; i < dts.length; i++) if (calm_step(c, dts[i])) return i + 1;
	return null;
};
const fill = (n, dt) => Array(n).fill(dt);
/** enough good frames to end any wait the count could ask for */
const plenty = (dt = good) => fill(CALM.n + 5, dt);

test("a fresh wait is not over", () => {
	assert.deepEqual(calm_start(), { n: 0, t: 0 });
});

test("ends on the nth good frame in a row", () => {
	assert.equal(run(plenty()), CALM.n);
});

test("a bad frame starts the count over", () => {
	// the swap's own frame is the first one seen, and the paint after it — the
	// wait is for what comes *after* those, which is the whole point
	assert.equal(run([bad, bad, ...plenty()]), 2 + CALM.n);
});

test("consecutive, not cumulative", () => {
	// twice to the brink and back: only the third run is unbroken, so the wait
	// ends on its nth frame and not a moment earlier
	const nearly = fill(CALM.n - 1, good);
	const dts = [...nearly, bad, ...nearly, bad, ...plenty()];
	assert.ok(
		dts.reduce((a, b) => a + b, 0) < CALM.max,
		"the cap would end this first — the case can't be told apart",
	);
	assert.equal(run(dts), 3 * CALM.n);
});

test("the cap ends a wait that never settles", () => {
	// an island that keeps costing frames must not strand a cover on the screen
	const n = run(fill(Math.ceil(CALM.max / bad) + 5, bad));
	assert.ok(n !== null, "never released");
	assert.ok(n * bad <= CALM.max + bad, "released late");
});

test("a 30Hz screen's ordinary frame counts as calm", () => {
	// otherwise every swap on such a display would sit out the full cap
	const c = calm_start();
	calm_step(c, 1 / 30);
	assert.equal(c.n, 1);
});

test("a frame worth waiting out does not", () => {
	// the 50–150ms kind — the ones an island swap actually costs in WebKit
	const c = calm_start();
	calm_step(c, 0.05);
	assert.equal(c.n, 0);
});

test("keeps counting time past the cap, for longer deadlines", () => {
	// `Machine` waits much longer than `max` for a mount that never announces,
	// and reads `t` to do it
	const c = calm_start();
	for (let i = 0; i < 100; i++) calm_step(c, 0.1);
	assert.ok(Math.abs(c.t - 10) < 1e-9);
});
