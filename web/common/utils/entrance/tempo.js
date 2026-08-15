/**
 * The tempo: how the trip is spent, as opposed to where it goes.
 *
 * Rotation is slaved to travel by the contact law (`roll.js`), so **any**
 * monotone map from time to distance along the path is exactly as physically
 * correct as any other. Speed up, slow down: the teeth follow, and nothing
 * slips. All the expression lives here and none of the correctness does.
 *
 * What that freedom is *for*: the phase. A gear coming up on a new piece of
 * metal meets it at whatever offset the geometry left, and that offset is
 * fixed against the path but not against the clock — the crest turns on
 * whether the gear hurries or not. So each engagement carries an `extra`:
 * seconds the schedule adds to the stretch *leading up to it*, until the
 * tooth it comes down on is the right one (`schedule.js`'s `tune`). The
 * extra is spread over the whole approach as a smooth slowdown — the gear
 * eases up on the new metal, catches, and goes on — rather than spent
 * standing still, so there is nothing to freeze and nothing to bill: the
 * map stays strictly monotone, and "when did it reach s?" has one answer.
 *
 * The construction is closed-form. The plain trip is `glide` over the whole
 * length; each extra rides in on its own `glide` of the *base time* across
 * its approach, which is zero-sloped at both ends — so the speed is
 * continuous everywhere, the joins are invisible, and both directions of
 * the map are exact rather than read off a table.
 */
import { clamp01, glide } from "./segments.js";

/** no gear's trip is shorter than this, however near it seats */
export const MIN = 0.18;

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
 * Lay out a trip of `len` units carrying `turned` teeth of its own rotation.
 * `stops` are the engagements: `{ s, extra }`, in path order — each `extra`
 * lengthens the stretch that *ends* there, so it delays that engagement and
 * everything after it by exactly `extra` seconds, which is the linear,
 * exact lever `tune` buys phase with.
 *
 * Returns the duration and both directions of the map: where the gear is at
 * `t`, and the one moment it reaches a given distance.
 */
export function tempo(len, turned, stops, k) {
	// the moving part of the trip: its own turn, at the one speed a rolling
	// body has. Teeth per second, so a big gear covers more ground than a
	// small one for the same number — which is what reads as mass.
	const move = Math.max(MIN, turned / (k.tps || 1e-9));
	// each stop, in *base time* — everything below is a map on that axis,
	// which is what makes the whole thing closed-form
	const at = [];
	for (const x of stops) {
		if (x.s <= 1e-9 || x.s >= len - 1e-9) continue;
		at.push({ b: move * unglide(clamp01(x.s / len)), extra: Math.max(0, x.extra ?? 0) });
	}
	/** true time at base time `b` — the base, plus every extra whose approach
	 *  has begun, eased in over that approach so the speed never jumps */
	const t_of = (b) => {
		let t = b;
		let lo = 0;
		for (const a of at) {
			const w = a.b - lo;
			t += a.extra * (w > 1e-12 ? glide(clamp01((b - lo) / w)) : b >= a.b ? 1 : 0);
			lo = a.b;
		}
		return t;
	};
	const dur = t_of(move);
	return {
		dur,
		/** the moment the trip reaches distance `s` — one moment, exactly:
		 *  the map is strictly monotone, so there is no interval to pick an
		 *  end of, and the spin bookkeeping (`fly`) leans on that */
		first_at: (s) => t_of(move * unglide(clamp01(s / len))),
		len_at: (t) => {
			if (t <= 0) return 0;
			if (t >= dur) return len;
			let lo = 0;
			let hi = move;
			for (let i = 0; i < 48; i++) {
				const m = (lo + hi) / 2;
				if (t_of(m) < t) lo = m;
				else hi = m;
			}
			return len * glide((lo + hi) / 2 / move);
		},
	};
}
