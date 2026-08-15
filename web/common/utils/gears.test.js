import { test } from "node:test";
import assert from "node:assert";
import {
	solve_ring,
	solve_train,
	solve_curve,
	gear,
	rack_h,
	seat_h,
	P,
	STEP,
	pitch_r,
	ADD,
	DED,
	PAD,
} from "./gears.js";

/**
 * Gears either interlock or they don't, and that is decidable — so decide it
 * rather than eyeballing it. Every path `gears.js` emits is M/L/z only, so we
 * turn the meshing pairs back into polygons, spin them through a whole
 * animation cycle, and assert no two outlines ever touch.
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
const slide = (pts, dy) => pts.map(([x, y]) => [x, y + dy]);
const slide_x = (pts, dx) => pts.map(([x, y]) => [x + dx, y]);
// paths are centred on their own origin; `at` places them (as the svg does)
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

/**
 * `inv` flips a polygon's sense: a ring gear's outline encloses the *air*
 * inside the annulus, so its material is everything the outline excludes.
 */
function overlap(A, B, invA = false, invB = false) {
	for (const p of A) if (inside(p, B) !== invB) return p;
	for (const p of B) if (inside(p, A) !== invA) return p;
	for (let i = 0; i < A.length; i++)
		for (let j = 0; j < B.length; j++)
			if (crosses(A[i], A[(i + 1) % A.length], B[j], B[(j + 1) % B.length]))
				return A[i];
	return null;
}

const FRAMES = 12;
const CASES = [
	[26],
	[26, 26],
	[26, 26, 26],
	[26, 26, 26, 26],
	[18, 34, 26, 41, 22], // islands of wildly different size
	[26, 26, 26, 26, 26, 26],
	[10, 64], // the size clamps, meshed against each other
];
const apps = (teeth) => teeth.map((t, i) => ({ name: `g${i}`, teeth: t }));

for (const teeth of CASES) {
	test(`planetary [${teeth}] meshes`, () => {
		const r = solve_ring(apps(teeth));
		const ring = poly(r.path.slice(r.path.lastIndexOf("M")));
		const ps = r.planets.map((p) => ({ ...p, poly: poly(p.path) }));
		for (let f = 0; f < FRAMES; f++) {
			const s = (STEP * f) / FRAMES;
			const rr = place(rot(ring, [0, 0], (-2 * Math.PI * s) / r.teeth), r.c);
			const spun = ps.map((p) =>
				place(rot(p.poly, [0, 0], (-2 * Math.PI * s) / p.teeth), p.at)
			);
			spun.forEach((pp, i) => {
				assert.equal(overlap(rr, pp, true, false), null, `ring↔planet${i} f${f}`);
				if (spun.length > 1) {
					const j = (i + 1) % spun.length;
					assert.equal(overlap(pp, spun[j]), null, `planet${i}↔planet${j} f${f}`);
				}
			});
		}
	});

	// every box shape the search can be handed: a wide strip, a laptop, a
	// phone, a square. Each picks a different fold, so each is a different
	// chain and has to mesh on its own.
	for (const [bw, bh] of [
		[800, 260],
		[760, 520],
		[390, 780],
		[500, 500],
		[320, 1200],
	]) {
		test(`train [${teeth}] meshes in ${bw}×${bh}`, () => {
			const t = solve_train(apps(teeth), bw, bh);
			const L = poly(t.left);
			const R = poly(t.right);
			const runs = t.runs.map((r) => ({
				...r,
				gears: r.gears.map((g) => ({ ...g, poly: poly(g.path) })),
			}));
			for (let f = 0; f < FRAMES; f++) {
				const s = f / FRAMES;
				const all = [];
				runs.forEach((r, ri) => {
					const spun = r.gears.map((g) =>
						place(rot(g.poly, [0, 0], (-2 * Math.PI * STEP * s * g.dir) / g.teeth), g.at)
					);
					// the rack that drives this row…
					const [drive, dslide] =
						r.anchor === "left" ? [L, t.left_slide] : [R, t.right_slide];
					assert.equal(
						overlap(slide(drive, dslide * s), spun[0]),
						null,
						`row${ri} ${r.anchor} rack↔first f${f}`
					);
					// …and, when it reaches both, the far one too — at the chain's
					// appointed rider, or a lone row's tail
					if (r.both)
						assert.equal(
							overlap(
								slide(R, t.right_slide * s),
								spun[r.rider ?? spun.length - 1]
							),
							null,
							`row${ri} right rack↔rider f${f}`
						);
					for (let i = 0; i + 1 < spun.length; i++)
						assert.equal(overlap(spun[i], spun[i + 1]), null, `row${ri} ${i}↔${i + 1} f${f}`);
					all.push(...spun);
				});
				// nothing that isn't a neighbour may touch — not across a row, and
				// not between rows, which is what caps the fold and spaces the stack
				const nb = new Set();
				let at = 0;
				for (const r of runs) {
					for (let i = 0; i + 1 < r.gears.length; i++) nb.add(`${at + i},${at + i + 1}`);
					at += r.gears.length;
				}
				for (let i = 0; i < all.length; i++)
					for (let j = i + 1; j < all.length; j++)
						if (!nb.has(`${i},${j}`))
							assert.equal(overlap(all[i], all[j]), null, `${i}↔${j} f${f}`);
			}
		});
	}
}

