/**
 * The corner flight: one gear crossing between the chrome's parked seat and
 * the curve's head seat, along the frame (docs/ui/chrome.md, "The overlay":
 * "your gear rolls out of the corner and leads").
 *
 * The path is the frame's own — out of the corner along the serration, to the
 * corner point, and down the overlay's rack to the head's seat. Never open
 * air. Which corner is the rack's: the trip runs *towards* the seat, and `sx`
 * is that direction (see below). Rolling fixes the rotation everywhere:
 *
 *   - On the serration it is the chrome's own seat equation (`rot_top`,
 *     which is `spin` with the baked-phase difference between the two paths
 *     folded in), so the departure is continuous with the parked pose by
 *     construction.
 *   - On the overlay's rack it is the rack seat equation at the machine's
 *     phase (`rot_desc`), so the landing *is* the seated pose — the gear
 *     arrives already turning with the machine, at the machine's own speed.
 *   - At the corner nothing is meshed, so the caller stands the gear still
 *     there to swap racks: a stationary transform (scale + crossfade + phase
 *     handoff), not a roll. Each rack pins one coordinate of the gear's centre
 *     and frees the other, so the corner is a single point where the mesh is
 *     exact at both bookends, and the swap is honest because both racks are
 *     mid-fade and nothing is engaged during it.
 *
 * The two rack regimes cannot agree by luck (different racks, different
 * scales), so each handoff buys one constant, and each is a constant the
 * machine sells for free:
 *
 *   - corner → rack, opening: the machine's **phase offset** (`dphi_for`).
 *     The overlay is solved *from* your gear — "the arriving gear owes no
 *     debt" — and everything phase-bearing (the rack's slide, the others'
 *     turns) is still faded out when it is set, so nothing on screen jumps.
 *   - corner → serration, closing: the **sub-tooth** the free roll misses
 *     the serration's teeth by, spent smoothly across the stationary
 *     transform — where nothing is meshed — with the whole teeth folded
 *     into the chrome's tick count, which moves nothing: the serration's
 *     travel wraps per pitch and the gear's picture repeats per tooth. The
 *     serration itself never shifts, because nothing was ever allowed to ask
 *     it to.
 *
 * Everything here is geometry in px; the caller owns the clock, and the
 * scale lerp (chrome pitch → overlay pitch) is spent **at the corner** —
 * the one stretch where nothing is meshed. On the serration the gear is
 * chrome-sized and truly seated; on the rack, overlay-sized and likewise. A
 * gear that grew while riding a rack would skid: its rendered pitch and the
 * rack's would disagree at every tooth. All of it keys off the arc-length
 * parameter, so a reversal mid-flight replays the identical picture
 * backwards.
 */
import { P } from "./gears/core.js";

export const clamp01 = (u) => Math.max(0, Math.min(1, u));
export const smooth = (u) => u * u * (3 - 2 * u);
export const lerp = (a, b, u) => a + (b - a) * u;

/** ease-in-out: zero velocity at both ends — each leg starts and ends at
 * rest, because the corner between them is a standstill (a stationary
 * transform, not a roll), and a leg that arrived at speed would skid into it. */
export const ease_in_out = (u) => {
	u = clamp01(u);
	return u < 0.5 ? 2 * u * u : 1 - (-2 * u + 2) ** 2 / 2;
};

/**
 * The path, by arc length: leg A along the serration (y easing from wherever
 * the parked pose left the gear onto the top-roll line), and leg C straight
 * down the rack's face to the seat. `at(d)` is the centre; the legs' lengths
 * are exposed because the rotation regimes, the scale and the fades all key
 * off them.
 *
 * The corner is a *point* — the one place the gear's centre can sit meshed
 * with the serration (y pinned) and the rack (x pinned) at once — and the
 * rack swap is a stationary transform the caller owns (scale + crossfade +
 * phase handoff, see `Machine.svelte`'s `step`). The swap is honest because
 * both racks are mid-fade and nothing is engaged during it.
 *
 * **`sx` is not an option.** The trip runs from the parked gear towards the
 * seat, so which way it goes along the serration is `sign(x_desc - from.x)`
 * and nothing else.
 *
 *   from    the gear's centre now, px
 *   x_desc  the descent line — the head seat's x, px
 *   y_seat  …and its y, px
 *   y_serr  the serration's pitch line, px
 *   r_top   the gear's pitch radius at *chrome* scale, px — the top-roll
 *           line sits this far under the serration, because that is the
 *           size the gear actually is while it rides it
 *   r_px    …and at overlay scale (the size the gear grows into at the
 *           corner, during the stationary transform)
 */
export function flight_path({ from, x_desc, y_seat, y_serr, r_top, r_px }) {
	/** which way along the serration the seat is — the whole of the mirror */
	const sx = Math.sign(x_desc - from[0]) || 1;
	const room = Math.abs(x_desc - from[0]);
	const yA = y_serr + r_top;
	// The gear rolls to the corner point (x_desc, yA) — meshed with the
	// serration at the y the serration demands and at the x the rack will demand
	// — then transforms in place and descends. Each rack pins one coordinate and
	// frees the other, so the corner is a single point and the mesh is exact at
	// both bookends; the swap is honest because both racks are mid-fade and
	// nothing is engaged during it.
	const LA = Math.max(room, 1e-6);
	const LC = Math.max(y_seat - yA, 1);
	const L = LA + LC;
	const at = (d) => {
		if (d <= LA)
			return { x: from[0] + sx * d, y: lerp(from[1], yA, smooth(clamp01(d / LA))) };
		return { x: x_desc, y: yA + Math.min(d - LA, LC) };
	};
	return { L, LA, LC, sx, at };
}

// ── the two rack regimes, and what each handoff solves for ──
//
// `o` carries the constants of whichever rack the gear is on:
//   top      { pxmu, N, dbake } — chrome px per module unit, tooth count, and
//            the baked-phase difference (deg) between the path being drawn
//            and the path the chrome's seat equation assumes
//   descent  { s, N, seat_y, slide, sigma } — overlay px per module unit,
//            tooth count, the seat's y in module units, the rack's travel
//            per machine cycle, and its orientation sign (`rack_sigma`)

/** meshing the serration at x, with `turns` teeth ticked — the chrome's `spin` */
export const rot_top = (x_px, turns, o) =>
	(-(x_px / o.pxmu / P + turns) * 360) / o.N + o.dbake;

/** …run backwards: the tick count that meets the serration at this rotation */
export const turns_for = (R, x_px, o) =>
	(-(R - o.dbake) * o.N) / 360 - x_px / o.pxmu / P;

/** meshing the overlay's rack at y, at machine phase `phi` — the rack seat
 * equation, so at the seat's own y this *is* the seated rendering */
export const rot_desc = (y_px, phi, o) =>
	((360 / o.N) * o.sigma * (o.seat_y - y_px / o.s + phi * o.slide)) / P;

/** …run backwards: the phase offset that brings the rack's teeth to meet a
 * gear already at rotation R — exactly, because R is the rendered rotation
 * of a node already on screen and must not move by so much as a tooth. The
 * offset's size doesn't matter: everything that reads the phase is periodic
 * in it, or priced against it (the entrance's `phi0`). */
export function dphi_for(R, y_px, phi, o) {
	const eff = ((R * o.N * P) / (360 * o.sigma) - (o.seat_y - y_px / o.s)) / o.slide;
	return eff - phi;
}
