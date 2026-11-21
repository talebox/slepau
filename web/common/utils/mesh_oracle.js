/**
 * The tests' oracle (test-only; nothing ships this).
 *
 * Gears either interlock or they don't, and that is decidable — so decide it
 * rather than eyeballing it. Every path the solvers emit is M/L/z only, so
 * the meshing pairs can be turned back into polygons, spun through a whole
 * animation cycle, and checked: no two outlines may ever touch.
 * `gears.test.js` proves the layouts with it, `entrance.test.js` the way in.
 */

export const poly = (d) =>
	d
		.trim()
		.split(/(?=[MLZz])/)
		.map((s) => s.trim())
		.filter((s) => /^[ML]/.test(s))
		.map((s) => s.slice(1).trim().split(/[\s,]+/).map(Number));

export const rot = (pts, c, th) =>
	pts.map(([x, y]) => {
		const [dx, dy] = [x - c[0], y - c[1]];
		return [
			c[0] + dx * Math.cos(th) - dy * Math.sin(th),
			c[1] + dx * Math.sin(th) + dy * Math.cos(th),
		];
	});
export const slide = (pts, dy) => pts.map(([x, y]) => [x, y + dy]);
export const slide_x = (pts, dx) => pts.map(([x, y]) => [x + dx, y]);
/** paths are centred on their own origin; `at` places them (as the svg does) */
export const place = (pts, at) => pts.map(([x, y]) => [x + at[0], y + at[1]]);

/** a solved gear, `steps` teeth into its travel, standing where it stands */
export const spun = (g, steps, pts = poly(g.path)) =>
	place(rot(pts, [0, 0], (-2 * Math.PI * steps * (g.dir ?? 1)) / g.teeth), g.at);

/**
 * The css transform the component builds, as a polygon — optionally pulled in
 * by a hair (`shrink`), because the entrance's walk rides the crests *exactly*
 * tangent and touching is not overlapping: without it the oracle answers a
 * floating-point question about whether two curves meant to kiss happen to
 * kiss on a vertex.
 */
export const drawn = (g, at, spin, shrink = 0) =>
	place(
		rot(poly(g.path), [0, 0], (spin * Math.PI) / 180).map(([x, y]) => [
			x * (1 - shrink),
			y * (1 - shrink),
		]),
		at
	);

function inside(p, pts) {
	let n = false;
	for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
		const [xi, yi] = pts[i];
		const [xj, yj] = pts[j];
		if (yi > p[1] !== yj > p[1] && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi)
			n = !n;
	}
	return n;
}const crosses = (a, b, c, d) => {
	const o = (p, q, r) =>
		Math.sign((q[1] - p[1]) * (r[0] - q[0]) - (q[0] - p[0]) * (r[1] - q[1]));
	return o(a, b, c) !== o(a, b, d) && o(c, d, a) !== o(c, d, b);
};

const bbox = (pts) => {
	let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
	for (const [x, y] of pts) {
		if (x < x0) x0 = x;
		if (y < y0) y0 = y;
		if (x > x1) x1 = x;
		if (y > y1) y1 = y;
	}
	return [x0, y0, x1, y1];
};
const boxed = (p, b) => p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3];

/**
 * `inv` flips a polygon's sense: a ring gear's outline encloses the *air*
 * inside the annulus, so its material is everything the outline excludes.
 * Returns a point of the overlap, or null for daylight.
 *
 * The boxes are only ever a *shortcut to the same answer* — a point outside a
 * (non-inverted) polygon's box is outside the polygon, two segments whose
 * boxes don't meet don't cross — so nothing here trades exactness for speed.
 */
export function overlap(A, B, invA = false, invB = false) {
	const [bA, bB] = [bbox(A), bbox(B)];
	const apart =
		bA[2] < bB[0] || bB[2] < bA[0] || bA[3] < bB[1] || bB[3] < bA[1];
	if (apart && !invA && !invB) return null;
	const is_in = (p, pts, bb) => boxed(p, bb) && inside(p, pts);
	for (const p of A) if (is_in(p, B, bB) !== invB) return p;
	for (const p of B) if (is_in(p, A, bA) !== invA) return p;
	if (apart) return null; // material can't cross where the outlines don't reach
	for (let i = 0; i < A.length; i++) {
		const [a, a2] = [A[i], A[(i + 1) % A.length]];
		const [ax0, ax1] = a[0] < a2[0] ? [a[0], a2[0]] : [a2[0], a[0]];
		const [ay0, ay1] = a[1] < a2[1] ? [a[1], a2[1]] : [a2[1], a[1]];
		if (ax1 < bB[0] || ax0 > bB[2] || ay1 < bB[1] || ay0 > bB[3]) continue;
		for (let j = 0; j < B.length; j++) {
			const [c, c2] = [B[j], B[(j + 1) % B.length]];
			if (
				Math.max(c[0], c2[0]) < ax0 ||
				Math.min(c[0], c2[0]) > ax1 ||
				Math.max(c[1], c2[1]) < ay0 ||
				Math.min(c[1], c2[1]) > ay1
			)
				continue;
			if (crosses(a, a2, c, c2)) return a;
		}
	}
	return null;
}

