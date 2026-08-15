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
import { turn, mesh_phase, rack_seat, ADD, P } from "../gears.js";
import { KNOBS } from "./knobs.js";
import { TAU, DEG, clamp01, sample, arc_seg, bear } from "./segments.js";
import { gear_rate, rack_vel } from "./roll.js";
import { plan } from "./plan.js";
import { route } from "./route.js";
import { bite_cap } from "./clearance.js";
import { tempo } from "./tempo.js";
import { release } from "./release.js";

/** tip circle tangent to tip circle — the metal's boundary (`clearance.js`) */
const KISS = 2 * ADD;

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
function fly(g, segs, k, extras) {
	let len = 0;
	let theta = 0;
	for (const s of segs) {
		s.s0 = len;
		s.th0 = theta;
		theta += s.roll * s.len;
		len += s.len;
	}
	// Where the metal underfoot changes hands — the engagements, and so the
	// places a dwell belongs. `extras` lengthens them one at a time; see `tune`.
	// A dip below the kiss on the *same* metal is a bite too: at and above the
	// kiss the gear rolls on its tips, whose rate is not the mesh's, so every
	// time the teeth go back in, the phase question is open again — one hug
	// stretch can engage its own carrier several times, over each intruder it
	// rose to clear (`route.js`'s contour), and each re-entry is caught,
	// bought and paid for on its own.
	const bites = [];
	for (let i = 1; i < segs.length; i++) {
		const hand = segs[i].on !== segs[i - 1].on;
		const dip =
			!hand &&
			segs[i].on &&
			segs[i].off[0] >= KISS - 1e-6 &&
			segs[i].off[1] < KISS - 1e-6;
		if (hand || dip) bites.push(i);
	}
	const stops = bites.map((i, j) => ({ s: segs[i].s0, extra: extras?.[j] ?? 0 }));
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
	// the run each engagement opens, so `tune` knows whose teeth it is entering
	const runs = bites.map((i, j) => ({
		on: segs[i].on,
		from: segs[i].s0,
		to: (bites[j + 1] != null ? segs[bites[j + 1]].s0 : len),
	}));
	// A dwell makes the trip flat in arc length, so a join under one has two
	// moments: when the wait begins and when it ends. `enter` is the first —
	// when contact with the new metal *could* begin, which is what the release
	// holds departures against. But the wait itself is spent leaning on the
	// **old** metal: the gear stands at the transfer, at the kiss, idled by
	// the crest it just left while the next one's teeth sweep past underneath
	// — which is the entire mechanism by which a dwell buys phase (`tune`).
	// Billed to the new metal instead, the wait would turn the gear at
	// exactly the rate that keeps its offset against that carrier constant,
	// and no amount of waiting could ever buy anything — by definition. So
	// each segment's drive is billed from `bill`, the moment its wait ends.
	let bank = 0;
	let was = null;
	segs.forEach((s, i) => {
		s.enter = tp.first_at(s.s0);
		s.bill = bites.includes(i) ? tp.last_at(s.s0) : s.enter;
		s.prev = was;
		if (was) bank += was.drive * (s.bill - was.bill);
		s.bank = bank;
		was = s;
	});
	bank += was.drive * (tp.dur - was.bill);
	return {
		segs,
		len,
		dur: tp.dur,
		tp,
		runs,
		extras: extras ?? runs.map(() => 0),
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

/** the least height a run rides off its own metal — what, if anything, of
 *  it is actually interleaved, and so whether its phase is anyone's business */
const run_low = (l, run) => {
	let low = Infinity;
	for (const s of l.segs) {
		if (s.s0 < run.from - 1e-9 || s.s0 >= run.to - 1e-9) continue;
		low = Math.min(low, s.off[0], s.off[1]);
	}
	return low;
};

const frac = (x) => x - Math.floor(x);
const fold_t = (x) => x - Math.round(x);
/** where a gear's teeth are on the drawn frame, in pitch units */
const teeth_at = (g, th) => frac(g.phase - (th * g.teeth) / 360);

/** the composed rotation of a flying gear, `dt` into a leg that left at `t0` */
function turned_by(g, l, dt, k) {
	const d = l.tp.len_at(dt);
	let s = l.seg_at(d);
	// under a dwell the clock is before the new segment's `bill`: the wait
	// still belongs to the old metal, so read the old segment's formula — the
	// two agree exactly at `bill`, which is the step onto the new crest
	while (s.prev && dt < s.bill) s = s.prev;
	const spin =
		s.th0 +
		s.roll * (d - s.s0) -
		l.theta +
		(s.bank + s.drive * (dt - s.bill) - l.bank) -
		l.free * (dt - l.dur);
	return { spin, at: sample(s, s.len > 0 ? (d - s.s0) / s.len : 0).at };
}

/**
 * How far this leg's teeth sit out of the gap of the carrier it is entering,
 * in teeth, on the frame the browser actually composites. Speaks gear *and*
 * rack — a rack's gap is anchored by whichever gear the solved machine seats
 * on it (`start` writes `q0`/`flow` onto the rail), so a rack nothing seats
 * on has no phase to be out of, and answers null.
 *
 * Measured at the run's **deepest** point, not its middle: below the kiss the
 * offset is pinned by rolling and constant, but a run may end riding back up
 * on its tips — whose rate is not the mesh's — and the middle can land
 * there. The deepest point is where the teeth actually interleave, which is
 * the only place the answer matters.
 */
function off_gap(g, l, t0, run, k) {
	const o = run.on?.gear;
	const rl = run.on?.rail;
	if (!o && (!rl || rl.q0 == null)) return null;
	let d = (run.from + run.to) / 2;
	let low = Infinity;
	for (const s of l.segs) {
		if (s.s0 < run.from - 1e-9 || s.s0 >= run.to - 1e-9) continue;
		const h = Math.min(s.off[0], s.off[1]);
		if (h < low - 1e-9) {
			low = h;
			d = s.s0 + s.len / 2;
		}
	}
	const dt = l.tp.first_at(d);
	const { spin, at } = turned_by(g, l, dt, k);
	const phi = (t0 + dt) / k.cycle;
	const mine = teeth_at(g, phi * turn(g.teeth, g.dir) + spin);
	const want = o
		? mesh_phase(
				teeth_at(o, phi * turn(o.teeth, o.dir)),
				o.teeth,
				g.teeth,
				bear(at, o.at)
			)
		: rack_seat(g.teeth, at, rl, (t0 + dt) * rl.flow) + rl.q0;
	return fold_t(mine - want);
}

/**
 * Buy the phase with **time**, which is the one currency the entrance has
 * spare.
 *
 * The geometry is already solved: the path is the path, and a gear rolling
 * along it is phase-exact against the surface it seats on and carries some
 * fixed offset against every other crest it crosses. That offset cannot be
 * argued with by moving the gear — rolling preserves it, and the handoffs
 * are geometric intersections with no slack in them.
 *
 * But it *can* be argued with by waiting. The contact law is split into a
 * part paid by the inch and a part paid by the second, so pausing the gear
 * does not pause the machine: hold it a moment longer before it comes down
 * on a crest and that crest turns on underneath it, arriving with a
 * different tooth presented. The relation is exact and linear — the carrier
 * advances at its own seated rate — and it is periodic in one tooth, so the
 * correction is never more than one tooth of the carrier's time, a few tens
 * of milliseconds. It reads as the gear catching, which is what a dwell is
 * for anyway.
 *
 * Nothing about the geometry moves, so nothing that was proved about it
 * needs proving again; and `spin` is pinned to zero at the seat by
 * construction rather than by cancellation, so no amount of retiming can
 * disturb the landing. That is why this is cheap: it is the one knob that
 * cannot break anything.
 */
function tune(g, l, k, t0, rebuild) {
	if (!l.segs || !l.runs?.length) return l;
	// `fly` writes the tempo's bookkeeping onto the segments themselves, which
	// every trial shares — so a leg is only valid until the next rebuild. Keep
	// the numbers, not the leg, and rebuild to read anything.
	let extras = l.extras.slice();
	/** every engagement's error at once, on a leg built for exactly these */
	const errs = (xs) => {
		const t = rebuild(xs);
		return t.runs.map((r) => (r.on?.gear ? off_gap(g, t, t0, r, k) : null));
	};
	let now = errs(extras);
	// The coupling runs one way: an extra delays its own engagement and
	// everything after it, and touches nothing before. So the system is
	// triangular, and the honest sweep is greedy — zero each engagement's own
	// gap in trip order, and let the later extras pay for whatever the shift
	// did downstream, exactly as they were going to anyway. (Judging every
	// trial on the *total* error deadlocks here: fixing the first engagement
	// unsettles all the later, still-untuned ones, the sum goes up, and the
	// one move that mattered gets refused.)
	for (let pass = 0; pass < 2; pass++) {
		let moved = false;
		for (let j = 0; j < extras.length; j++) {
			const on = l.runs[j].on;
			const o = on?.gear;
			if ((!o && on?.rail?.q0 == null) || now[j] == null || Math.abs(now[j]) < 2e-3)
				continue;
			// a run that never puts its teeth in has no phase to buy
			if (run_low(l, l.runs[j]) >= KISS - 1e-6) continue;
			// one tooth of this carrier's turn, in seconds — the scale of the
			// hunt, though not its period: a dwelling gear is still being driven,
			// so the *purchase rate* — teeth of gap per second of dwell — is the
			// carrier's rate less what the drive hands back, and only measuring
			// it tells you what a second buys
			const per = o
				? Math.abs(360 / ((turn(o.teeth, o.dir) / k.cycle) * o.teeth))
				: 1 / Math.max(Math.abs(on.rail.flow), 1e-9);
			const try_at = (add) => {
				const xs = extras.slice();
				xs[j] = Math.max(0, add);
				const es = errs(xs);
				return { at: es[j] == null ? Infinity : Math.abs(es[j]), xs, es, add: xs[j] };
			};
			// the response is exactly linear in the extra — every rate in it is a
			// constant — so read the gain off one probe and walk straight to the
			// zero, re-reading only for the fold's wraps
			let gain = 0;
			for (const h of [per / 8, per / 2]) {
				const p = try_at(extras[j] + h);
				const d = p.es[j] == null ? 0 : p.es[j] - now[j];
				if (Math.abs(d) > 5e-3) {
					gain = d / h;
					break;
				}
			}
			if (!gain) continue; // this dwell buys nothing; the kiss was the walk's
			// what the whole correction may cost: a purchase period much longer
			// than a tooth of the carrier's time means the drive is handing back
			// nearly everything the wait buys — a gap with a price, but not one
			// worth a visible freeze. Leave it; the depth referee in `start`
			// will keep the teeth out of what was never paid for.
			const lim = Math.min(3 * per, 1.5 * k.cycle);
			let pick = null;
			let at = extras[j];
			let err = now[j];
			for (let i = 0; i < 6 && Math.abs(err) > 1e-3; i++) {
				let d = -err / gain;
				// dwells only lengthen: a cut that would go negative wraps forward
				// by the true period, one whole tooth of purchase
				if (at + d < 0) d += 1 / Math.abs(gain);
				if (at + d > lim) break;
				const t = try_at(at + d);
				if (t.es[j] == null) break;
				at = t.add;
				err = t.es[j];
				pick = t;
			}
			if (pick && Math.abs(err) < Math.abs(now[j]) - 1e-4) {
				extras = pick.xs;
				now = pick.es;
				moved = true;
			}
		}
		if (!moved) break;
	}
	return rebuild(extras);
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
	const rails = raw.map((r) => {
		const rl = { ...r, vel: rack_vel(r, gears, k) };
		// …and its *phase*: a rack's teeth are where the machine says they are,
		// anchored by whichever gear the solved layout seats on it — seated or
		// not yet arrived, the seat is the layout's own claim. `off_gap` reads
		// these to price a rack's gap, which is what lets a walk hug one.
		const ax = rl.axis ?? 0;
		const anchor = gears.find(
			(g) => Math.abs(rl.dir * (g.at[ax] - rl.x) - g.r) < 1e-6
		);
		if (anchor) {
			rl.flow = rl.vel[1 - ax] / P;
			rl.q0 = fold_t(
				teeth_at(anchor, 0) - rack_seat(anchor.teeth, anchor.at, rl, 0)
			);
		}
		return rl;
	});
	/** which end of the rails this layout hands its gears in from, if it says.
	 * The curve means it: up out of the bottom corner, whatever the gear will
	 * do when it gets there; every other door stays as fallback. A layout that
	 * says nothing gets every door — the train's four corners, and any crest
	 * that pokes off the frame — and the shortest trip wins. */
	const ends = (Array.isArray(sol) ? null : sol.entry) ?? null;
	const pref = ends?.w ? (ends.w > 0 ? -1 : 1) : 0;
	/**
	 * …and `scatter` lets a gear toss for the other end instead.
	 *
	 * Hashed from `seed` and the gear's index rather than drawn from
	 * `Math.random`, because this file's first promise is that two entrances
	 * from the same solve draw the same frames — a replay has to be a replay.
	 * Two draws per gear: one for whether to ignore the layout's taste, one
	 * for which way to go instead.
	 */
	const dice = (n) => {
		let x = Math.imul((n ^ 0x9e3779b9) >>> 0, 0x85ebca6b);
		x = (x ^ (x >>> 13)) >>> 0;
		x = Math.imul(x, 0xc2b2ae35);
		return ((x ^ (x >>> 16)) >>> 0) / 4294967296;
	};
	const salt = Math.round((k.seed ?? 0) * 1e4) * 0x2545f49;
	const doors =
		k.scatter > 0
			? (i) =>
					dice(salt + i * 2 + 1) < k.scatter
						? dice(salt + i * 2 + 2) < 0.5
							? -1
							: 1
						: pref
			: pref;
	const index = new Map(gears.map((g, i) => [g.name, i]));

	const walkers = [];
	gears.forEach((g, i) => {
		const kind = g.arrive?.kind;
		if (kind === "pivot" || kind === "slide") walkers.push(i);
	});
	const { order, segs: found, defer } = plan(gears, walkers, rails, doors, frame, k);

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
	const depart = () => {
		legs.forEach((l) => {
			if (l) l.t0 = l.t1 = null;
		});
		release(gears, legs, flying, k);
		legs.forEach((l, i) => {
			if (!l || l.t0 != null) return;
			l.t0 = i * k.stagger;
			l.t1 = l.t0 + l.dur;
		});
	};
	depart();
	/**
	 * …and now buy the phase with the dwell (`tune`). A gear's teeth meet a
	 * crest it is only crossing at whatever offset the geometry left it; that
	 * offset is fixed against the path, but not against the *clock*, because
	 * the crest turns while the gear waits. So hold it a little longer at
	 * each engagement until the tooth it comes down on is the right one.
	 *
	 * Retiming is the one change that cannot cost anything: the geometry is
	 * untouched, so every clearance already proved still holds, and the
	 * landing is pinned to zero by construction rather than by arithmetic.
	 * Only the durations move, so the departures are simply worked out again.
	 *
	 * But a phase bought is bought **at a departure time**, and tuning moves
	 * durations, which moves departures — so a tuning done before the deal is
	 * final is money down the drain, and it is exactly the money the hug
	 * spends (`route.js`). The release is causal: a gear's departure reads
	 * only the legs released before it. So settle them in that order — tune
	 * one, re-deal, and if its own departure moved under it (its tempo is
	 * part of its own release), tune it again at the time it actually got.
	 * Once it holds still it is final: nothing later can move it.
	 *
	 * And when it holds still, the metal referees the purchase. Some gaps
	 * genuinely have no price — a carrier whose drive matches the last one's
	 * hands back during the wait exactly what the wait was for — and a
	 * residual the teeth cannot forgive at the depth the walk rides is a hug
	 * that was never really licensed. So cap that carrier's ride at the depth
	 * the residual *does* fit (`bite_cap`), walk the same path again at the
	 * capped heights, and re-deal: the route is deterministic, so nothing
	 * moves but how deep it dares. At worst a cap reaches the kiss, which is
	 * the walk that was always safe.
	 */
	if (k.dwell > 0) {
		const rs = defer < 0 ? rails : rails.filter((_, j) => j !== defer);
		const fixed = gears.filter((_, j) => !walkers.includes(j));
		const seated_for = (i) => {
			const p = order.indexOf(i);
			return [...fixed, ...order.slice(0, p).map((j) => gears[j])];
		};
		for (const i of flying) {
			if (!legs[i]?.segs) continue;
			// keyed by a gear's name or the rail object itself (`route` reads both)
			const caps = new Map();
			for (let deal = 0; deal < 6; deal++) {
				const l = legs[i];
				const at = l.t0;
				const rebuild = (extras) => {
					const t = fly(gears[i], l.segs, k, extras);
					t.at = (dt) => walk_at(t, dt);
					t.after = l.after;
					return t;
				};
				const tuned = tune(gears[i], l, k, at, rebuild);
				if (tuned !== l) legs[i] = tuned;
				// the purchase is in absolute time, so pin the departure it was made
				// at — lengthening the trip loosens this gear's own floors, and an
				// unpinned re-deal slides it earlier by exactly the dwell bought,
				// refunding the phase (`release.js` honours the pin)
				legs[i].pin = at;
				depart();
				if (Math.abs(legs[i].t0 - at) > 1e-9) continue; // moved: tune there
				// ── the deal stands; now every bought hug answers to the metal ──
				const t = legs[i];
				let vetoed = false;
				for (const r of t.runs) {
					const who = r.on?.gear?.name ?? r.on?.rail;
					if (who == null) continue;
					const err = off_gap(gears[i], t, at, r, k);
					if (err == null) continue;
					// how deep this run actually rides into the carrier's teeth
					const deep = t.segs.reduce(
						(m, s) =>
							s.s0 >= r.from - 1e-9 && s.s0 < r.to - 1e-9
								? Math.max(m, KISS - Math.min(s.off[0], s.off[1]))
								: m,
						0
					);
					const cap = Math.max(0, bite_cap(err));
					if (globalThis.__DEAL_DEBUG)
						console.log(`  ${gears[i].name} deal${deal} run on ${r.on?.gear?.name ?? "rack"}: err=${err.toFixed(3)} deep=${deep.toFixed(2)} cap=${cap.toFixed(2)}`);
					if (deep > cap + 1e-3) {
						caps.set(who, Math.max(caps.get(who) ?? 0, KISS - cap));
						vetoed = true;
					}
				}
				if (!vetoed) break;
				const pref_i = typeof doors === "function" ? doors(i) : doors;
				const segs = route(gears[i], seated_for(i), rs, pref_i, frame, k, caps);
				if (!segs) break; // cannot happen; keep the tuned leg regardless
				const nl = fly(gears[i], segs, k);
				nl.at = (dt) => walk_at(nl, dt);
				nl.after = legs[i].after;
				nl.pin = at;
				legs[i] = nl;
				depart();
			}
		}
	}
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
	let s = l.seg_at(d);
	// under a dwell, the wait belongs to the old metal — see `turned_by`
	while (s.prev && dt < s.bill) s = s.prev;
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
			(s.bank + s.drive * (dt - s.bill) - l.bank) -
			l.free * (dt - l.dur),
		opacity: st.t < l.t0 ? 0 : clamp01(u / (k.fade || 1e-9)),
	};
}
