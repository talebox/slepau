import { test } from "node:test";
import assert from "node:assert";
import {
	solve_ring,
	solve_train,
	solve_curve,
	turn,
	mesh_phase,
	rack_seat,
	ADD,
	P,
} from "./gears.js";
import { KNOBS, start, advance, pose, done, frame_in, rack_in } from "./entrance.js";
import { poly, place, slide, overlap, drawn, apps } from "./mesh_oracle.js";
import { sample, bear } from "./entrance/segments.js";

/**
 * The entrance, proved the way the layout is (`gears.test.js`).
 *
 * Everything here is decided rather than eyeballed, and all of it is decided
 * **on the frame the browser actually draws**. That is not a detail, it is
 * the lesson this suite was rewritten around. The component composites
 *
 *     rotate(phiu · turn + spin)
 *
 * and the machine's own clock is locked to the entrance's — both start when
 * the component mounts — so `phiu = t / cycle` and a test that looks at
 * `spin` alone is looking at half of a transform. The old suite did exactly
 * that, and it is why none of it caught a gear skidding: with the machine
 * frozen at phase zero, a rotation error proportional to *time* is
 * invisible, and a rotation error proportional to time was the bug.
 *
 * So: compose the frame, then ask it three things.
 *
 *   1. **It never touches anything.** Turn every path back into a polygon —
 *      every gear at its own rotation, every rack at its own travel — and
 *      check that no two of them overlap, at any frame, including two gears
 *      that are both still in the air.
 *   2. **It rolls.** Take the material point where a gear touches what it is
 *      riding, carry it forward on both bodies by the composed transform,
 *      and measure how far the two copies drift apart. That is sliding, by
 *      its definition, and it borrows no formula from the solver.
 *   3. **Everyone gets in.** The planner may pick the order and may hold one
 *      rack back (`entrance/plan.js`), so with rails on the board a refusal
 *      is a bug, not a finding.
 *
 * Then the one exactness that matters: it lands owing nothing, so the caller
 * can drop the entrance mid-frame and nothing moves.
 */

const NICK = 1e-4; // the walk rides *exactly* tangent; touching isn't overlapping
const FRAMES = 40;
const CASES = [
	// The machine the chrome actually draws, in the order it actually chains
	// them: auth, chunk, media, vreji (`Home.svelte`, and `/play`). Sorting it
	// is not the same machine — the chain alternates direction, so the order
	// decides which pairs *co-rotate*, and a co-rotating carrier is the case
	// the drive term is worst at. The suite used to carry only the sorted
	// version, and so never once tested the thing on the front page.
	[20, 24, 26, 18],
	[18, 20, 24, 26],
	[26, 26, 26],
	[18, 34, 26, 41, 22], // islands of wildly different size
	[26, 26],
	[26], // one gear spanning the whole corridor — deferral's own case
];
const BOXES = [
	[380, 760],
	[800, 260],
	[500, 500],
	[720, 650], // the playground's own stage
];
const CURVE_BOXES = [
	[390, 780],
	[360, 640],
	[720, 650],
];
const layout = (sol, gs = sol.gears) => ({
	gears: gs,
	rails: sol.rails,
	frame: sol.frame,
	entry: sol.entry,
});

// ── the composed frame ────────────────────────────────────────────────────────

/** the machine's own clock, at entrance time `t` — `Gears.svelte`'s `phiu` */
const phi = (t) => t / KNOBS.cycle;
/** …and what it has turned a settled gear by, in degrees */
const spun_by = (g, t) => phi(t) * turn(g.teeth, g.dir);
/** a count of teeth folded into (−0.5, 0.5] — "how far out of its gap" */
const fold_t = (x) => x - Math.round(x);
/**
 * Where a gear's teeth *are* on the drawn frame, in pitch units.
 *
 * `gear_path` puts tooth `p` at bearing 2πp/n in the same y-flipped
 * convention `bear` uses, and an svg `rotate(θ)` turns clockwise on screen —
 * which is decreasing bearing. So the phase runs down as θ runs up, and this
 * is the drawing's own tooth position rather than anybody's model of it.
 */
