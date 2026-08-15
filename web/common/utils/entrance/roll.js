/**
 * The contact law — the one equation the whole entrance stands on.
 *
 * A gear arriving by rolling owes no rotation to anybody, but that is only
 * true if it actually rolls, and rolling is a statement about a *point*, not
 * about a gear: **the material point where two bodies touch must have the
 * same velocity on both of them.** Write that out for a walker touching a
 * surface and it separates cleanly into two halves:
 *
 *     ω = −( ċ·t̂ ) / ρ        +      ( v_surface·t̂ ) / ρ
 *          the travel term              the drive term
 *
 * with `ċ` the way the walker's centre goes, `t̂` the tangent at the contact,
 * and `ρ` the radius that is doing the rolling. The halves are worth naming
 * because they behave so differently:
 *
 *   - the **travel** term is pure geometry. It is proportional to speed, so
 *     it is really a statement about *distance*: so many degrees per unit of
 *     path, whatever the clock does. Stop the gear and it stops.
 *   - the **drive** term has no speed in it at all. The crest under the
 *     walker is *turning* — this is a running machine — and it drags the
 *     walker round whether or not the walker is going anywhere. Stop the
 *     gear and this does not stop: it stands there and is driven, like the
 *     idler it momentarily is.
 *
 * Missing the drive term is the bug this file exists to end. It is invisible
 * when the carrier turns *against* the walker (the two clocks nearly cancel)
 * and gross when it turns *with* it (they add), which is exactly why the
 * fault used to look like it depended on rotation direction and nothing else.
 *
 * Because the schedule never lets a walker touch anything that has not
 * landed, every carrier is seated: `v_surface` is constant, and the drive
 * term is a constant rate rather than a coupled unknown. That is what keeps
 * an entrance a pure function of its own clock, with no machine phase
 * threaded through it.
 */
import { turn, ADD } from "../gears.js";
import { DEG, roll_rate } from "./segments.js";

/**
 * How far a tooth reaches past the pitch line, at the contact — which is to
 * say *which pair of circles is touching*, and there are honestly only two
 * answers.
 *
 * At `off = lift` the tip circles are exactly tangent: the teeth meet at
 * their points and nowhere else, so the tips are what touch and the phase is
 * nobody's business — tangent tip circles cannot overlap whatever the teeth
 * are doing. Anywhere below that the teeth are **interleaved**, and
 * interleaved teeth are a mesh: the contact is the pitch point, the pitch
 * circles are what touch, and the phase is very much somebody's business,
 * because a tooth is now in a gap and must stay in it.
 *
 * It is tempting to run a ramp between the two and be rid of the seam. Don't:
 * a ramp has the gear rolling on its tips while its teeth are already down
 * inside the other's, so its phase drifts exactly where phase has started to
 * matter, and it grinds. The step is not a simplification, it is the
 * engagement — the instant the teeth take over from the tips — and putting
 * it in makes the whole descent phase-exact for free. Deflating along the
 * line of centres with the phase already right only ever *increases*
 * engagement, so the landing cannot clash either.
 */
export const reach = (off, k) => (off >= 2 * ADD - 1e-9 ? ADD : 0);
export const contact_r = (r, off, k) => r + reach(off, k);

/**
 * The two radii actually doing the rolling, for a walker and the gear under
 * it whose centres stand `C` apart.
 *
 * A rolling radius is not a property of one body. Two circles that roll on
 * each other are **tangent** — their radii sum to the distance between the
 * centres (or differ by it, inside a ring) — and that is a constraint on the
 * *pair*. So the only freedom is how `C` is shared out, and `reach` above
 * has already said: in the ratio of whatever is touching, tips or pitch
 * lines.
 *
 * The subtlety, and the bug this ends: during a descent the centres are
 * `off` further apart than mesh, so the nominal pitch circles are **not**
 * tangent — there is a gap of exactly `off` between them — and a body cannot
 * roll on a circle it is not touching. Using them anyway makes the walker
 * turn by a factor of `C/mesh` too much, which is 6–7% at the top of a drop:
 * a fifth of a tooth of phase, shed over the descent, in exactly the frames
 * where the teeth have started to interleave and the eye is reading them.
 * That is a grind, and it is what the eye calls slipping.
 *
 * An involute pair forgives the extra distance — its ratio is famously
 * independent of it — so the fix is not to close the gap but to roll on the
 * circles that *are* tangent: the **operating** pitch circles, the nominal
 * ones scaled by `C/mesh`. They keep the tooth ratio (`rho_o/rho` is
 * untouched, so the drive term is untouched with it) and they touch, which
 * the nominal ones did not.
 *
 * `side` is the walker's, as in `rates`: −1 riding a crest, +1 inside a
 * ring, which is the one sign that turns a sum into a difference.
 */
