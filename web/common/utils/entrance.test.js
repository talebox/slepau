import { test } from "node:test";
import assert from "node:assert";
import { solve_ring, solve_train, solve_curve, ADD } from "./gears.js";
import { KNOBS, start, advance, pose, done, frame_in } from "./entrance.js";

/**
 * The entrance, proved the way the layout is (`gears.test.js`).
 *
 * The claim the whole design rests on is not "it looks like it rolls" — it is
 * two things, and both are decidable, so decide them rather than eyeballing
 * them:
 *
 *   1. **It never touches anything.** The walk rides the crests, tip circle on
 *      tip circle, so a gear on its way in may not once overlap a gear that
 *      has landed, or a rack. Turn every path back into a polygon and check
 *      every frame.
 *   2. **It rolls.** The turn and the travel are locked together — one is the
 *      other over the rolling radius — so a gear can neither skid along the
 *      metal nor float above it while pretending to.
 *
 * Then the one exactness that matters: it lands owing nothing, so the caller
 * can drop the entrance mid-frame and nothing moves.
 */

const poly = (d) =>
	d
		.trim()
		.split(/(?=[MLZz])/)
		.map((s) => s.trim())
		.filter((s) => /^[ML]/.test(s))
		.map((s) => s.slice(1).trim().split(/[\s,]+/).map(Number));
const rot = (pts, c, th) =>
	pts.map(([x, y]) => {
		const [dx, dy] = [x - c[0], y - c[1]];
		return [
			c[0] + dx * Math.cos(th) - dy * Math.sin(th),
			c[1] + dx * Math.sin(th) + dy * Math.cos(th),
		];
	});
const place = (pts, at) => pts.map(([x, y]) => [x + at[0], y + at[1]]);
function inside(p, pts) {
	let n = false;
	for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
		const [xi, yi] = pts[i];
		const [xj, yj] = pts[j];
		if (yi > p[1] !== yj > p[1] && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi)
			n = !n;
	}
	return n;
}
const crosses = (a, b, c, d) => {
	const o = (p, q, r) =>
		Math.sign((q[1] - p[1]) * (r[0] - q[0]) - (q[0] - p[0]) * (r[1] - q[1]));
	return o(a, b, c) !== o(a, b, d) && o(c, d, a) !== o(c, d, b);
};
function overlap(A, B, invA = false, invB = false) {
	for (const p of A) if (inside(p, B) !== invB) return p;
	for (const p of B) if (inside(p, A) !== invA) return p;
	for (let i = 0; i < A.length; i++)
		for (let j = 0; j < B.length; j++)
			if (crosses(A[i], A[(i + 1) % A.length], B[j], B[(j + 1) % B.length]))
				return A[i];
	return null;
}

/**
 * The css transform the component builds, as a polygon — pulled in by a hair,
 * because the walk rides the crests *exactly* tangent and touching is not
 * overlapping. Without it the oracle answers a floating-point question about
 * whether two curves that are meant to kiss happen to kiss on a vertex.
 */
const drawn = (g, at, spin, shrink = 0) =>
	place(
		rot(poly(g.path), [0, 0], (spin * Math.PI) / 180).map(([x, y]) => [
			x * (1 - shrink),
			y * (1 - shrink),
		]),
		at
	);
const NICK = 1e-4;
/** …and where it sits with nothing owing: the solved frame */
const seated = (g) => drawn(g, g.at, 0);

const FRAMES = 40;
const CASES = [
	[18, 20, 24, 26], // the real machine
	[26, 26, 26],
	[18, 34, 26, 41, 22], // islands of wildly different size
	[26, 26],
];
const apps = (teeth) => teeth.map((t, i) => ({ name: `g${i}`, teeth: t }));
/** every frame of a whole entrance, as the component would see them */
const frames = (st) =>
	Array.from({ length: FRAMES + 1 }, (_, f) => ({ ...st, t: (st.dur * f) / FRAMES }));
/**
 * Whether a gear is already dropping into its slot: nearer its driver than the
 * crests allow, which can only mean the last leg (the walk is held out at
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
 * The claim, for a layout with rails: at every frame, a gear that is moving is
 * clear of every gear the schedule says has already arrived, and of both
 * racks. A gear that hasn't set off yet is off the frame and can be ignored;
 * one that has landed is just part of the machine.
 */
function untouched(sol, racks, label) {
	const st = start(layout(sol));
	assert.ok(st, `${label}: no entrance at all`);
	for (const s of frames(st))
		sol.gears.forEach((g, i) => {
			const e = pose(s, i);
			if (!e || !e.opacity) return; // landed, or not out yet
			// a gear nobody could roll in is drawn on the solved frame, and whether
			// *that* clears the racks is the layout's question, not the entrance's
			if (!st.legs[i].segs) return;
			const me = drawn(g, e.at, e.spin, NICK);
			for (const r of racks)
				assert.equal(overlap(r, me), null, `${label}: ${g.name} in the rack at ${s.t}`);
			sol.gears.forEach((o, j) => {
				if (j >= i) return; // …and everything before it is seated by now
				assert.equal(
					pose(s, j),
					null,
					`${label}: ${o.name} was still moving when ${g.name} rolled over it`
				);
				assert.equal(
					overlap(seated(o), me),
					null,
					`${label}: ${g.name} fouled ${o.name} at t=${s.t.toFixed(3)}`
				);
			});
		});
}

