/**
 * The entrance, solved (docs/ui/chrome.md, "The entrance — rolling in from the
 * mesh math").
 *
 * A gear that is *moved* to a new position owes rotation; a gear that arrives
 * by **rolling** owes none — it is already turning the right way, at the right
 * speed, at every point of the trip. So the entrance is not an easing curve
 * applied to a position. It is a part being fitted: it comes in on the rack,
 * rolls along the machine that is already there, and drops into its own slot.
 *
 * **Nothing crosses open air.** That is the whole brief and it is also the
 * whole difficulty, because of one fact about gears:
 *
 * > A gear can only be phase-exact with **one** driver at a time.
 *
 * The moment it touches a second thing, its phase is asked to satisfy two
 * equations at once and they disagree. Measured on the real curve layouts, the
 * rack and the head disagree by 0.02 to 0.37 of a tooth at the very point
 * where a gear would hand off from one to the other — arbitrary, no hidden
 * consistency to exploit. A literal rolling walk over the machine therefore
 * crunches teeth at every handoff, by up to half a tooth, which at overlay
 * scale is about ten pixels of one tooth through another.
 *
 * The way out is to notice **what the walk is for**. It is not for meshing; it
 * is for getting there without floating. So the walk happens on the **crests**:
 * tip circle to tip circle, `lift` further out than mesh. There the gear is
 * visibly touching and visibly rolling, it *cannot* overlap anything (tangent
 * tip circles never intersect — the whole path is collision-free by
 * construction, not by luck), and there is no phase to obey, because riding on
 * the crests of a tooth is friction, not engagement.
 *
 * Then, and only at the end, it drops the `lift` into its slot, on its
 * driver's own equation, which is the one moment the eye is reading teeth —
 * and that moment is exact. Deflating along the line of centres with the phase
 * already right only ever *increases* engagement, so the drop cannot clash
 * either. It is how a gear goes on by hand: ride the crests until you find the
 * gap.
 *
 * Two consequences worth stating, because both look like bugs and neither is:
 *
 *   - **They all come in from the same end.** Direction used to be forced —
 *     a gear rolling *in mesh* must roll the way it turns, and chain
 *     neighbours turn opposite ways, so half of them would have had to enter
 *     from the far end of the rack. On the crests there is no mesh to obey,
 *     so every gear can come up the same rail from the same side. Half of
 *     them are therefore rolling against their resting direction on the way
 *     in and settle *through* zero as they seat. That is what actually
 *     happens to a part you roll into a running machine, and at these speeds
 *     (the walk is an order of magnitude faster than the machine's own turn)
 *     it reads as arriving and slowing down.
 *   - **Later gears travel further, and the last one climbs the lot.** The
 *     chain climbs away from the rack, so its seats are all up-and-away from
 *     the gear that drives them, and the only end you can climb a ladder from
 *     is the bottom. Each new gear therefore walks the whole flank of what is
 *     already there. That is the layout's fact, not the animation's: the trips
 *     grow because the machine does.
 *
 * Two layouts sit outside all of it, at opposite ends:
 *
 *   - **The ring** needs none of it. Its planets are *inside* their driver
 *     from the first frame — no outside to come from, nothing to walk over —
 *     so they arrive the one honest way: round the rim, in mesh the whole way,
 *     one arc, exact. `sweep` is theirs alone.
 *   - **The train** can't have it. Racks on both sides and neighbours on the
 *     others is a cage, which is the same finding `retract` makes when it
 *     returns 0 in the middle of one: there is no room to lift a gear out, so
 *     there is none to roll one in either. Its gears fade in — *in turn*,
 *     because one that were simply present from the first frame is one the
 *     others would roll straight through.
 *
 * Everything is a pure function of `t`, which the caller's one rAF loop
 * advances (docs/ui/chrome.md, "One clock"). Nothing in here integrates, and
 * two entrances from the same solve draw the same frames.
 */

import { ADD } from "./gears.js";

/**
 * The knobs. The shape of the motion is the machine's, so what is left to turn
 * is how far off the metal it rides, how long it takes, and how it settles.
 */
