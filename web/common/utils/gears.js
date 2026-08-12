/**
 * The gear machine, solved (docs/ui/plan.md, "The gears").
 *
 * `Gears.svelte` draws what this returns and owns nothing else. Everything
 * here is geometry, so it is testable — and `gears.test.js` does test it, by
 * turning the paths back into polygons and asserting that no two meshing
 * outlines ever overlap, through a whole animation cycle.
 *
 * Two gears mesh iff they share a *module* (pitch diameter ÷ teeth). We fix
 * the module at 1, which leaves a gear exactly one free parameter — its
 * tooth count. Radii, centres, tooth phases, speeds and rack travel are all
 * solved from that, so growing an island or adding one re-solves the picture
 * instead of breaking it. Units are module units; the caller scales.
 */
import { gear_path, polarToCartesian } from "./utils_svg.js";

export const M = 1; //     module — the one thing every gear must share
export const P = Math.PI * M; // one tooth, along any pitch line
export const ADD = 0.85; // tooth reach above the pitch line
export const DED = 1.05; // …and below it (deeper, so tips clear roots)
export const TOOTH = 0.6; // tooth width at the root, in pitch units
export const BACK = 1.4; // backing behind a rack's root line
export const RIM = 6; //   the ring's rim — wide enough to carry a name
export const PAD = 2.5; // breathing room inside the viewBox
export const STEP = 4; //  teeth travelled per cycle; the loop is seamless
export const SPACE = 1; // planet-to-planet gap, as a fraction of radius
export const FOLD = 78; // steepest fold a row will try, in degrees
export const ROWGAP = 1.2; // between stacked rows
export const REACH = 2 * ADD + 0.6; // a hanging row's far tip to the far rack
export const BOTH_BONUS = 0.12; // …worth this much size, see solve_train
const SPANS = 36; //       how finely we search the rack spacing

export const pitch_r = (n) => (M * n) / 2;
const wrap = (x) => x - Math.floor(x);
/** degrees turned per cycle, as css sees them. dir +1 = CCW on screen. */
const turn = (n, dir) => (-dir * 360 * STEP) / n;
/** label size that fits inside a gear of pitch radius r */
const fit = (r, s) => Math.min(r * 0.48, (2.4 * r) / Math.max(s.length, 1));

/**
 * A gear whose teeth *straddle* its pitch circle: root at r∓DED, tip at
 * r±DED. That is the whole reason teeth interlock instead of colliding — a
 * neighbour's tip lands in this one's root gap, not on its body.
 *
 * `phase` is the tooth-*centre* phase in pitch units; it is the single
 * unknown every meshing equation below solves for. `gear_path` counts its
 * offset from a tooth's leading edge, hence the −TOOTH/2.
 */
export function gear(n, phase, c, internal = false) {
	const s = internal ? -1 : 1;
	const root = pitch_r(n) - s * DED;
	return gear_path({
		radius: root,
		teeth: n,
		toothHeight: s * (ADD + DED),
		toothWidth: (TOOTH * 2 * Math.PI * root) / n,
		toothOffset: phase - TOOTH / 2,
		center: c,
	});
}

/**
 * A vertical rack — a gear of infinite radius. Teeth point along `dir`,
 * centres at y = P·(j + q). Drawn well past [y0, y1] so the travel loop
 * never shows an end.
 */
export function rack(x, dir, q, y0, y1) {
	const root = x - dir * DED;
	const tip = x + dir * ADD;
	const back = x - dir * (DED + BACK);
	const w = TOOTH * P;
	const over = (STEP + 2) * P;
	const [a, b] = [y0 - over, y1 + over];
	let d = `M ${back} ${a} L ${root} ${a}`;
	for (let j = Math.ceil(a / P - q); P * (j + q) - w / 2 < b; j++) {
		const c = P * (j + q);
		d += ` L ${root} ${c - w / 2} L ${tip} ${c - w / 4}`;
		d += ` L ${tip} ${c + w / 4} L ${root} ${c + w / 2}`;
	}
	return d + ` L ${root} ${b} L ${back} ${b} Z`;
}

