import { STEP } from "../gears.js";

/**
 * The knobs — all six of them, and every one is about *time*.
 *
 * Nothing here can move a gear off the metal. The shape of the motion is the
 * machine's: the route rides every surface in full mesh (`route.js`), the
 * contact law decides every angle (`roll.js`), and the phase at every
 * engagement is made exact by retiming alone (`schedule.js`). What is left
 * to turn is how fast it goes, how the departures are spaced, and how things
 * fade — and that is the whole surface on purpose. A knob that could unhook
 * a tooth is not expression, it is a bug with a slider.
 */
export const KNOBS = {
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
	/**
	 * How fast a gear turns on its way in, in **teeth per second** — the one
	 * speed a rolling body has, since rolling locks travel to turn. In this
	 * unit big gears cover more ground per second than small ones, which
	 * reads as mass, and the trip is eased, so it is the trip's *average*:
	 * fastest in the middle, zero at both ends. An average, not a contract —
	 * the schedule stretches each stretch a fraction of a tooth-period so
	 * every engagement lands tooth-in-gap (`schedule.js`'s `tune`).
	 */
	tps: 25,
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
	 * s for the frame to arrive. It **fades**: a rack has no natural start
	 * (`gears.js` draws them past both ends, so no end ever shows) and a ring
	 * that flew would be the one thing on screen not meshing anything.
	 */
	frame: 0.3,
	/**
	 * s a gear spends fading up — time, not a share, so a short trip (or a
	 * gear that only fades in place) is never a pop.
	 *
	 * Counted from the moment it reaches the frame, **not** from its
	 * departure: gears set off through doors, which are off screen, so a fade
	 * spent at the departure is a fade nobody sees (`schedule.js`'s `seen`).
	 * Long enough to read as an arrival rather than a flicker — it is the one
	 * moment a part is not yet part of the machine.
	 */
	fade: 0.35,
};