const tooth_phase = (g, th) =>
	((x) => x - Math.floor(x))(g.phase - (th * g.teeth) / 360);

/**
 * Every gear on screen at `t`, as the component would draw it: seated ones
 * turning with the machine, flying ones turning with the machine *and* owing
 * their entrance's `spin` on top. A gear that is not out yet isn't here; one
 * that nobody could roll in is drawn where it belongs, and whether *that*
 * clears the racks is the layout's question, not the entrance's.
 */
const cast = (sol, st, t) => {
	const out = [];
	sol.gears.forEach((g, i) => {
		const e = pose({ ...st, t }, i);
		if (!e) return out.push({ g, flying: false, pts: drawn(g, g.at, spun_by(g, t)) });
		if (!e.opacity || !st.legs[i].segs) return;
		out.push({ g, flying: true, pts: drawn(g, e.at, spun_by(g, t) + e.spin, NICK) });
	});
	return out;
};

/** the racks, travelling. `Rack.svelte` slides them on the *wrapped* phase */
const rails_at = (parts, st, t) =>
	parts.flatMap(([d, dy], j) =>
		st.defer === j ? [] : [slide(poly(d), (phi(t) % 1) * dy)]
	);

const curve_rails = (c) => [[c.rack, c.rack_slide]];
const train_rails = (t) => [
	[t.left, t.left_slide],
	[t.right, t.right_slide],
];

// ── 1. it never touches anything ──

/**
 * At every frame: nothing overlaps anything. Gear against gear — settled or
 * still flying, which is what polices `release.js` letting several of them
 * be in the air at once — and every gear against every rack that has
 * arrived.
 */
function untouched(sol, parts, label) {
	const st = start(layout(sol));
	assert.ok(st, `${label}: no entrance at all`);
	for (let f = 0; f <= FRAMES; f++) {
		const t = (st.dur * f) / FRAMES;
		const on = cast(sol, st, t);
		const racks = rails_at(parts, st, t);
		on.forEach((a, i) => {
			if (!a.flying) return;
			for (const r of racks)
				assert.equal(overlap(r, a.pts), null, `${label}: ${a.g.name} in a rack at t=${t.toFixed(3)}`);
		});
		// Every unordered pair with at least one gear in the air. Driving this
		// off the flying gear *and* skipping `j <= i` — as this did — compares a
		// walker only against gears later in the array, and gears arrive in
		// array order. So the last gear in is checked against **nothing at all**,
		// which is precisely the gear a viewer sees fouling. Two settled gears
		// are still the layout's own claim, not the entrance's.
		on.forEach((a, i) => {
			on.forEach((b, j) => {
				if (j <= i || (!a.flying && !b.flying)) return;
				assert.equal(
					overlap(a.pts, b.pts),
					null,
					`${label}: ${a.g.name} fouled ${b.g.name} at t=${t.toFixed(3)}`
				);
			});
		});
	}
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
			untouched(c, curve_rails(c), `curve ${bw}x${bh}`);
		}
	});

	test(`train [${teeth}] rolls in touching nothing, everywhere`, () => {
		for (const [bw, bh] of BOXES) {
			const t = solve_train(apps(teeth), bw, bh);
			const st = untouched(t, train_rails(t), `train ${bw}x${bh}`);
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
					assert.equal(l.t0, st.rack_t0); // …and comes down with the rack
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
		// material is what the outline excludes — hence `invA`. It turns too.
		const body = poly(r.path.slice(r.path.lastIndexOf("M")));
		for (let f = 0; f <= FRAMES; f++) {
			const t = (st.dur * f) / FRAMES;
			const ring = place(drawn({ path: r.path.slice(r.path.lastIndexOf("M")) }, [0, 0], phi(t) * r.turn), r.c);
			r.planets.forEach((p, i) => {
				const e = pose({ ...st, t }, i);
				if (!e) return;
				assert.equal(
					overlap(ring, drawn(p, e.at, spun_by(p, t) + e.spin), true, false),
					null,
					`planet${i} left the ring at t=${t.toFixed(3)}`
				);
			});
		}
		assert.ok(body.length);
	});
}

