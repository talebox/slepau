/**
 * **The stage's way out, as a gesture** (`docs/vidni.md` §7.10): a screen has
 * almost no input, so the one road back to being a hand is a **press-and-hold**
 * on the *ground* — the idle gear, the cover while something plays, the black —
 * and never a tap. A tap is what a sleeve, a child or a dropped remote does; a
 * hold of two seconds is deliberate, and the sheet it opens is the second
 * deliberate press.
 *
 * Three rules, and no fourth:
 *
 * - **The ground is not a control.** A press that starts on a button — the
 *   transport, the sheet's own actions — is that control's press and never a
 *   hold (`on_ground`). The stage's transport is *inside* the stage, so this is
 *   the difference between "pause" and "change the device's pose".
 * - **A hold is still.** A finger that wanders past `DRIFT_PX` is scrubbing or
 *   scrolling, not holding; the press is spent and the timer is put down.
 * - **One press, one sheet.** `tick` spends the press it fires, and `down`
 *   refuses while the sheet is open, so a second hold cannot stack a second
 *   sheet (a screen must not be able to hide one behind another).
 *
 * The controller is pure and takes its clock from the caller (`at`/`now`), so
 * the gesture's four cells — a hold fires, a tap does not, a control is not
 * ground, a second hold while the sheet is up does nothing — are `hold.test.js`
 * with no browser in the room. `Vidni.svelte` owns the listeners and the timer.
 */

/** How long the ground must be held, ms — §7.10's "~2 s". */
export const HOLD_MS = 2000

/** How far a press may wander and still become a hold, CSS px. */
export const DRIFT_PX = 12

/**
 * **A control's press is not the stage's.** The selector is every tappable
 * thing the shell already draws — the room's transport, the sheet's actions —
 * and `contenteditable` for the day a screen shows something editable. A
 * `target` with no `closest` (a keyboard event whose target is `document`) is
 * ground: there is no control under it.
 */
const CONTROL =
	"button, a[href], input, select, textarea, [role=button], [role=link], [contenteditable]"

/** Is this press on the stage's ground, not on a control? */
export function on_ground(target) {
	if (!target || typeof target.closest !== "function") return true
	return !target.closest(CONTROL)
}

/**
 * **One press's chance to become a hold.** `down` answers the press it took (or
 * `null`), `move`/`up` end it, and `tick` — the caller's timer — answers
 * `true` exactly once for a press held to `hold_ms`.
 *
 * `open` is the sheet's state, passed in rather than known here: the gesture
 * module has no opinion about what a hold opens, only that a second one while
 * it is open is not a second hold.
 */
export function press_hold({ hold_ms = HOLD_MS, drift = DRIFT_PX } = {}) {
	let press = null
	return {
		/** Start a press on `target`; `null` where it is a control, or the sheet
		 *  is already up. */
		down(target, { x = 0, y = 0, at = 0, open = false } = {}) {
			if (open || !on_ground(target)) {
				press = null
				return null
			}
			press = { x, y, at }
			return press
		},
		/** The pointer wandered: past `drift` this is a scrub, not a hold. */
		move(x, y) {
			if (press && Math.hypot(x - press.x, y - press.y) > drift) press = null
			return press
		},
		/** The press was let go before the threshold (or cancelled). */
		up() {
			press = null
		},
		/** The clock reached the threshold: fire this press once, and spend it. */
		tick(now) {
			if (!press || now - press.at < hold_ms) return false
			press = null
			return true
		},
		/** How long this press still has to wait, ms — `null` with no press. */
		wait(now) {
			return press ? Math.max(0, hold_ms - (now - press.at)) : null
		},
		/** The press in flight, or `null` — what a caller's own move reads. */
		get press() {
			return press
		},
	}
}