const pair_r = (r, r_o, side, C) => {
	const span = r_o - side * r;
	return [(C * r) / span, (C * r_o) / span];
};

/** a seated gear's own turn, in degrees per second of the caller's clock */
export const gear_rate = (o, k) => turn(o.teeth, o.dir) / k.cycle;

/**
 * A rack's travel, in units per second.
 *
 * Nothing in the machine drives a rack directly — the rim does — so rather
 * than take the number on faith we read it off the metal: a rack meshes a
 * gear, so the rack's surface goes exactly where that gear's rim goes at the
 * point they touch. That is the same contact law as everything else in this
 * file, run on a body of infinite radius, and it lands on the solvers' own
 * `rack_slide` to the last digit (the suite checks it, which is the point of
 * deriving it rather than plumbing it through).
 */
export function rack_vel(rail, gears, k) {
	const ax = rail.axis ?? 0;
	const o = gears.find(
		(g) => Math.abs(rail.dir * (g.at[ax] - rail.x) - g.r) < 1e-6
	);
	if (!o) return [0, 0];
	const n = [0, 0];
	n[ax] = -rail.dir; // from the gear's centre out to the rack
	const t = [-n[1], n[0]];
	const v = ((gear_rate(o, k) / DEG) * o.r); // rim speed at the contact
	return [t[0] * v, t[1] * v];
}

/**
 * The two rates for one stretch of rolling, given where it sits (`off`), the
 * way it travels (`s`, a unit vector) and the way the surface lies from the
 * walker's centre (`n`, likewise).
 *
 *   `roll`  degrees of the walker's own turn per unit of centre travel
 *   `drive` degrees per second, from the surface's own motion
 *
 * `on` says what is under the tooth:
 *
 *   `{ gear, side }`  metal that turns. `side` is −1 when the walker rides
 *                     the *outside* of it, as on a crest, and +1 when the
 *                     walker is *inside* it, as a planet is inside its ring
 *                     — which is the only thing that differs between the
 *                     two, and it differs by a sign.
 *   `{ vel }`         a rack: no rotation, only travel, and only the part of
 *                     it along the tangent is felt.
 *   nothing           a wall. No drive; the travel term is untouched.
 */
export function rates(g, on, off, s, n, k) {
	if (on?.gear) {
		// its teeth reach towards the walker, whichever side that is on, and the
		// pair's actual centre distance is `off` off mesh on that same side
		const e = reach(off, k);
		const C = on.gear.r - on.side * (g.r + off);
		const [rho, rho_o] = pair_r(g.r + e, on.gear.r - on.side * e, on.side, C);
		return {
			roll: roll_rate(s, n, rho),
			drive: (on.side * gear_rate(on.gear, k) * rho_o) / rho,
		};
	}
	// a rack, or a wall. A rack is the one body whose rolling radius really is
	// the walker's alone: its operating pitch *line* sits at the walker's own
	// pitch radius however far off the metal it rides, which is the same
	// centre-distance independence, taken to a body of infinite radius.
	const rho = contact_r(g.r, off, k);
	const roll = roll_rate(s, n, rho);
	if (!on) return { roll, drive: 0 };
	const t = [-n[1], n[0]];
	return { roll, drive: ((on.vel[0] * t[0] + on.vel[1] * t[1]) / rho) * DEG };
}
