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
 * The other thing this file owes anybody is the **phase**. The walk rides
 * every surface in full mesh (`route.js`), and rolling pins the phase
 * against the surface underfoot exactly and for free — but each *new* piece
 * of metal is met at whatever offset the geometry left, and that offset is
 * fixed against the path, not against the clock: the crest turns on while
 * the gear travels. So the offset is exactly linear in when the gear gets
 * there, and `tune` zeroes every engagement by retiming alone — the
 * departure buys the first surface, and each engagement's `extra` (spread
 * over the approach as a smooth slowdown, `tempo.js`) buys the next. No
 * geometry moves, so nothing proved about the route needs proving again.
 */
import { turn, mesh_phase, rack_seat, ADD, P } from "../gears.js";
import { KNOBS } from "./knobs.js";
import { TAU, DEG, clamp01, sample, arc_seg, bear } from "./segments.js";
import { gear_rate, rack_vel } from "./roll.js";
import { plan } from "./plan.js";
import { route } from "./route.js";
import { bite_cap } from "./clearance.js";
import { tempo, MIN } from "./tempo.js";
import { release } from "./release.js";

/** tip circle tangent to tip circle — the metal's boundary (`clearance.js`) */
const KISS = 2 * ADD;
/**
 * How long a gear takes to come up, given `span` seconds in which it can be
 * seen doing so.
 *
 * The knob, but capped so it is over *before* the gear lands rather than
 * exactly at it — a gear still fading as it seats snaps to solid on the frame
 * the entrance is dropped, which is the pop the fade is for. Decided once, in
 * `fly` (from the moment the gear reaches the frame to the seat) and for a
 * gear that fades in place (its whole arrival), and carried on the leg as
 * `fade` so `pose` spends exactly what was decided.
 */
const fade_of = (k, span) => Math.max(1e-9, Math.min(k.fade, span * 0.9));

/** the ring's arrival: radians of a planet's own turn spent rolling the rim.
 * In the planet's own angle, not bearing, so an 18-tooth planet and a
 * 26-tooth one come in having rolled the same fraction of themselves. */
const SWEEP = 1.6;