for (const teeth of CASES) {
	for (const [bw, bh] of [
		[390, 780],
		[360, 640],
		[900, 700],
	]) {
		test(`curve [${teeth}] rolls in touching nothing, in ${bw}x${bh}`, () => {
			const c = solve_curve(apps(teeth), bw, bh);
			if (!c) return; // it declined; the caller takes the train
			untouched(c, [poly(c.rack)], `curve ${bw}x${bh}`);
		});
	}

	test(`train [${teeth}] rolls in touching nothing`, () => {
		const t = solve_train(apps(teeth), 380, 760);
		untouched(t, [poly(t.left), poly(t.right)], "train");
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
	// into place with a rotation animation bolted on. Out on the crests the
	// radius is a little larger than the pitch radius (`lift`), and on the last
	// leg it is the pitch radius exactly, so the honest assertion is the
	// bracket rather than a number.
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
					// …and not across a handoff, where the path turns a corner and
					// the straight line between two samples is shorter than the way
					// it actually went. Rolling round one thing at a time is the
					// claim; the corner is where it changes which thing.
					const next = Math.hypot(c.at[0] - b.at[0], c.at[1] - b.at[1]);
					const dot =
						((b.at[0] - a.at[0]) * (c.at[0] - b.at[0]) +
							(b.at[1] - a.at[1]) * (c.at[1] - b.at[1])) /
						(went * next || 1);
					if (dot < 0.98) continue;
					// …except where it is dropping into the slot, which is the one
					// stretch that isn't rolling: it comes *in* along the line of
					// centres as well as round, and the radial part is travel with
					// no turn in it by design
					if (settling(g, a.at) || settling(g, b.at)) continue;
					assert.ok(
						turned * (g.r + KNOBS.lift) >= went - 1e-3 &&
							turned * g.r <= went + 1e-3,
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
			c.gears.slice(0, i).forEach((o) => {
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
	const c = solve_curve(apps([18, 20, 24, 26]), 390, 780);
	const st = start(layout(c));
	c.gears.forEach((g, i) => {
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
});

test("the drop is on the driver's own equation, to the tooth", () => {
	// The one stretch with a phase to be right about. On the crests there is
	// none — that is the whole trick — but the last of the trip is in mesh, and
	// there the turn owed is exactly the solver's own `k` times how far round
	// it still is. Anything else and the teeth land in each other.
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

test("a chain is serial: nobody rolls over a gear that hasn't landed", () => {
	const c = solve_curve(apps([18, 20, 24, 26]), 390, 780);
	const st = start(layout(c));
	st.legs.forEach((l, i) => {
		if (i === 0) return;
		assert.equal(l.after, i - 1);
		assert.ok(l.t0 >= st.legs[i - 1].t1 - 1e-9, `g${i} sets off before g${i - 1} seats`);
	});
});

test("nothing is ever drawn inside the frame before it has entered it", () => {
	// "they seem to just be floating in mid air": a gear that rolls in must be
	// off the frame at the moment it becomes visible.
	for (const teeth of CASES) {
		const c = solve_curve(apps(teeth), 390, 780);
		if (!c) continue;
		const st = start(layout(c));
		c.gears.forEach((g, i) => {
			const l = st.legs[i];
			if (!l?.segs) return; // it couldn't be rolled in; it fades in place
			const p = pose({ ...st, t: l.t0 }, i);
			const e = 1e-9;
			const out =
				p.at[0] + g.tip <= e ||
				p.at[1] + g.tip <= e ||
				p.at[0] - g.tip >= c.w - e ||
				p.at[1] - g.tip >= c.h - e;
			assert.ok(out, `${g.name} appears at [${p.at}] inside ${c.w}x${c.h}`);
		});
	}
});

test("the curve hands every gear in over the same end", () => {
	// One direction for the whole machine, which is only possible because the
	// crests have no phase to obey. Up out of the bottom corner: the chain
	// climbs away from the rack, so that is the only end you can climb it from.
	for (const teeth of CASES) {
		const c = solve_curve(apps(teeth), 390, 780);
		if (!c) continue;
		const st = start(layout(c));
		c.gears.forEach((g, i) => {
			const l = st.legs[i];
			assert.ok(l?.segs, `${g.name} could not be rolled in at all`);
			const p = pose({ ...st, t: l.t0 }, i);
			assert.ok(p.at[1] > c.h, `${g.name} came in at the top, from [${p.at}]`);
		});
	}
});

test("a gear nobody can deliver still takes its turn", () => {
	// The train is a cage — racks on both sides and neighbours on the others,
	// which is the same finding `retract` makes when it returns 0 there — so
	// some of its gears cannot be rolled in at all. They fade in, *in order*,
	// because a gear that were simply present from the first frame is one the
	// others would roll straight through.
	const t = solve_train(apps([18, 20, 24, 26]), 380, 760);
	const st = start(layout(t));
	const cut = st.legs.filter((l) => l && !l.segs);
	assert.ok(cut.length, "expected the train to refuse at least one gear");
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
});

test("reduced motion cuts to the end in one frame", () => {
	const r = solve_ring(apps([18, 20, 24, 26]));
	const st = advance(start(layout(r, r.planets)), 0.016, true);
	assert.ok(done(st));
	assert.equal(frame_in(st), 1);
	r.planets.forEach((_, i) => assert.equal(pose(st, i), null));
});

test("it is pure, and advancing never overshoots", () => {
	const r = solve_ring(apps([18, 20, 24, 26]));
	const a = start(layout(r, r.planets));
	const b = start(layout(r, r.planets));
	assert.deepEqual(pose({ ...a, t: 0.1 }, 2), pose({ ...b, t: 0.1 }, 2));
	let s = a;
	for (let i = 0; i < 500; i++) s = advance(s, 0.016);
	assert.equal(s.t, s.dur);
	// the original is untouched: nothing here mutates what it is handed
	assert.equal(a.t, 0);
	assert.deepEqual(pose({ ...a, t: 0.1 }, 2), pose({ ...b, t: 0.1 }, 2));
});
