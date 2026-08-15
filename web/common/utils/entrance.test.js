import { test } from "node:test";
import assert from "node:assert";
import { solve_ring, solve_train, solve_curve, ADD } from "./gears.js";
import { KNOBS, start, advance, pose, done, frame_in, rack_in } from "./entrance.js";
import { poly, place, overlap, drawn, apps } from "./mesh_oracle.js";

/**
 * The entrance, proved the way the layout is (`gears.test.js`).
 *
 * The claim the whole design rests on is not "it looks like it rolls" — it is
 * three things, and all are decidable, so decide them rather than eyeballing
 * them:
 *
 *   1. **It never touches anything.** The walk rides the crests, tip circle on
 *      tip circle, so a gear on its way in may not once overlap anything that
 *      is on screen. Turn every path back into a polygon and check every
 *      frame.
 *   2. **It rolls.** The turn and the travel are locked together — one is the
 *      other over the rolling radius — so a gear can neither skid along the
 *      metal nor float above it while pretending to.
 *   3. **Everyone gets in.** The planner may pick the order and may hold one
 *      rack back (`entrance/plan.js`), so with rails on the board a refusal
 *      is a bug, not a finding.
 *
 * Then the one exactness that matters: it lands owing nothing, so the caller
 * can drop the entrance mid-frame and nothing moves.
 */

// The polygon oracle is shared with the layout's own suite (`mesh_oracle.js`);
// `drawn` is pulled in by NICK where the walk rides the crests exactly tangent.
const NICK = 1e-4;
/** …and where it sits with nothing owing: the solved frame */
const seated = (g) => drawn(g, g.at, 0);

const FRAMES = 40;
const CASES = [
	[18, 20, 24, 26], // the real machine
	[26, 26, 26],
	[18, 34, 26, 41, 22], // islands of wildly different size
	[26, 26],
	[26], // one gear spanning the whole corridor — deferral's own case
];
const BOXES = [
	[380, 760],
	[800, 260],
	[500, 500],
];
/** every frame of a whole entrance, as the component would see them */
const frames = (st) =>
	Array.from({ length: FRAMES + 1 }, (_, f) => ({ ...st, t: (st.dur * f) / FRAMES }));
/**
 * Whether a gear is already dropping into its slot: nearer its landing surface
 * than the crests allow, which can only mean the drop (the walk is held out at
 * `lift` from everything it passes).
 */
const settling = (g, at) => {
	const a = g.arrive;
	if (a.kind === "pivot")
		return Math.hypot(at[0] - a.c[0], at[1] - a.c[1]) < a.rad + KNOBS.lift - 1e-6;
	if (a.kind === "slide") {
		const ax = a.u[0] ? 1 : 0; // the way across the rack it rides
		return Math.abs(at[ax] - a.at[ax]) < KNOBS.lift - 1e-9;
	}
	return false;
};
const layout = (sol, gs = sol.gears) => ({
	gears: gs,
	rails: sol.rails,
	frame: sol.frame,
	entry: sol.entry,
});

// ── 1. it never touches anything ──

/**
 * The claim, for a layout with rails: at every frame, a gear that is moving
 * is clear of everything on screen — every gear that has landed (in the
 * planner's order, not the list's), and every rack that has arrived. A rack
 * the planner deferred isn't there yet, and nothing else may be in flight at
 * the same time, which is asserted once, on the timeline itself.
 */
