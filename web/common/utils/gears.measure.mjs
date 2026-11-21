/**
 * The gear machine, measured. Not a test — a report (`node --test` never sees
 * it, it is not named `*.test.js`). `gears.test.js` asserts what must hold;
 * this prints *how much room* is left and *how far off* each invariant stands,
 * which is the number a tolerance has to be chosen from rather than guessed at.
 *
 *   node common/utils/gears.measure.mjs [--frames N] [--ms N]
 *
 * Per solver: the minimum clearance between every meshing pair of outlines
 * over a whole animation cycle (≤ 0 = they interpenetrate), the worst residual
 * on each seat equation in radians of tooth phase, the loop's seamlessness,
 * the ring's tooth sum and its minimality, `clears` against the polygon oracle
 * both ways, and the solve time of `solve_machine` across the wall's boxes.
 */
import {
	solve_ring,
	solve_train,
	solve_curve,
	solve_machine,
	pitch_r,
	wrap,
	wrap_angle,
	rack_seat,
	ring_seat,
	mesh_phase,
	clears,
	pack,
	turn,
	P,
	STEP,
	ADD,
	SPACE,
} from "./gears.js";
import { poly, rot, place, apps } from "./mesh_oracle.js";

const arg = (name, d) => {
	const i = process.argv.indexOf(`--${name}`);
	return i > 0 ? Number(process.argv[i + 1]) : d;
};
const FRAMES = arg("frames", 96);
const MS = arg("ms", 41);

// ── the measurement itself ──────────────────────────────────────────────────

const point_seg = (p, q, r) => {
	const [vx, vy] = [r[0] - q[0], r[1] - q[1]];
	const [wx, wy] = [p[0] - q[0], p[1] - q[1]];
	const L = vx * vx + vy * vy;
	const t = L ? Math.max(0, Math.min(1, (wx * vx + wy * vy) / L)) : 0;
	return Math.hypot(p[0] - (q[0] + vx * t), p[1] - (q[1] + vy * t));
};

/** is `p` inside the closed polygon `pts`? */
const inside = (p, pts) => {
	let n = false;
	for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
		const [xi, yi] = pts[i];
		const [xj, yj] = pts[j];
		if (yi > p[1] !== yj > p[1] && p[0] < ((xj - xi) * (p[1] - yi)) / (yj - yi) + xi)
			n = !n;
	}
	return n;
};

const edge_dist = (p, B) => {
	let b = Infinity;
	for (let j = 0; j < B.length; j++) {
		const d = point_seg(p, B[j], B[(j + 1) % B.length]);
		if (d < b) b = d;
	}
	return b;
};

/**
 * The signed distance between two outlines: positive apart, **negative the
 * depth of the deepest interpenetration**. A shallow crossing of two nearly
 * parallel outlines is exactly what a tooth mesh does wrong, and `overlap`'s
 * yes/no throws the depth away — this keeps it, so a profile can be tuned
 * against a number instead of a verdict.
 */
function signed(A, B) {
	let depth = 0;
	for (const p of A) if (inside(p, B)) depth = Math.max(depth, edge_dist(p, B));
	for (const p of B) if (inside(p, A)) depth = Math.max(depth, edge_dist(p, A));
	if (depth > 0) return -depth;
	let apart = Infinity;
	for (let i = 0; i < A.length; i++) {
		const p = A[i];
		const d = edge_dist(p, B);
		if (d < apart) apart = d;
	}
	return apart;
}

const fmt = (v) => (v === 0 ? "0" : v.toExponential(2));
let FAILS = 0;
/**
 * The plain distance between two outlines — 0 where they cross. For the
 * *ring*, whose inner outline encloses the air inside the annulus rather than
 * its metal, the point-in-polygon half of `signed` means the opposite, so
 * neighbouring planet-to-ring pairs are measured with this and everything
 * solid-to-solid with `signed`.
 */
