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
export const BACK = 4; //  backing behind a rack's root line — wide enough to carry a name, like the ring's RIM
export const RIM = 6; //   the ring's rim — wide enough to carry a name
export const PAD = 1.5; // breathing room inside the viewBox
export const STEP = 4; //  teeth travelled per cycle; the loop is seamless
export const SPACE = 0.5; // planet-to-planet gap, as a fraction of radius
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
 * Paths — the ring's and every planet's — are centred on their own origin;
 * `c` and `at` say where they go. Same contract as solve_train, and for the
 * same reason: placement is a transform, so it can be tweened.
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
			path: gear(a.teeth, phase, [0, 0]),
			turn: turn(a.teeth, 1),
			font: fit(rs[i], a.label ?? a.name ?? ""),
		};
	});

	// the rim's name arcs, centred top and bottom. Both run left → right
	// across their side of the circle, so both read upright.
	const tr = R + DED + RIM / 2;
	const arc = (a0, a1, sweep) =>
		`M ${polarToCartesian(a0, tr, [0, 0]).join(" ")} A ${tr} ${tr} 0 0 ${sweep} ` +
		polarToCartesian(a1, tr, [0, 0]).join(" ");

	return {
		size,
		c,
		teeth: N,
		outer,
		// rim, then the inward teeth — wound the other way, so the middle is a
		// hole and not a disc
		path:
			`M ${-outer} 0 a ${outer} ${outer} 0 1 1 ${2 * outer} 0 ` +
			`a ${outer} ${outer} 0 1 1 ${-2 * outer} 0 z ${gear(N, 0, [0, 0], true)}`,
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
 * Lay the gears out between two racks whose pitch lines are `W` apart.
 * Local frame: the left rack is x = 0, the stack starts at y = 0. Returns
 * null if it can't be made to fit; the search just moves on.
 *
 * Two shapes come out of here, and the split is not aesthetic — it is what
 * the phase equations allow (see solve_train's header):
 *   - `build_rows` — independent rows, for the two cases where they work:
 *     the single flat row, and the column of lone gears each spanning both
 *     racks (the phone layout).
 *   - `build_snake` — everything in between is one serpentine chain, so no
 *     part of the machine is ever disjoint from the rest.
 */
function build(apps, rows, W) {
	return rows === 1 || rows >= apps.length
		? build_rows(apps, rows, W)
		: build_snake(apps, rows, W);
}

function build_rows(apps, rows, W) {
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
		kind: "rows",
		gs,
		W,
		w: W + 2 * (DED + BACK) + 2 * PAD,
		cross: y - ROWGAP + 2 * PAD,
		spans: gs.filter((g) => g.both).length,
	};
}

/**
 * One chain, folded into `rows` passes that alternate direction — the ring
 * unrolled *and* still whole. Every gear meshes the next (the fold between
 * passes is just one more link), the head meshes the left rack, and the
 * right rack rides one gear at a right edge.
 *
 * Why a chain is always solvable where separate rows are not: each rack
 * equation eats one free phase, and separate rows share the two racks — so
 * only the first row gets them for free. A single chain brings exactly one
 * free phase and finds *both* rack phases still unclaimed: two equations,
 * three unknowns. No height quantisation, no parity condition.
 *
 * Why the rider must sit at an even chain index: direction alternates along
 * a chain, and a rack can only serve gears turning one way. The head (index
 * 0) takes the left rack, so the right rack's gear must match its parity —
 * which is also exactly what makes the right rack run opposite the left,
 * i.e. what unrolling a ring means. A right edge is the last gear of a
 * left-to-right pass or the first of a right-to-left one; two consecutive
 * edges straddle the parity, so a rider always exists.
 */
function build_snake(apps, rows, W) {
	const chunks = split(apps, rows);
	// the rider: the topmost even-indexed right-edge gear (never the head)
	let rider = -1;
	for (let k = 0, at = 0; k < chunks.length; at += chunks[k++].length) {
		const e = k % 2 === 0 ? at + chunks[k].length - 1 : at;
		if (rider < 0 && e > 0 && e % 2 === 0) rider = e;
	}
	const chain = [];
	for (let k = 0, at = 0; k < chunks.length; at += chunks[k++].length) {
		const c = chunks[k];
		const dirx = k % 2 ? -1 : 1;
		const rs = c.map((a) => pitch_r(a.teeth));
		const sum = chain_len(rs);
		// The pass's start: the head's rack seat, the rider's, or just clear of
		// the near rack. Its far end: the rider's exact seat, else across —
		// stopping REACH short of the far rack, which also lands it right where
		// the next pass has to start.
		const x0 =
			k === 0
				? rs[0]
				: rider === at
					? W - rs[0]
					: dirx > 0
						? rs[0] + REACH
						: W - rs[0] - REACH;
		const last = rs[rs.length - 1];
		const xe =
			rider === at + c.length - 1 && dirx > 0
				? W - last
				: dirx > 0
					? W - last - REACH
					: last + REACH;
		const t = sum ? ((xe - x0) * dirx) / sum : 0;
		if (rider === at + c.length - 1 && Math.abs(t) > 1 + 1e-9) return null; // seat out of reach
		const g = row(c, Math.acos(clamp(t)), dirx);
		// hang the pass off the previous one — the fold is one more mesh, so
		// the link is exactly centre-distance long, like every other
		let y0 = 0;
		if (k) {
			const e = chain[chain.length - 1];
			const d = e.r + g[0].r;
			const dd = d * d - (x0 - e.c[0]) * (x0 - e.c[0]);
			if (dd < 0) return null; // the fold can't reach
			y0 = e.c[1] + Math.sqrt(dd);
			g[0].b = Math.atan2(-(y0 - e.c[1]), x0 - e.c[0]);
		}
		for (const gg of g) gg.c = [gg.c[0] + x0, gg.c[1] + y0];
		chain.push(...g);
	}
	const top = Math.min(...chain.map((g) => g.c[1] - g.tip));
	chain.forEach((g) => (g.c = [g.c[0], g.c[1] - top]));
	if (!clears(chain)) return null;
	// nothing but the head may foul the left rack, nothing but the rider the right
	for (let i = 0; i < chain.length; i++) {
		if (i > 0 && chain[i].c[0] - chain[i].tip < ADD + 0.3) return null;
		if (i !== rider && chain[i].c[0] + chain[i].tip > W - ADD - 0.3) return null;
	}
	chain.origin = [0, 0];
	chain.out = 1;
	chain.both = true;
	chain.rider = rider;
	return {
		kind: "snake",
		gs: [chain],
		W,
		w: W + 2 * (DED + BACK) + 2 * PAD,
		cross: Math.max(...chain.map((g) => g.c[1] + g.tip)) + 2 * PAD,
		spans: 1,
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
 * Either alone is solvable at *any* height, because a chain's first gear has
 * a free phase to spend on it. Who gets to span both racks comes down to
 * counting unknowns:
 *
 *   - **one chain** (a lone flat row, or the serpentine) — always. It brings
 *     one free phase and finds both rack phases unclaimed: two equations,
 *     three unknowns.
 *   - **stacked lone gears** (the phone column) — the racks' phases are spent
 *     after the first, so each further gear pays with the only coin left, its
 *     height: solving both equations at once quantises it to half a tooth,
 *         2·y₀/P ≡ N₀/2 + C + 1 − Δ/P   (mod 1),
 *     which is solvable exactly because a lone gear is an *odd* chain. Even
 *     chains cancel the phase out of the pair and can't pay at all — which is
 *     why the in-between layouts are one serpentine, not stacked rows.
 *
 * The rack spacing is the one thing searched (with the row count); each
 * pass's fold then follows from how far it has to reach, so there is no
 * second knob. We keep what draws the biggest gears in the box we were
 * handed, with a small bonus for layouts that close on both racks — a
 * machine shut on both sides reads as one machine, and that is worth a
 * little size.
 *
 * Every gear's `path` is emitted centred on its own origin, and `at` says
 * where it goes — placement is a transform, not baked coordinates, so
 * layouts can be tweened (docs/ui/plan.md, "The gears": the morph).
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
			rim: { x: [0, 0], font: 1 },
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

	const { gs, W, w, kind } = best.t;
	// the racks want the whole box, so the viewBox takes the box's shape
	const h = Math.max(best.t.cross, (w * bh) / bw);
	const dx = PAD + edge;
	// The stack sits centred, or — `align: "top"` — snapped up under the box's
	// top edge, the guest door's pose. Either way the shift is nudged to a
	// half-tooth: the grid the column's heights were solved on, so moving the
	// whole machine can't shake a gear off its height.
	const dy =
		(align === "top"
			? Math.round((2 * PAD) / P)
			: Math.round((h - (best.t.cross - 2 * PAD)) / P)) *
		(P / 2);

	// One chain gets the free start — both racks take what they are given.
	// The column's gears spend theirs paying q_left = 0 (or q_right = 0), the
	// heights having settled the far equation already.
	const free = kind === "snake" || best.rows === 1;
	const gears = [];
	for (const g of gs) {
		g.forEach((k) => {
			k.at = [k.c[0] + g.origin[0] + dx, k.c[1] + g.origin[1] + dy];
		});
		const a = g[0];
		if (free) wind(g, 0, -1);
		else if (g.out > 0) wind(g, a.teeth / 2 + 0.5 - a.at[1] / P, -1);
		else wind(g, a.at[1] / P - 0.5, -1);

		g.forEach((k) => {
			k.path = gear(k.teeth, k.phase, [0, 0]);
			k.turn = turn(k.teeth, k.dir);
			k.font = fit(k.r, k.label ?? k.name ?? "");
			gears.push(k);
		});
	}

	const one = gs[0];
	// the gear the right rack rides: the chain's appointed rider, a lone
	// row's tail, or — in the column — whichever spanning gear it drives.
	// Every candidate agrees; that is the point.
	const rider =
		kind === "snake"
			? one[one.rider]
			: best.rows === 1
				? one[one.length - 1]
				: gs.flatMap((g) => (g.both ? [g[g.length - 1]] : g.out < 0 ? [g[0]] : []))[0];
	return {
		w,
		h,
		vb: [w, h],
		rows: best.rows,
		gears,
		runs: gs.map((g) => ({
			anchor: g.out > 0 ? "left" : "right",
			both: !!g.both,
			rider: g.rider,
			gears: g,
		})),
		left: rack(
			dx,
			1,
			wrap(one[0].at[1] / P + one[0].phase - one[0].teeth / 2 - 0.5),
			0,
			h
		),
		right: rack(W + dx, -1, free ? wrap(rider.at[1] / P - rider.phase - 0.5) : 0, 0, h),
		// travel per cycle, +y down. A rack runs opposite the gear it rides on,
		// so these come out of the gears rather than being decided here.
		left_slide: P * STEP * one[0].dir,
		right_slide: -P * STEP * rider.dir,
		// the unrolled rim: the ring's name rides inside the racks' backs,
		// the way it rides the ring's rim band
		rim: {
			x: [PAD + BACK / 2, w - PAD - BACK / 2],
			font: BACK * 0.55,
		},
	};
}
