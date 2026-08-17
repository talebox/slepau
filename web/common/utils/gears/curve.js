/**
 * The overlay's narrow pose: **one** rack, up the thumb's edge, with the app
 * gears hung off it along a curve (docs/ui/chrome.md, "The overlay").
 *
 * The orientation is the design, not a detail:
 *
 *   - the rack stands **vertical on one side edge**, bottom to top
 *   - the **head is your gear**, seated on that rack at the **bottom** of it —
 *     the corner a thumb is already in, and the one that leads the entrance
 *   - the curve sweeps from that seat up and across to the **far top corner**,
 *     and the rest of the machine lands along it
 *
 * Which edge is `side`, and it is the one thing here that is a *choice* rather
 * than geometry: right by default — the thumb's edge on a phone held in the
 * right hand — and left for the mirror. Everything below is written in terms
 * of "the rack's edge" and "the far edge" so the two are one solver and not
 * two, which is what keeps them provably the same machine (`gears.test.js`
 * runs every curve assertion on both). The mirror is a real reflection: the
 * chain is *solved* on the far side, not a solved chain flipped — flipping one
 * would invert every phase and turn direction it had already committed to.
 *
 * So `apps[0]` is not "the first island", it is *the island you are in* — the
 * caller orders them (`lead`, `Gears.svelte`). Everything downstream of the
 * head is reachable-but-secondary, which is the same ranking the geometry
 * makes: the further up the curve, the further from the hand.
 *
 * Why this layout can take a hand-drawn shape when `solve_train` cannot: a
 * chain's phases all follow from its head's plus the bearing of every link
 * (`wind`), and the links' bearings are exactly what fixing the curve fixes.
 * That leaves **one** free number, the head's own phase — and one driver to
 * spend it on. `solve_train` closes on *two* racks (they are one unrolled
 * rim), so it has a second equation to satisfy and has to buy it with the
 * layout: the rack spacing is searched and the folds come out as an answer.
 * Drop the second rack and the shape goes back to being an *input*. That is
 * the whole trick, and it is why the curve is the overlay's and not home's —
 * one rack is no longer a ring unrolled, it is a rack with a chain on it.
 *
 * What is *not* free is length: a chain is `Σ(rᵢ + rᵢ₊₁)` long, dictated by
 * tooth counts, while the curve is as long as the box. They will not agree,
 * so one of them gives — and it is the **scale**. `fill` is the knob: how
 * much of the curve the chain may eat, stopping short of 1 so the last gear
 * (yours) doesn't run into the far corner. Adding an island makes the gears
 * smaller rather than breaking the layout — the bargain the ring (`pack`
 * widens) and the train ("the layout that draws the biggest gears") both
 * already make. `max_r` stops one island drawing a dinner plate, and is the
 * only clamp.
 */
import {
	P,
	ADD,
	DED,
	BACK,
	RIM,
	PAD,
	STEP,
	pitch_r,
	clears,
	wind,
	dress,
	rack,
	rack_seat,
	arrive_chain,
	centroid,
} from "./core.js";
import { ring_teeth } from "./ring.js";
import { speckle } from "./finish.js";
import { chain_retracts } from "./escape.js";

/** a cubic, and its point, by the plainest means there is */
const bez = (p, t) => {
	const u = 1 - t;
	const [a, b, c, d] = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
	return [
		a * p[0][0] + b * p[1][0] + c * p[2][0] + d * p[3][0],
		a * p[0][1] + b * p[1][1] + c * p[2][1] + d * p[3][1],
	];
};

/**
 * The next seat along the curve: the first t past `t0` whose point is exactly
 * `d` from `c`. A cubic's chord length has no closed form, so this one stays
 * numeric — scanned, then bisected, because the chord distance is only
 * reliably monotone until the curve turns back on itself, and what is wanted
 * is the *first* crossing. 32 halvings of a 1/96 span is ~1e-12 of the curve:
 * exact past what a float viewBox can carry, and this runs inside the frame
 * search, so it is not the place to be generous.
 *
 * null means the curve ran out, which is the one honest failure here.
 */
