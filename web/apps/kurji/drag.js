/**
 * **Whose hand is on the strip** (`Scrub.svelte`) — one pointer's, never a
 * flag's.
 *
 * A drag is not a boolean. It is *this* pointer's: opened by a press that
 * means a seek (the left hand, and only it) and closed by that same pointer's
 * own lift. Keyed to the id, the three things a flag gets wrong stop being
 * possible — a second finger's lift ends the drag, a lift the strip never
 * hears leaves a drag standing at all, and the difference between "the hand
 * let go" and "the capture was taken away" is the event's own name.
 *
 * That last one is not hypothetical (the owner's report, 2026-10-26): the
 * lightbox's zoom surface takes the pointer capture in the *same* dispatch as
 * the strip's own `setPointerCapture`, so the strip is never told it lost it
 * and a `pointerup` retargeted there never reaches its handlers. The lift is
 * therefore watched on the window, and this is the rule that says whether an
 * event is the drag's at all.
 *
 * Pure on purpose: an event goes in as the three things it carries
 * (`pointerId`, `button`, `isPrimary`) and the answer is the state plus
 * whether the lift is a seek. `drag.test.js` holds the cells.
 */

/**
 * A press becomes the drag: returns the state, unchanged when this press is
 * not a seek's beginning (no length to seek along, a menu's hand, a pinch's
 * second finger) or when a hand already holds the strip.
 */
export function begin(held, e, seekable) {
	if (held !== null || !seekable || !e) return held
	if (e.button !== 0 || e.isPrimary === false) return held
	return e.pointerId
}

/**
 * How a gesture ends: `{ held, seek }`. `seek` is `true` only for this
 * pointer's own lift; `false` for a cancel or a capture lost, which end the
 * drag where the video really stands; `null` when the event is not this
 * drag's — and then nothing changes.
 */
export function end(held, e, how) {
	if (held === null || !e || e.pointerId !== held) return { held, seek: null }
	return { held: null, seek: how === "pointerup" }
}
