/**
 * The order they come in — chosen, not given.
 *
 * A route is relative to who is already there, and that is a lever, not a
 * fact: the machine may be assembled in any order at all, so long as a gear
 * that lands on its driver's crest lands after the driver (a rack is always
 * there, so a gear whose seat meshes one owes nobody). The list order is the
 * caller's taste — recency, the head first — so it is *preferred*, and only
 * departed from when it must be: the search maximises **how many roll**, and
 * the list breaks the draws. Seated sets are memoised — a route depends on
 * the set, not the sequence — so it is 2^n at the very worst, over the
 * handful of gears a layout holds, and it short-circuits the moment an order
 * takes everybody.
 *
 * A gear with no way in is a *position in that order*, not a wall across it.
 * It fades where it stands and the search carries on behind it, so one
 * undeliverable seat costs exactly itself. It used to cost everything: the
 * old fallback benched whichever gear was stuck and seated it, which turned
 * it into an obstacle for every gear that still had a way in — one refusal
 * cascaded into refusing the lot (4 gears, 0 rolled, where 3 was available).
 * That a gear is also a *surface* is why the fade's position is searched
 * rather than pushed to the end: seating one early sometimes opens a crest
 * for somebody behind it.
 *
 * The racks are **never** schedulable: both walls are up from the first
 * frame, and every route is planned against them — they are most of what a
 * walk rides in on. The one seat that genuinely cannot be reached that way
 * is the corridor's pinion, wedged between two racks moving against each
 * other (the two constraints sum to standing still, so no order and no door
 * delivers it) — and it fades in place, in its turn, like anything else
 * nobody can deliver. With no rails at all that is everyone, which is the
 * honest answer for a layout with no way in.
 */
import { route } from "./route.js";
import { clear } from "./clearance.js";

/**
 * Plan the walkers' assembly: which order, and each one's segments (null for
 * a fade). `walkers` is the indices of the gears that arrive by rolling, in
 * the caller's preferred order; returns `{ order, segs }` — `order` the
 * chosen sequence of those indices, `segs` keyed by gear index.
 */
export function plan(gears, walkers, rails, pref, frame, k) {
	const n = walkers.length;
	const full = (1 << n) - 1;
	/** everything that never walks — no `arrive`, or another kind of arrival
	 *  — is part of the machine from the first frame, so it starts seated */
	const fixed = gears.filter((_, i) => !walkers.includes(i));
	const seat_of = (mask) => {
		const out = [...fixed];
		for (let w = 0; w < n; w++) if (mask & (1 << w)) out.push(gears[walkers[w]]);
		return out;
	};
	const left_of = (mask) => {
		let c = 0;
		for (let w = 0; w < n; w++) if (!(mask & (1 << w))) c++;
		return c;
	};
	/**
	 * The most that can still roll from here, and an order that gets them.
	 * Memoised on the seated *set*, since that is all a route depends on.
	 *
	 * Every walker is tried in this position, whether or not it has a way in
	 * from here — one that hasn't fades *there*, and the search goes on
	 * behind it. That is the whole of it: a gear nobody can deliver costs
	 * exactly itself, never the ones it happens to be standing near.
	 */
	const memo = new Map();
	const from = (mask) => {
		if (mask === full) return { n: 0, order: [], segs: [] };
		const hit = memo.get(mask);
		if (hit) return hit;
		const seated = seat_of(mask);
		const left = left_of(mask);
		let best = null;
		for (let w = 0; w < n; w++) {
			if (mask & (1 << w)) continue;
			const i = walkers[w];
			const g = gears[i];
			const s = route(g, seated, rails, pref, frame, k);
			const won = s && clear(s, g, seated, rails, k) ? s : null;
			const rest = from(mask | (1 << w));
			const got = rest.n + (won ? 1 : 0);
			// strictly better only, so the caller's order survives as the
			// tie-break: the list is taste, and taste decides the draws
			if (!best || got > best.n)
				best = {
					n: got,
					order: [i, ...rest.order],
					segs: won ? [[i, won], ...rest.segs] : rest.segs,
				};
			if (best.n === left) break; // everyone left gets in; nothing beats that
		}
		memo.set(mask, best);
		return best;
	};
	const r = from(0);
	return { order: r.order, segs: new Map(r.segs) };
}
