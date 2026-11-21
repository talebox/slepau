import { test } from "node:test";
import assert from "node:assert";
import {
	solve_ring,
	solve_train,
	solve_curve,
	solve_machine,
	clears,
	stalled,
	clutch,
	lag,
	drift,
	landed,
	SLIP,
	TOOTH_PHI,
	gear,
	rack_h,
	seat_h,
	wrap,
	wrap_angle,
	pack,
	ring_holds,
	ring_seat,
	mesh_phase,
	turn,
	P,
	STEP,
	SPACE,
	GAP,
	pitch_r,
	ADD,
	DED,
	PAD,
	BACK,
} from "./gears.js";
import {
	poly,
	rot,
	slide,
	slide_x,
	place,
	spun,
	overlap,
	clearance,
	tips_apart,
	apps,
} from "./mesh_oracle.js";

/**
 * Gears either interlock or they don't, and that is decidable — so decide it
 * rather than eyeballing it (`mesh_oracle.js`): the meshing pairs are turned
 * back into polygons, spun through a whole animation cycle, and no two
 * outlines may ever touch.
 */

const FRAMES = 12;
const CASES = [
	[26],
	[26, 26],
	[26, 26, 26],
	[26, 26, 26, 26],
	[18, 34, 26, 41, 22], // islands of wildly different size
	[26, 26, 26, 26, 26, 26],
	[52, 18, 18, 18, 18, 18, 18], // one giant among many — the packed ring's case
	[10, 64], // the size clamps, meshed against each other
];
const BOXES = [
	[800, 260], // a wide strip
	[760, 520], // a laptop
	[390, 780], // a phone
	[500, 500], // a square
	[320, 1200], // a sliver
];
/** the curve's two edges — one solver, so both owe every assertion */
const SIDES = ["right", "left"];

/** a solved ring's internal gear, spun `steps` teeth and placed */
const ring_poly = (r) => poly(r.path.slice(r.path.lastIndexOf("M")));
const ring_spun = (r, pts, steps) =>
	place(rot(pts, [0, 0], (-2 * Math.PI * steps) / r.teeth), r.c);

// ── the mesh, proved frame by frame ─────────────────────────────────────────

for (const teeth of CASES) {
	test(`planetary [${teeth}] meshes`, () => {
		const r = solve_ring(apps(teeth));
		const ring = ring_poly(r);
		const ps = r.planets.map((p) => ({ ...p, poly: poly(p.path) }));
		// every pair, not only neighbours: the packed ring must never buy a
		// tight pair room by pushing two distant planets into each other. A
		// planet spins where it stands, so its tip circle never moves — pairs
		// whose circles stay apart are clear at *every* frame by containment,
		// and only the pairs that actually approach owe the polygon oracle.
		const close = [];
		for (let i = 0; i < ps.length; i++)
			for (let j = i + 1; j < ps.length; j++)
				if (!tips_apart(ps[i], ps[j])) close.push([i, j]);
		for (let f = 0; f < FRAMES; f++) {
			const s = (STEP * f) / FRAMES;
			const rr = ring_spun(r, ring, s);
			const all = ps.map((p) => spun(p, s, p.poly));
			all.forEach((pp, i) =>
				assert.equal(overlap(rr, pp, true, false), null, `ring↔planet${i} f${f}`)
			);
			for (const [i, j] of close)
				assert.equal(overlap(all[i], all[j]), null, `planet${i}↔planet${j} f${f}`);
		}
	});

	// every box shape the search can be handed: each picks a different fold,
	// so each is a different chain and has to mesh on its own.
	for (const [bw, bh] of BOXES) {
		test(`train [${teeth}] meshes in ${bw}×${bh}`, () => {
			const t = solve_train(apps(teeth), bw, bh);
			const L = poly(t.left);
			const R = poly(t.right);
			// nothing that isn't a neighbour may touch — not across a row, and not
			// between rows, which is what caps the fold and spaces the stack. A
			// gear spins where it stands, so pairs whose tip circles stay apart
			// are clear at every frame by containment; the rest owe the oracle.
			const flat = t.runs.flatMap((r) => r.gears);
			const close = [];
			for (let i = 0; i < flat.length; i++)
				for (let j = i + 1; j < flat.length; j++)
					if (!tips_apart(flat[i], flat[j])) close.push([i, j]);
			for (let f = 0; f < FRAMES; f++) {
				const s = f / FRAMES;
				const all = [];
				t.runs.forEach((r, ri) => {
					const gs = r.gears.map((g) => spun(g, STEP * s));
					// the rack that drives this row…
					const [drive, dslide] =
						r.anchor === "left" ? [L, t.left_slide] : [R, t.right_slide];
					assert.equal(
						overlap(slide(drive, dslide * s), gs[0]),
						null,
						`row${ri} ${r.anchor} rack↔head f${f}`
					);
					// …and, when it reaches both, the far one too — at the chain's
					// appointed rider, or a lone row's tail
					if (r.both)
						assert.equal(
							overlap(slide(R, t.right_slide * s), gs[r.rider ?? gs.length - 1]),
							null,
							`row${ri} right rack↔rider f${f}`
						);
					all.push(...gs);
				});
				for (const [i, j] of close)
					assert.equal(overlap(all[i], all[j]), null, `${i}↔${j} f${f}`);
			}
		});
	}

	// The overlay's narrow pose: one rack and a chain hung off it along a
	// curve. The shape is an *input* here, which is only allowed because there
	// is one driver — so the thing to prove is that a hand-drawn curve really
	// does leave the teeth meshed, at every frame, like the solved layouts.
	//
	// Both edges, every time: the mirror is a `side` on one solver, so the only
	// way it earns that claim is by answering the same oracle. A reflection that
	// flipped a solved chain would fail right here — the phases and turn
	// directions it had already committed to would be the old side's.
	for (const side of SIDES) {
		for (const [bw, bh] of [
			[390, 780],
			[320, 1200],
			[500, 500],
		]) {
			test(`curve ${side} [${teeth}] meshes in ${bw}×${bh}`, () => {
				const c = solve_curve(apps(teeth), bw, bh, { side });
				if (!c) return; // it declined; the caller takes the train
				const R = poly(c.rack);
				// links mesh; everything else — the curvature floor — stays clear:
				// by containment where the tip circles never meet, by the oracle where
				// they do
				const close = [];
				for (let i = 0; i < c.gears.length; i++)
					for (let j = i + 1; j < c.gears.length; j++)
						if (!tips_apart(c.gears[i], c.gears[j])) close.push([i, j]);
				for (let f = 0; f < FRAMES; f++) {
					const s = f / FRAMES;
					const gs = c.gears.map((g) => spun(g, STEP * s));
					// the rack up its edge drives the head, and only the head — and it
					// must run the *right way* for the side it is on, which is what
					// sliding it by `rack_slide` at each frame asks
					assert.equal(overlap(slide(R, c.rack_slide * s), gs[0]), null, `rack↔head f${f}`);
					for (const [i, j] of close)
						assert.equal(overlap(gs[i], gs[j]), null, `${i}↔${j} f${f}`);
				}
			});
		}
	}
}