function untouched(sol, racks, label) {
	const st = start(layout(sol));
	assert.ok(st, `${label}: no entrance at all`);
	// one gear in flight at a time: walked legs (and fades) never overlap
	const flights = st.legs.filter((l) => l?.walked).sort((a, b) => a.t0 - b.t0);
	for (let i = 1; i < flights.length; i++)
		assert.ok(
			flights[i].t0 >= flights[i - 1].t1 - 1e-9,
			`${label}: two gears in flight at once`
		);
	for (const s of frames(st))
		sol.gears.forEach((g, i) => {
			const e = pose(s, i);
			if (!e || !e.opacity) return; // landed, or not out yet
			// a gear nobody could roll in is drawn on the solved frame, and whether
			// *that* clears the racks is the layout's question, not the entrance's
			if (!st.legs[i].segs) return;
			const me = drawn(g, e.at, e.spin, NICK);
			racks.forEach((r, j) => {
				// a deferred rack is off the board until everyone has landed
				if (j === st.defer) return;
				assert.equal(overlap(r, me), null, `${label}: ${g.name} in the rack at ${s.t}`);
			});
			sol.gears.forEach((o, j) => {
				// pose null = landed (or never took part): part of the machine now.
				// Anything else is either invisible or barred by the serial check.
				if (j === i || pose(s, j)) return;
				assert.equal(
					overlap(seated(o), me),
					null,
					`${label}: ${g.name} fouled ${o.name} at t=${s.t.toFixed(3)}`
				);
			});
		});
	return st;
}

for (const teeth of CASES) {
	test(`curve [${teeth}] rolls in touching nothing`, () => {
		for (const [bw, bh] of [
			[390, 780],
			[360, 640],
		]) {
			const c = solve_curve(apps(teeth), bw, bh);
			if (!c) continue; // it declined; the caller takes the train
			untouched(c, [poly(c.rack)], `curve ${bw}x${bh}`);
		}
	});

	test(`train [${teeth}] rolls in touching nothing, everywhere`, () => {
		for (const [bw, bh] of BOXES) {
			const t = solve_train(apps(teeth), bw, bh);
			const st = untouched(t, [poly(t.left), poly(t.right)], `train ${bw}x${bh}`);
			// …and *everyone* got in: the planner picks the order and may hold a
			// rack back, so a refusal is a bug — with one proven exception. A
			// pinion between two counter-moving racks meshes both, and no motion
			// can bring it: such a gear is lowered *with* the deferred rack,
			// already on its teeth, which is how a hand assembles it too.
			const rl = st.defer < 0 ? null : t.rails[st.defer];
			const married = (g) =>
				rl && Math.abs(rl.dir * (g.at[rl.axis] - rl.x) - g.r) < 1e-6;
			st.legs.forEach((l, i) => {
				const g = t.gears[i];
				if (!l?.segs) {
					assert.ok(married(g), `[${teeth}] ${bw}×${bh}: ${g.name} was refused`);
					// …and it comes down with the rack, not before it
					assert.equal(l.t0, st.rack_t0);
					return;
				}
				// …while every trip starts hidden: off the frame, however it came in
				const p = pose({ ...st, t: l.t0 }, i);
				const out =
					p.at[0] + g.tip <= 1e-9 ||
					p.at[1] + g.tip <= 1e-9 ||
					p.at[0] - g.tip >= t.w - 1e-9 ||
					p.at[1] - g.tip >= t.h - 1e-9;
				assert.ok(out, `${g.name} appears at [${p.at}] inside ${t.w}x${t.h}`);
			});
		}
	});

	test(`ring [${teeth}] rolls in without leaving its rim`, () => {
		const r = solve_ring(apps(teeth));
		const st = start(layout(r, r.planets));
		// the ring's own outline encloses the air inside the annulus, so its
		// material is what the outline excludes — hence `invA`
		const ring = place(poly(r.path.slice(r.path.lastIndexOf("M"))), r.c);
		for (const s of frames(st))
			r.planets.forEach((p, i) => {
				const e = pose(s, i);
				if (!e) return;
				assert.equal(
					overlap(ring, drawn(p, e.at, e.spin), true, false),
					null,
					`planet${i} left the ring at t=${s.t.toFixed(3)}`
				);
			});
	});
}

// ── 2. it rolls ──