/**
 * The smallest ring that still lets every planet clear its neighbours — so
 * adding an island, or growing one, widens the ring instead of overlapping
 * it.
 */
export function ring_teeth(rs) {
	const n = rs.length;
	const clears = (R) =>
		n < 2 ||
		rs.every((r, i) => {
			const o = rs[(i + 1) % n];
			const d = (2 * Math.PI) / n;
			const gap = Math.hypot(R - r - (R - o) * Math.cos(d), (R - o) * Math.sin(d));
			return gap >= r + o + SPACE * Math.max(r, o);
		});
	let N = Math.ceil(2 * (2 * Math.max(...rs) + 1.5));
	while (N < 800 && !clears(N / 2)) N++;
	return N;
}

/**
 * The planetary ring: app gears mesh *inside* the talebox ring.
 *
 * Internal mesh, so ring and planets turn the same way, at N_ring/N_planet.
 * With the ring's phase pinned at 0, a planet at bearing γ must sit at
 *
 *     p = ½ + (N_planet − N_ring)·γ/2π          (mod 1)
 *
 * which lands a ring tooth in a planet gap at every γ, for any tooth counts.
 * Nothing here is tuned by eye.
 *
 * `apps` is [{ name, label, teeth, … }]; every field is carried through.
 */
export function solve_ring(apps) {
	const rs = apps.map((a) => pitch_r(a.teeth));
	const N = ring_teeth(rs.length ? rs : [pitch_r(26)]);
	const R = pitch_r(N);
	const outer = R + DED + RIM;
	const size = 2 * (outer + PAD);
	const c = [size / 2, size / 2];
	const n = apps.length;

	const planets = apps.map((a, i) => {
		const g = Math.PI / 2 - (2 * Math.PI * i) / n; // from the top, clockwise
		const at = polarToCartesian(g, R - rs[i], c);
		const phase = wrap(0.5 + ((a.teeth - N) * g) / (2 * Math.PI));
		return {
			...a,
			r: rs[i],
			tip: rs[i] + ADD,
			at,
			phase,
			path: gear(a.teeth, phase, at),
			turn: turn(a.teeth, 1),
			font: fit(rs[i], a.label ?? a.name ?? ""),
		};
	});

	// the rim's name arcs, centred top and bottom. Both run left → right
	// across their side of the circle, so both read upright.
	const tr = R + DED + RIM / 2;
	const arc = (a0, a1, sweep) =>
		`M ${polarToCartesian(a0, tr, c).join(" ")} A ${tr} ${tr} 0 0 ${sweep} ` +
		polarToCartesian(a1, tr, c).join(" ");

	return {
		size,
		c,
		teeth: N,
		outer,
		// rim, then the inward teeth — wound the other way, so the middle is a
		// hole and not a disc
		path:
			`M ${c[0] - outer} ${c[1]} a ${outer} ${outer} 0 1 1 ${2 * outer} 0 ` +
			`a ${outer} ${outer} 0 1 1 ${-2 * outer} 0 z ${gear(N, 0, c, true)}`,
		turn: turn(N, 1),
		top: arc(Math.PI * 0.88, Math.PI * 0.12, 1),
		bottom: arc(Math.PI * 1.12, Math.PI * 1.88, 0),
		font: RIM * 0.62,
		// what the planets leave free in the middle — the centre label's box
		hole: R - 2 * Math.max(...rs, 0) - ADD,
		planets,
	};
}

/**
 * One row of meshing gears, folded at ±`th`, running towards `out` (+1 = to
 * the right, away from the left rack; −1 = the mirror).
 *
 * External mesh, so neighbours turn opposite ways, and each next gear follows
 * from the bearing β between the two centres:
 *
 *     p₊ = −p − ½ + (N + N₊)·β/2π + N₊/2        (mod 1)
 *
 * That holds at *any* β — which is the whole trick behind `solve_train`. The
 * fold is free, so the same row can lie flat or stack into a column and the
 * teeth stay meshed either way. Positions here are local: gear 0 at the
 * origin. Phases come later, once the row knows where it sits.
 */
