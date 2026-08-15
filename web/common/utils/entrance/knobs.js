import { ADD, STEP } from "../gears.js";

/**
 * The knobs. The shape of the motion is the machine's — the contact law
 * decides every angle in the animation and none of it is authorable, which
 * is the point. What is left to turn is how far off the metal it rides, how
 * fast it goes, where it hesitates, and how it fades.
 */
export const KNOBS = {
	/**
	 * How far outside mesh the walk rides, in module units.
	 *
	 * `2 * ADD` is tip circle on tip circle — the crests just kissing, the
	 * largest value that still reads as contact and the height the walk's
	 * *graph* always lives at: out there tangent tip circles cannot intersect
	 * at any phase, so transfers, doors and dwells are collision-free by
	 * geometry alone.
	 *
	 * Below it the teeth interleave, and interleaved teeth are a **mesh** —
	 * so a smaller `lift` is a *hug*, honoured stretch by stretch where the
	 * phase is owned or bought (`route.js`): along the surface the gear will
	 * seat on, whose phase is pinned through the seat; and past any
	 * engagement, whose dwell buys the carrier's gap (`tune`). Everywhere
	 * else — a rack it doesn't seat on, a trip's first surface, anywhere the
	 * metal vetoes — the walk stays at the kiss. Turning it down tightens
	 * exactly what can be tightened, and nothing else.
	 */
	lift: 2 * ADD,
	/**
	 * Seconds per machine cycle — the one number tying the entrance's clock
	 * to the machine's, and `Gears.svelte`'s `DUR`.
	 *
	 * The walk needs it because the crest it is riding is *turning*: how fast
	 * decides how much of the walker's own rotation is already being handed
	 * to it for free, and getting that wrong is a skid (see `roll.js`). It
	 * lives here rather than in `gears/` because `gears/` may not own a
	 * timeline — nothing in there has an epoch, which is what keeps a
	 * re-solved machine meshed with one that has been turning since load.
	 */
	cycle: STEP * 0.85,
	/** the share of the last leg spent dropping that `lift` into the slot */
	drop: 0.45,
	/**
	 * How fast a gear turns on its way in, in **teeth per second** — the one
	 * speed a rolling body has, since rolling locks travel to turn. In this
	 * unit big gears cover more ground per second than small ones, which
	 * reads as mass, and the trip is eased, so it is the trip's *average*:
	 * fastest in the middle, zero at both ends.
	 */
	tps: 8,
	/**
	 * Teeth of pause at each engagement — the gear coming up on the next
	 * piece of metal, catching, and going on.
	 *
	 * In teeth, like `tps`, so it reads the same at every size and keeps its
	 * proportion when the trip's speed changes. It is not a freeze: the crest
	 * underneath is still turning and still driving, so the gear stands there
	 * being carried round, visibly engaged, which is the whole reason to want
	 * it. 0 turns it off exactly — the trip is then the plain eased one, to
	 * the last digit.
	 */
	dwell: 0.6,
	/** the share of a dwell spent easing in and out rather than held still */
	dwell_ease: 0.55,
	/** …but no gear's trip is shorter than this, however near it seats */
	min: 0.18,
	/** s between one gear setting off and the next being allowed to */
	stagger: 0.06,
	/**
	 * How many may be in the air at once, **at most**.
	 *
	 * 0 is "as many as the metal allows", which is the honest default: the
	 * release already refuses any departure that would touch something still
	 * moving, so the number in flight is normally decided by the machine
	 * rather than by a policy. This is the policy — for when you want the
	 * assembly read as deliberate rather than as a swarm. It can only ever
	 * make the entrance *more* serial, so it cannot make one unsafe: 1 is
	 * exactly the old one-at-a-time rule.
	 */
	at_once: 0,
	/**
	 * How often a gear ignores the layout's preferred door and comes in the
	 * other way, 0 to 1.
	 *
	 * The solver has a taste — the curve hands everything up out of one
	 * corner — and at 0 that taste is obeyed exactly, as it always was. Turn
	 * it up and each gear tosses for its end, which on the curve means some
	 * arrive over the top and some from below. It is only ever a *preference*:
	 * a gear that cannot get in the way it drew still takes any door it can,
	 * so this can change the picture but never the count.
	 */
	scatter: 0,
	/**
	 * The toss's seed. Anything at all, but the same number twice gives the
	 * same entrance twice — which the whole module depends on (`schedule.js`:
	 * two entrances from the same solve draw the same frames), so the dice are
	 * hashed from this rather than from `Math.random`.
	 */
	seed: 1,
	/**
	 * May a rack be held back and lowered on last?
	 *
	 * A corridor exactly one mesh wide is **rigid**: a pinion between two
	 * racks moving against each other cannot roll anywhere, because the two
	 * constraints sum to standing still. No order of the gears fixes that. So
	 * the machine is assembled the way a hand assembles it — lay the gears on
	 * one rack, lower the other onto them at the end — and a rack can do it
	 * gracefully because racks fade rather than fly.
	 *
	 * The cost is that one of the drivers is missing for most of the
	 * entrance, which reads oddly when the corridor was not that tight. At 0
	 * both racks are there from the first frame and whoever the corridor
	 * genuinely traps fades in place instead. It is only ever used when it
	 * *strictly* buys somebody their entrance, so at 1 it costs nothing where
	 * it is not needed.
	 */
	defer_rack: 1,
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