// The overlay's narrow pose: one rack and a chain hung off it along a curve.
// The shape is an *input* here, which is only allowed because there is one
// driver — so the thing to prove is that a hand-drawn curve really does leave
// the teeth meshed, at every frame, the same way the solved layouts do.
for (const teeth of CASES) {
	for (const [bw, bh] of [
		[390, 780],
		[320, 1200],
		[500, 500],
	]) {
		test(`curve [${teeth}] meshes in ${bw}×${bh}`, () => {
			const c = solve_curve(apps(teeth), bw, bh);
			if (!c) return; // it declined; the caller takes the train
			const R = poly(c.rack);
			const gs = c.gears.map((g) => ({ ...g, poly: poly(g.path) }));
			for (let f = 0; f < FRAMES; f++) {
				const s = f / FRAMES;
				const spun = gs.map((g) =>
					place(rot(g.poly, [0, 0], (-2 * Math.PI * STEP * s * g.dir) / g.teeth), g.at)
				);
				// the rack up the right edge drives the head, and only the head
				assert.equal(
					overlap(slide(R, c.rack_slide * s), spun[0]),
					null,
					`rack↔head f${f}`
				);
				for (let i = 0; i + 1 < spun.length; i++)
					assert.equal(overlap(spun[i], spun[i + 1]), null, `${i}↔${i + 1} f${f}`);
				// …and the curvature floor: nothing but neighbours may touch
				for (let i = 0; i < spun.length; i++)
					for (let j = i + 2; j < spun.length; j++)
						assert.equal(overlap(spun[i], spun[j]), null, `${i}↔${j} f${f}`);
			}
		});
	}
}

test("every gear on the curve sits exactly on it, a link apart", () => {
	const c = solve_curve(apps([18, 34, 26, 41, 22]), 390, 780);
	assert.ok(c, "five islands fit a phone");
	for (let i = 0; i + 1 < c.gears.length; i++) {
		const [a, b] = [c.gears[i], c.gears[i + 1]];
		assert.ok(
			Math.abs(Math.hypot(b.at[0] - a.at[0], b.at[1] - a.at[1]) - (a.r + b.r)) < 1e-6,
			`link ${i} is off the pitch`
		);
	}
	// The head is your gear, seated on the rack up the right edge — the corner
	// a thumb is already in, and the one the entrance leads from.
	const head = c.gears[0];
	assert.ok(
		Math.abs(head.at[0] - (c.vb[0] - DED - head.r)) < 1e-9,
		"the head is off its seat on the rack"
	);
	// …and the chain climbs away from it, towards the far corner
	const tail = c.gears[c.gears.length - 1];
	assert.ok(tail.at[1] < head.at[1], "the curve runs bottom-right to top-…");
	assert.ok(tail.at[0] < head.at[0], "…left");
});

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

