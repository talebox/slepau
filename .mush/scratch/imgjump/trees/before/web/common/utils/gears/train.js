/**
 * The ring unrolled: two vertical racks, with the app gears in rows between
 * them. **The left rack runs up and the right one runs down** — which is not
 * a choice, it is what unrolling a ring means. A turning ring's left and
 * right inner edges travel opposite ways, and the gears between them say the
 * same: a pinion driven by one rack drives the other backwards.
 *
 * A rack is the mesh equation with N → ∞ (`rack_seat`). Either rack alone is
 * solvable at *any* height, because a chain's first gear has a free phase to
 * spend on it. Who gets to span both racks comes down to counting unknowns:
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
import {
	P,
	ADD,
	DED,
	BACK,
	RIM,
	PAD,
	STEP,
	ROWGAP,
	REACH,
	BOTH_BONUS,
	pitch_r,
	clamp,
	chain_len,
	clears,
	wind,
	dress,
	rack,
	rack_seat,
	rack_q,
	arrive_chain,
	centroid,
} from "./core.js";
import { chain_retracts } from "./escape.js";
import { speckle } from "./finish.js";
import { ring_teeth } from "./ring.js";

const SPANS = 36; // the coarse sweep of the rack spacing; refined below

/**
 * One row of meshing gears, folded at ±`th`, running towards `out` (+1 = to
 * the right, away from the left rack; −1 = the mirror). The fold is free —
 * `mesh_phase` holds at any bearing — so the same row can lie flat or stack
 * into a column and the teeth stay meshed either way. Positions here are
 * local: gear 0 at the origin. Phases come later, once the row knows where
 * it sits.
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
 * the phase equations allow (see the header):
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

export function solve_train(
	apps,
	box_w = 0,
	box_h = 0,
	align = "center",
	grain = 100,
	grain_len = 0.18,
	clear = 0.2
) {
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
			rim: { x: [0, 0], font: 1, D: 1, grain: ["", ""] },
		};
	const bw = box_w || 400;
	const bh = box_h || 700;

	// Rack spacings worth trying: a sweep, plus the exact widths at which a
	// lone gear touches both racks (2r — the phone layout lives on these).
	const rs = apps.map((a) => pitch_r(a.teeth));
	const lo = 2 * Math.min(...rs);
	const hi = 2 * rs.reduce((s, r) => s + r, 0);

	// Fewest rows and narrowest spacing first, and improvements must be strict,
	// so the calmest of equally good layouts wins — which also keeps the answer
	// a pure function of the machine.
	let best;
	const consider = (rows, W) => {
		if (!(W > 0)) return;
		const t = build(apps, rows, W);
		if (!t) return;
		const s = Math.min(bw / t.w, bh / t.cross);
		const score = s * (1 + (BOTH_BONUS * t.spans) / rows);
		if (!best || score > best.score + 1e-9) best = { s, score, t, rows, W };
	};
	for (let rows = 1; rows <= n; rows++) {
		for (const r of rs) consider(rows, 2 * r);
		for (let k = 0; k <= SPANS; k++) consider(rows, lo + ((hi - lo) * k) / SPANS);
	}
	// …then let the grid go: the sweep only finds the right neighbourhood, and
	// walking it at ever finer steps hands back the last few percent, so the
	// grid's resolution is never the layout's. The exact 2r seats survive this
	// because a refinement only wins by beating them strictly.
	for (let span = (hi - lo) / SPANS, z = 0; z < 4; z++, span /= 4) {
		const { rows, W } = best;
		for (let k = -3; k <= 3; k++) if (k) consider(rows, W + (k * span) / 4);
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

	const racks = {
		left: { kind: "rack", axis: 0, x: dx, dir: 1 },
		right: { kind: "rack", axis: 0, x: W + dx, dir: -1 },
	};
	// One chain gets the free start — both racks take what they are given.
	// The column's gears spend theirs paying q = 0 on the rack they lead
	// (`rack_seat`), the heights having settled the far equation already.
	const free = kind === "snake" || best.rows === 1;
	const gears = [];
	for (const g of gs) {
		g.forEach((k) => {
			k.at = [k.c[0] + g.origin[0] + dx, k.c[1] + g.origin[1] + dy];
		});
		const a = g[0];
		wind(g, free ? 0 : rack_seat(a.teeth, a.at, g.out > 0 ? racks.left : racks.right), -1);
		g.forEach((k) => gears.push(dress(k)));
	}

	// …and where each one goes if it drops out of mesh. The chain names its own
	// partners; a gear that rides a rack answers to that too, and every gear it
	// was never meshed with gets a veto on the escape (docs/ui/chrome.md, "Home
	// is the machine unfolded"). Unlike the ring's planets there is no hole to
	// fall into here, so most of these leave sideways, off the line of the
	// chain — which is what "breaks the chain" has to look like.
	const mid = centroid(gears);
	for (const g of gs) {
		const ride = g.rider ?? g.length - 1;
		chain_retracts(
			g,
			gears,
			[racks.left, racks.right],
			(i) => [
				...(i === 0 ? [g.out > 0 ? racks.left : racks.right] : []),
				...(g.both && i === ride ? [racks.right] : []),
			],
			mid
		);
	}

	// …and the slot each of them drops into. Same two kinds as the curve's,
	// because a run *is* a chain: its head lands on the rack that drives it,
	// everything after it on the gear before it, and `entrance.js` gets them
	// there. The far rack is the one thing this can't honour on the way in — a
	// spanning run meshes it at the rider, who hasn't arrived yet — and it
	// costs nothing, since the debt is zero by the time anyone is seated.
	//
	// Home doesn't play this: an entrance is triggered by intent, never by a
	// solve. It is here because the train is one of the poses the overlay can
	// fall back to, and because `/play` compares the three.
	for (const g of gs)
		arrive_chain(g, g.out > 0 ? racks.left : racks.right, [w, h]);

	// The unrolled rim: font, wrap period, and the finish on the racks' backs.
	//
	// The notches ride the *words'* conveyor and not the rack. Both travel at
	// the teeth's speed, so nothing drifts either way — but each pattern is only
	// seamless across the loop it repeats on, and the rack's is a few pitches
	// while the word's is D. A texture has to come back around on the same beat
	// as the thing it keeps clear of, or the gap it left would land somewhere
	// else every loop.
	const rim_font = BACK * 0.55;
	const D = h + rim_font * 14;
	// the ring's own density, per unit of band — unrolling the machine
	// shouldn't change how finely its metal is worked
	const tr = pitch_r(ring_teeth(rs)) + DED + RIM / 2;
	const count = grain > 0 ? Math.round((grain / (2 * Math.PI * tr * RIM)) * D * BACK) : 0;
	const mid_y = h / 2; // the word's own place in the period
	// what a ten-glyph rim word takes at this cap height, plus the air `clear`
	// buys it — the same knob the ring's arcs spend
	const keep = rim_font * 6 * (0.5 + Math.max(0, clear));
	const rack_grain = (x0, seed) =>
		speckle(seed, count, BACK * grain_len, (rand) => {
			let y = mid_y + (rand() - 0.5) * D;
			for (let t = 0; t < 8 && Math.abs(y - mid_y) < keep; t++)
				y = mid_y + (rand() - 0.5) * D;
			if (Math.abs(y - mid_y) < keep) return null;
			// inset from both edges of the backing, as on the rim
			return [[x0 + BACK * (0.1 + 0.8 * rand()), y], [0, 1]];
		});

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
		left: rack(dx, 1, rack_q(one[0].teeth, one[0].at, racks.left, one[0].phase), 0, h),
		right: rack(
			W + dx,
			-1,
			free ? rack_q(rider.teeth, rider.at, racks.right, rider.phase) : 0,
			0,
			h
		),
		// travel per cycle, +y down. A rack runs opposite the gear it rides on,
		// so these come out of the gears rather than being decided here.
		left_slide: P * STEP * one[0].dir,
		right_slide: -P * STEP * rider.dir,
		// both rails deliver, from either end: a train's runs face both ways, so
		// there is no one side of it to come in on and no reason to invent one.
		// The entrance takes whichever gets each gear there in the shortest roll.
		rails: [
			{ axis: 0, x: dx, dir: 1 },
			{ axis: 0, x: W + dx, dir: -1 },
		],
		frame: [w, h],
		// the unrolled rim: the ring's name rides inside the racks' backs,
		// the way it rides the ring's rim band
		rim: {
			x: [PAD + BACK / 2, w - PAD - BACK / 2],
			font: rim_font,
			D,
			// one period each, the component tiles them; different seeds, or the
			// two backs would come out mirrored
			grain: [rack_grain(PAD, 20250814), rack_grain(w - PAD - BACK, 611)],
		},
	};
}
