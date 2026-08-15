/**
 * The schedule: who sets off when, and what to draw at `t`.
 *
 * Everything is a pure function of `t`, which the caller's one rAF loop
 * advances (docs/ui/chrome.md, "One clock"). Nothing in here integrates, and
 * two entrances from the same solve draw the same frames. The *order* is the
 * planner's (`plan.js`); this file only turns it into a timeline.
 */
import { KNOBS } from "./knobs.js";
import { TAU, clamp01, glide, sample, arc_seg } from "./segments.js";
import { plan } from "./plan.js";

/**
 * The ring's one arc: no rail, no walk, no drop. A planet is inside its driver
 * already, so it rolls round in mesh from `sweep` radians of its own turn away
 * and that is the entire trip.
 */
function orbit(g, k) {
	const a = g.arrive;
	if (!a || !a.k) return null;
	// Δφ in teeth for `sweep` radians of this gear's own turn, and the bearing
	// that buys it — capped by the solver, the only one that knows what else is
	// in the way (a planet that swung a whole spacing back would set off from
	// its neighbour's seat).
	const far = Math.min(Math.abs((k.sweep * g.teeth) / (TAU * a.k)), a.max ?? Infinity);
	// and the one way round it can come: a gear in mesh rolls in the way it
	// turns, or it spins backwards on approach and flips as it seats
	const s = -Math.sign(a.dir ?? 1) * Math.sign(a.k) * far;
	return [arc_seg(a.c, a.rad, a.b + s, -s, [0, 0], a.k * s * (360 / g.teeth))];
}

/**
 * Set one up. `sol` is a solved layout — `{ gears, rails, frame, entry }` — or
 * just its gears, in which case nothing has a rail to come in on and only the
 * ring's kind of arrival is left.
 *
 * The list order is the caller's taste (recency, and the head first); the
 * planner honours it where it can and departs where it must, since the one
 * true constraint is the machine's own — a gear may not roll through a gear.
 * A gear no order can deliver fades in where it belongs, in its turn; one
 * with no `arrive` at all doesn't take part, which is the whole of a layout
 * that has no entrance yet — and of reduced motion, which is this cut with
 * the clock thrown forward.
 */
export function start(sol, k = KNOBS) {
	const gears = Array.isArray(sol) ? sol : sol?.gears;
	if (!gears?.length) return null;
	const rails = (Array.isArray(sol) ? null : sol.rails) ?? [];
	const frame = (Array.isArray(sol) ? null : sol.frame) ?? [0, 0];
	/** which end of the rails this layout hands its gears in from, if it says.
	 * The curve means it: up out of the bottom corner, whatever the gear will
	 * do when it gets there; every other door stays as fallback. A layout that
	 * says nothing gets every door — the train's four corners, and any crest
	 * that pokes off the frame — and the shortest trip wins. */
	const ends = (Array.isArray(sol) ? null : sol.entry) ?? null;
	const pref = ends?.w ? (ends.w > 0 ? -1 : 1) : 0;
	const index = new Map(gears.map((g, i) => [g.name, i]));

	const walkers = [];
	gears.forEach((g, i) => {
		const kind = g.arrive?.kind;
		if (kind === "pivot" || kind === "slide") walkers.push(i);
	});
	const { order, segs: found, defer } = plan(gears, walkers, rails, pref, frame, k);

	const legs = gears.map((g, i) => {
		const a = g.arrive;
		if (!a) return null;
		const segs = a.kind === "orbit" ? orbit(g, k) : (found.get(i) ?? null);
		// Nobody could deliver it — a layout with no rails, or a seat no order
		// can reach over the crests. It still takes its turn — it just takes it
		// standing still, fading up in its own slot. Letting it simply *be
		// there* from the first frame would be worse than dull: the gears that
		// do roll would roll straight through it, since a walk only goes round
		// what the schedule says has already arrived.
		const after = a.after == null ? null : (index.get(a.after) ?? null);
		if (!segs?.length)
			return { segs: null, seat: g.at, len: 0, dur: k.min, walked: true, after };
		// turn still owed, read backwards from the seat, where it is zero — so
		// what a gear owes at the *start* of a leg is what it owed at the end,
		// less the turn the leg is about to do
		let owed = 0;
		for (let j = segs.length - 1; j >= 0; j--) {
			segs[j].owed = owed;
			owed -= segs[j].spin;
		}
		const len = segs.reduce((s, x) => s + x.len, 0);
		// its clock is its own turn: `tps` teeth per second, averaged over the
		// trip — so the speed is the gear's, not the frame's, and tuning it is
		// tuning the one physical rate the animation has
		const turned = segs.reduce((s, x) => s + Math.abs(x.spin), 0) * (g.teeth / 360);
		return {
			segs,
			len,
			dur: Math.max(k.min, turned / (k.tps || 1e-9)),
			/** it came in over the machine, so the machine has to be there first */
			walked: a.kind !== "orbit",
			after,
		};
	});
	if (!legs.some(Boolean)) return null;
	// Drive order, and it is not a stagger knob. A gear that **walked** in came
	// over everything seated before it — not just the one it seats on, the
	// whole of what was there — so it may not set off until all of them have
	// landed. That is what makes the machine assemble in order rather than
	// through itself. The order is the planner's; a planet walked over nothing
	// and is merely staggered.
	let landed = 0;
	order.forEach((i, j) => {
		const l = legs[i];
		l.t0 = j ? landed + k.stagger : 0;
		l.t1 = l.t0 + l.dur;
		landed = Math.max(landed, l.t1);
	});
	legs.forEach((l, i) => {
		if (!l || l.t0 != null) return;
		l.t0 = i * k.stagger;
		l.t1 = l.t0 + l.dur;
	});
	// a deferred rack is lowered on last — it fades, as racks do, once
	// everything that needed its absence has landed. A gear nobody could roll
	// in whose seat meshes that rack comes down *with* it, already on its
	// teeth: the corridor case's one honest arrival (a pinion between two
	// counter-moving racks meshes both, so no motion can bring it — the rack
	// is lowered with the pinion on it, which is how a hand does it too).
	const rl = defer < 0 ? null : rails[defer];
	const married = (i) =>
		rl &&
		!legs[i]?.segs &&
		Math.abs(rl.dir * (gears[i].at[rl.axis] - rl.x) - gears[i].r) < 1e-6;
	const rolled = order.filter((i) => !married(i));
	const all_in = Math.max(0, ...rolled.map((i) => legs[i].t1));
	const rack_t0 = defer < 0 ? 0 : all_in + k.stagger;
	for (const i of order)
		if (married(i)) {
			legs[i].t0 = rack_t0;
			legs[i].t1 = rack_t0 + k.frame;
		}
	const dur = Math.max(
		k.frame,
		...legs.map((l) => l?.t1 ?? 0),
		rack_t0 + (defer < 0 ? 0 : k.frame)
	);
	return { t: 0, dur, legs, k, defer, rack_t0 };
}

