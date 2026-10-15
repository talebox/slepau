/**
 * **The emoji door's two rules** — pure, so `emoji.test.js` holds them
 * without a browser: which door the composer row offers, and where a picked
 * emoji lands.
 *
 * **The door is a *space* question, so it reads width** (owner, 2026-10-09).
 * The composer row is four boxes and the words need what is left; on a narrow
 * row a fifth box crowds them, so the emoji door is a **long-press on the
 * attach clip** — the same slot, a second verb — and on a wide row there is
 * room for a mark of its own beside it. The width is the row's own
 * (`bind:clientWidth`), not the viewport's.
 *
 * This is deliberately **not** the history panel's rule: that one poses by
 * *pointer* (`apps/chunk/store.js`'s `is_touch$`, the owner's 2026-10-06
 * ruling) because it asks *how a hand lands*, where a row of buttons asks
 * *how much room the words have*. The two axes are different questions and
 * must not be confused — a wide phone landscape gets the button, a narrow
 * desk window gets the long-press.
 */

/** The row's own line, in px: 40rem, the width tavla's own styles already
 *  call a pane narrow (`apps/tavla/index.scss`). Below it the words keep the
 *  row to themselves; at it a mark beside the clip costs nothing. */
export const EMOJI_BUTTON_AT = 640

/** Which door the row shows: `"press"` when there is no room (the clip's own
 *  long-press), `"button"` when there is (a mark of its own). A width this
 *  build cannot read is the narrow one — never refuse a door for a `NaN`. */
export const emoji_door = (width) =>
	Number(width) >= EMOJI_BUTTON_AT ? "button" : "press"

/**
 * **A pick lands where the caret is.** The emoji goes in at the selection,
 * replacing it the way typing would, and the caret follows it — so a person
 * tapping through the surface types left-to-right instead of finding every
 * emoji at the end. The box with no live selection (an unfocused field, a
 * test) appends, which is exactly what a caret at the end means. `start` and
 * `end` are the textarea's own `selectionStart`/`selectionEnd`.
 */
export function insert_at(text, start, end, snippet) {
	const body = String(text ?? "")
	const at = clamp(start ?? body.length, 0, body.length)
	const to = clamp(end ?? at, at, body.length)
	return { text: body.slice(0, at) + snippet + body.slice(to), caret: at + snippet.length }
}

const clamp = (n, lo, hi) => Math.min(Math.max(n, lo), hi)