function walk(p, t0, c, d) {
	const far = (t) => Math.hypot(bez(p, t)[0] - c[0], bez(p, t)[1] - c[1]);
	const step = (1 - t0) / 96;
	if (step <= 0) return null;
	for (let t = t0 + step, lo = t0; t <= 1 + 1e-12; t += step) {
		if (far(Math.min(t, 1)) < d) {
			lo = t;
			continue;
		}
		let hi = Math.min(t, 1);
		for (let i = 0; i < 32; i++) {
			const m = (lo + hi) / 2;
			if (far(m) >= d) hi = m;
			else lo = m;
		}
		return hi;
	}
	return null;
}

/**
 * The frame is found by bisecting on **the walk itself**, and that detail is
 * the one that bit: a link is a *chord*, and `fill` is a share of the
 * *parameter*. Solving the arc length instead looks equivalent and isn't — on
 * a curve bendy enough, the arc can be long enough while the chord between
 * the ends is shorter than a single link, and the chain runs off the end of a
 * curve that measured fine. Asking the question we actually mean ("does this
 * frame seat every gear inside `fill` of the curve?") is monotone in `w`, so
 * it bisects, and it cannot disagree with the placement because it *is* the
 * placement.
 *
 * Returns null when it genuinely doesn't fit — the caller falls back to the
 * train. There is no search to widen, on purpose: one rack, one shape.
 */