/**
 * The containment theorem, usable as a verdict: a gear's outline lives inside
 * its tip circle by construction (ADD is the tooth's whole reach), so two
 * gears whose tip circles don't meet cannot overlap — no polygon work owed.
 * `d` shifts `a` (a disengaged gear is checked where it lands).
 */
export const tips_apart = (a, b, d = [0, 0]) =>
	Math.hypot(a.at[0] + d[0] - b.at[0], a.at[1] + d[1] - b.at[1]) >= a.tip + b.tip;

const point_seg = (p, q, r) => {
	const [vx, vy] = [r[0] - q[0], r[1] - q[1]];
	const [wx, wy] = [p[0] - q[0], p[1] - q[1]];
	const L = vx * vx + vy * vy;
	const t = L ? Math.max(0, Math.min(1, (wx * vx + wy * vy) / L)) : 0;
	return Math.hypot(p[0] - (q[0] + vx * t), p[1] - (q[1] + vy * t));
};

const edge_dist = (p, B, bound) => {
	let b = bound;
	for (let j = 0; j < B.length; j++) {
		const d = point_seg(p, B[j], B[(j + 1) % B.length]);
		if (d < b) b = d;
	}
	return b;
};

/**
 * **The measured tolerance**: how far apart two outlines are, positive, or how
 * deep they interpenetrate, negative. `overlap` answers yes/no about a pair
 * that is *meant* to interlock — a tooth sitting in a gap comes within a
 * tenth of a module of its neighbours, and "not overlapping" is no evidence
 * of anything. This is the number a profile is held to: `gears.test.js` floors
 * it over a whole animation cycle, for every pair of tooth counts the machine
 * can produce, so a tooth that grazes its partner is a red test rather than a
 * megapixel nobody looked at.
 *
 * Positive is the plain distance between the two closed outlines; negative is
 * the deepest a vertex of one reaches into the other, which is the honest size
 * of a shallow crossing. Two passes, coarse then fine: the coarse one seeds
 * the bound the fine one prunes with, so the cost is near the contact and not
 * the eleven teeth nobody is looking at.
 */
export function clearance(A, B, invA = false, invB = false) {
	let depth = 0;
	// `inv` is a ring gear's outline: it encloses the air inside the annulus,
	// so a point of the other outline "inside" it is the hole, not a crash.
	if (!invB) for (const p of A) if (inside(p, B)) depth = Math.max(depth, edge_dist(p, B, Infinity));
	if (!invA) for (const p of B) if (inside(p, A)) depth = Math.max(depth, edge_dist(p, A, Infinity));
	if (depth > 0) return -depth;
	const b = bbox(B);
	let best = Infinity;
	for (let i = 0; i < A.length; i += 6) {
		const d = edge_dist(A[i], B, best);
		if (d < best) best = d;
	}
	for (let i = 0; i < A.length; i++) {
		const p = A[i];
		const p2 = A[(i + 1) % A.length];
		if (
			Math.min(p[0], p2[0]) - best > b[2] ||
			Math.max(p[0], p2[0]) + best < b[0] ||
			Math.min(p[1], p2[1]) - best > b[3] ||
			Math.max(p[1], p2[1]) + best < b[1]
		)
			continue;
		for (let j = 0; j < B.length; j++) {
			const q = B[j];
			const q2 = B[(j + 1) % B.length];
			const o = (u, v, w) =>
				(v[1] - u[1]) * (w[0] - v[0]) - (v[0] - u[0]) * (w[1] - v[1]);
			if (o(p, p2, q) * o(p, p2, q2) < 0 && o(q, q2, p) * o(q, q2, p2) < 0) return 0;
			if (
				Math.max(q[0], q2[0]) + best < Math.min(p[0], p2[0]) ||
				Math.min(q[0], q2[0]) - best > Math.max(p[0], p2[0]) ||
				Math.max(q[1], q2[1]) + best < Math.min(p[1], p2[1]) ||
				Math.min(q[1], q2[1]) - best > Math.max(p[1], p2[1])
			)
				continue;
			const d = Math.min(
				point_seg(p, q, q2),
				point_seg(p2, q, q2),
				point_seg(q, p, p2),
				point_seg(q2, p, p2)
			);
			if (d < best) best = d;
		}
	}
	return best;
}

/** test machines: n islands from a list of tooth counts */
export const apps = (teeth) => teeth.map((t, i) => ({ name: `g${i}`, teeth: t }));
