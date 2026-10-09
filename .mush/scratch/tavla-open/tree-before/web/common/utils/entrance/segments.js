/**
 * The rolling vocabulary: what a piece of an entrance *is*.
 *
 * A segment is a stretch of surface the gear rolls on, with the whole of its
 * motion in it: where it is, how far off the metal (`off`, so the last one
 * can put it down), and the two rates the contact law gives it —
 *
 *   `roll`   degrees of its own turn per unit of travel along the path
 *   `drive`  degrees per second, from the surface's own motion
 *
 * Keeping those apart is the point. One is a fact about *distance* and one
 * is a fact about *time*, and the whole reason the animation can be retimed
 * freely — dwells, keyframes, anything monotone — without ever slipping is
 * that the first survives any reparametrisation and the second is a
 * constant. See `roll.js` for where they come from and `tempo.js` for what
 * that freedom is worth.
 *
 * `on` is whose surface this is, which nobody needs in order to *draw* the
 * segment and the scheduler needs in order to know whom this gear is about
 * to lean on (`release.js`).
 *
 * Two shapes — a rack's straight and a gear's arc — and nothing downstream
 * cares which is which.
 */

export const TAU = 2 * Math.PI;
export const DEG = 180 / Math.PI;
export const clamp01 = (u) => (u < 0 ? 0 : u > 1 ? 1 : u);
/**
 * Smooth at both ends. The far end is not taste: a gear still travelling when
 * it lands is a gear whose teeth arrive at a speed the machine isn't turning
 * at. Zero velocity at u = 1 is what makes the join invisible, and the near
 * end is smooth for the mirror reason, since it sets off from nothing.
 *
 * Note what this does to the rotation, which is the effect the brief asked for
 * and nobody has to author: the gear turns fastest in the middle of its trip
 * and settles into the machine's own rate exactly as it seats. It speeds up
 * because it is rolling somewhere, and stops because it arrived.
 */
export const glide = (u) => u * u * (3 - 2 * u);
const lerp = (a, b, u) => a + (b - a) * u;
/** an angle folded into (−π, π] */
export const fold = (x) => x - TAU * Math.round(x / TAU);
/**
 * Bearings run **y-flipped**, as they do throughout `gears.js`: a point at
 * bearing b and radius R from c is `c + R·(cos b, −sin b)`. Angles are then
 * ordinary maths angles about a y-down canvas, which is the one convention the
 * solvers' own equations are written in.
 */
export const bear = (p, c) => Math.atan2(-(p[1] - c[1]), p[0] - c[0]);
export const at_b = (c, R, b) => [c[0] + R * Math.cos(b), c[1] - R * Math.sin(b)];
/**
 * How fast a rolling gear turns, per unit of travel: the contact point has to
 * stand still, and that fixes both the rate and the sign.
 *
 *     ω = (v × n) / R
 *
 * with `v` the way the centre goes, `n` the way the surface lies from it, and
 * `R` the radius that is doing the rolling. One rule for a rack and for a
 * gear, and it agrees with the solvers' own `arrive.k` wherever both apply —
 * which is the check that the crest walk and the mesh are the same physics.
 */
export const roll_rate = (v, n, R) => ((v[0] * n[1] - v[1] * n[0]) / R) * DEG;

export const line_seg = (p0, v, n, len, off, m = {}) => ({
	arc: false,
	p0,
	v,
	n,
	len,
	off,
	roll: m.roll ?? 0,
	drive: m.drive ?? 0,
	on: m.on ?? null,
});
export const arc_seg = (c, rad, b0, db, off, m = {}) => ({
	arc: true,
	c,
	/** the distance between centres at **mesh**; `off` is what holds it out */
	rad,
	b0,
	db,
	/**
	 * How far the centre actually goes. A stretch at constant `off` is a plain
	 * arc and this is `|db|·r`; a descent is a *spiral*, and it is longer than
	 * its mean arc by exactly the amount it also falls. Ignoring that is a
	 * first-order error in the travel, and travel is what the rotation is
	 * slaved to — so it is a first-order skid, which is not a rounding.
	 */
	len: Math.hypot(off[1] - off[0], db * (rad + (off[0] + off[1]) / 2)),
	off,
	roll: m.roll ?? 0,
	drive: m.drive ?? 0,
	on: m.on ?? null,
});

/** where a segment puts the gear, and how much turn it still owes there */
export function sample(s, u) {
	const off = lerp(s.off[0], s.off[1], u);
	if (s.arc) {
		const b = s.b0 + s.db * u;
		return { at: at_b(s.c, s.rad + off, b), b };
	}
	const t = s.len * u;
	return {
		at: [s.p0[0] + s.v[0] * t - s.n[0] * off, s.p0[1] + s.v[1] * t - s.n[1] * off],
	};
}