function row(items, th, out) {
	const g = items.map((a) => ({
		...a,
		r: pitch_r(a.teeth),
		tip: pitch_r(a.teeth) + ADD,
	}));
	g[0].c = [0, 0];
	for (let i = 1; i < g.length; i++) {
		const d = g[i - 1].r + g[i].r;
		// the first fold goes *down*, so a row reads in order from the top and
		// the stack of rows reads in order too
		const fold = (i % 2 ? -1 : 1) * th;
		const b = out > 0 ? fold : Math.PI - fold; // mirrored for a right-hand row
		g[i].b = b;
		g[i].c = [g[i - 1].c[0] + d * Math.cos(b), g[i - 1].c[1] - d * Math.sin(b)];
	}
	g.out = out;
	return g;
}

/** total centre-to-centre length of a row's links */
const chain_len = (rs) => rs.slice(1).reduce((s, r, i) => s + rs[i] + r, 0);
const clamp = (x) => Math.max(-1, Math.min(1, x));

/** phase and direction, once gear 0's are known */
function wind(g, phase, dir) {
	g[0].phase = wrap(phase);
	g[0].dir = dir;
	for (let i = 1; i < g.length; i++) {
		g[i].dir = -g[i - 1].dir;
		g[i].phase = wrap(
			-g[i - 1].phase -
				0.5 +
				((g[i - 1].teeth + g[i].teeth) * g[i].b) / (2 * Math.PI) +
				g[i].teeth / 2
		);
	}
}

/** does any pair that *isn't* meant to mesh touch? */
function clears(g) {
	for (let i = 0; i < g.length; i++)
		for (let j = i + 2; j < g.length; j++)
			if (Math.hypot(g[j].c[0] - g[i].c[0], g[j].c[1] - g[i].c[1]) < g[i].tip + g[j].tip + 0.3)
				return false;
	return true;
}

/** as even a split as the count allows, in order */
function split(a, k) {
	const out = [];
	for (let i = 0, r = 0; r < k; r++) {
		const m = Math.ceil((a.length - i) / (k - r));
		out.push(a.slice(i, i + m));
		i += m;
	}
	return out;
}

const lo_of = (g) => Math.min(...g.map((x) => x.c[1] - x.tip));
const hi_of = (g) => Math.max(...g.map((x) => x.c[1] + x.tip));

/**
 * Lay `rows` rows of gears out between two racks whose pitch lines are `W`
 * apart. Local frame: the left rack is x = 0, the stack starts at y = 0.
 * Returns null if any row can't be made to fit. The fold is not a parameter:
 * each row's fold is whatever makes it reach the length it needs to.
 */
