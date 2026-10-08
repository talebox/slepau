/**
 * The disengage (docs/ui/chrome.md, "Home is the machine unfolded"): where a
 * gear goes when it drops out of mesh, and how far. Both are geometry, so
 * both are solved here — against the very partners the mesh was solved
 * against — rather than being a hand-picked offset that stops being true the
 * first time an island changes size.
 *
 * The distance along a direction is *exact*. A partner's "too close" region
 * cut by a ray is an interval with closed-form ends — linear for a rack,
 * quadratic for a gear, the complement of a quadratic for the ring a gear
 * sits inside — so the first clear point is the end of a swept union of
 * intervals, not the answer of a scan that can miss an opening narrower than
 * its step.
 */
import { ADD } from "./core.js";

/**
 * How wide the gap has to be to *read* as one, and the whole of the
 * disengage's taste: one tooth's reach, which is a little under half a
 * tooth's height. In module units, so it is the same fraction of a tooth at
 * every pitch and there is no pixel knob to drift.
 */
export const GAP = ADD;

/**
 * How much room a partner leaves a gear of tip radius `tip` standing at `at`:
 * ≥ 0 is clear, < 0 is meshed (or crashed). Three kinds, because the machine
 * has three: an ordinary gear, the ring it sits *inside*, and a rack.
 */
export function clearance(at, tip, p) {
	// `axis` is which coordinate the rack's pitch line is a constant of: 0 for
	// the train's vertical racks, 1 for the serration (see core's rails).
	if (p.kind === "rack") return p.dir * (at[p.axis ?? 0] - p.x) - tip - ADD;
	const d = Math.hypot(at[0] - p.c[0], at[1] - p.c[1]);
	return p.internal ? p.tip - d - tip : d - p.tip - tip;
}

/**
 * The stretch of the ray `at + u·d` on which `p` leaves less than `margin`:
 * a list of [lo, hi] intervals (±Infinity for "from here on out").
 */
function blocked(at, tip, u, p, margin) {
	if (p.kind === "rack") {
		// clearance is linear in d: slope·d + f0 < margin on one side of a root
		const ax = p.axis ?? 0;
		const slope = p.dir * u[ax];
		const f0 = clearance(at, tip, p) - margin;
		if (Math.abs(slope) < 1e-12) return f0 < 0 ? [[-Infinity, Infinity]] : [];
		const d0 = -f0 / slope;
		return slope > 0 ? [[-Infinity, d0]] : [[d0, Infinity]];
	}
	// circles: |w + u·d| crosses ρ where d² + 2(w·u)d + |w|² − ρ² = 0
	const w = [at[0] - p.c[0], at[1] - p.c[1]];
	const m = -(w[0] * u[0] + w[1] * u[1]);
	const roots = (rho) => {
		const D = m * m - (w[0] * w[0] + w[1] * w[1] - rho * rho);
		return D > 0 ? [m - Math.sqrt(D), m + Math.sqrt(D)] : null;
	};
	if (p.internal) {
		// inside the ring: clear only while |w + u·d| ≤ tip_ring − tip − margin
		const rho = p.tip - tip - margin;
		if (rho <= 0) return [[-Infinity, Infinity]];
		const r = roots(rho);
		if (!r) return [[-Infinity, Infinity]];
		return [
			[-Infinity, r[0]],
			[r[1], Infinity],
		];
	}
	// beside a gear: blocked while |w + u·d| < tip_p + tip + margin
	const r = roots(p.tip + tip + margin);
	return r ? [r] : [];
}

/**
 * The smallest step along `u` that leaves every partner `margin` clear, or
 * null if none does within `far`. The blocked intervals are swept in order,
 * so the answer is the *first* clearing — which matters, because clearance is
 * not monotone in the distance: a planet leaving its ring inwards clears at
 * 2·ADD and fouls it again on the far side, and a gear stepping off a rack
 * walks into its neighbour. Asking for the margin *here*, rather than adding
 * it to the answer afterwards, is the difference: some of these openings are
 * thin, and a distance nudged past one lands back in mesh.
 */