test("turn and travel are locked together: it never skids and never floats", () => {
	// A rolling body turns its own radius' worth per unit travelled, and that
	// is the whole difference between a gear rolling in and a gear being slid
	// into place with a rotation animation bolted on. The spin is the
	// machine's own phase field (route.js), so the honest bracket is
	// [pitch-tracking, crest radius] — and it holds wherever **one** surface
	// governs. Where two come within `near` of the gear at once is the
	// leeway: the fields disagree there by the machine's own drift, and the
	// blend absorbs it in the open — that stretch is the feature, not a skid.
	const alone = (sol, g, p) => {
		let n = 0;
		for (const o of sol.gears ?? []) {
			if (o === g) continue;
			const gap = Math.hypot(p[0] - o.at[0], p[1] - o.at[1]) - (g.r + o.r + KNOBS.lift);
			if (gap < KNOBS.near) n++;
		}
		for (const rl of sol.rails ?? [])
			if (rl.dir * (p[rl.axis] - rl.x) - (g.r + KNOBS.lift) < KNOBS.near) n++;
		return n <= 1;
	};
	for (const teeth of CASES) {
		const c = solve_curve(apps(teeth), 390, 780);
		const r = solve_ring(apps(teeth));
		for (const [what, sol, gs] of [
			["curve", c, c?.gears],
			["ring", r, r.planets],
		]) {
			if (!gs) continue;
			const st = start(layout(sol, gs));
			gs.forEach((g, i) => {
				const l = st.legs[i];
				if (!l?.segs) return;
				const step = l.dur / FRAMES;
				for (let f = 0; f < FRAMES - 1; f++) {
					const t = l.t0 + step * f;
					const a = pose({ ...st, t }, i);
					const b = pose({ ...st, t: t + step }, i);
					const c = pose({ ...st, t: t + 2 * step }, i);
					if (!a || !b || !c) continue;
					const went = Math.hypot(b.at[0] - a.at[0], b.at[1] - a.at[1]);
					const turned = (Math.abs(b.spin - a.spin) * Math.PI) / 180;
					if (went < 1e-6) continue;
					// …not across a handoff, where the path turns a corner and the
					// straight line between two samples is shorter than the way it
					// actually went…
					const next = Math.hypot(c.at[0] - b.at[0], c.at[1] - b.at[1]);
					const dot =
						((b.at[0] - a.at[0]) * (c.at[0] - b.at[0]) +
							(b.at[1] - a.at[1]) * (c.at[1] - b.at[1])) /
						(went * next || 1);
					if (dot < 0.98) continue;
					// …not in the drop, which comes *in* along the line of centres
					// as well as round — the radial part is travel with no turn in
					// it by design — and not in the blend, which is the leeway
					if (settling(g, a.at) || settling(g, b.at)) continue;
					if (!alone(sol, g, a.at) || !alone(sol, g, b.at)) continue;
					assert.ok(
						turned * (g.r + KNOBS.lift) >= went - 1e-2 &&
							turned * g.r <= went + 1e-2,
						`${what} ${g.name} went ${went.toFixed(3)} turning ${turned.toFixed(3)}rad`
					);
				}
			});
		}
	}
});

test("the walk rides the crests: tip circles kiss, and never more", () => {
	const c = solve_curve(apps([18, 20, 24, 26]), 390, 780);
	const st = start(layout(c));
	for (const s of frames(st))
		c.gears.forEach((g, i) => {
			const e = pose(s, i);
			if (!e || !e.opacity) return;
			c.gears.forEach((o, j) => {
				if (j === i || pose(s, j)) return;
				const d = Math.hypot(e.at[0] - o.at[0], e.at[1] - o.at[1]);
				// never closer than mesh — and only that close at the very end,
				// where it is dropping into the one slot it belongs in
				assert.ok(d >= g.r + o.r - 1e-6, `${g.name} inside ${o.name}: ${d}`);
			});
		});
	// …and `lift` is what holds it out there: at 2·ADD the tip circles are
	// exactly tangent, which is the largest gap that still reads as contact
	assert.equal(KNOBS.lift, 2 * ADD);
});

// ── 3. what the component relies on ──