function build(apps, rows, W) {
	const gs = [];
	const chunks = split(apps, rows);
	for (let i = 0; i < chunks.length; i++) {
		const c = chunks[i];
		const rs = c.map((a) => pitch_r(a.teeth));
		const sum = chain_len(rs);
		const ends = rs[0] + rs[rs.length - 1];
		// Can this row reach *both* racks? It has one free phase to spend and
		// two racks to satisfy — unless its gear count is odd, when the row's own
		// height takes up the slack (`base`, below). A single row is always fine:
		// nothing else is using the far rack, so its phase is ours to set.
		const both = (rows === 1 || c.length % 2 === 1) && Math.abs(W - ends) <= sum + 1e-9;
		const out = both || i % 2 === 0 ? 1 : -1;
		const want = both ? W : W - REACH; // a hanging row stops just short
		const g = row(c, sum ? Math.acos(clamp((want - ends) / sum)) : 0, out);
		if (!clears(g)) return null;
		g.both = both;
		if (both && rows > 1) {
			// Where this row is allowed to sit. Solving both rack equations at once
			// (with q_left = q_right = 0) leaves
			//     2·y₀/P ≡ N₀/2 + C + 1 − Δ/P   (mod 1)
			// so the row's height is quantised to half a tooth — C is the last
			// gear's phase when the first one's is zero, Δ the row's own rise.
			wind(g, 0, -1);
			g.base =
				(g[0].teeth / 2 +
					g[g.length - 1].phase +
					1 -
					(g[g.length - 1].c[1] - g[0].c[1]) / P) /
				2;
		} else if (!both) {
			const far =
				out > 0
					? rs[0] + Math.max(...g.map((x) => x.c[0] + x.tip))
					: rs[0] - Math.min(...g.map((x) => x.c[0] - x.tip));
			if (far > W - ADD - 0.3) return null; // it would foul the far rack
		}
		gs.push(g);
	}

	let y = 0;
	for (const g of gs) {
		let ry = y - lo_of(g); // gear 0 sits at the row's local origin
		if (g.base !== undefined)
			ry = P * (g.base + Math.ceil((ry / P - g.base) * 2 - 1e-9) / 2);
		g.origin = [g.out > 0 ? g[0].r : W - g[0].r, ry];
		y = ry + hi_of(g) + ROWGAP;
	}
	return {
		gs,
		W,
		w: W + 2 * (DED + BACK) + 2 * PAD,
		cross: y - ROWGAP + 2 * PAD,
		spans: gs.filter((g) => g.both).length,
	};
}

/**
 * The ring unrolled: two vertical racks, with the app gears in rows between
 * them. **The left rack runs up and the right one runs down** — which is not a
 * choice, it is what unrolling a ring means. A turning ring's left and right
 * inner edges travel opposite ways, and the gears between them say the same:
 * a pinion driven by one rack drives the other backwards.
 *
 * A rack is the mesh equation with N → ∞. For a gear against the left rack,
 * and one against the right:
 *
 *     q_left  = y/P + p − N/2 − ½          p = q_left  − y/P + N/2 + ½
 *     q_right = y/P − p − ½                p = y/P − q_right − ½
 *
 * Either alone is solvable at *any* height, because the row's first gear has a
 * free phase to spend on it. A row reaching **both** racks has to satisfy both
 * with that one phase — and whether it can comes down to its gear count:
 *
 *   - **odd** — yes. The two equations then differ by their *sum* rather than
 *     cancelling, and it comes out as
 *         2·y₀/P ≡ N₀/2 + C + 1 − Δ/P   (mod 1)
 *     so the row is free to reach both, at heights quantised to half a tooth.
 *     That is why a column of one gear per row — the phone layout — has every
 *     gear touching both racks.
 *   - **even** — no. The phase cancels out of the pair and what is left is a
 *     condition on the row's shape, which the rack spacing has already fixed.
 *     Such a row hangs off one rack, and rows take turns for balance.
 *   - **one row on its own** — always yes, whatever the count: nothing else is
 *     using the far rack, so its phase is ours to set too.
 *
 * The rack spacing is the one thing searched (with the row count); each row's
 * fold then follows from how far it has to reach, so there is no second knob.
 * We keep what draws the biggest gears in the box we were handed, with a small
 * bonus for rows that reach both racks — a machine that closes on both sides
 * reads as one machine, and that is worth a little size.
 */