function dist(A, B) {
	let best = Infinity;
	for (let i = 0; i < A.length; i++) {
		const p = A[i];
		const p2 = A[(i + 1) % A.length];
		for (let j = 0; j < B.length; j++) {
			const q = B[j];
			const q2 = B[(j + 1) % B.length];
			const o = (u, v, w) =>
				(v[1] - u[1]) * (w[0] - v[0]) - (v[0] - u[0]) * (w[1] - v[1]);
			if (o(p, p2, q) * o(p, p2, q2) < 0 && o(q, q2, p) * o(q, q2, p2) < 0) return 0;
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

/** the smallest clearance any meshing pair ever has, over a cycle */
function pair_min(one, two, label, f = signed) {
	let worst = Infinity;
	for (let k = 0; k < FRAMES; k++) {
		const s = k / FRAMES; // one whole cycle, as the component's phase runs
		const d = f(one(s), two(s));
		if (d < worst) worst = d;
	}
	if (!(worst > 0)) {
		FAILS++;
		console.log(`  !! ${label}: ${fmt(worst)}`);
	}
	return worst;
}

// a solved gear, `cyc` of a cycle into the animation, then placed: a cycle is
// `STEP` teeth for every gear at once (`turn`), so the spin is STEP·cyc teeth
const spun = (g, pts, cyc) =>
	place(rot(pts, [0, 0], (-2 * Math.PI * STEP * cyc * (g.dir ?? 1)) / g.teeth), g.at);
const slid = (pts, dy) => place(pts, [0, dy]);
const ring_poly = (r) => poly(r.path.slice(r.path.lastIndexOf("M")));
const ring_spun = (r, pts, cyc) =>
	place(rot(pts, [0, 0], (-2 * Math.PI * STEP * cyc) / r.teeth), r.c);
const poly_of = (g) => poly(g.path);

/** the worst phase residual of a meshing pair, in radians of tooth phase */
const mesh_res = (a, b) => {
	const bear = Math.atan2(-(b.at[1] - a.at[1]), b.at[0] - a.at[0]);
	const want = mesh_phase(a.phase, a.teeth, b.teeth, bear);
	return Math.abs(wrap_angle(2 * Math.PI * wrap(b.phase - want)));
};

const rows = [];
const row = (what, clear, phase, note) => rows.push({ what, clear, phase, note });

// ── the ring ───────────────────────────────────────────────────────────────
console.log("\n── the ring ──");
const CASES = [
	[26],
	[26, 26],
	[26, 26, 26],
	[18, 34, 26, 41, 22],
	[52, 18, 18, 18, 18, 18, 18],
	[10, 64],
];
for (const teeth of CASES) {
	const r = solve_ring(apps(teeth));
	const ring = ring_poly(r);
	const ps = r.planets.map((p) => ({ ...p, poly: poly_of(p), spun: spun.bind(null) }));
	let worst = Infinity;
	r.planets.forEach((p, i) => {
		worst = Math.min(
			worst,
			pair_min(
				(s) => ring_spun(r, ring, s),
				(s) => spun(ps[i], ps[i].poly, s),
				`ring [${teeth}] planet${i}↔ring`,
				dist
			)
		);
	});
	for (let i = 0; i < r.planets.length; i++) {
		const j = (i + 1) % r.planets.length;
		if (j === i) continue;
		const d = Math.hypot(ps[i].at[0] - ps[j].at[0], ps[i].at[1] - ps[j].at[1]);
		if (d >= ps[i].tip + ps[j].tip) continue; // never approaches: containment
		worst = Math.min(
			worst,
			pair_min(
				(s) => spun(ps[i], ps[i].poly, s),
				(s) => spun(ps[j], ps[j].poly, s),
				`ring [${teeth}] planet${i}↔${j}`
			)
		);
	}
	let phase = 0;
	const ang = (x) => Math.atan2(-(x.at[1] - r.c[1]), x.at[0] - r.c[0]);
	for (const p of r.planets)
		phase = Math.max(
			phase,
			Math.abs(wrap_angle(2 * Math.PI * wrap(p.phase - ring_seat(r.teeth, p.teeth, ang(p)))))
		);
	let sum = 0;
	if (r.planets.length < 2) sum = 2 * Math.PI;
	else
		for (let i = 0; i < r.planets.length; i++) {
			const j = (i + 1) % r.planets.length;
			sum +=
				(((ang(r.planets[i]) - ang(r.planets[j])) % (2 * Math.PI)) + 2 * Math.PI) %
				(2 * Math.PI);
		}
	const sumerr = Math.abs(sum - 2 * Math.PI);
	const minimal = pack(r.planets.map((p) => p.r)).N === r.teeth;
	if (phase > 1e-9) FAILS++;
	row(
		`ring [${teeth.join(",")}] N=${r.teeth}`,
		worst,
		phase,
		`Σgaps−2π ${sumerr.toExponential(1)} rad · minimal ${minimal} · hole ${r.hole.toFixed(2)}`
	);
}

// ── the train ──────────────────────────────────────────────────────────────
console.log("\n── the train ──");
const BOXES = [
	[800, 260],
	[760, 520],
	[390, 780],
	[500, 500],
	[320, 1200],
];
for (const teeth of [[26], [26, 26, 26], [18, 34, 26, 41, 22], [26, 26, 26, 26, 26, 26]]) {
	for (const [bw, bh] of BOXES) {
		const t = solve_train(apps(teeth), bw, bh);
		const [L, R] = [poly(t.left), poly(t.right)];
		let worst = Infinity;
		let phase = 0;
		for (const run of t.runs) {
			const gs = run.gears.map((g) => ({ ...g, poly: poly_of(g) }));
			const [drive, dslide] = run.anchor === "left" ? [L, t.left_slide] : [R, t.right_slide];
			worst = Math.min(
				worst,
				pair_min(
					(s) => slid(drive, dslide * s),
					(s) => spun(gs[0], gs[0].poly, s),
					`train ${bw}×${bh} ${run.anchor}rack↔head`
				)
			);
			if (run.both) {
				const k = run.rider ?? gs.length - 1;
				worst = Math.min(
					worst,
					pair_min(
						(s) => slid(R, t.right_slide * s),
						(s) => spun(gs[k], gs[k].poly, s),
						`train ${bw}×${bh} rightrack↔rider`
					)
				);
			}
			for (let i = 0; i + 1 < gs.length; i++) {
				worst = Math.min(
					worst,
					pair_min(
						(s) => spun(gs[i], gs[i].poly, s),
						(s) => spun(gs[i + 1], gs[i + 1].poly, s),
						`train ${bw}×${bh} ${i}↔${i + 1}`
					)
				);
				phase = Math.max(phase, mesh_res(gs[i], gs[i + 1]));
			}
		}
		if (phase > 1e-9) FAILS++;
		row(`train [${teeth.length}] ${bw}×${bh}`, worst, phase, `${t.rows} row(s) · ${t.runs.length} run(s)`);
	}
}

// ── the curve ──────────────────────────────────────────────────────────────
console.log("\n── the curve ──");
for (const side of ["right", "left"])
	for (const teeth of [[26, 26, 26, 26], [18, 34, 26, 41, 22], [26, 26, 26, 26, 26, 26]])
		for (const [bw, bh] of [
			[390, 780],
			[320, 1200],
			[500, 500],
		]) {
			const c = solve_curve(apps(teeth), bw, bh, { side });
			if (!c) continue;
			const R = poly(c.rack);
			const gs = c.gears.map((g) => ({ ...g, poly: poly_of(g) }));
			let worst = pair_min(
				(s) => slid(R, c.rack_slide * s),
				(s) => spun(gs[0], gs[0].poly, s),
				`curve ${side} rack↔head`
			);
			let phase = 0;
			for (let i = 0; i + 1 < gs.length; i++) {
				worst = Math.min(
					worst,
					pair_min(
						(s) => spun(gs[i], gs[i].poly, s),
						(s) => spun(gs[i + 1], gs[i + 1].poly, s),
						`curve ${side} ${i}↔${i + 1}`
					)
				);
				phase = Math.max(phase, mesh_res(gs[i], gs[i + 1]));
			}
			if (phase > 1e-9) FAILS++;
			row(`curve ${side} [${teeth.length}] ${bw}×${bh}`, worst, phase, `${c.vb.map((v) => v.toFixed(0))}`);
		}

// ── the loop, and `clears` ─────────────────────────────────────────────────
console.log("\n── the loop ──");
let seam = 0;
for (let n = 6; n <= 120; n++)
	for (const dir of [1, -1]) {
		// how many teeth of turn a cycle is, and how far off an integer
		const k = (turn(n, dir) * Math.PI) / 180 / (2 * Math.PI / n);
		seam = Math.max(seam, Math.abs(k - Math.round(k)) * ((2 * Math.PI) / n));
	}
const rack_seam = Math.abs((P * STEP) / P - STEP);
console.log(`  worst seamlessness error: ${seam.toExponential(2)} rad of tooth phase`);
console.log(`  rack travel per cycle: ${STEP} pitches exactly (${rack_seam.toExponential(2)} off)`);
if (seam > 1e-12) FAILS++;

// `clears` is the layout search's cheap veto: tip circles plus 0.3. Truthful
// means it never says "clear" about a pair that really crashes (a false
// negative — the dangerous direction) — and a false positive only costs a
// layout, which is worth knowing the size of.
let crash = 0;
let missed = 0;
let spare = 0;
for (const teeth of CASES) {
	const t = solve_train(apps(teeth), 500, 500);
	const flat = t.runs.flatMap((r) => r.gears);
	for (let i = 0; i < flat.length; i++)
		for (let j = i + 1; j < flat.length; j++) {
			const real = signed(place(poly_of(flat[i]), flat[i].at), spun(flat[j], poly_of(flat[j]), 0)) < 0;
			const said = !clears([flat[i], flat[j]]);
			if (real) crash++;
			if (real && !said) missed++;
			if (!real && said) spare++;
		}
}
console.log(
	`  clears: ${crash} real crash(es) found, ${missed} missed, ${spare} pair(s) vetoed that were clear`
);
if (missed) FAILS++;

// ── the machine, timed ─────────────────────────────────────────────────────
console.log("\n── solve_machine, ms (median of " + MS + ") ──");
const WALL = [
	["auth", 20],
	["chunk", 24],
	["kurji", 26],
	["tavla", 22],
	["vreji", 18],
	["rilti", 20],
].map(([name, teeth]) => ({ name, label: name, teeth, hue: 0, dir: 1 }));
const VIEWS = [
	[640, 332.8],
	[640, 640],
	[390, 320],
	[640, 564],
	[1000, 564],
	[1600, 564],
	[390, 780],
	[1440, 900],
];
const median = (a) => a.slice().sort((x, y) => x - y)[a.length >> 1];
let total = 0;
for (const [w, h] of VIEWS) {
	for (const narrow of [false, true]) {
		const times = [];
		let pose = "";
		for (let i = 0; i < MS; i++) {
			const t0 = performance.now();
			const m = solve_machine(WALL, { w, h, narrow });
			times.push(performance.now() - t0);
			pose = m.pose;
		}
		const ms = median(times);
		total += ms;
		console.log(
			`  ${String(w).padStart(5)}×${String(Math.round(h)).padEnd(4)} ${narrow ? "narrow" : "wide  "} ${pose.padEnd(6)} ${ms.toFixed(3)} ms`
		);
	}
}
console.log(`  total ${total.toFixed(2)} ms over ${VIEWS.length * 2} solves`);

// ── the table ──────────────────────────────────────────────────────────────
console.log("\n── the numbers ──");
const w = (s, n) => String(s).padEnd(n);
console.log(w("solve", 34) + w("min clearance", 15) + w("phase err (rad)", 17) + "note");
for (const r of rows)
	console.log(
		w(r.what, 34) + w(fmt(r.clear), 15) + w(r.phase.toExponential(1), 17) + (r.note ?? "")
	);
console.log(
	`\n${FAILS} measurement(s) at or past the floor.` + (FAILS ? "  ← look above" : "  all clear")
);