export const KNOBS = {
	/**
	 * How far outside mesh the walk rides, in module units. `2 * ADD` is tip
	 * circle on tip circle — the crests just kissing, which is the largest
	 * value that still reads as contact and the smallest that can never
	 * overlap. Below it the teeth start to interpenetrate (there is no phase
	 * out here to keep them out of each other's way); above it the gear
	 * visibly hovers.
	 */
	lift: 2 * ADD,
	/** the share of the last leg spent dropping that `lift` into the slot */
	drop: 0.45,
	/** seconds to walk the long side of the frame; every trip is at this speed */
	roll: 0.5,
	/** …but no gear's trip is shorter than this, however near it seats */
	min: 0.18,
	/** s between one gear seating and the next setting off */
	stagger: 0.06,
	/**
	 * s for the frame to arrive. It **fades**: a rack has no natural start
	 * (`gears.js` draws them past both ends, so no end ever shows) and a ring
	 * that flew would be the one thing on screen not meshing anything.
	 */
	frame: 0.3,
	/** the share of its own trip a gear spends fading up */
	fade: 0.15,
	/**
	 * The ring's, and the ring's only: how much of itself a planet turns on its
	 * way round the rim, in radians. The doc's δ — in radians of the gear's own
	 * turn and not of bearing, so an 18-tooth planet and a 26-tooth one come in
	 * having rolled the same fraction of themselves.
	 */
	sweep: 1.6,
};

const TAU = 2 * Math.PI;
const DEG = 180 / Math.PI;
const clamp01 = (u) => (u < 0 ? 0 : u > 1 ? 1 : u);
/**
 * Smooth at both ends. The far end is not taste: a gear still travelling when
 * it lands is a gear whose teeth arrive at a speed the machine isn't turning
 * at. Zero velocity at u = 1 is what makes the join invisible, and the near
 * end is smooth for the mirror reason, since it sets off from nothing.
 *
 * Note what this does to the rotation, which is the effect the brief asked for
 * and nobody has to author: the gear turns fastest in the middle of its trip
 * and settles into the machine's own rate exactly as it seats. It speeds up
 * because it is rolling somewhere, and stops because it arrived.
 */
const glide = (u) => u * u * (3 - 2 * u);
const lerp = (a, b, u) => a + (b - a) * u;
/** an angle folded into (−π, π] */
const fold = (x) => x - TAU * Math.round(x / TAU);
/**
 * Bearings run **y-flipped**, as they do throughout `gears.js`: a point at
 * bearing b and radius R from c is `c + R·(cos b, −sin b)`. Angles are then
 * ordinary maths angles about a y-down canvas, which is the one convention the
 * solvers' own equations are written in.
 */
const bear = (p, c) => Math.atan2(-(p[1] - c[1]), p[0] - c[0]);
const at_b = (c, R, b) => [c[0] + R * Math.cos(b), c[1] - R * Math.sin(b)];
/** the way a point moves as its bearing grows — a unit, since `at_b` is polar */
const tang = (b) => [-Math.sin(b), -Math.cos(b)];
/**
 * How fast a rolling gear turns, per unit of travel: the contact point has to
 * stand still, and that fixes both the rate and the sign.
 *
 *     ω = (v × n) / R
 *
 * with `v` the way the centre goes, `n` the way the surface lies from it, and
 * `R` the radius that is doing the rolling. One rule for a rack and for a
 * gear, and it agrees with the solvers' own `arrive.k` wherever both apply —
 * which is the check that the crest walk and the mesh are the same physics.
 */
const roll_rate = (v, n, R) => ((v[0] * n[1] - v[1] * n[0]) / R) * DEG;

// ── the walk ────────────────────────────────────────────────────────────────

/**
 * A segment is a piece of surface the gear rolls on, with the whole of its
 * motion in it: where it is, how far off the metal (`off`, so the last one can
 * put it down), and how much of its own turn it owes over the length. Two
 * shapes — a rack's straight and a gear's arc — and the walker doesn't care
 * which is which.
 */
