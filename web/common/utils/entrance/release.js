/**
 * When each gear is let go — the difference between a machine assembling and
 * a queue being served.
 *
 * The rule this replaces was one line and far too strong: *nobody sets off
 * until everybody before them has landed*. That is the safe answer to a
 * question nobody asked. The real constraint is not about gears, it is about
 * **contacts**, and it has two halves:
 *
 *   1. **Whatever it leans on must be home.** Not everything — only the
 *      surfaces its route actually rides — and not at its departure, but at
 *      the moment it reaches them. So a gear can be halfway up the rack
 *      while the one it will eventually climb is still finding its slot.
 *      This is where nearly all the life comes from, and it is also what
 *      keeps the physics honest: a seated carrier turns at a constant rate,
 *      which is exactly the assumption `roll.js` is built on.
 *
 *   2. **Nothing may touch anything else that is still moving.** This is
 *      genuinely new, and it is the thing serialising used to hide. A route
 *      is planned against the seats of whoever was placed *before* it, so
 *      two gears can meet in a place neither route has heard of — and it
 *      cuts both ways in time, which is easy to get half right:
 *
 *        - a gear still flying is not at its seat, it is somewhere along its
 *          own path, and another one in the air can run into it there;
 *        - a gear that has **landed** is a wall, and a gear planned before it
 *          existed knows nothing about that wall. So the watch cannot stop
 *          when the younger one seats. It runs until *both* are home.
 *
 *      There is nothing clever to do here and nothing clever is needed: both
 *      trajectories are pure functions of time, so evaluate them and look.
 *      The one pair exempted is a gear and something its own route rides or
 *      lands on — coming down onto your driver is *supposed* to end inside
 *      its tip circle, and that geometry is the route's to prove.
 *
 * The search is the obvious one — take the earliest moment (1) allows, walk
 * forward until (2) is quiet — and it cannot fail to terminate, because the
 * old rule is still sitting there at the end of the interval as a guaranteed
 * answer. Overlap where it can, serialise where it must, never worse than
 * before.
 */

/** how finely a candidate departure is checked against everyone else's trip */
const N = 48;

/**
 * Hand out departure times, in the planner's order.
 *
 * `legs` is indexed like `gears`; a leg with `segs` flies, one without fades
 * where it belongs. Mutates each leg's `t0`/`t1`, and answers with the
 * moment the last of them is home.
 */
export function release(gears, legs, order, k) {
	const flown = [];
	let landed = 0;
	order.forEach((i, nth) => {
		const l = legs[i];
		if (!l) return;
		const g = gears[i];
		// ── (1) every carrier this route leans on, home before it is leaned on ──
		// …and never earlier than a departure the tune has spent money at. A
		// dwell buys phase in *absolute* time — hold the gear, the carrier
		// turns on underneath — and lengthening a trip loosens the very floors
		// computed below, so an unpinned deal would slide the departure earlier
		// by exactly the dwell bought and hand the whole purchase back
		// (`schedule.js`'s deal loop sets the pin).
		let floor = Math.max(nth ? flown[flown.length - 1].t0 + k.stagger : 0, l.pin ?? 0);
		for (const s of l.segs ?? []) {
			const o = s.on?.gear;
			const j = o ? gears.indexOf(o) : -1;
			const t1 = j >= 0 ? (legs[j]?.t1 ?? 0) : 0;
			// `enter` is time-into-the-trip, so the bound is on the departure
			if (t1 > 0) floor = Math.max(floor, t1 - s.enter);
		}
		// …and, if the caller asked for it, no more than `at_once` in the air.
		// Purely a policy on top of the physics: it can only push a departure
		// later, never earlier, so nothing proved above can come undone. 1 is
		// the old serial rule exactly.
		if (k.at_once > 0 && flown.length >= k.at_once)
			floor = Math.max(floor, flown[flown.length - k.at_once].t1);
		// a gear that merely fades still may not do it through somebody
		const ceiling = Math.max(floor, landed + (nth ? k.stagger : 0));
		// ── (2) …and nobody is standing, or walking, where it is going ──
		const hits = (t0) => {
			const t1 = t0 + l.dur;
			for (const f of flown) {
				const o = gears[f.i];
				const lo = Math.max(t0, f.t0);
				const hi = Math.max(t1, f.t1); // …until *both* are home
				if (hi <= lo) continue;
				for (let s = 0; s <= N; s++) {
					const t = lo + ((hi - lo) * s) / N;
					if (t >= t1 && t >= f.t1) break; // both seated: the layout's own claim
					// …and at this instant, is one of them *riding* the other? Then
					// being inside its tip circle is the arrival, not a crash. Asked
					// per instant and not per pair: the very same two gears must keep
					// their distance right up until the moment one steps on to the
					// other, or a gear would be free to fly through its own driver on
					// the grounds that it means to land on it later.
					if (l.on_at(t - t0) === o || f.leg.on_at(t - f.t0) === g) continue;
					const a = l.at(t - t0);
					const b = f.leg.at(t - f.t0);
					const gap = Math.hypot(a[0] - b[0], a[1] - b[1]);
					if (gap < g.tip + o.tip - 1e-3) return true;
				}
			}
			return false;
		};
		let t0 = floor;
		if (ceiling > floor) {
			const step = (ceiling - floor) / 24;
			while (t0 < ceiling && hits(t0)) t0 += step;
			t0 = Math.min(t0, ceiling); // the old rule, still true, still waiting
		}
		l.t0 = t0;
		l.t1 = t0 + l.dur;
		landed = Math.max(landed, l.t1);
		flown.push({ i, leg: l, t0, t1: l.t1 });
	});
	return landed;
}