export function solve_curve(apps, box_w = 0, box_h = 0, opts = {}) {
	const n = apps.length;
	if (!n) return null;
	const bw = box_w || 390;
	const bh = box_h || 780;
	const {
		/** how much of the curve the chain is allowed to eat */
		fill = 0.94,
		/**
		 * The biggest a gear may be drawn, as a fraction of the box's short side.
		 * A guard for the one-or-two-island case, not a second opinion about
		 * layout: set it low enough to bind in the ordinary case and it silently
		 * takes the wheel — `fill` stops meaning anything and a sixth island
		 * stops making the gears smaller.
		 */
		max_r = 0.28,
		/**
		 * Which edge the rack stands on: "right" (the default, the thumb's) or
		 * "left" (the mirror). Nothing but the placement reads it — the phases,
		 * the drops and the retracts are all solved *after*, from the rail this
		 * picks, so neither side is the special one.
		 */
		side = "right",
		/**
		 * The shape, in fractions of the box's **interior**, and **measured from
		 * the far edge in towards the rack**: `fx` 0 is the far edge, 1 is the
		 * head's seat. Written that way so one set of numbers draws the same
		 * shape on either edge — `side` mirrors the frame, not the taste.
		 *
		 * The first point is the head's seat on the rack, so only its *y* is a
		 * taste — its x is one pitch radius off the rack's pitch line, which is
		 * geometry.
		 *
		 * The interior, and not the viewBox, because a curve authored edge to
		 * edge hangs half of the first and last gear off the screen: these
		 * fractions place *centres*, and a centre needs a tip radius of room.
		 * Inset once, here, and no shape anybody draws later can overflow.
		 *
		 * The curve **leaves the rack** — out along the bottom before turning up
		 * — rather than climbing its face. That is load-bearing, not styling.
		 * A chain running parallel to a rack is hemmed exactly the way the
		 * train's is: rack on one side, neighbours on the other two, no *short*
		 * way out, and `retract` returns 0 for the gears in the middle of it.
		 * Departing from the rack is what buys the daylight on the outside of
		 * the bend, and with it the disengage — the vocabulary the whole machine
		 * says "unsaved" in.
		 *
		 * So the curve doesn't dissolve the train's finding by being a curve. It
		 * dissolves it by being a shape you get to draw, and then drawing one
		 * that goes somewhere. (The head keeps one foot on the rack whatever you
		 * draw, so it alone can still come back pinned at some sizes.)
		 */
		shape = [
			[null, 0.94],
			[0.5, 1.0],
			[0.1, 0.62],
			[0.06, 0.06],
		],
		/** density of the rack's finish notches — same knob, same units, as the
		 * ring's and the train's (`grain` in `Gears.svelte`), so the three poses'
		 * metal reads as one worked surface. */
		grain = 100,
		/** notch length as a share of the backing — as on the ring's band */
		grain_len = 0.18,
	} = opts;

	const rs = apps.map((a) => pitch_r(a.teeth));
	const aspect = bh / bw;
	/** which way "into the box" points from the rack: the sign the whole mirror
	 * comes down to, and also the rail's `dir` — its teeth reach inward. */
	const sgn = side === "left" ? 1 : -1;
	/** the widest tip on the chain — the inset every edge owes */
	const R = Math.max(...rs) + ADD + PAD;
	/** the rack's pitch line. The backing sits to the frame edge and the teeth
	 * reach in, the way the train's racks do — so what is on screen is a rack
	 * with width and an end line, not a serration of teeth alone. */
	const edge = DED + BACK;
	const rack_x = (w) => (sgn > 0 ? PAD + edge : w - PAD - edge);
	/** …and the head's seat on it: one pitch radius to the teeth's side */
	const seat_x = (w) => rack_x(w) + sgn * rs[0];

	const pts = (w) => {
		const h = w * aspect;
		const sx = seat_x(w);
		/** the far edge, which is where `fx` counts from */
		const far = sgn > 0 ? w - R : R;
		/** …and how much box there is between it and the seat. Clamped at zero
		 * *towards the rack*, so a box too narrow to hold the chain collapses the
		 * shape onto the seat rather than turning it inside out. */
		const span = sgn > 0 ? Math.min(0, sx - far) : Math.max(0, sx - far);
		return shape.map(([fx, fy]) => [
			fx === null ? sx : far + fx * span,
			R + fy * Math.max(0, h - 2 * R),
		]);
	};

	/**
	 * Seat every gear on the curve this frame draws, or null. Each centre lands
	 * *on* the curve at exactly a link's chord from the last, so the bearing is
	 * whatever the curve says — the only thing `wind` needs.
	 */
	const seat = (w) => {
		const p = pts(w);
		const at = [[seat_x(w), p[0][1]]];
		let t = 0;
		for (let i = 1; i < n; i++) {
			const next = walk(p, t, at[i - 1], rs[i - 1] + rs[i]);
			if (next === null || next > fill) return null;
			t = next;
			at.push(bez(p, t));
		}
		return { p, at };
	};

	// the smallest frame that seats them — monotone, so bisected
	let lo = 2 * R + 1;
	let hi = lo;
	for (let i = 0; i < 48 && !seat(hi); i++) hi *= 1.5;
	if (!seat(hi)) return null; // no frame does; take the train
	for (let i = 0; i < 26; i++) {
		const m = (lo + hi) / 2;
		if (seat(m)) hi = m;
		else lo = m;
	}
	// …and the one clamp: px per module unit is bw/w, so a *smaller* viewBox is
	// a bigger gear. Don't let one island draw a dinner plate.
	const w = Math.max(hi, (Math.max(...rs) * bw) / (max_r * Math.min(bw, bh)));
	const h = w * aspect;
	const solved = seat(w);
	if (!solved) return null;
	const { p } = solved;

	const chain = apps.map((a, i) => ({
		...a,
		r: rs[i],
		tip: rs[i] + ADD,
		at: solved.at[i],
	}));
	for (let i = 1; i < n; i++)
		chain[i].b = Math.atan2(
			-(chain[i].at[1] - chain[i - 1].at[1]),
			chain[i].at[0] - chain[i - 1].at[0]
		);
	// the curvature floor, which is a check and not a search: nothing but
	// neighbours may touch. On a gentle sweep it never binds; on a fold that
	// doubles back it does, and then this isn't the layout.
	const probe = chain.map((g) => ({ ...g, c: g.at }));
	if (!clears(probe)) return null;
	// inside the frame on all four sides. Both x walls are checked, not just the
	// far one: the rack's side is the head's own and never in question, but the
	// *mirror* makes "far" the other wall, and a check that named an edge would
	// have been half a check on one of the two sides.
	if (chain.some((g) => g.at[0] - g.tip < -PAD || g.at[0] + g.tip > w + PAD))
		return null;
	if (chain.some((g) => g.at[1] - g.tip < -PAD || g.at[1] + g.tip > h + PAD))
		return null;

	// One driver, so one free phase, and the rack takes it: q = 0 and the head
	// seats itself (`rack_seat`). Everything after that is the chain's own
	// recurrence.
	const bar = { kind: "rack", axis: 0, x: rack_x(w), dir: sgn };
	wind(chain, rack_seat(chain[0].teeth, chain[0].at, bar), -1);
	chain.forEach(dress);
	// …and the slot each of them drops into (docs/ui/chrome.md, "The
	// entrance"): the head on the rack that drives it, the rest on the gear
	// before them — see `arrive_chain`.
	arrive_chain(chain, bar, [w, h]);
	// …and where each drops out of mesh. On an open curve there is daylight on
	// the outside of the bend, which is the one thing the train cannot offer —
	// so unlike the train, nothing here comes back pinned but (at most) the
	// head, whose one foot stays on the rack.
	chain_retracts(chain, chain, [bar], (i) => (i === 0 ? [bar] : []), centroid(chain));

	// the rack's finish: the same worked-metal notches the train's racks carry,
	// scattered over the backing and riding the same loop (so they slide with
	// the teeth at the teeth's own speed — see `Conveyor.svelte`). No word rides
	// this rack, so the band is the whole backing; the density is the ring's
	// own, read across from its band to this one, exactly as `solve_train` does.
	const rim_font = BACK * 0.55;
	const D = h + rim_font * 14;
	const tr = pitch_r(ring_teeth(rs)) + DED + RIM / 2;
	const count = grain > 0 ? Math.round((grain / (2 * Math.PI * tr * RIM)) * D * BACK) : 0;
	const back_x = sgn > 0 ? PAD : w - PAD - BACK;
	const rack_grain = (x0, seed) =>
		speckle(seed, count, BACK * grain_len, (rand) => [
			[x0 + BACK * (0.1 + 0.8 * rand()), h / 2 + (rand() - 0.5) * D],
			[0, 1],
		]);

	return {
		w,
		h,
		vb: [w, h],
		/** which edge the rack came out on — what a caller anchors its column to */
		side: sgn > 0 ? "left" : "right",
		gears: chain,
		// one run, one driver: a jam is a wall and everything past it honestly
		// stops. No `both`, no rider — that whole question was the second rack's.
		runs: [{ anchor: sgn > 0 ? "left" : "right", both: false, gears: chain }],
		rack: rack(rack_x(w), sgn, 0, 0, h),
		// The one rail anything can be delivered on, and the end it comes from:
		// **up out of the bottom of the rack**, the corner the head seats in.
		//
		// That direction is the layout's, not a taste. The chain *climbs away*
		// from the rack, so its seats are all up and inward of the gear that
		// drives them. A gear sent down the rack meets the chain's near flank
		// moving downwards, rolls the wrong way round it, and ends up in the
		// crevice between the chain and the rack with nowhere to go — you cannot
		// climb a ladder by falling past it. Sent up, it rolls up the flank the
		// way the seats go and arrives at every one of them.
		rails: [{ axis: 0, x: rack_x(w), dir: sgn }],
		frame: [w, h],
		// The end is the rail's own coordinate, not the screen's, so it is the
		// bottom on either edge: the chain climbs, whichever way it leans.
		entry: { w: -1 },
		// the rack runs against the gear it drives, at the teeth's own speed — and
		// which way that is depends on the side the contact is on, exactly as the
		// train's two racks run opposite each other for the one gear direction
		rack_slide: sgn * P * STEP * chain[0].dir,
		// the finish loop the rack's grain rides (`rim.D`, as on the train), and
		// the one period of notches for it. No `x`/`font`: no word is cut into
		// this rack, so `Rim.svelte` is never mounted for the curve.
		rim: { D, grain: [rack_grain(back_x, 20250814)] },
		// the shape it walked, for the playground to draw and nobody else
		path: `M ${p[0][0]} ${p[0][1]} C ${p[1][0]} ${p[1][1]} ${p[2][0]} ${p[2][1]} ${p[3][0]} ${p[3][1]}`,
	};
}
