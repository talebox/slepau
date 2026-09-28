import { test } from "node:test";
import assert from "node:assert/strict";
import {
	KNOBS,
	parts,
	start,
	advance,
	pose,
	tick,
	jam,
	unjam,
	x_rest,
	x_visit,
	x_drop,
	seat,
	spin,
	travel,
} from "./chrome.js";
import { P } from "./gears.js";

/**
 * The chrome's claims are about *time*, so they are checked by running time:
 * one frame at a time, at a frame rate, exactly as the component does. The
 * schedule is a pure reducer, so this is the whole thing under test — there is
 * nothing about it a browser knows that node doesn't.
 *
 * The mesh itself is proved next door, in `gears.test.js`.
 */

const K = { ...KNOBS };
const P26 = parts(26, 400);
const DT = 1 / 60;

/**
 * Run the machine for `secs`, calling `at` before each frame; report the trip.
 * The script is handed the frame *number* as well as the clock, because
 * "every twelfth frame" is a thing you can say exactly and "every fifth of a
 * second" is not.
 */
function run(s, secs, k = K, at = () => {}, reduce = false) {
	const seen = new Set();
	const poses = [];
	const states = [];
	for (let i = 0; i < Math.round(secs / DT); i++) {
		s = at(s, i * DT, i) ?? s;
		s = advance(s, DT, P26, k, reduce);
		seen.add(s.at);
		poses.push(pose(s, P26, k));
		states.push(s);
	}
	return { s, seen, poses, states };
}

test("nothing happens until something happens", () => {
	const { s, seen, poses } = run(start(), 3);
	assert.deepEqual([...seen], ["rest"]);
	assert.equal(s.turns, 0);
	assert.ok(poses.every((p) => !p.busy && p.x === x_rest(P26, K)));
});

test("one save is one visit, and the teeth end where they started", () => {
	let fired = false;
	const { s, seen, poses } = run(start(), 6, K, (s) => {
		if (fired) return s;
		fired = true;
		return tick(s, K);
	});
	// out of the corner, a turn, a beat, and back
	assert.deepEqual([...seen], ["in", "turn", "hold", "out", "rest"]);
	// exactly one pitch — an integer, which is the whole point: the motion is
	// visible during the event and invisible after
	assert.equal(s.turns, 1);
	assert.equal(s.at, "rest");
	assert.equal(pose(s, P26, K).x, x_rest(P26, K));
	// it really did come in far enough to see the contact
	assert.ok(Math.max(...poses.map((p) => p.x)) >= x_visit(P26, K) - 1e-9);
	// and it really did turn on the way — smoothly, never backwards
	const turns = poses.map((p) => p.turns);
	assert.ok(turns.every((t, i) => i === 0 || t >= turns[i - 1] - 1e-9), "no back-tick");
});

test("a burst is one visit, not a cuckoo clock", () => {
	// five saves inside a second, the way an autosave storm arrives
	const { s, poses, states } = run(start(), 8, K, (s, t, i) =>
		i < 60 && i % 12 === 0 ? tick(s, K) : s
	);
	// it left the corner once and never came back for a second helping
	const busy = poses.map((p) => p.busy);
	assert.ok(busy[0], "it set off on the first save");
	assert.equal(
		busy.filter((b, i) => i > 0 && b && !busy[i - 1]).length,
		0,
		"it visited exactly once"
	);
	assert.ok(!busy.at(-1), "and went home afterwards");
	// every save was paid — they came slowly enough — and on whole teeth
	assert.equal(s.turns, 5);
	// …but never more than the cap was ever outstanding, which is what keeps a
	// burst from spinning the gear like a fan
	assert.ok(states.every((st) => st.owed <= K.cap), "pending stayed capped");
});

test("a storm pays the cap and no more", () => {
	// twenty saves in one frame: nobody can read twenty pitches, and pretending
	// to turn them is the fan
	const { s } = run(start(), 8, K, (s, t, i) => {
		if (i) return s;
		for (let n = 0; n < 20; n++) s = tick(s, K);
		return s;
	});
	assert.equal(s.turns, K.cap);
	assert.equal(s.at, "rest");
});

test("a jam parks, visibly, and stays parked", () => {
	let done = false;
	const { s, poses } = run(start(), 10, K, (s) => {
		if (done) return s;
		done = true;
		return jam(tick(s, K));
	});
	assert.equal(s.at, "stuck");
	assert.equal(pose(s, P26, K).sunk, 1);
	// out of mesh means out of mesh: past the teeth, with daylight to spare
	assert.ok(x_drop(K) > 2 * 0.85, "the drop clears the teeth");
	// …and it is squatting on the corner, not hiding at rest
	assert.ok(pose(s, P26, K).x > x_rest(P26, K));
	assert.ok(poses.at(-1).stuck);
});