// ── 2. it rolls ──

/**
 * The material point at the contact, carried forward on both bodies by the
 * transform the component composites, and measured for drift along the
 * tangent. Nothing in here is rearranged from anything in `entrance/` — it
 * is the definition of sliding, applied to the drawing.
 *
 * Two honest restrictions, and neither is a tolerance:
 *
 *   - only against the surface the gear is **riding**. Brushing past a crest
 *     you are not rolling on is a pass, not a skid, and no rigid body can
 *     roll on two things at once anyway.
 *   - only at *tip* contact, where the crests kiss. Once the teeth
 *     interleave the contact is the pitch point and the claim there is a
 *     different one — not about a point at all, but about a tooth staying in
 *     its gap — which `drifted` below asks in teeth. Between them they cover
 *     the whole of every trip, and it is worth saying why that had to be
 *     said: this one alone measured 0% of the first gear's journey in every
 *     layout on the board, and reported it clean.
 *
 * The bound is generous by three orders of magnitude on purpose: the fault
 * this replaced slid a whole tooth and more per crest, and what is left is a
 * finite difference straddling the corners where the path changes surface,
 * which shrinks with the sampling rather than being there.
 */
function slid(sol, gs, st) {
	const N = 400;
	const rot = (p, a) => [
		p[0] * Math.cos(a) - p[1] * Math.sin(a),
		p[0] * Math.sin(a) + p[1] * Math.cos(a),
	];
	const worst = new Map();
	gs.forEach((g, i) => {
		const l = st.legs[i];
		if (!l?.segs) return;
		const dt = l.dur / N;
		const shot = (t) => {
			const e = pose({ ...st, t }, i);
			return {
				at: e ? e.at : g.at,
				th: ((spun_by(g, t) + (e ? e.spin : 0)) * Math.PI) / 180,
				seg: l.seg_at(l.tp.len_at(t - l.t0)),
			};
		};
		for (let f = 0; f < N; f++) {
			const t = l.t0 + dt * f;
			const A = shot(t);
			const B = shot(t + dt);
			const on = A.seg.on?.gear;
			// one surface, and the crests kissing: the claim's own domain
			if (!on || A.seg !== B.seg) continue;
			if (A.seg.off[0] < KNOBS.lift - 1e-9 || A.seg.off[1] < KNOBS.lift - 1e-9) continue;
			const d = Math.hypot(A.at[0] - on.at[0], A.at[1] - on.at[1]);
			const u = [(on.at[0] - A.at[0]) / d, (on.at[1] - A.at[1]) / d];
			const tg = [-u[1], u[0]];
			const C = [A.at[0] + g.tip * u[0], A.at[1] + g.tip * u[1]];
			const oa = (x) => (spun_by(on, x) * Math.PI) / 180;
			const pg = rot([C[0] - A.at[0], C[1] - A.at[1]], B.th - A.th);
			const po = rot([C[0] - on.at[0], C[1] - on.at[1]], oa(t + dt) - oa(t));
			const s =
				(B.at[0] + pg[0] - on.at[0] - po[0]) * tg[0] +
				(B.at[1] + pg[1] - on.at[1] - po[1]) * tg[1];
			const key = `${g.name} over ${on.name}`;
			worst.set(key, (worst.get(key) ?? 0) + Math.abs(s) / P);
		}
	});
	return worst;
}

test("it rolls: the contact point does not slide", () => {
	for (const teeth of CASES) {
		const c = solve_curve(apps(teeth), 390, 780);
		const t = solve_train(apps(teeth), 380, 760);
		for (const [what, sol] of [
			["curve", c],
			["train", t],
		]) {
			if (!sol) continue;
			const st = start(layout(sol));
			const seen = slid(sol, sol.gears, st);
			for (const [key, v] of seen)
				assert.ok(v < 0.02, `${what} [${teeth}]: ${key} slid ${v.toFixed(4)} teeth`);
		}
	}
});

