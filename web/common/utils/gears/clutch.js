/**
 * The clutch (docs/ui/chrome.md, "Home is the machine unfolded"): how a gear
 * leaves the machine's clock when it jams, and how it comes back.
 *
 * A gear that stops has to *stop*, not disappear from the frame it was in.
 * The old answer froze its phase on the frame the jam arrived and started it
 * again on the frame the jam cleared — a wheel hitting a wall, and a wheel
 * shot out of one. Metal coasts. So a leaving gear keeps its own reading of
 * the one clock, behind the machine's by a **lag** in cycles, and that lag is
 * the whole of this room: how fast it grows is how stopped the gear is, and
 * `1 − drift` is the gear's own speed as a fraction of the machine's.
 *
 * Nothing here owns a timeline — every function is handed the machine's phase
 * and answers — so a slipping gear is still described in the running
 * machine's time, which is `Gears.svelte`'s one-clock rule, unbroken. It also
 * means a gear's slip freezes when the machine does, for nothing (see `stop`
 * there): a machine that isn't turning cannot leave anybody behind.
 *
 * Coming back is the harder half, and the reason this is mesh math rather
 * than an ease. While the gear stood still the machine kept turning, so by
 * the time it is asked back the lag is *any* number — and a gear a fraction
 * of a tooth out of phase does not re-engage, it grinds. What saves it is
 * that teeth are periodic: a lag of a whole number of teeth is a gear turned
 * onto its own tooth pattern, which is no lag at all. So the bite lands on
 * the nearest tooth and the gear is exactly meshed again, not nearly — and
 * the alignment is paid by turning a little slower or faster on the way in,
 * where the gear is out of mesh anyway and has the room.
 */
import { STEP } from "./core.js";

/** one tooth, in cycles — a cycle is STEP of them, for every gear at once */
export const TOOTH_PHI = 1 / STEP;
/**
 * How much machine a gear takes to drop out, or to bite back, in cycles —
 * two teeth, and the two is not taste.
 *
 * Over the window the lag's speed walks from 0 to 1 (or back), so a straight
 * walk travels half of it: one tooth. That is exactly the spacing of the
 * seats the bite is allowed to land on, so the alignment it owes is never
 * more than half a seat, and the bend it puts in the walk to pay for it never
 * takes the gear more than ~4% outside [stopped, machine speed]. Half as wide
 * and the same alignment would send a gear visibly backwards; twice as wide
 * and the machine spends three seconds not answering.
 */
export const SLIP = 2 * TOOTH_PHI;

/**
 * A slip in flight: the lag over one window of machine phase.
 *
 *   { at, l0, v0, l1, v1 } — begun at machine phase `at`, SLIP wide, from lag
 *   `l0` growing at `v0` to lag `l1` growing at `v1`.
 *
 * `v` is the lag's growth per cycle of machine: 1 is a gear standing still
 * while the machine turns, 0 is a gear keeping up with it. Everything between
 * is the slip itself.
 */

/** the window's cubic, as [a, b, c] of a·u³ + b·u² + c·u, in lag per SLIP */
function curve(s) {
	const d = (s.l1 - s.l0) / SLIP;
	// the Hermite through (0, l0), (1, l1) with the two ends' speeds. Pick
	// l1 − l0 = SLIP·(v0 + v1)/2 and it degenerates to a *straight* walk of the
	// speed — a = 0 — which is what the free slip below asks for, and what the
	// bite bends away from by at most half a tooth.
	return [s.v1 + s.v0 - 2 * d, 3 * d - 2 * s.v0 - s.v1, s.v0];
}

/** how far behind the machine's clock this gear is at `phi`, in cycles */
export function lag(s, phi) {
	if (!s) return 0;
	const x = phi - s.at;
	// past the window it simply holds what it ended on: v1 = 1 is the gear
	// standing still while the machine runs away, v1 = 0 is the gear turning
	// with it again, and neither needs a state of its own to say so
	if (x >= SLIP) return s.l1 + (x - SLIP) * s.v1;
	const u = Math.max(0, x / SLIP);
	const [a, b, c] = curve(s);
	return s.l0 + SLIP * (((a * u + b) * u + c) * u);
}

/** …and how fast that lag is growing — 0 turning, 1 stopped */
export function drift(s, phi) {
	if (!s) return 0;
	const x = phi - s.at;
	if (x >= SLIP) return s.v1;
	const u = Math.max(0, x / SLIP);
	const [a, b, c] = curve(s);
	return (3 * a * u + 2 * b) * u + c;
}

/**
 * Has this gear finished coming back? Then its lag is a whole number of
 * teeth, which is a gear standing exactly where it would have stood, so the
 * caller may forget the whole thing and hand it back to the machine's clock
 * with nothing changing on screen.
 */
export const landed = (s, phi) => !!s && !s.v1 && phi - s.at >= SLIP;

/**
 * The slip a gear is on, given what it was on and whether it is out now.
 * Returns `prev` untouched when it is already headed the right way — a
 * re-solve must not restart a slip — and null for a gear that has never left.
 *
 * The new window starts from the lag and the speed the old one is *at*, so an
 * interrupted slip (jammed again halfway back) is one continuous motion and
 * not a jolt; there is no state to be in but "where it is and how fast".
 */
export function clutch(phi, prev, out) {
	const v1 = out ? 1 : 0;
	if (!prev && !out) return null;
	if (prev && prev.v1 === v1) return prev;
	const l0 = lag(prev, phi);
	const v0 = drift(prev, phi);
	/** where a straight walk of the speed would leave it */
	const free = l0 + (SLIP * (v0 + v1)) / 2;
	return {
		at: phi,
		l0,
		v0,
		// going out, any lag will do — the gear is off its bearing and owes
		// nobody a phase. Coming back it owes everybody one, and the nearest
		// tooth is the cheapest way to be exactly right rather than nearly.
		l1: out ? free : Math.round(free / TOOTH_PHI) * TOOTH_PHI,
		v1,
	};
}
