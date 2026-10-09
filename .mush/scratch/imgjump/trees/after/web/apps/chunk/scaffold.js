/**
 * **The two card zones retire themselves** (owner's ask, 2026-10-06). Every
 * chunk card used to wear two invisible halves washed with material colour —
 * a red on the left, a blue on the right, for ever. They are dimmed icons
 * now (`pages/Well.svelte`): a pencil on the left (open the note in the
 * editor) and a dash with three dots on the right (walk into its children).
 * Each *use* of a half dims its icon a little further, on this device alone,
 * until it is gone.
 *
 * The curve is the whole rule, and it is pure: `SCAFFOLD_INK` at the first
 * look, most of the way down an **ease-in** so the icon stays legible for
 * most of its ten uses, and exactly `0` at `SCAFFOLD_USES`. The counting is
 * the component's — it keeps the tallies in the device settings
 * (`store.js::local_settings$`) and hands this module a number; nothing here
 * reads a store or knows what a note is.
 */

/** The ink a zone draws its first icon with: dim enough to read as
 *  furniture, present enough to be found. */
export const SCAFFOLD_INK = 0.45

/** How many times a zone survives. The tenth use is the last: at this count
 *  the ink is `0` and the icon is gone. */
export const SCAFFOLD_USES = 10

/**
 * The ink a zone's icon draws with after `uses` uses of it: ease-in, squared,
 * so the first few uses move it little (`0.41` at three, `0.34` at five) and
 * the last ones take it away. A count at or past `SCAFFOLD_USES` is `0`,
 * never negative, and an unreadable count (a device that never used the zone,
 * a hand-edited setting) is the fresh ink.
 */
export function scaffold_ink(uses) {
	const n = Math.floor(Number(uses))
	if (!Number.isFinite(n) || n <= 0) return SCAFFOLD_INK
	if (n >= SCAFFOLD_USES) return 0
	return SCAFFOLD_INK * (1 - (n / SCAFFOLD_USES) ** 2)
}