test("a gear held still on a turning crest is still driven", () => {
	// The dwell's whole reason for being, and the one thing the model this
	// replaced could not do at all: stop the travel and the *drive* term does
	// not stop, because the metal underneath has not stopped. A gear that
	// froze there would be skidding at the full rim speed — which is what a
	// position-only spin would have given.
	const c = solve_curve(apps([18, 20, 24, 26]), 390, 780);
	const st = start(layout(c), { ...KNOBS, dwell: 3, dwell_ease: 0 });
	let held = 0;
	c.gears.forEach((g, i) => {
		const l = st.legs[i];
		if (!l?.segs) return;
		const N = 400;
		for (let f = 0; f < N; f++) {
			const t = l.t0 + (l.dur * f) / N;
			const a = pose({ ...st, t }, i);
			const b = pose({ ...st, t: t + l.dur / N }, i);
			if (!a || !b) continue;
			const went = Math.hypot(b.at[0] - a.at[0], b.at[1] - a.at[1]);
			if (went > 1e-6) continue; // moving: not the moment in question
			held++;
			// standing still, and still turning — at exactly the rate the crest
			// beneath it hands over, which is what `spin` has to make up for
			const seg = l.seg_at(l.tp.len_at(t - l.t0));
			const rate = (b.spin - a.spin) / (l.dur / N) + l.free;
			assert.ok(
				Math.abs(rate - seg.drive) < 1e-3,
				`${g.name} held still turned at ${rate.toFixed(3)}, not ${seg.drive.toFixed(3)}`
			);
		}
	});
	assert.ok(held > 10, `the dwell never actually held anything (${held})`);
});

test("retiming cannot change the geometry, only the pace", () => {
	// The point of splitting the law into a part paid by the inch and a part
	// paid by the second: any monotone tempo is as physically correct as any
	// other. So a trip with dwells passes through exactly the same *places*
	// as one without, and only the clock differs.
	const c = solve_curve(apps([18, 20, 24, 26]), 390, 780);
	const a = start(layout(c), { ...KNOBS, dwell: 0 });
	const b = start(layout(c), { ...KNOBS, dwell: 2 });
	assert.ok(b.dur > a.dur * 1.05, "a dwell has to cost time");
	c.gears.forEach((g, i) => {
		const la = a.legs[i];
		const lb = b.legs[i];
		if (!la?.segs) return;
		assert.ok(Math.abs(la.len - lb.len) < 1e-9, `${g.name} took a different path`);
		// asked in *distance*, which is the parameter the claim is about: at the
		// same point along the path, both are in the same place, owing the same
		// turn for having got there. When each arrives is the tempo's business.
		for (const s of [0.1, 0.35, 0.6, 0.9]) {
			const d = la.len * s;
			const [sa, sb] = [la.seg_at(d), lb.seg_at(d)];
			const pa = sample(sa, (d - sa.s0) / sa.len);
			const pb = sample(sb, (d - sb.s0) / sb.len);
			assert.ok(
				Math.hypot(pa.at[0] - pb.at[0], pa.at[1] - pb.at[1]) < 1e-9,
				`${g.name} at ${s} of its trip went somewhere else when retimed`
			);
			const turned = (x, sg) => sg.th0 + sg.roll * (d - sg.s0);
			assert.ok(
				Math.abs(turned(la, sa) - turned(lb, sb)) < 1e-9,
				`${g.name} rolled a different amount to reach the same place`
			);
		}
	});
});

test("the walk rides the crests: tip circles kiss, and never more", () => {
	const c = solve_curve(apps([18, 20, 24, 26]), 390, 780);
	const st = start(layout(c));
	for (let f = 0; f <= FRAMES; f++) {
		const t = (st.dur * f) / FRAMES;
		c.gears.forEach((g, i) => {
			const e = pose({ ...st, t }, i);
			if (!e || !e.opacity) return;
			c.gears.forEach((o, j) => {
				if (j === i || pose({ ...st, t }, j)) return;
				const d = Math.hypot(e.at[0] - o.at[0], e.at[1] - o.at[1]);
				// never closer than mesh — and only that close at the very end,
				// where it is dropping into the one slot it belongs in
				assert.ok(d >= g.r + o.r - 1e-6, `${g.name} inside ${o.name}: ${d}`);
			});
		});
	}
	// …and `lift` is what holds it out there: at 2·ADD the tip circles are
	// exactly tangent, which is the largest gap that still reads as contact
	assert.equal(KNOBS.lift, 2 * ADD);
});