test("resolving whirrs through the backlog and leaves", () => {
	// more saves than a visit would ever pay for, so the backlog is the point
	const N = K.cap + 2;
	const { s } = run(start(), 14, K, (s, t, i) => {
		if (i === 0) return jam(s);
		// …landing one by one while it is stuck
		if (i > 60 && i <= 60 + N * 15 && i % 15 === 0) return tick(s, K);
		if (i === 240) return unjam(s);
		return s;
	});
	assert.equal(s.at, "rest", "it went home once it was fixed");
	assert.equal(pose(s, P26, K).sunk, 0, "back in mesh");
	// every held save was paid — the backlog is *not* capped, that is the point
	assert.equal(s.turns, N);
	assert.ok(s.turns > K.cap, `whirred ${s.turns} teeth, past the ${K.cap} cap`);
	assert.equal(s.turns, Math.round(s.turns), "and still landed on whole teeth");
});

test("news mid-exit turns it around instead of starting over", () => {
	let n = 0;
	const { s, poses } = run(start(), 8, K, (s, t, i) => {
		if (i === 0) return tick(s, K);
		// a second save while it is on its way out
		if (s.at === "out" && n++ === 0) return tick(s, K);
		return s;
	});
	assert.equal(s.turns, 2);
	// it never made it all the way home in between
	const home = poses.findIndex((p) => !p.busy);
	assert.ok(home === -1 || poses.slice(home).every((p) => !p.busy), "one trip, not two");
});

test("…from where it had got to, without teleporting home first", () => {
	// The bug this is here for: an interrupted phase used to *land* before the
	// next one began, so a save during the exit put the gear back at the sliver
	// and rolled it in again from there. On screen that is a jump to the parked
	// pose — not the roll slowing, stopping, and coming back.
	let n = 0;
	const { poses } = run(start(), 8, K, (s, t, i) => {
		if (i === 0) return tick(s, K);
		if (s.at === "out" && n++ === 0) return tick(s, K);
		return s;
	});
	// the fastest frame any roll can have: glide's slope peaks at 3/2, and a
	// shorter trip is given proportionally less time, so this bounds them all
	const full = Math.abs(x_visit(P26, K) - x_rest(P26, K));
	const step = (full / K.roll) * 1.5 * DT;
	const xs = poses.map((p) => p.x);
	assert.ok(
		xs.every((x, i) => i === 0 || Math.abs(x - xs[i - 1]) <= step + 1e-9),
		"the gear never jumped"
	);
	// …and it really did turn round in flight rather than finish the trip
	const back = xs.findIndex((x, i) => i > 0 && x < xs[i - 1]);
	const again = xs.findIndex((x, i) => i > back && back > 0 && x > xs[i - 1]);
	assert.ok(back > 0 && again > back, "out, then in again");
	assert.ok(xs[again - 1] > x_rest(P26, K) + 1e-9, "it turned before it got home");
});

test("a jam mid-turn stops the teeth where they are", () => {
	// the same rule for the other channel: an interrupted turn must not snap
	// the whole batch through before it drops out of mesh
	let done = false;
	const { poses } = run(start(), 6, K, (s, t, i) => {
		if (i === 0) return tick(s, K, 4);
		if (s.at === "turn" && s.t > 0 && !done) return (done = true), jam(s);
		return s;
	});
	assert.ok(done, "it was turning when the jam landed");
	// settle's slope peaks at 2, at the start of the batch
	const step = ((Math.sqrt(K.cap) / K.tick) * 2 + K.whirr) * DT;
	const ts = poses.map((p) => p.turns);
	assert.ok(
		ts.every((v, i) => i === 0 || Math.abs(v - ts[i - 1]) <= step + 1e-9),
		"the teeth never jumped"
	);
});

