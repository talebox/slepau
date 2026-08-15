/**
 * The schedule: who sets off when, and what to draw at `t`.
 *
 * Everything is a pure function of `t`, which the caller's one rAF loop
 * advances (docs/ui/chrome.md, "One clock"). Nothing in here integrates, and
 * two entrances from the same solve draw the same frames. The *order* is the
 * planner's (`plan.js`) and the departures are the release's
 * (`release.js`); this file turns a route into a timeline and reads it.
 *
 * The one piece of real arithmetic is the spin, and it is short, because
 * `roll.js` split the contact law into a part that depends on distance and a
 * part that depends on time:
 *
 *     spin(t) = [ Θ(s) − Θ(end) ]  +  [ D(t) − D(end) ]  −  free·(t − end)
 *
 * Θ is the rotation the path itself owes, banked per segment; D is what the
 * turning metal underneath has handed over; `free` is what the machine gives
 * every gear for nothing, which `Gears.svelte` is already applying as
 * `phiu · turn` and which this therefore has to give back. Every term is
 * written against the *end* of the trip, which is the whole trick: read
 * backwards from the seat, `spin` is exactly zero there by construction
 * rather than by cancellation, so the caller may drop an entrance on any
 * frame and nothing moves.
 *
 * It falls out that the landing is smooth in the rate as well as the angle.
 * At the seat the travel term is spent and the drive term has become the
 * gear's own seated turn — `−ω_o·r_o/r_g`, which is what `turn()` says it
 * is — so `spin` arrives at zero with zero slope, without anyone easing it
 * there.
 */
import { turn } from "../gears.js";
import { KNOBS } from "./knobs.js";
import { TAU, DEG, clamp01, sample, arc_seg } from "./segments.js";
import { gear_rate, rack_vel } from "./roll.js";
import { plan } from "./plan.js";
import { tempo } from "./tempo.js";
import { release } from "./release.js";

/**
 * The ring's one arc: no rail, no walk, no drop. A planet is inside its driver
 * already, so it rolls round in mesh from `sweep` radians of its own turn away
 * and that is the entire trip.
 *
 * The same law as everywhere else, with the two signs an *internal* mesh
 * turns over: the rim lies outward from the planet rather than inward, and
 * it drives from the far side of nothing — so the planet turns the ring's
 * way instead of against it. Worth checking by hand, because it is the one
 * place the conventions could hide in each other: stand the planet still and
 * the drive term alone comes to `turn(teeth, 1)`, its own seated rate,
 * exactly.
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
	const db = -s;
	// the rim's pitch radius, read off the geometry rather than plumbed in:
	// the planet's centre rides `R − r` from the middle
	const R = a.rad + g.r;
	const rim = { teeth: 2 * R, r: R, dir: 1 };
	return [
		arc_seg(a.c, a.rad, a.b + s, db, [0, 0], {
			roll: (Math.sign(db) * DEG) / g.r,
			drive: (gear_rate(rim, k) * R) / g.r,
			on: null, // the rim is on screen from the first frame; nobody waits
		}),
	];
}

/**
 * Turn a route into a leg: where it is at `dt` into its trip, what it owes
 * there, and how long the whole thing takes.
 *
 * Three passes, none of them clever. Bank the geometry along the path — paid
 * by the inch, so it needs no clock at all. Hand the path to `tempo`, which
 * decides how the time is spent. Then bank the drive, which is paid by the
 * second and so has to wait for the tempo to exist.
 *
 * The drive is banked off `first_at` — the moment the trip *reaches* each
 * segment, which is the same instant `seg_at` starts answering with it — and
 * each segment's opening balance is the one before it, carried. Chaining it
 * that way rather than measuring each segment's span independently is what
 * makes `spin` continuous at a handoff **by construction**: at the join,
 * both segments' formulae are the same number, whatever the tempo did in
 * between. A dwell sits exactly on such a join, and holds the gear there,
 * so this is not a nicety.
 */
