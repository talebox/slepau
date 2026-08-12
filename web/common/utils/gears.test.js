import { test } from "node:test";
import assert from "node:assert";
import { solve_ring, solve_train, P, STEP, pitch_r, ADD, PAD } from "./gears.js";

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