const line_seg = (p0, v, n, len, off, spin) => ({
	arc: false,
	p0,
	v,
	n,
	len,
	off,
	spin,
});
const arc_seg = (c, rad, b0, db, off, spin) => ({
	arc: true,
	c,
	/** the distance between centres at **mesh**; `off` is what holds it out */
	rad,
	b0,
	db,
	len: Math.abs(db) * (rad + off[0]),
	off,
	spin,
});

/** where a segment puts the gear, and how much turn it still owes there */
function sample(s, u) {
	const off = lerp(s.off[0], s.off[1], u);
	if (s.arc) {
		const b = s.b0 + s.db * u;
		return { at: at_b(s.c, s.rad + off, b), b };
	}
	const t = s.len * u;
	return {
		at: [s.p0[0] + s.v[0] * t - s.n[0] * off, s.p0[1] + s.v[1] * t - s.n[1] * off],
	};
}

/** cut one in two at `u`, so the tail can be the drop */
function split(s, u) {
	const mid = lerp(s.off[0], s.off[1], u);
	const head = { ...s, off: [s.off[0], mid], spin: s.spin * u };
	const tail = { ...s, off: [mid, s.off[1]], spin: s.spin * (1 - u) };
	if (s.arc) {
		head.db = s.db * u;
		head.len = s.len * u;
		tail.b0 = s.b0 + s.db * u;
		tail.db = s.db * (1 - u);
		tail.len = s.len * (1 - u);
	} else {
		head.len = s.len * u;
		tail.p0 = [s.p0[0] + s.v[0] * s.len * u, s.p0[1] + s.v[1] * s.len * u];
		tail.len = s.len * (1 - u);
	}
	return [head, tail];
}

/**
 * Where a gear orbiting `cur` first touches `o`, as a sweep from `b0` the way
 * `sig` goes — the law of cosines, and null when the two never meet.
 */
function meets(cur, o, b0, sig) {
	const dx = o.c[0] - cur.c[0];
	const dy = o.c[1] - cur.c[1];
	const D = Math.hypot(dx, dy);
	if (D < 1e-9) return null;
	const cos = (cur.R * cur.R + D * D - o.R * o.R) / (2 * cur.R * D);
	if (!(cos >= -1 && cos <= 1)) return null;
	const bd = Math.atan2(-dy, dx);
	const w = Math.acos(cos);
	let best = null;
	for (const b of [bd + w, bd - w]) {
		let s = fold(b - b0);
		if (sig > 0 ? s < 1e-9 : s > -1e-9) s += sig * TAU;
		if (best === null || Math.abs(s) < Math.abs(best)) best = s;
	}
	return best;
}

/**
 * …and where it rolls off a gear onto a rack: the sweep, from `b0` the way
 * `sig` goes, at which it would cross the line it can ride that rack on —
 * counting only the crossings where it is heading *into* the rack, since the
 * one where it is leaving is behind it by definition.
 */
function leaves(cur, rail, need, b0, sig) {
	const ax = rail.axis;
	const R = cur.R;
	const want = rail.x + rail.dir * need;
	// p[ax] is `c + R·cos b` across, `c − R·sin b` down
	const q = ax ? (cur.c[ax] - want) / R : (want - cur.c[ax]) / R;
	if (!(q >= -1 && q <= 1)) return null;
	const w = ax ? Math.asin(q) : Math.acos(q);
	let best = null;
	for (const b of ax ? [w, Math.PI - w] : [w, -w]) {
		const slope = ax ? -R * Math.cos(b) : -R * Math.sin(b); // d p[ax] / d b
		if (rail.dir * slope * sig >= -1e-12) continue; // going away, not in
		let s = fold(b - b0);
		// A crossing at no sweep at all is not one turn away, it is **here**:
		// the gear is against the rack and rolling into it, which is a wedge and
		// the caller's cue to give up on this end. Wrapping it would send it all
		// the way round instead, straight through the rack it is already on.
		if (Math.abs(s) > 1e-6 && (sig > 0 ? s < 0 : s > 0)) s += sig * TAU;
		else if (Math.abs(s) <= 1e-6) s = 0;
		if (best === null || Math.abs(s) < Math.abs(best)) best = s;
	}
	return best;
}