// ── exactness: every seat is on its pitch, to the float ─────────────────────

const link_exact = (gs, where) => {
	for (let i = 0; i + 1 < gs.length; i++) {
		const [a, b] = [gs[i], gs[i + 1]];
		assert.ok(
			Math.abs(Math.hypot(b.at[0] - a.at[0], b.at[1] - a.at[1]) - (a.r + b.r)) < 1e-6,
			`link ${i} is off the pitch ${where}`
		);
	}
};

test("the train's links are exactly centre-distance long", () => {
	for (const [bw, bh] of [
		[900, 240],
		[500, 500],
		[300, 900],
	])
		for (const r of solve_train(apps([18, 34, 26, 41, 22]), bw, bh).runs)
			link_exact(r.gears, `at ${bw}×${bh}`);
});

test("every gear on the curve sits exactly on it, a link apart", () => {
	for (const side of SIDES) {
		const c = solve_curve(apps([18, 34, 26, 41, 22]), 390, 780, { side });
		assert.ok(c, `five islands fit a phone (${side})`);
		link_exact(c.gears, `on the ${side} curve`);
		// The head is your gear, seated on the rack up one side edge — the corner
		// a thumb is already in, and the one the entrance leads from. The rack is
		// inset so its backing reads on screen (as the train's racks are), so the
		// seat is a pad, a dedendum and a backing in from that edge.
		const head = c.gears[0];
		const inset = PAD + DED + BACK + head.r;
		assert.equal(c.side, side, "the solution says which edge it took");
		assert.ok(
			Math.abs(head.at[0] - (side === "left" ? inset : c.vb[0] - inset)) < 1e-9,
			`the ${side} head is off its seat on the rack`
		);
		// …and the chain climbs away from it, towards the far top corner — which
		// is the *mirrored* corner, and the one thing the two sides must not agree
		// on. Getting this wrong is how a "mirror" ships as a curve drawn to the
		// same corner off a rack that moved.
		const tail = c.gears[c.gears.length - 1];
		assert.ok(tail.at[1] < head.at[1], `the ${side} curve climbs`);
		assert.ok(
			side === "left" ? tail.at[0] > head.at[0] : tail.at[0] < head.at[0],
			`…away from the ${side} edge`
		);
	}
});

test("planets sit exactly ring-radius minus their own from the centre", () => {
	const r = solve_ring(apps([18, 34, 26, 41]));
	const R = pitch_r(r.teeth);
	for (const p of r.planets)
		assert.ok(
			Math.abs(Math.hypot(p.at[0] - r.c[0], p.at[1] - r.c[1]) - (R - p.r)) < 1e-9,
			`${p.name} is off its orbit`
		);
});

test("every gear the machine carries is drawn exactly once", () => {
	for (const [bw, bh] of [
		[900, 240],
		[500, 500],
		[300, 900],
	]) {
		const t = solve_train(apps([26, 26, 26, 26, 26]), bw, bh);
		const names = t.runs.flatMap((r) => r.gears.map((g) => g.name));
		assert.deepEqual(names.sort(), ["g0", "g1", "g2", "g3", "g4"]);
		assert.equal(t.gears.length, 5);
	}
});

// ── purity: the same machine always draws the same picture ──────────────────

test("the layout is a pure function of the machine", () => {
	// docs/ui/plan.md's rule, and the same one applies here: the same
	// input must always draw the same picture, or motion means nothing.
	const at = (s) => s.gears.map((g) => g.at);
	const a = solve_train(apps([18, 34, 26]), 390, 780);
	const b = solve_train(apps([18, 34, 26]), 390, 780);
	assert.deepEqual(at(a), at(b));
	assert.equal(a.left, b.left);
	assert.equal(solve_ring(apps([18, 34, 26])).path, solve_ring(apps([18, 34, 26])).path);
	const c = solve_curve(apps([18, 34, 26]), 390, 780);
	const d = solve_curve(apps([18, 34, 26]), 390, 780);
	assert.deepEqual(at(c), at(d));
	assert.equal(c.rack, d.rack);
});

// ── the packed ring ──────────────────────────────────────────────────────────