test("it lands exactly on the solved frame, owing nothing", () => {
	for (const [sol, gs] of [
		[solve_curve(apps([18, 20, 24, 26]), 390, 780), null],
		[solve_train(apps([18, 20, 24, 26]), 380, 760), null],
	]) {
		const gears = gs ?? sol.gears;
		const st = start(layout(sol, gears));
		gears.forEach((g, i) => {
			// a hair before it lands, it is already there to a rounding error…
			const e = pose({ ...st, t: st.legs[i].t1 - 1e-9 }, i);
			assert.ok(Math.hypot(e.at[0] - g.at[0], e.at[1] - g.at[1]) < 1e-6, `${g.name} place`);
			// …owing no rotation, which is what lets the component simply drop the
			// entrance and have nothing move
			assert.ok(Math.abs(e.spin) < 1e-6, `${g.name} spin ${e.spin}`);
			assert.equal(e.opacity, 1);
			// …and after it, the component is told to draw the solved frame itself
			assert.equal(pose({ ...st, t: st.legs[i].t1 }, i), null);
		});
	}
});

test("the drop is on the lander's own equation, to the tooth", () => {
	// The one stretch with a phase to be right about. On the crests there is
	// none — that is the whole trick — but the last of the trip descends in
	// mesh, and there the turn owed is exactly the solver's own `k` times how
	// far round it still is. Anything else and the teeth land in each other.
	const c = solve_curve(apps([18, 20, 24, 26]), 390, 780);
	const st = start(layout(c));
	c.gears.forEach((g, i) => {
		const a = g.arrive;
		if (a.kind !== "pivot") return;
		const l = st.legs[i];
		for (const u of [0.99, 0.995, 0.999]) {
			const e = pose({ ...st, t: l.t0 + l.dur * u }, i);
			const b = Math.atan2(-(e.at[1] - a.c[1]), e.at[0] - a.c[0]);
			const owed = -(a.k * (b - a.b) * 360) / g.teeth;
			assert.ok(
				Math.abs(e.spin - owed) < 0.5,
				`${g.name} at u=${u} owes ${e.spin.toFixed(2)}° where the mesh says ${owed.toFixed(2)}°`
			);
		}
	});
});

test("the curve keeps its chain serial and its one way in", () => {
	// The list order is the planner's *preference*, and on the curve nothing
	// forces a departure: the chain climbs away from the rack, so it assembles
	// head first, each gear over the flank of what is already there — and all
	// of them up out of the bottom corner, which the layout asks for by name
	// (`entry`) and is only possible because the crests have no phase to obey.
	for (const teeth of CASES) {
		const c = solve_curve(apps(teeth), 390, 780);
		if (!c) continue;
		const st = start(layout(c));
		st.legs.forEach((l, i) => {
			assert.ok(l?.segs, `${c.gears[i].name} could not be rolled in at all`);
			if (i > 0) {
				assert.equal(l.after, i - 1);
				assert.ok(l.t0 >= st.legs[i - 1].t1 - 1e-9, `g${i} sets off before g${i - 1} seats`);
			}
			const p = pose({ ...st, t: l.t0 }, i);
			assert.ok(p.at[1] > c.h, `${c.gears[i].name} came in from [${p.at}], not the bottom`);
		});
		// one rack: nothing to hold back
		assert.equal(st.defer, -1);
	}
});

test("a rack the planner held back arrives last, and fades", () => {
	// A pinion between two racks moving against each other cannot roll
	// anywhere — the two constraints sum to standing still — so the one-gear
	// train's corridor is rigid while both walls are up. The planner lowers
	// one wall on last instead, which is how the real thing is assembled.
	const t = solve_train(apps([26]), 380, 760);
	const st = start(layout(t));
	assert.ok(st.defer >= 0, "the corridor case must defer a rack");
	assert.ok(st.legs[0].segs, "deferring is what buys the entrance");
	// off the board until everything has landed…
	const landed = Math.max(...st.legs.map((l) => l.t1));
	assert.ok(st.rack_t0 >= landed, "the rack came down on a gear still moving");
	assert.equal(rack_in({ ...st, t: landed }, st.defer), 0);
	// …then in, by fading — racks never fly — while the other one was always
	// the frame's own arrival
	assert.equal(rack_in({ ...st, t: st.dur }, st.defer), 1);
	assert.equal(rack_in({ ...st, t: st.dur }, 1 - st.defer), 1);
	assert.equal(rack_in({ ...st, t: st.k.frame }, 1 - st.defer), frame_in({ ...st, t: st.k.frame }));
	assert.ok(done({ ...st, t: st.dur }));
});