export function solve_train(apps, box_w = 0, box_h = 0, align = "center") {
	const n = apps.length;
	const edge = DED + BACK;
	if (!n)
		return {
			w: 10,
			h: 10,
			vb: [10, 10],
			rows: 0,
			gears: [],
			runs: [],
			left: "",
			right: "",
			left_slide: 0,
			right_slide: 0,
			rim: { x: [0, 0], y: 5, font: 1 },
		};
	const bw = box_w || 400;
	const bh = box_h || 700;

	// Rack spacings worth trying: a sweep, plus the exact widths at which a
	// lone gear touches both racks (2r — the phone layout lives on these).
	const rs = apps.map((a) => pitch_r(a.teeth));
	const lo = 2 * Math.min(...rs);
	const hi = 2 * rs.reduce((s, r) => s + r, 0);
	const widths = [
		...rs.map((r) => 2 * r),
		...Array.from({ length: SPANS + 1 }, (_, k) => lo + ((hi - lo) * k) / SPANS),
	];

	// Fewest rows and narrowest spacing first, and improvements must be strict,
	// so the calmest of equally good layouts wins.
	let best;
	for (let rows = 1; rows <= n; rows++)
		for (const W of widths) {
			const t = build(apps, rows, W);
			if (!t) continue;
			const s = Math.min(bw / t.w, bh / t.cross);
			const score = s * (1 + (BOTH_BONUS * t.spans) / rows);
			if (!best || score > best.score + 1e-9) best = { s, score, t, rows };
		}

	const { gs, W, w } = best.t;
	// the racks want the whole box, so the viewBox takes the box's shape
	const h = Math.max(best.t.cross, (w * bh) / bw);
	const dx = PAD + edge;
	// The stack sits centred, or — `align: "top"` — snapped up under the box's
	// top edge, the guest door's pose. Either way the shift is nudged to a
	// half-tooth: the grid both-racks rows were solved on, so moving the whole
	// machine can't shake one off its height.
	const dy =
		(align === "top"
			? Math.round((2 * PAD) / P)
			: Math.round((h - (best.t.cross - 2 * PAD)) / P)) *
		(P / 2);

	const gears = [];
	for (const g of gs) {
		g.forEach((k) => {
			k.at = [k.c[0] + g.origin[0] + dx, k.c[1] + g.origin[1] + dy];
		});
		// Gear 0 spends its free phase on the rack that drives it, against
		// q_left = q_right = 0. A row reaching both racks has already been placed
		// at a height that makes the far one come out right. One row on its own is
		// the exception: nothing else is using either rack, so its phase starts at
		// zero and both racks take what they are given.
		// Every first gear turns the same way, which is what keeps one rack
		// running up and the other down no matter how the rows are arranged.
		const a = g[0];
		if (best.rows === 1) wind(g, 0, -1);
		else if (g.out > 0) wind(g, a.teeth / 2 + 0.5 - a.at[1] / P, -1);
		else wind(g, a.at[1] / P - 0.5, -1);

		g.forEach((k) => {
			k.path = gear(k.teeth, k.phase, k.at);
			k.turn = turn(k.teeth, k.dir);
			k.font = fit(k.r, k.label ?? k.name ?? "");
			gears.push(k);
		});
	}

	const one = gs[0];
	const end = one[one.length - 1];
	// whichever gear the right rack actually rides on: a both-racks row's last,
	// or a right-hand row's first. Every candidate agrees — that is the point.
	const rider = gs.flatMap((g) =>
		g.both ? [g[g.length - 1]] : g.out < 0 ? [g[0]] : []
	)[0];
	return {
		w,
		h,
		vb: [w, h],
		rows: best.rows,
		gears,
		runs: gs.map((g) => ({
			anchor: g.out > 0 ? "left" : "right",
			both: !!g.both,
			gears: g,
		})),
		left: rack(
			dx,
			1,
			wrap(one[0].at[1] / P + one[0].phase - one[0].teeth / 2 - 0.5),
			0,
			h
		),
		right: rack(
			W + dx,
			-1,
			best.rows === 1 ? wrap(end.at[1] / P - end.phase - 0.5) : 0,
			0,
			h
		),
		// travel per cycle, +y down. A rack runs opposite the gear it rides on,
		// so these come out of the gears rather than being decided here.
		left_slide: P * STEP * one[0].dir,
		right_slide: -P * STEP * (best.rows === 1 ? end.dir : rider.dir),
		// the unrolled rim: the ring's name rides the gutters outside the racks'
		// backs, level with the middle of the stack
		rim: {
			x: [PAD / 2, w - PAD / 2],
			y: dy + (best.t.cross - 2 * PAD) / 2,
			font: PAD * 0.88,
		},
	};
}
