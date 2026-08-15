/**
 * The tempo: how the trip is spent, as opposed to where it goes.
 *
 * This is the layer the old design did not have, and not having it is what
 * made every question about the *feel* of an entrance into a question about
 * its physics. It needn't be. Rotation is slaved to travel by the contact
 * law (`roll.js`), so **any** monotone map from time to distance along the
 * path is exactly as physically correct as any other. Speed up, slow down,
 * stop dead and start again: the teeth follow, and nothing slips. All the
 * expression lives here and none of the correctness does.
 *
 * What that buys, concretely: a **dwell**. Ask for a tooth of pause at each
 * engagement and the gear eases to a stop as it comes up on the next piece
 * of metal, waits, and goes on. It does not freeze while it waits — the
 * crest beneath it is still turning, and the drive term still drives it, so
 * it stands there being carried, visibly still engaged, exactly as a part
 * being fitted by hand catches and turns before it goes on. That reading is
 * not authored anywhere; it is what the law says happens, and the old
 * position-only model could not have produced it at all (stop the gear there
 * and it would have gone rigid, which is a skid, not a pause).
 *
 * The shape is a **gate** — a speed multiplier in [0, 1], dipping to nothing
 * around each stop — integrated into a progress curve. Anything you can
 * write as a gate works, because nothing downstream knows what the gate was.
 * With no stops the gate is flat, the integral is the identity, and the
 * result is the plain eased trip it always was, to the last digit.
 */
import { clamp01, glide } from "./segments.js";

/** samples along the trip; the gate is arbitrary, so it is read, not solved */
const N = 512;

/** glide, run backwards — the progress that reaches a given fraction of the path */
function unglide(y) {
	let lo = 0;
	let hi = 1;
	for (let i = 0; i < 48; i++) {
		const m = (lo + hi) / 2;
		if (glide(m) < y) lo = m;
		else hi = m;
	}
	return (lo + hi) / 2;
}

/**
 * One stop's dip: nothing at all across the hold, easing back to full speed
 * over `ease` either side. `at` is in the same seconds as the gate's own
 * argument — see `tempo` for how a stop's arc length becomes one.
 */
const dip = (t, at, hold, ease) => {
	const d = Math.abs(t - at) - hold / 2;
	if (d <= 0) return 0;
	return ease > 0 ? glide(clamp01(d / ease)) : 1;
};

/**
 * Lay out a trip of `len` units carrying `turned` teeth of its own rotation,
 * pausing at each of `stops` (arc lengths along the path).
 *
 * Returns the duration, where the gear is at `t`, and the *first* moment it
 * reaches a given distance.
 *
 * That last one is deliberately not "the" moment. A dwell makes the trip
 * flat in arc length, so "when did it reach s?" has a whole interval of
 * answers, and picking the wrong end of that interval is how a time-paid
 * quantity ends up discontinuous at exactly the handoff it was supposed to
 * smooth. The earliest is the honest one: it is when contact *begins*, which
 * is what both callers actually mean.
 */
export function tempo(len, turned, stops, k) {
	// a stop is an arc length, or an arc length carrying its own extra hold —
	// see `phase_stops` in `schedule.js` for who asks for one and why
	const at_of = (x) => (typeof x === "number" ? x : x.s);
	const extra_of = (x) => (typeof x === "number" ? 0 : Math.max(0, x.extra ?? 0));
	// the moving part of the trip: its own turn, at the one speed a rolling
	// body has. Teeth per second, so a big gear covers more ground than a
	// small one for the same number — which is what reads as mass.
	const move = Math.max(k.min, turned / (k.tps || 1e-9));
	const hold = Math.max(0, k.dwell) / (k.tps || 1e-9);
	const ease = hold * clamp01(k.dwell_ease);
	const core = Math.max(0, hold - ease);
	// A stop costs the trip `core + ease` seconds — the hold outright, plus
	// what the two ramps give up between them (glide averages a half, and
	// there are two of them). Knowing the cost in closed form is what lets a
	// stop be placed at the moment the gear *arrives*, in one pass: everything
	// before it runs at full speed, so its own arrival is simply its share of
	// the path plus the cost of every stop before it.
	const ats = [];
	let spent = 0;
	stops.forEach((x) => {
		const s = at_of(x);
		if (s <= 1e-9 || s >= len - 1e-9) return;
		// this stop's own hold: the knob's, plus whatever the phase asked for
		const mine = Math.max(0, hold + extra_of(x) - ease);
		ats.push({ at: move * unglide(s / len) + spent, core: mine });
		spent += mine + ease;
	});
	const dur = move + spent;
	const gate = (t) => ats.reduce((m, a) => Math.min(m, dip(t, a.at, a.core, ease)), 1);

	// the gate, integrated — read rather than solved, so the gate above may be
	// anything at all without a line of this changing
	const ts = new Float64Array(N + 1);
	const ss = new Float64Array(N + 1);
	const dt = dur / N;
	let acc = 0;
	for (let i = 0; i <= N; i++) {
		ts[i] = i * dt;
		ss[i] = acc;
		// midpoint, so a symmetric dip costs exactly what it says it costs
		if (i < N) acc += gate(ts[i] + dt / 2) * dt;
	}
	const total = ss[N] || 1;
	// …and finally through `glide`, which is what puts zero speed at both ends
	// of the whole trip: a gear still travelling as it lands is a gear whose
	// teeth arrive at a speed the machine is not turning at.
	for (let i = 0; i <= N; i++) ss[i] = len * glide(ss[i] / total);

	/** binary search in a monotone table, then straight-line between */
	const lerp_at = (xs, ys, x) => {
		if (x <= xs[0]) return ys[0];
		if (x >= xs[N]) return ys[N];
		let lo = 0;
		let hi = N;
		while (hi - lo > 1) {
			const m = (lo + hi) >> 1;
			if (xs[m] <= x) lo = m;
			else hi = m;
		}
		const w = xs[hi] - xs[lo];
		return w > 0 ? ys[lo] + ((ys[hi] - ys[lo]) * (x - xs[lo])) / w : ys[lo];
	};
	// Both crossings are interpolated, not snapped to the table's grid: the
	// spin bookkeeping (`schedule.js`'s `fly`) bills whole dwells against
	// these moments, and a grid-snapped answer puts up to one grid step of a
	// carrier's drive on the wrong side of a handoff — a tenth of a tooth,
	// right where the teeth have started to interleave.
	return {
		dur,
		len_at: (t) => lerp_at(ts, ss, t),
		first_at: (s) => {
			if (s <= ss[0] + 1e-12) return 0;
			for (let i = 1; i <= N; i++)
				if (ss[i] >= s - 1e-12) {
					const w = ss[i] - ss[i - 1];
					return w > 1e-12 ? ts[i - 1] + ((s - ss[i - 1]) / w) * dt : ts[i];
				}
			return dur;
		},
		/** …and the *last* moment there — past a dwell, when the wait ends. The
		 * other end of the same interval, for the caller billing the wait to
		 * the metal it is spent on (`schedule.js`'s `fly`). */
		last_at: (s) => {
			if (s >= ss[N] - 1e-12) return dur;
			for (let i = N - 1; i >= 0; i--)
				if (ss[i] <= s + 1e-12) {
					const w = ss[i + 1] - ss[i];
					return w > 1e-12 ? ts[i] + ((s - ss[i]) / w) * dt : ts[i + 1];
				}
			return 0;
		},
	};
}