test("a gear nobody can deliver still takes its turn", () => {
	// With no rails there is no way in at all — the one honest refusal left.
	// Such a gear fades in, *in order*, because one that were simply present
	// from the first frame is one the others would roll straight through.
	const t = solve_train(apps([18, 20, 24, 26]), 380, 760);
	const st = start(t.gears); // gears alone: no rails, no frame, no entry
	const cut = st.legs.filter((l) => l && !l.segs);
	assert.equal(cut.length, st.legs.length, "no rails should mean nobody rolls");
	for (const l of cut) {
		assert.ok(l.dur > 0);
		assert.equal(pose({ ...st, t: l.t0 - 1e-6 }, st.legs.indexOf(l))?.opacity, 0);
	}
});

test("planets share a driver, so they are merely staggered", () => {
	const r = solve_ring(apps([18, 20, 24, 26]));
	const st = start(layout(r, r.planets), { ...KNOBS, stagger: 0.2 });
	// the ring is on screen from the first frame, so nothing waits for anything
	st.legs.forEach((l, i) => {
		assert.equal(l.t0, i * 0.2);
		assert.equal(l.after, null);
	});
	const mid = { ...st, t: 0.1 };
	assert.equal(pose(mid, 2).opacity, 0);
	assert.ok(pose(mid, 0).opacity > 0);
});

test("sweep is radians of the planet's own turn", () => {
	// The ring's one knob, and the reason it is in *this* unit: an 18-tooth
	// planet and a 26-tooth one must arrive having turned the same amount of
	// themselves, or the small ones look flung and the big ones look nudged.
	const r = solve_ring(apps([18, 20, 24, 26]));
	const st = start(layout(r, r.planets), { ...KNOBS, sweep: 1 });
	r.planets.forEach((g, i) => {
		const l = st.legs[i];
		if (Math.abs(l.segs[0].db + (l.segs[1]?.db ?? 0)) >= g.arrive.max - 1e-9) return;
		const turned = Math.abs(pose({ ...st, t: l.t0 }, i).spin);
		assert.ok(Math.abs(turned - 180 / Math.PI) < 1e-6, `${g.name} turned ${turned}deg`);
	});
});

test("no arrive, no entrance — and that is the cut", () => {
	assert.equal(start([{ name: "a", teeth: 26 }]), null);
	assert.equal(start([]), null);
	assert.equal(start(null), null);
	assert.equal(pose(null, 0), null);
	assert.ok(done(null));
	assert.equal(frame_in(null), 1);
	assert.equal(rack_in(null, 0), 1);
});

test("reduced motion cuts to the end in one frame", () => {
	const r = solve_ring(apps([18, 20, 24, 26]));
	const st = advance(start(layout(r, r.planets)), 0.016, true);
	assert.ok(done(st));
	assert.equal(frame_in(st), 1);
	r.planets.forEach((_, i) => assert.equal(pose(st, i), null));
	// …and the corridor case lands with its deferred rack fully down
	const t = solve_train(apps([26]), 380, 760);
	const cut = advance(start(layout(t)), 0.016, true);
	assert.equal(rack_in(cut, cut.defer), 1);
});

test("it is pure, and advancing never overshoots", () => {
	const r = solve_train(apps([18, 20, 24, 26]), 380, 760);
	const a = start(layout(r));
	const b = start(layout(r));
	assert.deepEqual(pose({ ...a, t: 0.1 }, 2), pose({ ...b, t: 0.1 }, 2));
	let s = a;
	for (let i = 0; i < 500; i++) s = advance(s, 0.016);
	assert.equal(s.t, s.dur);
	// the original is untouched: nothing here mutates what it is handed
	assert.equal(a.t, 0);
	assert.deepEqual(pose({ ...a, t: 0.1 }, 2), pose({ ...b, t: 0.1 }, 2));
});