/**
 * One frame, on the caller's `dt`. Reduced motion is the same code path with
 * the clock thrown forward — the doc's cut, and no second branch to disagree
 * with the first.
 */
export const advance = (st, dt, reduce = false) =>
	!st ? st : { ...st, t: reduce ? st.dur : Math.min(st.dur, st.t + dt) };

export const done = (st) => !st || st.t >= st.dur;

/** the frame's own arrival: it fades, and it goes first */
export const frame_in = (st) => (!st ? 1 : clamp01(st.t / (st.k.frame || 1e-9)));

/**
 * Rack `j`'s arrival — the frame's, unless the planner held this one back to
 * open the corridor, in which case it is the *last* thing in: lowered onto
 * gears that could never have rolled past it (see `plan.js`).
 */
export const rack_in = (st, j) =>
	!st || st.defer !== j
		? frame_in(st)
		: st.t >= st.dur
			? 1
			: clamp01((st.t - st.rack_t0) / (st.k.frame || 1e-9));

/**
 * What to draw for gear `i`, as a pure function of how far in we are:
 *
 *   `at`       its centre, in the solver's units
 *   `spin`     the extra rotation it owes, in degrees, *added* to the
 *              machine's own — zero at the seat, exactly
 *   `opacity`  0 until it sets off
 *
 * Null once it has landed, and for a gear that never flew; the caller draws it
 * on the frame the solver gave it, which is the only way the join can be
 * perfect.
 */
export function pose(st, i) {
	const l = st?.legs?.[i];
	if (!l || st.t >= l.t1) return null;
	const k = st.k;
	const u = l.dur > 0 ? clamp01((st.t - l.t0) / l.dur) : 1;
	const fade = { opacity: st.t < l.t0 ? 0 : clamp01(u / (k.fade || 1e-9)) };
	// nobody could roll it in: it arrives by simply being there, in its turn —
	// fading over its whole leg, which is what lets one lowered *with* the
	// deferred rack (see `start`) track the rack's own coming-down exactly
	if (!l.segs) return { at: l.seat, spin: 0, opacity: st.t < l.t0 ? 0 : u };
	// one speed for the whole trip, eased at both ends — the walk is a rolling
	// body and a rolling body doesn't restart at every handoff
	let s = glide(u) * l.len;
	let seg = l.segs[0];
	for (const x of l.segs) {
		seg = x;
		if (s <= x.len || x === l.segs[l.segs.length - 1]) break;
		s -= x.len;
	}
	const p = seg.len > 0 ? clamp01(s / seg.len) : 1;
	const { at } = sample(seg, p);
	return { at, spin: seg.owed - seg.spin * (1 - p), ...fade };
}