// ── 3. what the component relies on ──

test("it lands exactly on the solved frame, owing nothing", () => {
	for (const sol of [
		solve_curve(apps([18, 20, 24, 26]), 390, 780),
		solve_train(apps([18, 20, 24, 26]), 380, 760),
	]) {
		const st = start(layout(sol));
		sol.gears.forEach((g, i) => {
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

test("the drive it lands on *is* the machine's own turn", () => {
	// The sharpest check in the suite, and the cheapest. At the seat the travel
	// term is spent, so whatever `spin` is still doing is the drive term alone
	// — and the drive term there must have become the gear's own settled rate,
	// because a seated gear is exactly a gear being driven by its neighbour.
	// So the last segment's `drive` has to equal `turn(teeth, dir) / cycle`,
	// which comes from `gears/core.js` and knows nothing about any of this.
	//
	// It ties every sign in `roll.js` to the machine at once: the carrier's
	// rate, the side the contact is on, the rolling radii, and the handedness
	// of the tangent. Get any one of them backwards and this is off by a
	// factor or a sign, on a gear that is merely sitting still.
	for (const sol of [
		solve_curve(apps([18, 20, 24, 26]), 390, 780),
		solve_train(apps([18, 20, 24, 26]), 380, 760),
	]) {
		const st = start(layout(sol));
		sol.gears.forEach((g, i) => {
			const l = st.legs[i];
			if (!l?.segs) return;
			const last = l.segs[l.segs.length - 1];
			assert.ok(
				Math.abs(last.drive - l.free) < 1e-9,
				`${g.name} seats being driven at ${last.drive} where the machine turns it ${l.free}`
			);
		});
	}
});

/**
 * The descent, which is the half of every trip nobody was looking at.
 *
 * `slid` above measures the crests, and only the crests: it wants a gear
 * under the walker and it wants the tips merely kissing. Below `lift` the
 * teeth are **interleaved**, and there the claim is not about a contact
 * point at all — it is that a tooth is in a gap and stays in it. That is 9
 * to 45% of every trip, it is the moment of engagement, and it is what the
 * eye calls slipping when it goes wrong.
 *
 * So ask the layout. An involute pair's phase relation is `mesh_phase`, and
 * a rack's is `rack_seat`; both come from `gears/core.js`, both are proved
 * by `gears.test.js`, and — the property this rests on — **neither contains
 * a centre distance**, because an involute ratio does not depend on one. So
 * they are as true `off` above mesh, mid-descent, as they are at the seat.
 * Read the teeth off the composed frame, ask the layout where they should
 * be, and difference the two. Units: teeth.
 *
 * A rack is drawn at a `q` of its own choosing, which is a fact about the
 * picture and not about rolling, so it is calibrated away against whatever
 * the finished machine seats on that rail — the same free calibration the
 * gear half gets from `g.phase`. On the seated machine the residual is then
 * 3e-15 and does not move as the rack travels, which is what says the
 * calibration took nothing real with it.
 */
function drifted(sol, parts, label, worst) {
	const st = start(layout(sol));
	const key = (r) => `${r.axis}|${r.dir}|${r.x}`;
	const rails = new Map();
	(sol.rails ?? []).forEach((rl, j) => {
		const g = sol.gears.find((x) => Math.abs(rl.dir * (x.at[rl.axis] - rl.x) - x.r) < 1e-6);
		if (!g) return; // a rack nothing has seated on has no phase to be true to
		rails.set(key(rl), {
			q0: fold_t(tooth_phase(g, 0) - rack_seat(g.teeth, g.at, rl, 0)),
			dy: parts[j][1],
		});
	});
	const N = 500;
	sol.gears.forEach((g, i) => {
		const l = st.legs[i];
		if (!l?.segs) return;
		for (let f = 0; f <= N; f++) {
			const t = l.t0 + (l.dur * f) / N;
			const e = pose({ ...st, t }, i);
			if (!e) continue;
			const s = l.seg_at(l.tp.len_at(t - l.t0));
			// out at full lift the crests merely kiss and the phase is nobody's
			// business — which is what `lift` is for, and `slid`'s domain
			if (Math.max(s.off[0], s.off[1]) > KNOBS.lift - 1e-9) continue;
			const o = s.on?.gear;
			const rl = s.on?.rail;
			const r = rl && rails.get(key(rl));
			if (!o && !r) continue;
			const want = o
				? mesh_phase(tooth_phase(o, spun_by(o, t)), o.teeth, g.teeth, bear(e.at, o.at))
				: rack_seat(g.teeth, e.at, rl, (phi(t) * r.dy) / P) + r.q0;
			const d = Math.abs(fold_t(tooth_phase(g, spun_by(g, t) + e.spin) - want));
			const who = `${label}: ${g.name} into ${o ? o.name : "the rack"}`;
			if (d > (worst.get(who) ?? -1)) worst.set(who, d);
		}
	});
}

test("the descent is a mesh: every tooth stays in its gap", () => {
	const worst = new Map();
	for (const teeth of CASES) {
		for (const [bw, bh] of BOXES) {
			const t = solve_train(apps(teeth), bw, bh);
			if (t) drifted(t, train_rails(t), `train ${bw}×${bh} [${teeth}]`, worst);
		}
		for (const [bw, bh] of CURVE_BOXES) {
			const c = solve_curve(apps(teeth), bw, bh);
			if (c) drifted(c, curve_rails(c), `curve ${bw}×${bh} [${teeth}]`, worst);
		}
	}
	// The check that the check ran. This is the whole reason the fault lived so
	// long: the old oracle skipped every rack segment and the entire descent,
	// so it measured 0% of the first gear's trip in every layout on the board
	// and reported it as clean. A silent domain is worse than a loose bound.
	assert.ok(worst.size > 40, `only ${worst.size} descents were measured at all`);
	for (const [who, d] of worst)
		assert.ok(d < 1e-6, `${who} drifted ${d.toExponential(2)} teeth out of its gap`);
});

test("a gear waits for what it leans on, and for nothing else", () => {
	// The rule `release.js` replaced a queue with. A walker may not touch a
	// carrier before that carrier is home — but it may be well on its way
	// while the carrier finishes, so departures overlap and the machine
	// assembles instead of queueing. The curve's chain is still serial in the
	// only sense that matters: each gear rides the one before it.
	for (const teeth of CASES) {
		const c = solve_curve(apps(teeth), 390, 780);
		if (!c) continue;
		const st = start(layout(c));
		st.legs.forEach((l, i) => {
			assert.ok(l?.segs, `${c.gears[i].name} could not be rolled in at all`);
			if (i > 0) assert.equal(l.after, i - 1);
			// every crest it rides was home before it got there
			for (const s of l.segs) {
				const o = s.on?.gear;
				if (!o) continue;
				const j = c.gears.indexOf(o);
				assert.ok(
					l.t0 + s.enter >= st.legs[j].t1 - 1e-6,
					`g${i} stepped on ${o.name} at ${(l.t0 + s.enter).toFixed(3)}, ` +
						`and it only seats at ${st.legs[j].t1.toFixed(3)}`
				);
			}
			const p = pose({ ...st, t: l.t0 }, i);
			assert.ok(p.at[1] > c.h, `${c.gears[i].name} came in from [${p.at}], not the bottom`);
		});
		assert.equal(st.defer, -1); // one rack: nothing to hold back
	}
});

test("several are in the air at once, and it is not an accident", () => {
	// The point of the above. On a chain of any length the later gears set off
	// long before the earlier ones have finished; if this ever reads false the
	// release has quietly fallen back to serialising, and the entrance is
	// correct but dull.
	const c = solve_curve(apps([18, 20, 24, 26]), 390, 780);
	const st = start(layout(c));
	let together = 0;
	for (let f = 0; f <= 200; f++) {
		const t = (st.dur * f) / 200;
		const n = st.legs.filter((l) => l?.segs && t >= l.t0 && t < l.t1).length;
		together = Math.max(together, n);
	}
	assert.ok(together >= 2, `never more than ${together} gear in flight`);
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
	assert.equal(
		rack_in({ ...st, t: st.k.frame }, 1 - st.defer),
		frame_in({ ...st, t: st.k.frame })
	);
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

test("everybody rolls in, and the one who cannot is the one who never could", () => {
	// Two failures met here, and both are gone, so the claim is now the strong
	// one: on every layout in every box, a gear that does not roll is a gear
	// that *cannot* — a pinion married to the deferred rack, meshing two
	// counter-moving racks at once, which no motion can deliver and which the
	// machine therefore lowers with the rack, as a hand would.
	//
	// It used to be weaker in two directions. The planner benched a stuck gear
	// by *seating it as an obstacle*, so one refusal took the rest down with
	// it (0 of 4 where 3 were available). And the train's "wedge" — a seat
	// meshing a neighbour while also down inside a rack's band — refused three
	// more, because `fits` was being charged a fifth of a tooth of drift
	// against the very gear the descent was rolling on. That drift was the
	// contact law using pitch circles that were not touching (`roll.js`); with
	// the operating radii it is 1e-14, the wedge fits, and the exception list
	// is down to the one arrangement that is genuinely impossible.
	for (const teeth of CASES)
		for (const [bw, bh] of [...BOXES, ...CURVE_BOXES])
			for (const sol of [solve_train(apps(teeth), bw, bh), solve_curve(apps(teeth), bw, bh)]) {
				if (!sol) continue;
				const s = start(layout(sol));
				const rl = s.defer < 0 ? null : sol.rails[s.defer];
				s.legs.forEach((l, i) => {
					if (l?.segs) return;
					const g = sol.gears[i];
					assert.ok(
						rl && Math.abs(rl.dir * (g.at[rl.axis] - rl.x) - g.r) < 1e-6,
						`[${teeth}] ${bw}×${bh}: ${g.name} was refused, and not by marriage`
					);
				});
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

test("a planet arrives at its own seated rate, which pins the ring's signs", () => {
	// Internal mesh turns two of the law's signs over, and a planet is the
	// only thing in the machine that meets them. Stand one still and the
	// drive term alone must come to `turn(teeth, 1)` — its own settled rate —
	// which is checkable against `gears/core.js` rather than against this.
	const r = solve_ring(apps([18, 20, 24, 26]));
	const st = start(layout(r, r.planets));
	r.planets.forEach((g, i) => {
		const l = st.legs[i];
		const want = turn(g.teeth, g.dir) / KNOBS.cycle;
		assert.ok(
			Math.abs(l.segs[0].drive - want) < 1e-9,
			`${g.name} is driven at ${l.segs[0].drive} where the machine turns it ${want}`
		);
	});
});

test("sweep is radians of the planet's own turn", () => {
	// The ring's one knob, and the reason it is in *this* unit: an 18-tooth
	// planet and a 26-tooth one must arrive having turned the same amount of
	// themselves, or the small ones look flung and the big ones look nudged.
	const r = solve_ring(apps([18, 20, 24, 26]));
	const st = start(layout(r, r.planets), { ...KNOBS, sweep: 1, dwell: 0 });
	r.planets.forEach((g, i) => {
		const l = st.legs[i];
		if (Math.abs(l.segs[0].db) >= g.arrive.max - 1e-9) return;
		// the path's own turn, which is what `sweep` speaks of — the drive it
		// also collects on the way is the machine's, not the trip's
		const rolled = Math.abs(l.theta);
		assert.ok(Math.abs(rolled - 180 / Math.PI) < 1e-6, `${g.name} rolled ${rolled}deg`);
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