/**
 * The ring's one arc: no rail, no walk, no drop. A planet is inside its driver
 * already, so it rolls round in mesh from `SWEEP` radians of its own turn away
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
	// Δφ in teeth for `SWEEP` radians of this gear's own turn, and the bearing
	// that buys it — capped by the solver, the only one that knows what else is
	// in the way (a planet that swung a whole spacing back would set off from
	// its neighbour's seat).
	const far = Math.min(Math.abs((SWEEP * g.teeth) / (TAU * a.k)), a.max ?? Infinity);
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
 * The drive is banked off `first_at` — the moment the trip reaches each
 * segment, which is the same instant `seg_at` starts answering with it —
 * and each segment's opening balance is the one before it, carried. The
 * tempo is strictly monotone, so that moment is one moment, and chaining
 * the balances makes `spin` continuous at every join **by construction**:
 * both segments' formulae are the same number there, whatever the tempo did
 * on the way.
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
	// Where the phase question opens — the engagements. A handoff always; and
	// a dip back below the kiss on the *same* metal too, because at and above
	// the kiss the gear rolls on its tips, whose rate is not the mesh's, so
	// every time the teeth go back in the question is open again — one
	// stretch can re-engage its own carrier over each intruder it rose to
	// clear (`route.js`'s contour), and each re-entry is bought on its own.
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
	// One **stop** per distinct place — a handoff and the dip right after it
	// share a point, and two knobs on one point would be one lever wearing
	// two names (and a zero-width chunk, which is a freeze). Each stop's
	// extra is spread over the stretch leading up to it (`tempo.js`).
	const stops = [];
	const stop_of = bites.map((i) => {
		const s = segs[i].s0;
		if (!stops.length || s - stops[stops.length - 1].s > 1e-9)
			stops.push({ s, extra: extras?.[stops.length] ?? 0 });
		return stops.length - 1;
	});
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
	// The runs, one per engagement — whose teeth the gear is in between one
	// bite and the next, so `tune` knows what each knob buys. The first run
	// is the trip's own entry, which has no stop: the departure buys it.
	const runs = [
		{ on: segs[0].on, from: 0, to: bites.length ? segs[bites[0]].s0 : len },
		...bites.map((i, j) => ({
			on: segs[i].on,
			from: segs[i].s0,
			to: bites[j + 1] != null ? segs[bites[j + 1]].s0 : len,
			stop: stop_of[j],
		})),
	];
	let bank = 0;
	let was = null;
	for (const s of segs) {
		s.enter = tp.first_at(s.s0);
		if (was) bank += was.drive * (s.enter - was.enter);
		s.bank = bank;
		was = s;
	}
	bank += was.drive * (tp.dur - was.enter);
	/**
	 * …and the moment it can first be *seen*.
	 *
	 * The fade exists so a gear does not blink into being. But a gear sets off
	 * through a **door**, which is off the frame — behind the svg's own clip —
	 * so a fade counted from the departure is spent where nobody is looking,
	 * and the gear crosses the edge at full opacity anyway. That is the whole
	 * of why the knob read as dead: it was working, out of shot.
	 *
	 * So it is anchored here instead: the first distance along the path at
	 * which the gear's tips reach the box, in that trip's own time. The fade
	 * is then cut to fit what is left of the trip from there — never pulled
	 * back to start off the frame, and always over before the seat: landing
	 * part-transparent and snapping to solid is the very pop this prevents.
	 */
	const box = g.arrive?.frame;
	let seen = 0;
	if (box) {
		const N = 96;
		for (let i = 0; i <= N; i++) {
			const d = (len * i) / N;
			const sg = seg_at(d);
			const at = sample(sg, sg.len > 0 ? clamp01((d - sg.s0) / sg.len) : 1).at;
			if (
				at[0] + g.tip > 0 &&
				at[0] - g.tip < box[0] &&
				at[1] + g.tip > 0 &&
				at[1] - g.tip < box[1]
			) {
				seen = Math.max(0, Math.min(tp.dur, tp.first_at(d)));
				break;
			}
		}
	}
	return {
		segs,
		len,
		dur: tp.dur,
		/** time into the trip the fade starts at — see above */
		seen,
		/** …and how long it takes from there, over before the seat */
		fade: fade_of(k, tp.dur - seen),
		tp,
		runs,
		extras: extras ?? stops.map(() => 0),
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

/** the composed rotation of a flying gear, `dt` into its trip */
function turned_by(g, l, dt, k) {
	const d = l.tp.len_at(dt);
	const s = l.seg_at(d);
	const spin =
		s.th0 +
		s.roll * (d - s.s0) -
		l.theta +
		(s.bank + s.drive * (dt - s.enter) - l.bank) -
		l.free * (dt - l.dur);
	return { spin, at: sample(s, s.len > 0 ? (d - s.s0) / s.len : 0).at };
}

/**
 * How far this run's teeth sit out of the gap of the carrier it rides, in
 * teeth, on the frame the browser actually composites. Speaks gear *and*
 * rack — a rack's gap is anchored by whichever gear the solved machine seats
 * on it (`start` writes `q0`/`flow` onto the rail), so a rack nothing seats
 * on has no phase to be out of, and answers null.
 *
 * `phi0` is the machine's own phase (in cycles) at the entrance's t = 0.
 * The machine has been turning since page load and an entrance starts
 * whenever somebody asks — so "where are the carrier's teeth" is a question
 * about the *browser's* clock, not the entrance's. A whole cycle is a whole
 * number of teeth for every gear, so only the fraction matters; get it
 * wrong and every purchase is priced against a frame nobody is drawing.
 *
 * Measured at the run's **deepest** point: below the kiss the offset is
 * pinned by rolling and constant, but a run may end riding back up on its
 * tips — whose rate is not the mesh's — and only where the teeth actually
 * interleave does the answer matter.
 */
function off_gap(g, l, t0, run, k, phi0) {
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
	const phi = phi0 + (t0 + dt) / k.cycle;
	const mine = teeth_at(g, phi * turn(g.teeth, g.dir) + spin);
	const want = o
		? mesh_phase(
				teeth_at(o, phi * turn(o.teeth, o.dir)),
				o.teeth,
				g.teeth,
				bear(at, o.at)
			)
		: rack_seat(g.teeth, at, rl, phi * k.cycle * rl.flow) + rl.q0;
	return fold_t(mine - want);
}

/**
 * Buy the phase with **time**, which is the one currency the entrance has
 * spare.
 *
 * The geometry is already solved: the path is the path, and a gear rolling
 * along it is phase-exact against the surface underfoot and carries some
 * fixed offset against every piece of metal it steps onto. That offset
 * cannot be argued with by moving the gear — rolling preserves it, and the
 * handoffs are geometric intersections with no slack in them. But it *can*
 * be argued with by the clock: the carrier turns at its own seated rate
 * whatever the walker does, so every run's offset is an **affine** function
 * of the trip's times — the departure, and each engagement's `extra` — and
 * periodic in one tooth of the carrier.
 *
 * So this is not a search, it is algebra done by probe. The knobs are the
 * departure and the extras — one more knob than there are engagements to
 * buy — and every rate in the system is a constant, so one small trial per
 * knob reads the whole gain matrix, exactly. Which knob pays for which run
 * cannot be assumed (shift the whole trip against a carrier of matching
 * parity and nothing changes — the natural knob is dead and another one
 * pays instead), so the little linear system is solved **jointly**, with
 * the pivots picking the knobs that work; and because a knob may not run
 * backwards — the departure only ever moves later, an extra only ever
 * lengthens — the wraps (whole teeth added to each run's target, the
 * lattice the periodicity provides) are carried through the elimination as
 * symbols, every knob's price comes out affine in them, and the cheapest
 * lattice point with every knob on its own side of zero and under its
 * limit is simply read off.
 *
 * Nothing about the geometry moves, so nothing proved about it needs
 * proving again; and `spin` is pinned to zero at the seat by construction,
 * so no amount of retiming can disturb the landing. A gap whose price is
 * out of all proportion — a stall, a crawl — is left unbought, and the
 * depth referee in `start` keeps the teeth out of what was never paid for.
 */
function tune(g, l, k, t0, rebuild, phi0) {
	if (!l.segs || !l.runs?.length) return { leg: l, delay: 0 };
	// `fly` writes the tempo's bookkeeping onto the segments themselves, which
	// every trial shares — so a leg is only valid until the next rebuild. Keep
	// the numbers, not the leg, and rebuild to read anything.
	const m = l.extras.length;
	/** knob 0 is the departure's delay; knob c ≥ 1 is `extras[c − 1]` */
	let x = [0, ...l.extras];
	const lim = [2 * k.cycle, ...l.extras.map(() => k.cycle)];
	/** every run's error at once, on a leg built for exactly these knobs */
	const errs = (v) => {
		const t = rebuild(v.slice(1));
		return { t, es: t.runs.map((r) => off_gap(g, t, t0 + v[0], r, k, phi0)) };
	};
	let now = errs(x);
	// the rounds: solve, verify on a rebuilt leg, and go again only for the
	// float dust a wrap may have left — the system is affine, so one round is
	// normally the whole story
	for (let round = 0; round < 3; round++) {
		// a run that never puts its teeth in has no phase to buy
		const J = now.es
			.map((_, j) => j)
			.filter(
				(j) =>
					now.es[j] != null && run_low(now.t, now.t.runs[j]) < KISS - 1e-6
			);
		if (!J.some((j) => Math.abs(now.es[j]) > 1e-6)) break;
		// the gain matrix, one probe per knob — exact, because affine
		const h = k.cycle / 64;
		const G = [];
		for (let c = 0; c <= m; c++) {
			const v = x.slice();
			v[c] += h;
			const p = errs(v);
			G.push(
				J.map((j) =>
					now.es[j] == null || p.es[j] == null
						? 0
						: fold_t(p.es[j] - now.es[j]) / h
				)
			);
		}
		/**
		 * The little system, eliminated once with the wraps kept symbolic.
		 * Row r is run `keep[r]`; Gaussian elimination with column pivoting
		 * picks, for each run, whichever knob still on the bench pays it
		 * best, and a run no knob can pay never gets a pivot — the referee's
		 * case, not ours. `w` carries each row's wrap coefficients through
		 * the row ops, so every pivot's price ends up affine in the wraps.
		 */
		const solve = (drop) => {
			const keep = J.filter((j) => !drop.has(j));
			const rows = keep.map((j, r) => ({
				j,
				a: G.map((col) => col[J.indexOf(j)]),
				b: -now.es[j],
				w: keep.map((_, q) => (q === r ? 1 : 0)),
			}));
			const piv = [];
			const used = new Set();
			for (const row of rows) {
				let best = -1;
				for (let c = 0; c <= m; c++)
					if (!used.has(c) && (best < 0 || Math.abs(row.a[c]) > Math.abs(row.a[best])))
						best = c;
				if (best < 0 || Math.abs(row.a[best]) < 1e-7) continue; // unpayable
				used.add(best);
				piv.push({ row, c: best });
				for (const o of rows)
					if (o !== row && Math.abs(o.a[best]) > 1e-12) {
						const f = o.a[best] / row.a[best];
						for (let c = 0; c <= m; c++) o.a[c] -= f * row.a[c];
						o.b -= f * row.b;
						for (let q = 0; q < o.w.length; q++) o.w[q] -= f * row.w[q];
						o.a[best] = 0;
					}
			}
			return { piv, keep };
		};
		/**
		 * Read the deal off the lattice: each pivot's price is affine in the
		 * wraps, so walk every small wrap choice and keep the cheapest one
		 * that lands every knob on its own side of zero and under its limit.
		 * Exhaustive, tiny, and deterministic — nothing here can wander off.
		 */
		const price = (sol) => {
			if (!sol.piv.length) return null;
			const idx = sol.piv.map((p) => sol.keep.indexOf(p.row.j));
			const R = sol.piv.length > 4 ? 1 : 3;
			const n = sol.piv.map(() => -R);
			let best = null;
			for (;;) {
				let cost = 0;
				const ds = [];
				for (const p of sol.piv) {
					let b = p.row.b;
					for (let q = 0; q < sol.piv.length; q++) b += p.row.w[idx[q]] * n[q];
					const d = b / p.row.a[p.c];
					const v = x[p.c] + d;
					if (v < -1e-9 || v > lim[p.c] + 1e-9) {
						ds.length = 0;
						break;
					}
					ds.push(d);
					cost += Math.abs(d);
				}
				if (ds.length === sol.piv.length && (!best || cost < best.cost))
					best = { cost, ds };
				let i = 0;
				for (; i < n.length; i++) {
					if (++n[i] <= R) break;
					n[i] = -R;
				}
				if (i === n.length) break;
			}
			return best;
		};
		// No deal at any wrap means some run's price is out of all proportion.
		// Refuse runs **one at a time** — whichever refusal leaves the cheapest
		// feasible deal for the rest — never the whole round: what stays unpaid
		// is the referee's to keep the teeth out of, and everything else is
		// still owed in full.
		const drop = new Set();
		let sol = solve(drop);
		let deal = price(sol);
		while (!deal && sol.piv.length) {
			let take = null;
			for (const p of sol.piv) {
				const s2 = solve(new Set(drop).add(p.row.j));
				const q2 = price(s2);
				if (q2 && (!take || q2.cost < take.deal.cost))
					take = { j: p.row.j, sol: s2, deal: q2 };
			}
			if (!take) break;
			drop.add(take.j);
			sol = take.sol;
			deal = take.deal;
		}
		if (!deal) break;
		sol.piv.forEach((p, pi) => {
			x[p.c] = Math.max(0, x[p.c] + deal.ds[pi]);
		});
		now = errs(x);
	}
	return { leg: rebuild(x.slice(1)), delay: x[0] };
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
 *
 * `phi0` is the machine's phase (in cycles, `--phiu`) the moment this
 * entrance begins. The machine has been turning since page load, and every
 * phase purchase below is priced against where the teeth will actually be
 * drawn — pass the clock's reading, or the whole walk meshes with a machine
 * that isn't there. The caller must then advance the entrance on that same
 * clock (`Gears.svelte`'s one rAF), never a private one.
 */
export function start(sol, k = KNOBS, phi0 = 0) {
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
		// these to price a rack's gap, which is what lets a walk mesh one.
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
	const index = new Map(gears.map((g, i) => [g.name, i]));

	const walkers = [];
	gears.forEach((g, i) => {
		const kind = g.arrive?.kind;
		if (kind === "pivot" || kind === "slide") walkers.push(i);
	});
	const { order, segs: found } = plan(gears, walkers, rails, pref, frame, k);

	const legs = gears.map((g, i) => {
		const a = g.arrive;
		if (!a) return null;
		const segs = a.kind === "orbit" ? orbit(g, k) : (found.get(i) ?? null);
		const after = a.after == null ? null : (index.get(a.after) ?? null);
		// Nobody could deliver it — a layout with no rails, or a seat no order
		// can reach over the crests (the corridor's pinion, wedged between two
		// counter-moving racks, is the honest case). It still takes its turn —
		// it just takes it standing still, fading up in its own slot. Letting
		// it simply *be there* from the first frame would be worse than dull:
		// the gears that do roll would roll straight through it, since a walk
		// only goes round what the schedule says has already arrived.
		if (!segs?.length) {
			// its whole arrival *is* the fade — give it the time to be seen
			const dur = Math.max(MIN, k.fade);
			return {
				segs: null,
				seat: g.at,
				len: 0,
				dur,
				seen: 0,
				fade: fade_of(k, dur),
				at: () => g.at,
				on_at: () => null,
				after,
			};
		}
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
	 * …and now make every engagement true (`tune`). A phase bought is bought
	 * **at a departure time**, and tuning moves durations, which moves
	 * departures — so a tuning done before the deal is final is money down
	 * the drain. The release is causal: a gear's departure reads only the
	 * legs released before it. So settle them in that order — tune one,
	 * re-deal, and if its own departure moved under it (its tempo is part of
	 * its own release), tune it again at the time it actually got. Once it
	 * holds still it is final: nothing later can move it. `pin` is what
	 * keeps a later re-deal from refunding the purchase (`release.js`).
	 *
	 * And when it holds still, the metal referees the purchase. Some gaps
	 * genuinely have no price — a carrier whose drive hands back during the
	 * wait exactly what the wait was for — and a residual the teeth cannot
	 * forgive at the depth the walk rides is a mesh that was never really
	 * licensed. So cap that carrier's ride at the depth the residual *does*
	 * fit (`bite_cap`), walk the same path again at the capped heights, and
	 * re-deal: the route is deterministic, so nothing moves but how deep it
	 * dares. At worst a cap reaches the kiss, which is the walk that is safe
	 * by geometry alone.
	 */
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
			const { leg: tuned, delay } = tune(gears[i], l, k, at, rebuild, phi0);
			legs[i] = tuned;
			// the purchase is in absolute time, so pin the departure it was made
			// at — the delay is part of the purchase, and an unpinned re-deal
			// would slide the departure back and refund the phase
			legs[i].pin = at + delay;
			depart();
			if (Math.abs(legs[i].t0 - (at + delay)) > 1e-9) continue; // moved: tune there
			// ── the deal stands; now every mesh answers to the metal ──
			const t = legs[i];
			let vetoed = false;
			for (const r of t.runs) {
				const who = r.on?.gear?.name ?? r.on?.rail;
				if (who == null) continue;
				const err = off_gap(gears[i], t, legs[i].t0, r, k, phi0);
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
				if (deep > cap + 1e-3) {
					caps.set(who, Math.max(caps.get(who) ?? 0, KISS - cap));
					vetoed = true;
				}
			}
			if (!vetoed) break;
			const segs = route(gears[i], seated_for(i), rails, pref, frame, k, caps);
			if (!segs) break; // cannot happen; keep the tuned leg regardless
			const nl = fly(gears[i], segs, k);
			nl.at = (dt) => walk_at(nl, dt);
			nl.after = legs[i].after;
			nl.pin = legs[i].pin;
			legs[i] = nl;
			depart();
		}
	}
	const dur = Math.max(k.frame, ...legs.map((l) => l?.t1 ?? 0));
	return { t: 0, dur, legs, k, defer: -1, rack_t0: 0 };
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

/** a rack's arrival is the frame's own — racks are never held back: the
 *  route is planned with every wall up, which is what the walk leans on */
export const rack_in = (st, j) => frame_in(st);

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
	// The fade is *time* — seconds of coming up, however long the trip — so a
	// short trip (or a gear that only fades in place) is never a pop. And it is
	// counted from the moment the gear reaches the frame rather than from its
	// departure, because a departure happens off screen (`fly`'s `seen`), and
	// cut to fit what is left of the trip from there (`fly`'s `fade`).
	const up = clamp01((dt - l.seen) / l.fade);
	// nobody could roll it in: it arrives by simply being there, in its turn
	if (!l.segs)
		return {
			at: l.seat,
			spin: 0,
			opacity: st.t < l.t0 ? 0 : up,
		};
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
		opacity: st.t < l.t0 ? 0 : up,
	};
}