function fly(g, segs, k) {
	let len = 0;
	let theta = 0;
	for (const s of segs) {
		s.s0 = len;
		s.th0 = theta;
		theta += s.roll * s.len;
		len += s.len;
	}
	// where the metal underfoot changes hands — the engagements, and so the
	// places a dwell belongs
	const stops = [];
	for (let i = 1; i < segs.length; i++)
		if (segs[i].on !== segs[i - 1].on) stops.push(segs[i].s0);
	const turned = segs.reduce((a, s) => a + Math.abs(s.roll * s.len), 0);
	const seg_at = (d) => {
		let hit = segs[0];
		for (const s of segs) {
			hit = s;
			if (d < s.s0 + s.len) break;
		}
		return hit;
	};
	const tp = tempo(len, (turned * g.teeth) / 360, stops, k);
	let bank = 0;
	let was = null;
	for (const s of segs) {
		s.enter = tp.first_at(s.s0);
		if (was) bank += was.drive * (s.enter - was.enter);
		s.bank = bank;
		was = s;
	}
	bank += was.drive * (tp.dur - was.enter);
	return {
		segs,
		len,
		dur: tp.dur,
		tp,
		seg_at,
		/** whose crest it is on `dt` into the trip, if anyone's — all the
		 *  release needs to tell a landing from a collision */
		on_at: (dt) =>
			seg_at(tp.len_at(Math.max(0, Math.min(tp.dur, dt)))).on?.gear ?? null,
		/** the path's whole turn, and the whole of what the metal handed over —
		 *  both read at the end, because that is where `spin` is pinned to zero */
		theta,
		bank,
		/** what the machine turns this gear for nothing, per second */
		free: turn(g.teeth, g.dir) / k.cycle,
	};
}

/** where a leg is, `dt` into its trip — the one thing `release.js` needs */
const walk_at = (l, dt) => {
	const d = l.tp.len_at(Math.max(0, Math.min(l.dur, dt)));
	const s = l.seg_at(d);
	return sample(s, s.len > 0 ? clamp01((d - s.s0) / s.len) : 1).at;
};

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
	const raw = (Array.isArray(sol) ? null : sol.rails) ?? [];
	const frame = (Array.isArray(sol) ? null : sol.frame) ?? [0, 0];
	// A rack travels, and a gear riding it has to know how fast — so each rail
	// is copied carrying the speed its own metal runs at, read off whichever
	// gear the finished machine seats on it (`roll.js`). Copied, not written
	// through: the solver's output is the solver's.
	const rails = raw.map((r) => ({ ...r, vel: rack_vel(r, gears, k) }));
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
		const after = a.after == null ? null : (index.get(a.after) ?? null);
		// Nobody could deliver it — a layout with no rails, or a seat no order
		// can reach over the crests. It still takes its turn — it just takes it
		// standing still, fading up in its own slot. Letting it simply *be
		// there* from the first frame would be worse than dull: the gears that
		// do roll would roll straight through it, since a walk only goes round
		// what the schedule says has already arrived.
		if (!segs?.length)
			return {
				segs: null,
				seat: g.at,
				len: 0,
				dur: k.min,
				at: () => g.at,
				on_at: () => null,
				after,
			};
		const l = fly(g, segs, k);
		l.at = (dt) => walk_at(l, dt);
		l.after = after;
		return l;
	});
	if (!legs.some(Boolean)) return null;
	// Departures. A gear that walked came over the machine, so the machine has
	// to be under it — but only the parts it actually touches, and only by the
	// time it gets to them. That is `release.js`, and it is what lets several
	// gears be in the air at once without any of them ever meeting.
	const flying = order.filter((i) => legs[i]);
	release(gears, legs, flying, k);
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
	const all_in = Math.max(0, ...rolled.map((i) => legs[i]?.t1 ?? 0));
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
	const dt = st.t - l.t0;
	const u = l.dur > 0 ? clamp01(dt / l.dur) : 1;
	// nobody could roll it in: it arrives by simply being there, in its turn —
	// fading over its whole leg, which is what lets one lowered *with* the
	// deferred rack (see `start`) track the rack's own coming-down exactly
	if (!l.segs) return { at: l.seat, spin: 0, opacity: st.t < l.t0 ? 0 : u };
	const d = l.tp.len_at(dt);
	const s = l.seg_at(d);
	const p = s.len > 0 ? clamp01((d - s.s0) / s.len) : 1;
	return {
		at: sample(s, p).at,
		// …the path's own turn, plus what the metal underneath handed over,
		// less what the machine is giving away for free — all read backwards
		// from the seat, where every one of them is spent
		spin:
			s.th0 +
			s.roll * (d - s.s0) -
			l.theta +
			(s.bank + s.drive * (dt - s.enter) - l.bank) -
			l.free * (dt - l.dur),
		opacity: st.t < l.t0 ? 0 : clamp01(u / (k.fade || 1e-9)),
	};
}
