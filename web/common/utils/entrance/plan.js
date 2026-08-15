/**
 * The order they come in — chosen, not given.
 *
 * A route is relative to who is already there, and that is a lever, not a
 * fact: the machine may be assembled in any order at all, so long as a gear
 * that lands on its driver's crest lands after the driver (a rack is always
 * there, so a gear whose seat meshes one owes nobody). The list order is the
 * caller's taste — recency, the head first — so it is *preferred*, and only
 * departed from when it must be: seat the next gear the list wants whenever
 * a way in exists for it, and when seating someone would cage someone else,
 * back up and try another order. Failed seated-sets are memoised — a route
 * depends on the set, not the sequence — so the search is 2^n at the very
 * worst, over the handful of gears a layout holds.
 *
 * The racks are schedulable too. A pinion between two racks moving against
 * each other cannot roll anywhere — the two constraints sum to standing
 * still — so a corridor exactly one mesh wide is rigid, however the gears
 * are ordered. It is not rigid while a wall is missing: lay the gears in on
 * one rack and lower the other onto them last, which is how the real thing
 * is assembled, and which the racks can do gracefully because they fade
 * rather than fly (`KNOBS.frame`). One rack may be **deferred** this way,
 * and only when it strictly buys somebody their entrance.
 *
 * Only when *no* order and *no* deferral can roll a gear in does it fade
 * instead: it takes its turn in the chosen order, standing still, because
 * one that were simply present from the first frame is one the others would
 * roll straight through. With no rails at all that is everyone, which is the
 * honest answer for a layout with no way in.
 */
import { route } from "./route.js";
import { sample } from "./segments.js";

/**
 * Sanity, cheaply: a walk that ends up inside something is worse than no
 * walk at all. The route's spans are each proven at a point and its drops
 * sampled, so this is the belt to those braces — everything out here is
 * tangent-circle geometry, and a handful of samples per segment is enough
 * to catch anything that slipped between the proofs.
 */
function clear(segs, g, seated, rails, k) {
	const N = 12;
	for (const s of segs) {
		// riding at full lift is the strict regime; anything nearer the metal —
		// a descent, or a lane sliding in at the seat's own depth — is on the
		// machine's own phase (route.js's `blend`) and may come as near
		// everything as the seat itself does, that arrangement being the one
		// the layout proved
		const eased = s.off[1] < s.off[0] || s.off[0] < k.lift - 1e-9;
		for (let i = 0; i <= N; i++) {
			const { at } = sample(s, i / N);
			for (const o of seated) {
				const d = Math.hypot(at[0] - o.at[0], at[1] - o.at[1]);
				const floor = eased
					? Math.min(g.r + o.r, Math.hypot(g.at[0] - o.at[0], g.at[1] - o.at[1]))
					: g.r + o.r + k.lift;
				if (d < floor - 1e-3) return false;
			}
			for (const r of rails) {
				const d = r.dir * (at[r.axis] - r.x);
				const floor = eased
					? Math.min(g.r, r.dir * (g.at[r.axis] - r.x))
					: g.r + k.lift;
				if (d < floor - 1e-3) return false;
			}
		}
	}
	return true;
}

/**
 * Plan the walkers' assembly: which order, each one's segments (null for a
 * fade), and whether a rack held back to make it possible. `walkers` is the
 * indices of the gears that arrive by rolling, in the caller's preferred
 * order; returns `{ order, segs, defer }` — `order` the chosen sequence of
 * those indices, `segs` keyed by gear index, `defer` the index of the rack
 * that arrives last, or -1 when they were all there from the start.
 */
export function plan(gears, walkers, rails, pref, frame, k) {
	const assemble = (rs) => {
		const segs = new Map();
		const stuck = new Set();
		/** a route is a function of the seated *set*; the mask is that set */
		const attempt = (mask, seated) => {
			if (mask === (1 << walkers.length) - 1) return [];
			if (stuck.has(mask)) return null;
			for (let w = 0; w < walkers.length; w++) {
				if (mask & (1 << w)) continue;
				const i = walkers[w];
				const g = gears[i];
				const s = route(g, seated, rs, pref, frame, k);
				if (!s || !clear(s, g, seated, rs, k)) continue;
				const rest = attempt(mask | (1 << w), [...seated, g]);
				if (rest) {
					segs.set(i, s);
					return [i, ...rest];
				}
			}
			stuck.add(mask);
			return null;
		};
		/** …and whoever no order delivers fades, seated, and the search goes on.
		 * Everything that never walks — no `arrive`, or another kind of arrival
		 * — is part of the machine from the first frame, so it starts seated. */
		let mask = 0;
		let seated = gears.filter((_, i) => !walkers.includes(i));
		const order = [];
		for (;;) {
			const rest = attempt(mask, seated);
			if (rest) return { order: [...order, ...rest], segs };
			// fade someone — one that genuinely can't route from here, so a gear
			// with a way in is never benched while a stuck one takes its place
			const out = walkers.map((_, w) => w).filter((w) => !(mask & (1 << w)));
			if (!out.length) return { order, segs };
			const w =
				out.find((w) => {
					const s = route(gears[walkers[w]], seated, rs, pref, frame, k);
					return !s || !clear(s, gears[walkers[w]], seated, rs, k);
				}) ?? out[0];
			mask |= 1 << w;
			seated = [...seated, gears[walkers[w]]];
			order.push(walkers[w]);
			stuck.clear(); // the world changed; old dead ends may be doors now
		}
	};
	const fades = (r) => walkers.length - r.segs.size;
	let best = { ...assemble(rails), defer: -1 };
	for (let j = 0; j < rails.length && fades(best) > 0; j++) {
		if (rails.length < 2) break; // the last rack is the only way in at all
		const r = assemble(rails.filter((_, i) => i !== j));
		if (fades(r) < fades(best)) best = { ...r, defer: j };
	}
	return best;
}