const MAX_LEGS = 12;

/**
 * The march: roll `g` in along `enter` (travelling `w` along it) and over
 * whatever is already there, until it reaches its own slot. Returns the
 * segments, or null when this rail and this end can't deliver it — the caller
 * then tries another, and a gear nobody can deliver simply doesn't fly.
 *
 * The rule at every step is the same one, and it is the whole algorithm: **go
 * until you touch something, then go round that.** The *first* thing touched,
 * always — which is what keeps the gear outside everything else, since it
 * never gets to pass through a surface it has not been handed to. A rack is
 * one of those surfaces like any other: roll into one and you roll along it,
 * which is what lets a gear cross a train and come at its seat from the far
 * side.
 */
function march(g, seated, rails, enter, w, frame, k) {
	const a = g.arrive;
	if (!a || (a.kind !== "pivot" && a.kind !== "slide")) return null;
	const lift = k.lift;
	/** the radius that does the rolling out here — half the lift each, so the
	 *  two crest radii still add up to the distance between the centres */
	const Ri = g.r + lift / 2;
	const obs = seated.map((o) => ({
		c: o.at,
		R: g.r + o.r + lift,
		mesh: g.r + o.r,
		name: o.name,
	}));
	/** the one it will actually mesh, and the bearing it owes it */
	const prev = a.kind === "pivot" ? obs.find((o) => o.name === a.after) : null;
	if (a.kind === "pivot" && !prev) return null;
	/** …or the rack it will, in which case only that one can take it home */
	const home = (r) =>
		a.kind === "slide" && Math.abs(r.x + r.dir * g.r - a.at[r.axis]) < 1e-6;

	const segs = [];
	let on = { rail: enter, w, t: w > 0 ? -(g.tip + 1) : frame[1 - enter.axis] + g.tip + 1 };
	let pos = null;
	let vel = null;

	for (let step = 0; step < MAX_LEGS; step++) {
		if (on.rail) {
			// ── along a rack, to the first thing in the way ──
			const { rail } = on;
			const ax = rail.axis;
			const tv = 1 - ax;
			const n = [0, 0];
			n[ax] = -rail.dir; // from the gear's centre towards the rack
			const v = [0, 0];
			v[tv] = on.w;
			/** the centre's line when it *meshes* the rack; `off` lifts it clear */
			const p0 = [0, 0];
			p0[ax] = rail.x + rail.dir * g.r;
			p0[tv] = on.t;
			const ride = rail.x + rail.dir * (g.r + lift);
			const mine = home(rail);
			let stop = mine ? (a.at[tv] - on.t) * on.w : Infinity;
			if (mine && stop <= 1e-9) return null; // its seat is behind it
			let hit = null;
			for (const o of obs) {
				const d = ride - o.c[ax];
				if (Math.abs(d) >= o.R) continue;
				const half = Math.sqrt(o.R * o.R - d * d);
				for (const q of [o.c[tv] - half, o.c[tv] + half]) {
					const s = (q - on.t) * on.w;
					if (s > 1e-9 && s < stop) {
						stop = s;
						hit = o;
					}
				}
			}
			if (!isFinite(stop)) return null; // nothing to roll onto, no seat: dead end
			segs.push(line_seg(p0, v, n, stop, [lift, lift], roll_rate(v, n, Ri) * stop));
			pos = sample(segs[segs.length - 1], 1).at;
			vel = v;
			if (!hit) return mine ? settle(segs, g, a, k) : null;
			on = { obs: hit };
		} else {
			// ── and round a gear, to the first thing in the way ──
			const cur = on.obs;
			const b0 = bear(pos, cur.c);
			const t0 = tang(b0);
			const sig = t0[0] * vel[0] + t0[1] * vel[1] >= 0 ? 1 : -1;
			let db = null;
			let nxt = null;
			let onto = null;
			const nearer = (s, o, r) => {
				if (s === null || (db !== null && Math.abs(s) >= Math.abs(db))) return;
				db = s;
				nxt = o;
				onto = r;
			};
			if (cur === prev) {
				// its own slot, if the way it is going gets there
				const d = fold(a.b - b0);
				if (Math.abs(d) < 1e-9) db = 0;
				else if (sig * d > 0) db = d;
			}
			for (const o of obs) if (o !== cur) nearer(meets(cur, o, b0, sig), o, null);
			for (const r of rails) nearer(leaves(cur, r, g.r + lift, b0, sig), null, r);
			if (db === null) return null; // round and round: this end delivers nothing
			if (onto && Math.abs(db) < 1e-9) return null; // wedged against the rack
			// rolling on the outside: the turn is the sweep, geared up by how much
			// bigger the thing under it is (`(Ri + Ro)/Ri`, which is `cur.R/Ri`)
			segs.push(
				arc_seg(cur.c, cur.mesh, b0, db, [lift, lift], -db * (cur.R / Ri) * DEG)
			);
			pos = sample(segs[segs.length - 1], 1).at;
			vel = tang(b0 + db).map((c) => c * sig);
			if (nxt) on = { obs: nxt };
			else if (onto) {
				const tv = 1 - onto.axis;
				if (Math.abs(vel[tv]) < 1e-9) return null; // straight at the rack
				on = { rail: onto, w: Math.sign(vel[tv]), t: pos[tv] };
			} else return settle(segs, g, a, k);
		}
	}
	return null;
}