test("reduced motion cuts instead of rolling, and lands in the same places", () => {
	let fired = false;
	const { s, poses } = run(
		start(),
		6,
		K,
		(s) => {
			if (fired) return s;
			fired = true;
			return tick(s, K);
		},
		true
	);
	assert.equal(s.turns, 1, "the same tooth was turned");
	assert.equal(s.at, "rest");
	// two positions and nothing between them — the sliver and the half-gear
	const xs = [...new Set(poses.map((p) => Math.round(p.x * 1e6)))];
	assert.deepEqual(
		xs.sort((a, b) => a - b),
		[x_rest(P26, K), x_visit(P26, K)].map((v) => Math.round(v * 1e6))
	);
	// and it was on screen long enough to be read
	assert.ok(poses.filter((p) => p.busy).length * DT >= K.linger - DT);
});

test("the same events draw the same picture", () => {
	const script = (s, t, i) => (i === 30 ? tick(s, K) : s);
	const a = run(start(), 5, K, script).poses.map((p) => [p.x, p.turns, p.sunk]);
	const b = run(start(), 5, K, script).poses.map((p) => [p.x, p.turns, p.sunk]);
	assert.deepEqual(a, b);
});

test("rolling and ticking turn the gear the two ways they should", () => {
	// one pitch of travel is 360/N of turn…
	const one = spin(P26, P, 0) - spin(P26, 0, 0);
	assert.ok(Math.abs(Math.abs(one) - 360 / 26) < 1e-9);
	// …and one tick is the same angle, and one pitch of serration, the other way
	assert.ok(Math.abs(Math.abs(spin(P26, 0, 1) - spin(P26, 0, 0)) - 360 / 26) < 1e-9);
	assert.equal(travel(0.5), -P / 2);
	// the rack's travel wraps at whole teeth — where its own picture repeats, so
	// a session's worth of saves can't slide it away
	for (const t of [0, 1, 2, 17, -3])
		assert.ok(Math.abs(travel(t)) < 1e-9, `a whole tick leaves the rack where it was (${t})`);
	assert.ok(Math.abs(travel(2.25) - travel(9.25)) < 1e-9);
});

test("the visit's depth is also how far on screen the contact is", () => {
	// the mesh point sits directly above the centre, so this is one number and
	// not two — the slider's threshold is x = 0
	assert.equal(x_visit(P26, { ...K, depth: 0 }), 0);
	assert.ok(x_visit(P26, { ...K, depth: 12 }) > 0);
	// …and at rest only the sliver shows
	const k = { ...K, sliver: 8 };
	assert.ok(Math.abs(x_rest(P26, k) + P26.tip - (8 * P) / k.pitch) < 1e-9);
});

test("the right corner mirrors the seat and keeps the turn honest", () => {
	// The island's corner (`corner`, the registry entry) is the one place the
	// chrome has a side. The rule is one sentence — mirror the *pixels*, never
	// the turn — and these are its three consequences: the placement mirrors,
	// the roll follows the seat (so a visit rolls instead of skidding), and the
	// tick keeps the app's own sign on either screen.
	const W = 800;
	// 1. the placement is the mirror, and nothing else
	for (const x of [x_rest(P26, K), x_visit(P26, K), 0])
		assert.ok(Math.abs(seat(x, W, "right") - (W - seat(x, W, "left"))) < 1e-9);
	const rest_l = seat(x_rest(P26, K), W, "left");
	const visit_l = seat(x_visit(P26, K), W, "left");
	const rest_r = seat(x_rest(P26, K), W, "right");
	const visit_r = seat(x_visit(P26, K), W, "right");
	// each corner's visit comes into its own screen
	assert.ok(visit_l > rest_l, "left: the gear rolls right, on screen");
	assert.ok(visit_r < rest_r, "right: the gear rolls left, on screen");
	// 2. the roll rolls: `spin` reads the absolute seat, so the two sides turn
	// the other way each — the way their own travel demands
	const rolled_l = spin(P26, visit_l, 0) - spin(P26, rest_l, 0);
	const rolled_r = spin(P26, visit_r, 0) - spin(P26, rest_r, 0);
	assert.ok(Math.abs(Math.abs(rolled_l) - Math.abs(rolled_r)) < 1e-9, "one roll, mirrored");
	assert.ok(rolled_l * rolled_r < 0, "…and the other way round, as the travel is");
	// 3. a tick is one tooth of the app's own spin, in either corner
	const tick_l = spin(P26, visit_l, 1) - spin(P26, visit_l, 0);
	const tick_r = spin(P26, visit_r, 1) - spin(P26, visit_r, 0);
	assert.ok(Math.abs(tick_l - tick_r) < 1e-9, "the tick's sign is the app's, not the corner's");
	assert.ok(Math.abs(Math.abs(tick_l) - 360 / 26) < 1e-9, "one tick, one tooth");
});