test("on the curve every gear off the rack has somewhere to go", () => {
	// The train's finding, escaped (docs/ui/chrome.md). Between two racks a
	// gear is hemmed on both sides and comes back pinned; a curve that leaves
	// its rack has daylight on the outside of every bend, so the disengage —
	// the vocabulary the whole machine says "unsaved" in — is available again.
	// The head keeps one foot on the rack whatever the shape, so it is the one
	// seat that may still pin.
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
			const c = solve_curve(apps(teeth), bw, bh);
			assert.ok(c, `[${teeth}] fits ${bw}×${bh}`);
			c.gears.forEach((g, i) => {
				const where = `[${teeth}] ${bw}×${bh} ${g.name}`;
				// the head is the one seat that can still be pinned: its rack spans
				// the whole width, so its only escape is off the rack — and whether
				// that is into its neighbour is the *curve's* call, not geometry's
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
	const run = (shape) => solve_curve(apps([26, 26, 26, 26]), 390, 780, { shape });
	const hug = run([
		[null, 0.94],
		[1.0, 0.6],
		[1.0, 0.3],
		[0.06, 0.06],
	]);
	assert.ok(
		hug.gears.slice(1, -1).some((g) => g.retract.d === 0),
		"a chain up the rack's face is hemmed against it, like the train's"
	);
	// …and the shipped shape, which goes somewhere, keeps all of them
	assert.ok(
		run(undefined)
			.gears.slice(1)
			.every((g) => g.retract.d > 0),
		"a curve that leaves the rack keeps the disengage"
	);
});

test("the curve is a pure function of the machine", () => {
	const a = solve_curve(apps([18, 34, 26]), 390, 780);
	const b = solve_curve(apps([18, 34, 26]), 390, 780);
	assert.deepEqual(
		a.gears.map((g) => g.at),
		b.gears.map((g) => g.at)
	);
	assert.equal(a.rack, b.rack);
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

test("the train's links are exactly centre-distance long", () => {
	for (const [bw, bh] of [
		[900, 240],
		[500, 500],
		[300, 900],
	]) {
		const t = solve_train(apps([18, 34, 26, 41, 22]), bw, bh);
		for (const r of t.runs)
			for (let i = 0; i + 1 < r.gears.length; i++) {
				const [a, b] = [r.gears[i], r.gears[i + 1]];
				assert.ok(
					Math.abs(Math.hypot(b.at[0] - a.at[0], b.at[1] - a.at[1]) - (a.r + b.r)) < 1e-9,
					`link ${i} is off the pitch at ${bw}×${bh}`
				);
			}
	}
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

test("planets sit exactly ring-radius minus their own from the centre", () => {
	const r = solve_ring(apps([18, 34, 26, 41]));
	const R = pitch_r(r.teeth);
	for (const p of r.planets)
		assert.ok(
			Math.abs(Math.hypot(p.at[0] - r.c[0], p.at[1] - r.c[1]) - (R - p.r)) < 1e-9,
			`${p.name} is off its orbit`
		);
});

test("the layout is a pure function of the machine", () => {
	// docs/ui/federation.md's rule, and the same one applies here: the same
	// input must always draw the same picture, or motion means nothing.
	const a = solve_train(apps([18, 34, 26]), 390, 780);
	const b = solve_train(apps([18, 34, 26]), 390, 780);
	assert.deepEqual(a.gears.map((g) => g.at), b.gears.map((g) => g.at));
	assert.equal(a.left, b.left);
	assert.equal(solve_ring(apps([18, 34, 26])).path, solve_ring(apps([18, 34, 26])).path);
});

test("a bigger island gets a bigger gear, and the ring makes room", () => {
	const small = solve_ring(apps([26, 26, 26, 26]));
	const big = solve_ring(apps([26, 26, 52, 26]));
	assert.ok(big.planets[2].r > small.planets[2].r, "the grown island grew");
	assert.ok(big.teeth > small.teeth, "the ring widened to hold it");
});

/**
 * The chrome's own mesh (docs/ui/chrome.md): one gear riding one horizontal
 * rack. Two claims, and they are different claims — that the seat equation is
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
				overlap(
					rk,
					place(rot(base, [0, 0], (-2 * Math.PI * x) / (P * teeth)), [x, y + r])
				),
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

/**
 * The disengage is only worth anything if it *is* disengaged — a gear that
 * drops "out of mesh" and still overlaps a tooth is a rendering bug wearing an
 * alarm's clothes. The solved distance already carries the visible gap, so this
 * renders it exactly as the machine does and expects daylight everywhere.
 *
 * `d = 0` is the pinned answer (a lone gear with a rack on each side) and is
 * skipped here — it is checked on its own below.
 */
test("a disengaged gear touches nothing it used to mesh", () => {
	const off = (g) => place(poly(g.path), [
		g.at[0] + g.retract.u[0] * g.retract.d,
		g.at[1] + g.retract.u[1] * g.retract.d,
	]);

	for (const teeth of CASES) {
		const r = solve_ring(apps(teeth));
		const ring = place(poly(r.path.slice(r.path.lastIndexOf("M"))), r.c);
		r.planets.forEach((p, i) => {
			const out = off(p);
			assert.equal(overlap(ring, out, true, false), null, `ring [${teeth}] planet${i}`);
			r.planets.forEach((q, j) => {
				if (j !== i)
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
				const where = `train [${teeth}] ${bw}\u00d7${bh} gear${i}`;
				assert.equal(overlap(L, out), null, `${where} \u2194 left rack`);
				assert.equal(overlap(R, out), null, `${where} \u2194 right rack`);
				t.gears.forEach((o, j) => {
					if (j !== i)
						assert.equal(
							overlap(out, place(poly(o.path), o.at)),
							null,
							`${where} \u2194 gear${j}`
						);
				});
			});
		}
	}
});

test("the disengage is a hop off the bearing, never a trip across the machine", () => {
	// It has to read as "that one dropped out", not "that one left". Without the
	// bound the sweep will pass *through* a neighbour and report the daylight on
	// its far side, three radii away — a real gap, and the wrong picture.
	for (const [bw, bh] of [
		[900, 260],
		[390, 780],
		[500, 500],
	])
		for (const g of solve_train(apps([18, 34, 26, 41, 22]), bw, bh).gears)
			assert.ok(g.retract.d <= g.tip, `${g.name} hopped ${g.retract.d} at ${bw}\u00d7${bh}`);

	// The ring always has somewhere to put one, and it is the same short drop
	// for every planet — two tooth reaches and the visible gap, by construction.
	for (const g of solve_ring(apps([18, 34, 26, 41, 22])).planets) {
		assert.ok(g.retract.d > 0, `${g.name} can always fall into the ring's hole`);
		assert.ok(g.retract.d < g.tip, `${g.name} went further than a disengage`);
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

test("an empty machine doesn't throw", () => {
	assert.equal(solve_train([], 390, 780).gears.length, 0);
	assert.equal(solve_ring([]).planets.length, 0);
});

test("the box decides the rows: a strip is one, a tall box is many", () => {
	const four = apps([26, 26, 26, 26]);
	assert.equal(solve_train(four, 900, 240).rows, 1, "a wide strip lies flat");
	const tall = solve_train(four, 300, 1100);
	assert.ok(tall.rows > 1, "a tall box stacks rows");
	assert.ok(
		solve_train(four, 300, 1100).rows >= solve_train(four, 500, 500).rows,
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