export function reach(at, tip, u, ps, margin, far) {
	const bs = [];
	for (const p of ps)
		for (const b of blocked(at, tip, u, p, margin)) if (b[1] > 0) bs.push(b);
	bs.sort((a, b) => a[0] - b[0]);
	let d = 0;
	for (const [a, b] of bs) {
		if (a > d) break; // daylight before this interval starts
		d = Math.max(d, b);
	}
	return d <= far ? d : null;
}

/**
 * Where a gear goes when it drops out of mesh. The rule is the only one that
 * needs no taste: **the shortest displacement, in any direction, that leaves
 * every partner a visible `GAP` — and it has to be short.** So we sweep the
 * directions rather than guess a few (the constraint set is not convex, so
 * the direction is honestly a search — only the distance along each one is
 * closed-form): a gear mid-chain has a partner on each side and leaves
 * sideways, a planet falls into the ring's hole, a gear on a rack steps off
 * it, and none of those three had to be written down.
 *
 * The bound is not decoration. Without it the sweep will happily *pass
 * through* a neighbour and report the clearance on its far side — which is a
 * real gap, three radii away, and reads as the gear having left the building
 * rather than having dropped out of mesh. A disengage is a hop off the
 * bearing, so nothing further than the gear's own tip radius counts as one.
 *
 * `strangers` are the gears this one was never meshed with: they can't say
 * where it goes, but they can veto an escape that would crash into them.
 * `away` breaks the many ties — a chain's two sideways escapes cost exactly
 * the same — towards the side of the line the rest of the machine isn't on.
 *
 * **`d = 0` means pinned**, and it is a real answer, not a failure. A lone
 * gear with a rack on each side has nowhere to go, and a chain hemmed in by
 * both racks has nowhere *short*: sideways is a rack and lengthways is a
 * neighbour. The train is honestly tighter than the ring, and a machine that
 * can't disengage a gear has to say so some other way — which is exactly the
 * question docs/ui/chrome.md leaves to the playground.
 */
export function retract(at, tip, ps, away = at, strangers = []) {
	if (!ps.length) return { u: [0, 1], d: 2 * ADD };
	const TRIES = 96;
	const outs = [];
	for (let i = 0; i < TRIES; i++) {
		const a = (2 * Math.PI * i) / TRIES;
		const u = [Math.cos(a), Math.sin(a)];
		const d = reach(at, tip, u, ps, GAP, tip);
		if (d === null) continue;
		if (strangers.some((g) => clearance([at[0] + u[0] * d, at[1] + u[1] * d], tip, g) < 0))
			continue;
		outs.push({ u, d, free: -((away[0] - at[0]) * u[0] + (away[1] - at[1]) * u[1]) });
	}
	if (!outs.length) return { u: [0, 0], d: 0 };
	const least = Math.min(...outs.map((o) => o.d));
	const { u, d } = outs
		.filter((o) => o.d <= least * 1.02)
		.reduce((a, b) => (b.free > a.free ? b : a));
	return { u, d };
}

/**
 * Every gear of a chain's disengage, solved against its own partners —
 * neighbours in the chain, plus whatever rails `rides(i)` says it meshes —
 * with everything else in `all` (and every rail it doesn't ride) as a
 * stranger with a veto. The one shape the train and the curve share.
 */
export function chain_retracts(chain, all, rails, rides, mid) {
	chain.forEach((k, i) => {
		const nb = [chain[i - 1], chain[i + 1]].filter(Boolean);
		const ps = [...nb.map((o) => ({ c: o.at, tip: o.tip })), ...rides(i)];
		k.retract = retract(k.at, k.tip, ps, mid, [
			...all.flatMap((o) =>
				o === k || nb.includes(o) ? [] : [{ c: o.at, tip: o.tip }]
			),
			...rails.filter((r) => !ps.includes(r)),
		]);
	});
}