/**
 * The last thing that happens: the gear stops riding the crests and takes its
 * driver's own equation, dropping `lift` into the slot as it comes. This is
 * the only stretch that has a phase to be right about — and it is exact,
 * because the turn it owes runs out at precisely the seat.
 */
function settle(segs, g, a, k) {
	const [head, tail] = split(segs.pop(), 1 - clamp01(k.drop));
	tail.off = [tail.off[0], 0];
	// on the driver's equation now, not the crests': the difference is under a
	// percent, but this is the one it has to land on
	const rate = -a.k * (360 / g.teeth);
	tail.spin = rate * (tail.arc ? tail.db : tail.len * (tail.v[0] * a.u[0] + tail.v[1] * a.u[1]));
	if (head.len > 1e-9) segs.push(head);
	segs.push(tail);
	return segs;
}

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
 * Sanity, cheaply: a walk that ends up inside something is worse than no walk
 * at all, and the march can only guarantee the surface it is on. Everything
 * out here is tangent-circle geometry, so a handful of samples is enough to
 * catch a path that went round the wrong way.
 */
function clear(segs, g, seated, rails, k) {
	const N = 12;
	for (const s of segs) {
		for (let i = 0; i <= N; i++) {
			const { at } = sample(s, i / N);
			const settling = s.off[1] < s.off[0];
			for (const o of seated) {
				const d = Math.hypot(at[0] - o.at[0], at[1] - o.at[1]);
				const floor = settling
					? Math.min(g.r + o.r, Math.hypot(g.at[0] - o.at[0], g.at[1] - o.at[1]))
					: g.r + o.r + k.lift;
				if (d < floor - 1e-3) return false;
			}
			for (const r of rails) {
				const d = r.dir * (at[r.axis] - r.x);
				const floor = settling ? g.r : g.r + k.lift;
				if (d < floor - 1e-3) return false;
			}
		}
	}
	return true;
}

// ── the schedule ────────────────────────────────────────────────────────────

/**
 * Set one up. `sol` is a solved layout — `{ gears, rails, frame, entry }` — or
 * just its gears, in which case nothing has a rail to come in on and only the
 * ring's kind of arrival is left.
 *
 * The order is the order they come in, which is the caller's business
 * (recency, and the head first). A gear the machine can't deliver fades in
 * where it belongs, in its turn; a gear with no `arrive` at all doesn't take
 * part, which is the whole of a layout that has no entrance yet — and of
 * reduced motion, which is this cut with the clock thrown forward.
 */
