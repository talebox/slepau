import { ADD, STEP } from "../gears.js";

/**
 * The knobs. The shape of the motion is the machine's — the contact law
 * decides every angle in the animation and none of it is authorable, which
 * is the point. What is left to turn is how far off the metal it rides, how
 * fast it goes, where it hesitates, and how it fades.
 */
export const KNOBS = {
	/**
	 * How far outside mesh the walk rides, in module units. `2 * ADD` is tip
	 * circle on tip circle — the crests just kissing, which is the largest
	 * value that still reads as contact and the smallest that can never
	 * overlap. That second property is doing real work: tangent tip circles
	 * cannot intersect *at any phase*, so out here the walk is collision-free
	 * by geometry alone and needs no phase argument to be safe.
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
