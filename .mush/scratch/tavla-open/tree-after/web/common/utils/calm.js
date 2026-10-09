/**
 * Waiting for the browser to stop struggling.
 *
 * Swapping an island is the most expensive thing this shell ever does in one
 * frame: a component tree is destroyed, a lazy module is evaluated, a new tree
 * is built, and then the browser pays for all of it at once — layout, first
 * paint, the first images, and whatever the engine had been putting off. The
 * old island's whole DOM becoming garbage in one go is also the likeliest
 * moment for a collection, and in WebKit that lands on the main thread.
 *
 * Measured on the same machine, attaching a 2000-node subtree costs ~103ms in
 * WebKitGTK against ~49ms in Firefox — and only ~17ms of it is the insertion;
 * the rest is laying out and painting what just became visible. So it is not a
 * cost that can be written around. It can only be *spent somewhere nobody is
 * looking*.
 *
 * Which is what this is for. Both of the shell's swap animations have a moment
 * that is safe to sit in — the dive's cover is a solid disc past the screen's
 * corners, the handoff's first frame is the picture you just tapped — and the
 * mistake in both was leaving that moment immediately, so the next animation
 * started underneath a browser that hadn't finished. Holding there until the
 * frames come back turns a stutter into a pause you cannot see.
 *
 * "Come back" is measured, not timed, because the cost varies with the island:
 * `n` consecutive frames no longer than `dt`, or `max` seconds, whichever
 * lands first. The cap is what stops an island that never goes quiet — a slow
 * socket answer, a big image decoding — from stranding a cover on the screen.
 */
export const CALM = {
	/** consecutive good frames that end the wait. Enough to see past the mount's
	 *  own frame and the paint that follows it, few enough to stay a pause. */
	n: 36,
	/**
	 * s — the longest frame that still counts as the browser coping.
	 *
	 * Loose on purpose. It has to read as calm on a 30Hz screen (33ms) as well
	 * as a 60Hz one, and the frames this exists to wait out are the 50–150ms
	 * kind, not a dropped one. Tightening it doesn't find more stutter, it just
	 * makes every swap take `max`.
	 */
	dt: 0.035,
	/** s — the longest the wait may last when the frames never do settle */
	max: 5.0,
};

/** a fresh wait */
export const calm_start = () => ({ n: 0, t: 0 });

/**
 * Advance a wait by one frame, and say whether it is over.
 *
 * `dt` is wall seconds, and it has to be the **unclamped** ones. Not the
 * machine's clock, which stops under reduced motion and coasts with the gears'
 * spin-down — a wait measured on that either never ends or ends early. And not
 * the clamped delta the rAF loops feed their physics either: they cap it at
 * 0.1s so one stalled frame can't teleport a gear, and a cap that hides how bad
 * a frame was is the one thing this must not have. Long frames are the entire
 * signal, and `max` is a deadline in seconds, not in frames.
 *
 * Mutates, because a caller holding this in reactive state wants a frame that
 * changed nothing to cost nothing.
 */
export function calm_step(c, dt) {
	c.n = dt <= CALM.dt ? c.n + 1 : 0;
	c.t += dt;
	return c.n >= CALM.n || c.t > CALM.max;
}
