import { ADD } from "../gears.js";

/**
 * The knobs. The shape of the motion is the machine's, so what is left to turn
 * is how far off the metal it rides, how long it takes, and how it settles.
 */
export const KNOBS = {
	/**
	 * How far outside mesh the walk rides, in module units. `2 * ADD` is tip
	 * circle on tip circle — the crests just kissing, which is the largest
	 * value that still reads as contact and the smallest that can never
	 * overlap. Below it the teeth start to interpenetrate (there is no phase
	 * out here to keep them out of each other's way); above it the gear
	 * visibly hovers.
	 */
	lift: 2 * ADD,
	/**
	 * The approach margin, in module units: how much gap is left when a
	 * passing gear's teeth begin lining up with the thing it is nearing. The
	 * spin everywhere is a proximity blend of the machine's own phase fields
	 * (route.js) — whatever the gear touches it tracks exactly, which is what
	 * rolling over a *running* machine means; `near` is how early the next
	 * surface starts to matter. Too small snaps the last degrees in; too large
	 * couples it to metal it visibly isn't near.
	 */
	near: 3,
	/** the share of the last leg spent dropping that `lift` into the slot */
	drop: 0.45,
	/**
	 * How fast a gear turns on its way in, in **teeth per second** — the one
	 * speed a rolling body has, since rolling locks travel to turn. In this
	 * unit big gears cover more ground per second than small ones, which reads
	 * as mass, and `glide` makes it the trip's *average*: fastest in the
	 * middle, zero at both ends, settling into the machine's own rate exactly
	 * as it seats.
	 */
	tps: 60,
	/** …but no gear's trip is shorter than this, however near it seats */
	min: 0.18,
	/** s between one gear seating and the next setting off */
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
