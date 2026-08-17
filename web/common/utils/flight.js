/**
 * The corner flight: one gear crossing between the chrome's parked seat and
 * the curve's head seat, along the frame (docs/ui/chrome.md, "The overlay":
 * "your gear rolls out of the corner and leads").
 *
 * The path is the frame's own — out of the corner along the serration, round
 * the inside of a top corner, and down the overlay's rack to the head's seat.
 * Never open air. Which corner is the rack's: the trip runs *towards* the seat,
 * and `sx` is that direction (see below). Rolling fixes the rotation everywhere:
 *
 *   - On the serration it is the chrome's own seat equation (`rot_top`,
 *     which is `spin` with the baked-phase difference between the two paths
 *     folded in), so the departure is continuous with the parked pose by
 *     construction.
 *   - On the overlay's rack it is the rack seat equation at the machine's
 *     phase (`rot_desc`), so the landing *is* the seated pose — the gear
 *     arrives already turning with the machine, at the machine's own speed.
 *   - Round the corner nothing is meshed, so the sense simply continues:
 *     −ds/r. An inside corner preserves rolling direction — both racks
 *     impose the same sense — which is why the trip has no flip in it.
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
 *     the serration's teeth by, spent smoothly across the arc — where
 *     nothing is meshed — with the whole teeth folded into the chrome's
 *     tick count, which moves nothing: the serration's travel wraps per
 *     pitch and the gear's picture repeats per tooth. The serration itself
 *     never shifts, because nothing was ever allowed to ask it to.
 *
 * Everything here is geometry in px; the caller owns the clock, and the
 * scale lerp (chrome pitch → overlay pitch) is spent **round the corner** —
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

/** ease-out: the flight launches from the corner and decelerates into its
 * seat — each action (open, close, reversed close) starts fast, ends slow. */
export const ease_out = (u) => 1 - (1 - u) ** 3;
/** …and back, so a place on the path can be turned into a moment on the clock */
export const ease_out_inv = (y) => 1 - (1 - clamp01(y)) ** (1 / 3);

/**
 * A trip's clock with a **stall** in the middle of it: `u` in, `u` out, both
 * fractions of the trip's time, with `hold` of that time spent standing still
 * at `at`.
 *
 * Identity when `hold` is 0 — bit for bit, not nearly, because most trips don't
 * need one and must not pay a rounding for the ones that do.
 *
 * What it is for: a gear crossing between two racks that want opposite senses
 * has to turn around, and the corner is the only place it may (nothing is
 * meshed there). A turnaround at speed is a skid; a turnaround from a standstill
 * is a handover. So both halves ease *into* the stall and out of it — zero
 * velocity at both edges of the plateau — and the gear arrives at rest rather
 * than stopping dead, which would read as hitting something.
 *
 * Feed the result to `ease_out`, not the other way round: a plateau in *time*
 * stays a plateau after any monotone map, so the gear genuinely stands still,
 * and `ease_out_inv` puts it at the place on the path you asked for.
 */
export function stall(u, at, hold) {
	if (!(hold > 0)) return u;
	const h = Math.min(hold, 0.9);
	const a = Math.max(0, Math.min(at * (1 - h), 1 - h));
	const b = a + h;
	if (u <= a) return a > 0 ? at * (1 - (1 - u / a) ** 2) : at;
	if (u < b) return at;
	return b < 1 ? at + (1 - at) * ((u - b) / (1 - b)) ** 2 : at;
}

/**
 * The path, by arc length: leg A along the serration (y easing from wherever
 * the parked pose left the gear onto the top-roll line), a quarter arc round
 * the inside of the corner, and leg C straight down the rack's face to the
 * seat. `at(d)` is the centre; the legs' lengths are exposed because the
 * rotation regimes, the scale and the fades all key off them.
 *
 * **`sx` is not an option.** The trip runs from the parked gear towards the
 * seat, so which way it goes along the serration is `sign(x_desc - from.x)` and
 * nothing else. It is also leg A's roll sense, which the caller needs: the two
 * ends of the trip are free to *disagree* about which way the gear should be
 * turning (a right-edge rack is descended clockwise, a left-edge one
 * counter-clockwise, and the serration only rolls one way for a given `sx`), and
 * the corner is where that is settled — see `march`'s sense blend and `stall`.
 *
 *   from    the gear's centre now, px
 *   x_desc  the descent line — the head seat's x, px
 *   y_seat  …and its y, px
 *   y_serr  the serration's pitch line, px
 *   r_top   the gear's pitch radius at *chrome* scale, px — the top-roll
 *           line sits this far under the serration, because that is the
 *           size the gear actually is while it rides it
 *   r_px    …and at overlay scale (also the corner's radius: a quarter turn
 *           of the centre about the corner point, taken at the size it is
 *           growing into)
 */
export function flight_path({ from, x_desc, y_seat, y_serr, r_top, r_px }) {
	/** which way along the serration the seat is — the whole of the mirror */
	const sx = Math.sign(x_desc - from[0]) || 1;
	const room = Math.abs(x_desc - from[0]);
	// The corner is a quarter turn of the *centre* about the corner point, so it
	// eats `rho` of the run-up. A box too small to hold it **tightens the turn**
	// rather than clamping the corner's position: the arc has to end exactly on
	// the descent line, and a clamp that moved it left the gear to cross the
	// leftover in one frame — a sideways jump onto the rack, at the one boundary
	// where a jump is a lie about mesh.
	const rho = Math.max(Math.min(r_px, room - 1), 1);
	const yA = y_serr + r_top;
	const xc = x_desc - sx * rho;
	const LA = Math.max(room - rho, 1e-6);
	const LARC = (rho * Math.PI) / 2;
	const LC = Math.max(y_seat - (yA + rho), 1);
	const L = LA + LARC + LC;
	const at = (d) => {
		if (d <= LA)
			return { x: from[0] + sx * d, y: lerp(from[1], yA, smooth(clamp01(d / LA))) };
		if (d <= LA + LARC) {
			const th = -Math.PI / 2 + (d - LA) / rho;
			return { x: xc + sx * rho * Math.cos(th), y: yA + rho + rho * Math.sin(th) };
		}
		return { x: x_desc, y: yA + rho + Math.min(d - LA - LARC, LC) };
	};
	return { L, LA, LARC, LC, rho, sx, at };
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