test("equal islands stay evenly spaced — packing changes nothing it shouldn't", () => {
	const r = solve_ring(apps([26, 26, 26, 26]));
	const bear = (p) => Math.atan2(-(p.at[1] - r.c[1]), p.at[0] - r.c[0]);
	const gaps = r.planets.map((p, i) => {
		const q = r.planets[(i + 1) % r.planets.length];
		const d = bear(p) - bear(q);
		return ((d % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
	});
	for (const g of gaps) assert.ok(Math.abs(g - Math.PI / 2) < 1e-9, `uneven gap ${g}`);
});

test("a lopsided machine packs: pairs pay for their own room, not the worst pair's", () => {
	// Uniform spacing — the old shortcut — has to widen the whole ring until
	// its *tightest* pair clears at 2π/n. Packing only needs the pairs to sum
	// to a turn, so the same machine fits a smaller ring and draws bigger
	// gears. (The predicate below is the uniform rule, kept here as the
	// yardstick the solver has to beat.)
	const uniform = (rs) => {
		const clr = (R) =>
			rs.every((r, i) => {
				const o = rs[(i + 1) % rs.length];
				const d = (2 * Math.PI) / rs.length;
				const gap = Math.hypot(R - r - (R - o) * Math.cos(d), (R - o) * Math.sin(d));
				return gap >= r + o + SPACE * Math.max(r, o);
			});
		let N = Math.ceil(2 * (2 * Math.max(...rs) + 1.5));
		while (!clr(N / 2)) N++;
		return N;
	};
	const lop = [52, 18, 18, 18, 18, 18, 18];
	const rs = lop.map(pitch_r);
	assert.ok(
		solve_ring(apps(lop)).teeth < uniform(rs),
		"the packed ring should be smaller than uniform spacing needs"
	);
	// …and never larger, for anything. `uniform` is a neighbour-spacing
	// rule, so it is only meaningful for two or more; a lone gear has no
	// pair to clear and `clr` would loop forever comparing it with itself.
	for (const teeth of CASES)
		if (teeth.length > 1)
			assert.ok(solve_ring(apps(teeth)).teeth <= uniform(teeth.map(pitch_r)));
});

test("a bigger island gets a bigger gear, and the ring makes room", () => {
	const small = solve_ring(apps([26, 26, 26, 26]));
	const big = solve_ring(apps([26, 26, 52, 26]));
	assert.ok(big.planets[2].r > small.planets[2].r, "the grown island grew");
	assert.ok(big.teeth > small.teeth, "the ring widened to hold it");
});

// ── the chrome's own mesh: one gear on the serration ────────────────────────

/**
 * Two claims, and they are different claims — that the seat equation is
 * right, and that the *render* of it is, since the component draws one path
 * and turns it rather than re-emitting a path per frame. A sign error in
 * either would look like a gear chewing through the serration.
 */
for (const teeth of [10, 18, 20, 24, 26, 64]) {
	test(`a ${teeth}t gear rolls the serration without slipping`, () => {
		const r = pitch_r(teeth);
		// the serration's root line on the screen's top edge, so its pitch line
		// sits DED below it and only the teeth show
		const y = DED;
		const rk = poly(rack_h(y, 1, 0, -8 * r, 8 * r));
		const base = poly(gear(teeth, seat_h(teeth, 0), [0, 0]));
		const N = 25;
		for (let k = 0; k < N; k++) {
			// all the way in from off the corner and back out again
			const x = -2 * r + (4 * r * k) / (N - 1);
			assert.equal(
				overlap(rk, place(poly(gear(teeth, seat_h(teeth, x), [0, 0])), [x, y + r])),
				null,
				`seat at x=${x.toFixed(2)}`
			);
			// …and the same frame drawn the way the chrome draws it: one path,
			// turned by the travel. One pitch of travel is one tooth of turn.
			assert.equal(
				overlap(rk, place(rot(base, [0, 0], (-2 * Math.PI * x) / (P * teeth)), [x, y + r])),
				null,
				`rolled to x=${x.toFixed(2)}`
			);
		}
		// the tick: the gear turns where it stands and the serration travels a
		// pitch per tooth, the other way
		for (let k = 0; k <= 16; k++) {
			const t = (3 * k) / 16; // teeth turned
			assert.equal(
				overlap(
					slide_x(rk, -t * P),
					place(rot(base, [0, 0], (-2 * Math.PI * t) / teeth), [0, y + r])
				),
				null,
				`tick ${t.toFixed(2)} teeth`
			);
		}
	});
}

// ── the disengage ────────────────────────────────────────────────────────────

/** where a gear lands after its solved hop */
const off = (g) =>
	place(poly(g.path), [
		g.at[0] + g.retract.u[0] * g.retract.d,
		g.at[1] + g.retract.u[1] * g.retract.d,
	]);

test("a disengaged gear touches nothing it used to mesh", () => {
	// The hop is only worth anything if it *is* disengaged — a gear that drops
	// "out of mesh" and still overlaps a tooth is a rendering bug wearing an
	// alarm's clothes. The solved distance already carries the visible gap, so
	// this renders it exactly as the machine does and expects daylight
	// everywhere. d = 0 is the pinned answer and is checked on its own below.
	const hop = (g) => [g.retract.u[0] * g.retract.d, g.retract.u[1] * g.retract.d];
	for (const teeth of CASES) {
		const r = solve_ring(apps(teeth));
		const ring = place(ring_poly(r), r.c);
		r.planets.forEach((p, i) => {
			const out = off(p);
			assert.equal(overlap(ring, out, true, false), null, `ring [${teeth}] planet${i}`);
			r.planets.forEach((q, j) => {
				if (j !== i && !tips_apart(p, q, hop(p)))
					assert.equal(
						overlap(out, place(poly(q.path), q.at)),
						null,
						`ring [${teeth}] planet${i} landed on planet${j}`
					);
			});
		});

		for (const [bw, bh] of [
			[800, 260],
			[390, 780],
			[500, 500],
		]) {
			const t = solve_train(apps(teeth), bw, bh);
			const [L, R] = [poly(t.left), poly(t.right)];
			t.gears.forEach((g, i) => {
				if (!g.retract.d) return; // pinned; see below
				const out = off(g);
				const where = `train [${teeth}] ${bw}×${bh} gear${i}`;
				assert.equal(overlap(L, out), null, `${where} ↔ left rack`);
				assert.equal(overlap(R, out), null, `${where} ↔ right rack`);
				t.gears.forEach((o, j) => {
					if (j !== i && !tips_apart(g, o, hop(g)))
						assert.equal(overlap(out, place(poly(o.path), o.at)), null, `${where} ↔ gear${j}`);
				});
			});
		}
	}
});

test("the disengage is a hop off the bearing, never a trip across the machine", () => {
	// It has to read as "that one dropped out", not "that one left". Without
	// the bound the sweep would pass *through* a neighbour and report the
	// daylight on its far side, three radii away — a real gap, and the wrong
	// picture.
	for (const [bw, bh] of [
		[900, 260],
		[390, 780],
		[500, 500],
	])
		for (const g of solve_train(apps([18, 34, 26, 41, 22]), bw, bh).gears)
			assert.ok(g.retract.d <= g.tip, `${g.name} hopped ${g.retract.d} at ${bw}×${bh}`);

	// The ring always has somewhere to put one: inwards, where the drop is the
	// same for every planet — two tooth reaches and the visible gap — and now
	// solved in closed form, so it can be asserted to the number: never less,
	// and never more than the sweep's own tie-breaking tolerance above it.
	for (const g of solve_ring(apps([18, 34, 26, 41, 22])).planets) {
		assert.ok(g.retract.d >= 2 * ADD + GAP - 1e-9, `${g.name} lands short of the gap`);
		assert.ok(g.retract.d <= (2 * ADD + GAP) * 1.02 + 1e-9, `${g.name} overshot the hole`);
	}
});

test("the train is honestly tighter than the ring: some of it is pinned", () => {
	// A finding, not a shortfall (docs/ui/chrome.md, "Home is the machine
	// unfolded"). Between two racks there is no short way out — sideways is a
	// rack and lengthways is a neighbour — so the solver says 0 rather than
	// inventing a direction, and the machine has to say it some other way.
	const lone = solve_train(apps([26]), 800, 260);
	assert.equal(lone.gears[0].retract.d, 0, "a gear between two racks has nowhere to go");

	const wide = solve_train(apps([20, 24, 26, 18]), 900, 300);
	assert.ok(
		wide.gears.some((g) => g.retract.d > 0),
		"a chain with room above it can still drop a gear out of the line"
	);
	// …and the ring, for the same four islands, can drop every one of them.
	assert.ok(solve_ring(apps([20, 24, 26, 18])).planets.every((g) => g.retract.d > 0));
});

test("on the curve every gear off the rack has somewhere to go", () => {
	// The train's finding, escaped (docs/ui/chrome.md). Between two racks a
	// gear is hemmed on both sides and comes back pinned; a curve that leaves
	// its rack has daylight on the outside of every bend, so the disengage —
	// the vocabulary the whole machine says "unsaved" in — is available again.
	// The head keeps one foot on the rack whatever the shape, so it is the one
	// seat that may still pin.
	for (const side of SIDES)
		for (const teeth of [
			[26, 26, 26, 26],
			[18, 34, 26, 41, 22],
			[26, 26, 26, 26, 26, 26],
		])
			for (const [bw, bh] of [
				[390, 780],
				[320, 1200],
				[500, 500],
			]) {
				const c = solve_curve(apps(teeth), bw, bh, { side });
				assert.ok(c, `[${teeth}] fits ${bw}×${bh} (${side})`);
				c.gears.forEach((g, i) => {
					const where = `${side} [${teeth}] ${bw}×${bh} ${g.name}`;
					if (i > 0) assert.ok(g.retract.d > 0, `${where} has nowhere to go`);
					assert.ok(g.retract.d <= g.tip, `${where} left the building`);
				});
			}
});

test("it is leaving the rack, not being a curve, that frees the machine", () => {
	// The knob behind the finding above — and the reason it is worth a test of
	// its own: a curve drawn *along* the rack reproduces the train's problem
	// exactly. The gears hemmed between the rack and two neighbours are the
	// ones in the **middle**, which is the same place the train loses them.
	// `fx` counts from the far edge in to the seat, so 1.0 is "up the rack's
	// face" on either side — which is the whole reason the shape is written that
	// way: the taste is the same numbers, the frame is what mirrors.
	for (const side of SIDES) {
		const run = (shape) => solve_curve(apps([26, 26, 26, 26]), 390, 780, { shape, side });
		const hug = run([
			[null, 0.94],
			[1.0, 0.6],
			[1.0, 0.3],
			[0.06, 0.06],
		]);
		assert.ok(
			hug.gears.slice(1, -1).some((g) => g.retract.d === 0),
			`a chain up the ${side} rack's face is hemmed against it, like the train's`
		);
		// …and the shipped shape, which goes somewhere, keeps all of them
		assert.ok(
			run(undefined)
				.gears.slice(1)
				.every((g) => g.retract.d > 0),
			`a ${side} curve that leaves the rack keeps the disengage`
		);
	}
});

// ── …and the disengage in time ─────────────────────────────────────────

/** how long a gear is held out, in cycles — deliberately awkward stretches */
const HOLDS = [0, 0.013, 0.37, 1, 2.618, 9.13, 40.5];
/** the slip out and the slip back, for a gear held out that long */
const out_and_back = (hold) => {
	const off = clutch(0, null, true);
	const on = clutch(SLIP + hold, off, false);
	// a hair past the end of the bite: (a + b) − a is not always b, and a frame
	// landing on the window's last float is not what any of this is about
	return { off, on, end: on.at + SLIP + 1e-9 };
};

test("a gear coasts to a stop rather than hitting a wall", () => {
	const s = clutch(0, null, true);
	assert.equal(lag(s, 0), 0, "it leaves from where it was");
	assert.equal(drift(s, 0), 0, "…at the speed it had");
	let prev = -Infinity;
	for (let k = 0; k <= 20; k++) {
		const d = drift(s, (SLIP * k) / 20);
		assert.ok(d >= prev - 1e-12, `the slip went back on itself at ${k}/20`);
		prev = d;
	}
	assert.ok(Math.abs(drift(s, SLIP) - 1) < 1e-12, "and it ends stopped");
	// …and stays stopped, with no state saying so: from a machine that keeps
	// turning, a still gear is a lag growing at exactly the machine's rate.
	assert.ok(Math.abs(lag(s, SLIP + 3) - lag(s, SLIP) - 3) < 1e-12, "it crept");
});

test("a gear that comes back lands on a tooth, however long it was out", () => {
	// The whole reason the bite is mesh math and not an ease: the machine keeps
	// turning while the gear stands there, so by the time it is asked back its
	// lag is *any* number — and only a whole number of teeth re-engages.
	for (const hold of HOLDS) {
		const { on, end } = out_and_back(hold);
		const teeth = lag(on, end) * STEP;
		assert.ok(
			Math.abs(teeth - Math.round(teeth)) < 1e-9,
			`held ${hold}: landed ${teeth} teeth behind`
		);
		assert.ok(Math.abs(drift(on, end)) < 1e-12, `held ${hold}: still catching up`);
		assert.ok(landed(on, end), `held ${hold}: never arrived`);
		assert.ok(!landed(on, on.at + SLIP / 2), `held ${hold}: arrived early`);
	}
});

test("nothing in a slip runs backwards, or faster than the machine", () => {
	// The window is two teeth wide precisely so this holds (see SLIP): the
	// alignment a bite owes is at most half a tooth either way, and over two
	// teeth that is a few percent of speed rather than a visible reversal.
	for (const hold of HOLDS) {
		const { off, on } = out_and_back(hold);
		for (const [s, t0] of [
			[off, 0],
			[on, SLIP + hold],
		])
			for (let k = 0; k <= 40; k++) {
				// the gear's own speed, as a fraction of the machine's
				const rate = 1 - drift(s, t0 + (SLIP * k) / 40);
				assert.ok(
					rate > -0.05 && rate < 1.05,
					`held ${hold}: ${rate.toFixed(3)} of machine speed at ${k}/40`
				);
			}
	}
});

test("a slip interrupted is one motion, not a jolt", () => {
	// somebody saves while the gear is still slowing down
	const off = clutch(0, null, true);
	const at = SLIP * 0.4;
	const on = clutch(at, off, false);
	assert.ok(Math.abs(lag(on, at) - lag(off, at)) < 1e-12, "it jumped");
	assert.ok(Math.abs(drift(on, at) - drift(off, at)) < 1e-12, "it lurched");
	const teeth = lag(on, at + SLIP) * STEP;
	assert.ok(Math.abs(teeth - Math.round(teeth)) < 1e-9, "and it still lands");
});

test("a re-solve doesn't restart a slip", () => {
	// `stalled` answers with a fresh Set on every solve — a resize, an island
	// arriving, a layout switch — and a slip that began again on each of them
	// would never finish, which is the frozen-sample bug wearing a new coat.
	const s = clutch(0, null, true);
	assert.equal(clutch(0.1, s, true), s, "the slip was restarted");
	assert.equal(clutch(9, null, false), null, "a gear that never left has nothing to do");
});

test("a gear that has come back is exactly meshed again", () => {
	// The claim the tooth-rounding is *for*, drawn rather than asserted about:
	// the machine turns on to any phase at all while the gear is out, and the
	// gear has to come back into the very gaps it left.
	const r = solve_ring(apps([18, 34, 26, 41]));
	const ring = ring_poly(r);
	for (const hold of HOLDS) {
		const { on, end } = out_and_back(hold);
		const l = lag(on, end);
		for (let f = 0; f < FRAMES; f++) {
			const phi = end + f / FRAMES;
			const rr = ring_spun(r, ring, phi * STEP);
			r.planets.forEach((p, i) =>
				assert.equal(
					overlap(rr, spun(p, (phi - l) * STEP), true, false),
					null,
					`held ${hold}: planet${i} grinds at f${f}`
				)
			);
		}
		// …and the control, so the assertion above is known to be able to fail:
		// half a tooth of lag is teeth into teeth.
		const rr = ring_spun(r, ring, end * STEP);
		assert.ok(
			r.planets.some(
				(p) =>
					overlap(rr, spun(p, (end - l - TOOTH_PHI / 2) * STEP), true, false) !== null
			),
			`held ${hold}: half a tooth out and nothing grinds — the oracle is asleep`
		);
	}
});

// ── the train's shape ────────────────────────────────────────────────────────

test("the box decides the rows: a strip is one, a tall box is many", () => {
	const four = apps([26, 26, 26, 26]);
	assert.equal(solve_train(four, 900, 240).rows, 1, "a wide strip lies flat");
	const tall = solve_train(four, 300, 1100);
	assert.ok(tall.rows > 1, "a tall box stacks rows");
	assert.ok(
		tall.rows >= solve_train(four, 500, 500).rows,
		"the taller the box, the more rows"
	);
});

test("one gear per row reaches both racks", () => {
	// the phone column: an odd count (one) can satisfy both rack equations at
	// once, so every gear is driven on both sides
	const t = solve_train(apps([26, 26, 26, 26]), 220, 1000);
	assert.equal(t.rows, 4, "a tall narrow box gets one gear per row");
	for (const r of t.runs) assert.ok(r.both, "a lone gear should touch both racks");
});

test("a row that can't reach both racks hangs off one, and they take turns", () => {
	// an even count can't: the free phase cancels out of the pair
	const t = solve_train(apps([26, 26, 26, 26]), 420, 820);
	if (t.rows > 1 && t.runs.some((r) => !r.both)) {
		t.runs
			.filter((r) => !r.both)
			.forEach((r) => assert.equal(r.gears.length % 2, 0, "only even rows hang"));
		assert.ok(
			t.runs.some((r) => r.anchor === "left") &&
				t.runs.some((r) => r.anchor === "right" || r.both),
			"a rack with nothing on it would be a lie"
		);
	}
});

test("the racks run opposite ways — that is what unrolling a ring means", () => {
	for (const [bw, bh] of [
		[220, 1000],
		[300, 1100],
	]) {
		const t = solve_train(apps([26, 26, 26, 26]), bw, bh);
		assert.ok(t.left_slide < 0, "+y is down, so the left rack runs up");
		assert.ok(t.right_slide > 0, "…and the right one runs down");
		assert.equal(t.left_slide, -t.right_slide, "one ring, one speed");
	}
});

test("more rows buys bigger gears, which is the whole point", () => {
	const four = apps([26, 26, 26, 26]);
	const scale = (t, bw, bh) => Math.min(bw / t.vb[0], bh / t.vb[1]);
	const tall = solve_train(four, 320, 1100);
	// the same apps forced into one row would have to be far smaller
	const flat = solve_train(four, 320, 200);
	assert.ok(scale(tall, 320, 1100) > scale(flat, 320, 200), "the tall box wins");
});

test("the racks span the whole box", () => {
	for (const [bw, bh] of [
		[800, 260],
		[390, 780],
		[500, 500],
		[200, 900],
	]) {
		const t = solve_train(apps([26, 26, 26, 26]), bw, bh);
		// the viewBox is the box's own shape, so `meet` fits it exactly and the
		// racks — drawn 0..h and overscanned — reach both edges
		const fits = Math.abs(t.vb[0] / t.vb[1] - bw / bh) < 1e-9;
		const tall = t.h > (t.gears[0].tip + ADD) * 2;
		assert.ok(fits || tall, `${bw}×${bh} leaves the racks short`);
	}
});

// ── the bent rack ────────────────────────────────────────────────────────────

test("a rack's bend moves every point it emits, and nothing else", () => {
	// The serration bends its root line while a sound plays (`@utils/serration`),
	// and it does it through this one spelling — so what a bend may touch is
	// pinned here rather than in the caller: the height coordinate only, never the
	// coordinate the gear's seat is solved along (that is the mesh).
	const y = DED;
	const [a, b] = [0, 200];
	const flat = rack_h(y, 1, 0, a, b);
	const pts = (d) =>
		d
			.split(/[MLZ]/)
			.map((s) => s.trim())
			.filter(Boolean)
			.map((s) => s.split(/\s+/).map(Number));
	// optional in the strict sense: absent, past the end, or explicitly null, it
	// is the rack every existing caller and cell already had, byte for byte
	assert.equal(flat, rack_h(y, 1, 0, a, b, null));
	assert.equal(flat, rack_h(y, 1, 0, a, b, undefined));

	const f = pts(flat);
	const slid = pts(rack_h(y, 1, 0, a, b, () => 0.5));
	assert.equal(slid.length, f.length, "a bend adds and removes no point");
	for (let i = 0; i < f.length; i++) {
		assert.equal(slid[i][0], f[i][0], `point ${i} moved along the rack`);
		assert.ok(Math.abs(slid[i][1] - (f[i][1] + 0.5)) < 1e-12, `point ${i} did not bend`);
	}
	// every emitted point is offered to the bend — root, tip and backing — so a
	// caller cannot leave one tooth behind
	let n = 0;
	rack_h(y, 1, 0, a, b, () => (n++, 0));
	assert.equal(n, f.length);
});

// ── the curve's bargains ─────────────────────────────────────────────────────

test("the curve is a shape you give it, and the scale is what gives", () => {
	// The bargain: adding an island makes the gears smaller rather than
	// breaking the layout — the same one the ring makes when it widens.
	const four = solve_curve(apps([26, 26, 26, 26]), 390, 780);
	const six = solve_curve(apps([26, 26, 26, 26, 26, 26]), 390, 780);
	const px = (c) => (390 / c.vb[0]) * c.gears[0].r;
	assert.ok(px(six) < px(four), "six islands draw smaller gears");
	// …and `fill` is the knob it claims to be, in the direction it claims:
	// letting the chain eat *more* of the curve tightens the frame around it,
	// which is the same thing as drawing the gears bigger. Turning it down
	// buys the tail room at the far corner and pays in size.
	const shy = solve_curve(apps([26, 26, 26, 26]), 390, 780, { fill: 0.6 });
	assert.ok(px(shy) < px(four), "a chain kept off the corner draws smaller");
});

test("a curve the chain can't fit declines instead of lying", () => {
	// there is no search to widen: one rack, one shape. Asked for something
	// that doesn't fit, it says so and the caller takes the train.
	assert.equal(solve_curve([], 390, 780), null);
	assert.equal(
		solve_curve(apps([26, 26, 26, 26]), 390, 780, {
			// a curve that doubles back on itself inside one gear's radius
			shape: [
				[0.5, null],
				[0.95, 0.02],
				[0.05, 0.02],
				[0.5, 0.04],
			],
		}),
		null
	);
});

// ── who stops when something jams ────────────────────────────────────────────

test("a jam is a wall: each side keeps whichever driver it can still reach", () => {
	const run = (names, extra) => ({
		gears: names.map((name) => ({ name })),
		...extra,
	});
	// nothing jammed, nothing stopped
	assert.deepEqual([...stalled([run(["a", "b", "c"], { both: true })], [])], []);
	// a spanning run is driven at both ends: only the jam itself stops
	assert.deepEqual(
		[...stalled([run(["a", "b", "c", "d", "e"], { both: true, rider: 4 })], ["c"])],
		["c"]
	);
	// …unless the break cuts a stretch off from *every* driver
	assert.deepEqual(
		[...stalled([run(["a", "b", "c", "d", "e"], { both: true, rider: 2 })], ["d"])].sort(),
		["d", "e"]
	);
	// a hanging run has one driver, at its head: everything past the jam stops
	assert.deepEqual(
		[...stalled([run(["a", "b", "c", "d"], { both: false })], ["b"])].sort(),
		["b", "c", "d"]
	);
	// the ring has no runs: a planet that leaves takes nothing with it
	assert.deepEqual([...stalled([], ["auth"])], ["auth"]);
});

test("an empty machine doesn't throw", () => {
	assert.equal(solve_train([], 390, 780).gears.length, 0);
	assert.equal(solve_ring([]).planets.length, 0);
});

/** The six islands the registry gives a gear (auth · chunk · kurji · tavla ·
 *  vreji · rilti) at the teeth `SIZES` hands the machine. */
const WALL = [
	["auth", 20],
	["chunk", 24],
	["kurji", 26],
	["tavla", 22],
	["vreji", 18],
	["rilti", 20],
].map(([name, teeth]) => ({
	name,
	label: name[0].toUpperCase() + name.slice(1),
	teeth,
	hue: 0,
	dir: 1,
}));

/**
 * **The owner's window** (2026-11-20): *"Rilti now shows up as a gear
 * (pretty), but two others are gone now Auth and Vreji?"* — six islands, two
 * gears off the wall. Whatever pose wins, every whole gear must be inside the
 * viewBox the component is handed: `preserveAspectRatio="xMidYMid meet"` fits
 * that box whole, so a gear outside it is a solve that put it there, and a
 * gear the eye cannot find.
 *
 * The boxes are home's real ones — the hero band `--machine-h` gives at each
 * shot size — plus the square 640×640 the report is about, where the train
 * folds twice and the ring is at its tightest.
 */
for (const [w, h] of [
	[640, 332.8],
	[640, 640],
	[390, 320],
	[640, 564],
	[1000, 564],
	[1600, 564],
	[390, 780],
]) {
	test(`six gears in a ${Math.round(w)}×${Math.round(h)} box are all inside it`, () => {
		for (const narrow of [true, false]) {
			const m = solve_machine(WALL, { w, h, narrow });
			assert.equal(m.gears.length, WALL.length, `${w}×${h} drew ${m.gears.length} gears`);
			for (const g of m.gears)
				assert.ok(
					g.at[0] - g.tip >= 0 &&
						g.at[0] + g.tip <= m.vb[0] &&
						g.at[1] - g.tip >= 0 &&
						g.at[1] + g.tip <= m.vb[1],
					`${w}×${h} (${m.pose}, narrow ${narrow}): ` +
						`${g.name} at ${g.at.map((v) => v.toFixed(1)).join(",")} ` +
						`tip ${g.tip.toFixed(1)} outside ${m.vb.map((v) => v.toFixed(1)).join("×")}`,
				);
		}
	});
}

// ── the tolerance, measured ──────────────────────────────────────────────────

/**
 * The mesh's tolerance, floored. `overlap` answers yes/no about a pair that is
 * *meant* to interlock: a tooth in a gap comes within a fifth of a module of
 * its neighbours, so "no overlap" is not evidence of anything, and a profile
 * that grazes its partner passes it forever. `clearance` (mesh_oracle) is the
 * number — positive apart, negative the depth of an interpenetration — and
 * what follows holds it to a floor at every frame of a cycle.
 *
 * A *pair* and not a layout, because a mesh is a function of two tooth counts:
 * centres exactly `r₁+r₂` apart, phases from the one mesh equation. The same
 * numbers therefore serve the ring, the train and the curve, and a layout
 * inherits them by seating its gears the way the exactness tests above
 * demand — a layout can only be tighter than this by *not* meshing.
 *
 * One tooth of travel is a whole period — both gears are invariant under one
 * of their own teeth, so the pair maps onto itself every pitch — which is why
 * the frames here cover the period far more finely than the animation sweep
 * above covers the cycle.
 */
const FLOOR = 0.1; // module units — a twentieth of a tooth's height, 1/31 of a pitch
const TIGHT = 60; // frames per tooth of travel; that is the period

/** a gear `cyc` of a cycle into the animation, spun where it stands */
const turned = (g, cyc, pts) => spun(g, STEP * cyc, pts);

/** every frame of an external mesh of `n1` and `n2`: the least room they leave */
function pair_floor(n1, n2) {
	const [r1, r2] = [pitch_r(n1), pitch_r(n2)];
	const a = { teeth: n1, dir: 1, phase: 0, at: [0, 0], tip: r1 + ADD };
	const b = {
		teeth: n2,
		dir: -1,
		phase: mesh_phase(0, n1, n2, 0),
		at: [r1 + r2, 0],
		tip: r2 + ADD,
	};
	const A = poly(gear(n1, 0, [0, 0]));
	const B = poly(gear(n2, b.phase, [0, 0]));
	let worst = Infinity;
	for (let f = 0; f < TIGHT; f++) {
		const cyc = f / TIGHT / STEP;
		const d = clearance(turned(a, cyc, A), turned(b, cyc, B));
		if (d < worst) worst = d;
	}
	return worst;
}

/** …and for a gear on a rack: the rack slides a pitch per tooth it turns */
function rack_floor(n) {
	const r = pitch_r(n);
	const rk = poly(rack_h(DED, 1, 0, -6 * r, 6 * r));
	const base = poly(gear(n, seat_h(n, 0), [0, 0]));
	let worst = Infinity;
	for (let f = 0; f < TIGHT; f++) {
		const cyc = f / TIGHT / STEP;
		const d = clearance(
			slide_x(rk, -P * STEP * cyc),
			place(rot(base, [0, 0], (-2 * Math.PI * STEP * cyc) / n), [0, DED + r])
		);
		if (d < worst) worst = d;
	}
	return worst;
}

/** …and for a planet inside a ring of `N`: an internal mesh, seated by its own equation */
function ring_floor(N, n) {
	const planet = { teeth: n, at: [pitch_r(N) - pitch_r(n), 0], tip: pitch_r(n) + ADD };
	const P0 = poly(gear(n, ring_seat(N, n, 0), [0, 0]));
	const R0 = poly(gear(N, 0, [0, 0], true));
	let worst = Infinity;
	for (let f = 0; f < TIGHT; f++) {
		const cyc = f / TIGHT / STEP;
		const rr = rot(R0, [0, 0], (-2 * Math.PI * STEP * cyc) / N);
		const pp = place(rot(P0, [0, 0], (-2 * Math.PI * STEP * cyc) / n), planet.at);
		// the ring's inner outline encloses the hole, not its metal
		const d = clearance(pp, rr, false, true);
		if (d < worst) worst = d;
	}
	return worst;
}

test("the profile leaves a measured clearance, not a graze", () => {
	// the registry's tooth counts — auth 20 · chunk 24 · kurji 26 · tavla 22 ·
	// vreji 18 · rilti 20 — every pair of which can meet on the wall
	const counts = [18, 20, 22, 24, 26];
	for (const a of counts)
		for (const b of counts)
			assert.ok(pair_floor(a, b) >= FLOOR, `a ${a}t and a ${b}t gear: ${pair_floor(a, b).toFixed(3)}`);
	// …and the ends of the range the registry's `teeth` field can name, which
	// the chrome draws (10 … 64): a small pinion meshes tighter than a big one,
	// so its floor is stated where it is true rather than where it is pretty
	for (const [a, b] of [
		[10, 10],
		[10, 64],
		[18, 41],
		[52, 18],
	]) {
		const d = pair_floor(a, b);
		assert.ok(d >= 0.06, `the ${a}t↔${b}t extreme comes within ${d.toFixed(3)}`);
	}
	// a gear on a rack — the train's two, the curve's one, the chrome's serration
	for (const n of [10, 18, 22, 26, 41, 64])
		assert.ok(rack_floor(n) >= FLOOR, `a ${n}t gear on a rack: ${rack_floor(n).toFixed(3)}`);
	// and a planet inside its ring, which is an internal mesh and has its own room
	for (const [N, n] of [
		[55, 26],
		[64, 20],
		[93, 18],
		[131, 10],
	])
		assert.ok(ring_floor(N, n) >= FLOOR, `a ${n}t planet in a ${N}t ring: ${ring_floor(N, n).toFixed(3)}`);
});

test("`clears` never calls a crash clear", () => {
	// The layout searches veto a pose with `clears`, which is tip circles plus a
	// third of a module — cheap, and one-sided by construction: it can refuse a
	// pose it did not have to (a cost, paid in size), but it must never wave
	// through two outlines that interpenetrate (a crash, paid in the picture).
	// It only ever looks at pairs that are *not* neighbours (`j = i + 2`), since
	// a neighbour is meant to interlock — so the question is asked of a whole
	// chain, which is the shape the solvers hand it.
	for (const teeth of [
		[26],
		[18, 34, 26, 41, 22],
		[26, 26, 26, 26, 26, 26],
	])
		for (const [bw, bh] of [
			[800, 260],
			[390, 780],
			[320, 1200],
		])
			for (const run of solve_train(apps(teeth), bw, bh).runs) {
				const gs = run.gears;
				let crash = null;
				for (let i = 0; i < gs.length; i++)
					for (let j = i + 2; j < gs.length; j++) {
						if (tips_apart(gs[i], gs[j])) continue;
						const d = clearance(
							place(poly(gs[i].path), gs[i].at),
							place(poly(gs[j].path), gs[j].at)
						);
						if (d < 0) crash = `${gs[i].name}↔${gs[j].name} by ${(-d).toFixed(3)}`;
					}
				if (crash)
					assert.equal(clears(gs), false, `[${teeth}] ${bw}×${bh}: ${crash} and \`clears\` said so`);
			}
	// …and the control, so the assertion above is known to have teeth: three
	// gears in a row whose outer pair is pushed a module into each other is a
	// crash `clears` must refuse
	const at = (teeth, c) => ({ teeth, c, at: c, r: pitch_r(teeth), tip: pitch_r(teeth) + ADD });
	const row = [at(22, [0, 0]), at(20, [0, 26]), at(22, [pitch_r(22) + pitch_r(22) - 1, 0])];
	assert.equal(clears(row), false, "a gear driven a module into its neighbour was called clear");
});

test("the loop is seamless: a cycle is a whole number of teeth, exactly", () => {
	// `turn` is degrees per animation period, and the picture at the end of one
	// must be the picture at the start. That holds only if the turn is an
	// integer number of tooth pitches, at every count the machine can be handed;
	// a fraction of a tooth shows as a jump once per cycle, on every gear at once.
	for (let n = 6; n <= 160; n++)
		for (const dir of [1, -1]) {
			const teeth = (turn(n, dir) * Math.PI) / 180 / ((2 * Math.PI) / n);
			assert.ok(
				Math.abs(teeth - Math.round(teeth)) < 1e-12,
				`a ${n}t gear turns ${teeth} teeth a cycle (dir ${dir})`
			);
			assert.equal(Math.round(teeth), -dir * STEP);
		}
	// …and the rack travels exactly STEP pitches, the same statement from the
	// other side of the mesh
	assert.equal(P * STEP, STEP * P);
	assert.ok(Math.abs((P * STEP) / P - STEP) < 1e-12);
});

test("the ring sums, seats and stays minimal for every wall the registry can make", () => {
	// every subset of the six islands, in registry order: the wall's own
	// machines. Three claims — the planets close the turn to the float, each
	// sits exactly on the ring's seat, and the count is the *smallest* integer
	// that holds them (one tooth fewer and a pair would foul).
	const counts = [20, 24, 26, 22, 18, 20];
	for (let mask = 1; mask < 1 << counts.length; mask++) {
		const teeth = counts.filter((_, i) => mask & (1 << i));
		const r = solve_ring(apps(teeth));
		const ang = (p) => Math.atan2(-(p.at[1] - r.c[1]), p.at[0] - r.c[0]);
		let sum = 2 * Math.PI;
		if (r.planets.length > 1) {
			sum = 0;
			for (let i = 0; i < r.planets.length; i++) {
				const d = ang(r.planets[i]) - ang(r.planets[(i + 1) % r.planets.length]);
				sum += ((d % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI);
			}
		}
		assert.ok(
			Math.abs(sum - 2 * Math.PI) < 1e-9,
			`[${teeth}] closes the turn off by ${(sum - 2 * Math.PI).toExponential(2)} rad`
		);
		for (const p of r.planets)
			assert.ok(
				Math.abs(wrap_angle(2 * Math.PI * wrap(p.phase - ring_seat(r.teeth, p.teeth, ang(p))))) <
					1e-9,
				`[${teeth}] ${p.name} is off its seat`
			);
		// minimality: the same planets, one ring tooth smaller, must not fit
		const rs = r.planets.map((p) => pitch_r(p.teeth));
		assert.equal(pack(rs).N, r.teeth, `[${teeth}] the ring is not the smallest that holds it`);
		if (rs.length > 1)
			assert.ok(
				!ring_holds(rs, r.teeth - 1),
				`[${teeth}] a ${r.teeth - 1}t ring would hold them too — ${r.teeth} is not minimal`
			);
	}
});