export function start(sol, k = KNOBS) {
	const gears = Array.isArray(sol) ? sol : sol?.gears;
	if (!gears?.length) return null;
	const rails = (Array.isArray(sol) ? null : sol.rails) ?? [];
	const frame = (Array.isArray(sol) ? null : sol.frame) ?? [0, 0];
	/** which end of which rail this layout hands its gears in from, if it says */
	const ends = (Array.isArray(sol) ? null : sol.entry) ?? null;
	const span = Math.max(frame[0], frame[1], 1);
	const index = new Map(gears.map((g, i) => [g.name, i]));

	/**
	 * Every way in this layout allows, in tiers. A layout that names an end
	 * means it: the curve hands every gear in up out of the bottom corner
	 * whatever it will do when it gets there, and only tries the other end if
	 * that one can't reach at all. Within a tier the shortest trip wins, which
	 * is the whole of the train's "either rack, either way".
	 */
	const tiers = ends?.w
		? [rails.map((r) => [r, ends.w]), rails.map((r) => [r, -ends.w])]
		: [rails.flatMap((r) => [[r, 1], [r, -1]])];

	const legs = gears.map((g, i) => {
		const a = g.arrive;
		if (!a) return null;
		const seated = gears.slice(0, i);
		let segs = a.kind === "orbit" ? orbit(g, k) : null;
		for (const tier of segs ? [] : tiers) {
			for (const [r, w] of tier) {
				const way = march(g, seated, rails, r, w, frame, k);
				if (!way || !clear(way, g, seated, rails, k)) continue;
				const len = (x) => x.reduce((s, y) => s + y.len, 0);
				if (!segs || len(way) < len(segs)) segs = way;
			}
			if (segs) break;
		}
		// Nobody could deliver it. It still takes its turn — it just takes it
		// standing still, fading up in its own slot. Letting it simply *be there*
		// from the first frame would be worse than dull: the gears that do roll
		// would roll straight through it, since the march only knows to go round
		// what the schedule says has already arrived.
		if (!segs?.length)
			return {
				segs: null,
				seat: g.at,
				len: 0,
				dur: k.min,
				walked: true,
				after: a.after == null ? null : (index.get(a.after) ?? null),
			};
		// turn still owed, read backwards from the seat, where it is zero — so
		// what a gear owes at the *start* of a leg is what it owed at the end,
		// less the turn the leg is about to do
		let owed = 0;
		for (let j = segs.length - 1; j >= 0; j--) {
			segs[j].owed = owed;
			owed -= segs[j].spin;
		}
		const len = segs.reduce((s, x) => s + x.len, 0);
		return {
			segs,
			len,
			dur: Math.max(k.min, (k.roll * len) / span),
			/** it came in over the machine, so the machine has to be there first */
			walked: a.kind !== "orbit",
			after: a.after == null ? null : (index.get(a.after) ?? null),
		};
	});
	if (!legs.some(Boolean)) return null;
	// Drive order, and it is not a stagger knob. A gear that **walked** in came
	// over everything before it in the list — not just the one it seats on, the
	// whole of what was there — so it may not set off until all of them have
	// landed. That is what makes the machine assemble in order rather than
	// through itself, and it is why a train's separate runs still queue. A
	// planet walked over nothing and is merely staggered.
	legs.forEach((l, i) => {
		if (!l) return;
		const before = l.walked ? legs.slice(0, i).filter(Boolean) : [];
		l.t0 = before.length ? Math.max(...before.map((x) => x.t1)) + k.stagger : i * k.stagger;
		l.t1 = l.t0 + l.dur;
	});
	const dur = Math.max(k.frame, ...legs.map((l) => l?.t1 ?? 0));
	return { t: 0, dur, legs, k };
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
	// nobody could roll it in: it arrives by simply being there, in its turn
	if (!l.segs) return { at: l.seat, spin: 0, ...fade };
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
