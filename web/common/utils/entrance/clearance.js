/**
 * May the gear be here? — asked once, of everybody who needs to ask it.
 *
 * Two regimes, and the line between them is the **kiss** — tip circle on tip
 * circle, the metal's own boundary, not the knob's:
 *
 *   - **riding at or above the kiss** is the strict one. Tangent tip circles
 *     cannot intersect at any phase whatsoever — so out here clearance is
 *     pure geometry and the answer is exact, which is why the walk's graph
 *     lives at this height (`route.js`'s `T`).
 *   - **anything nearer the metal** — a hug, a descent into a slot, or a lane
 *     sliding in at the seat's own depth — may come as near everything as
 *     the seat itself does, and no nearer. That is not a licence: every such
 *     arrangement is one the seated machine already exhibits, moved along a
 *     surface, and the layout proved it when it placed the seat.
 *
 * Rolling settles the phase against **one** surface — whichever the segment
 * is rolling on — exactly and for free, which is most of what the old
 * version of this file was for. What rolling cannot settle is the *other*
 * surface, and the machine has places where a seat is interleaved with two:
 * the train's wedge, where a gear meshes its neighbour and is also down
 * inside a rack's band. There the module's opening line bites, a gear can be
 * phase-exact with one driver at a time, and the honest question is not
 * "which is it true to" but **"do the teeth still fit"** — which `fits`
 * below answers, and which is a question about metal, not about models.
 */
import { rack_k, TOOTH, ADD, DED } from "../gears.js";
import { TAU, DEG, fold, bear, sample } from "./segments.js";

const N = 12;
/** tip circle tangent to tip circle — the metal's own boundary. The knob
 * (`k.lift`) says where the walk *rides*; where teeth start to interleave is
 * not the knob's to move, and everything here measures from the metal. */
const KISS = 2 * ADD;

/** how near this segment is allowed to get, given how far out it rides */
const floors = (s) => s.off[1] < s.off[0] || s.off[0] < KISS - 1e-9;

/**
 * Every station of `segs` clears everything on the board. Sampled rather than
 * solved: out here it is all tangent-circle geometry, the route proved each
 * span at a point already, and a dozen stations a segment catches anything
 * that slipped between the proofs.
 */
export function clear(segs, g, seated, rails, k) {
	for (const s of segs) {
		const eased = floors(s);
		for (let i = 0; i <= N; i++) {
			const { at } = sample(s, i / N);
			for (const o of seated) {
				// the surface being rolled on holds the gear at exactly `off` —
				// that distance is the segment's own geometry, not a question
				if (s.on?.gear === o) continue;
				const d = Math.hypot(at[0] - o.at[0], at[1] - o.at[1]);
				const floor = eased
					? Math.min(g.r + o.r, Math.hypot(g.at[0] - o.at[0], g.at[1] - o.at[1]))
					: g.r + o.r + KISS;
				if (d < floor - 1e-3) return false;
			}
			for (const r of rails) {
				if (s.on?.rail === r) continue;
				const d = r.dir * (at[r.axis] - r.x);
				const floor = eased
					? Math.min(g.r, r.dir * (g.at[r.axis] - r.x))
					: g.r + KISS;
				if (d < floor - 1e-3) return false;
			}
		}
	}
	return true;
}

/**
 * Every surface the gear could be interleaved with, and where its teeth would
 * have to sit to be true to that one. `pen` is signed depth past the crest
 * kiss (positive = tip circles interleaved); `E` the extra rotation, in
 * degrees, that keeps the gear true to this surface at `p`, zero at the seat.
 *
 * These are the machine's own equations differentiated — `mesh_phase` in the
 * bearing, `rack_seat` in the travel — and at full mesh each agrees exactly
 * with the rolling law `roll.js` uses, which is the check that the walk and
 * the mesh are the same physics rather than two stories about it.
 */
const fields = (g, seated, rails, k) => [
	...seated.map((o) => {
		const R = g.r + o.r + KISS;
		const ko = ((o.teeth + g.teeth) / TAU) * (360 / g.teeth);
		const b0 = bear(g.at, o.at);
		return {
			pen: (p) => R - Math.hypot(p[0] - o.at[0], p[1] - o.at[1]),
			E: (p) => -ko * fold(bear(p, o.at) - b0),
		};
	}),
	...rails.map((rl) => {
		const ax = rl.axis ?? 0;
		const tv = 1 - ax;
		const kq = rack_k(rl) * (360 / g.teeth);
		return {
			pen: (p) => g.r + KISS - rl.dir * (p[ax] - rl.x),
			E: (p) => -kq * (p[tv] - g.at[tv]),
		};
	}),
];

/**
 * How much a tooth forgives, `pen` deep.
 *
 * Not a guess: the teeth are trapezoids, `TOOTH·P` wide at the root and half
 * that at the tip, so two of them interleaved `pen` deep leave, per side,
 *
 *     slack(pen) = ½·(1 − TOOTH − TOOTH·pen / 2(ADD+DED))   teeth
 *
 * (the flanks' widths sum independently of where the planes cross — the x
 * cancels). Tips are pointy: at a graze ±0.2 of a tooth passes; at full mesh
 * ±0.07. Nine tenths of it, for the corners the linear flank ignores; the
 * polygon oracle referees the same truth in the tests.
 */
const slack = (pen) => 0.45 * (1 - TOOTH - (TOOTH * pen) / (2 * (ADD + DED)));

/**
 * The same line, run backwards: the deepest the tips may interleave while
 * carrying a phase error of `err` teeth — `slack` solved for `pen`, with a
 * bit held back (the error must fit in 85% of the gap) for the corners the
 * linear flank ignores. Negative means not even a graze: the schedule uses
 * this to cap a hug whose gap the dwell could not buy (`schedule.js`).
 */
export const bite_cap = (err) =>
	(((0.45 * (1 - TOOTH) - Math.abs(err) / 0.85) / (0.45 * TOOTH)) * 2 * (ADD + DED));

/**
 * Do the teeth fit, all the way down?
 *
 * `segs` roll, so their rotation relative to the seat is theirs to state and
 * is read straight off them — backwards from the end, where it is nothing.
 * Against whatever surface they are *rolling on* that is exact by
 * construction and this will always agree. Against any **other** surface
 * they have got down inside, it is a drift, and the only question is whether
 * the drift is smaller than the gap a trapezoid tooth leaves beside itself.
 *
 * Near the seat it always is — every field is zero there, because the layout
 * placed the seat to satisfy all of them at once. Far from it, it isn't, and
 * a descent that starts too high in a wedge is exactly a descent that grinds
 * against the wall it is not landing on. Refusing it is what sends the route
 * to the lane, and the planner to lowering a rack on last.
 */
export function fits(segs, g, seated, rails, k) {
	const fs = fields(g, seated, rails, k);
	// what each station still owes, read back from the seat where it owes none
	const owed = new Array(segs.length);
	let acc = 0;
	for (let i = segs.length - 1; i >= 0; i--) {
		owed[i] = acc;
		acc -= segs[i].roll * segs[i].len;
	}
	for (let i = 0; i < segs.length; i++) {
		for (const u of [0, 0.5, 1]) {
			const { at } = sample(segs[i], u);
			const spin = owed[i] - segs[i].roll * segs[i].len * (1 - u);
			for (const f of fs) {
				const pen = f.pen(at);
				if (pen <= 1e-9) continue; // out here the tips merely kiss
				if (Math.abs(spin - f.E(at)) * (g.teeth / 360) > slack(pen)) return false;
			}
		}
	}
	return true;
}
