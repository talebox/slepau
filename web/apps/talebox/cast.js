/**
 * **The hand's cast door** (`docs/vidni.md` §7.12, §7.13) — the two facts a
 * page's own press and the shell's card must agree on, and neither of them is a
 * wire field:
 *
 * - **the ask** — `{record, kind, title, session, at}`, the one record a page's
 *   own button binds and hands to the shell. The page knows *what* it is; the
 *   shell knows *where* it goes (the screen this hand used last, or the picker
 *   when there is none), so the press publishes and the screens panel decides. The
 *   body is `ask_of`'s below — the nomination a picker was opened for
 *   (`@stores/hand.js::nominate`) reads the same one, so the card and the picker
 *   cannot speak two asks. This is
 *   why the ask is a store of its own: `ask_cast` has exactly two callers —
 *   kurji's `Inspector.svelte:622` and chunk's `pages/Edit.svelte:1109` — and
 *   `@stores/screens` would drag chunk's socket into every island that names it.
 *   **The shell never calls it**: `ScreensPanel.svelte:267` subscribes to `ask$`
 *   and answers, which is the whole of the shell's part.
 * - **the card** — `true` while the screens panel's popup is up
 *   (`ScreensPanel.svelte`'s `mode="popup"` density). The sound slot
 *   (`@comps/SoundPill`'s `open`) and a page press with no screen both open it;
 *   the panel's own ✕, Escape and a pick put it away.
 *
 * Page-session, like the nomination and the queue (§7.2): nothing here
 * replicates, a reload loses it, and a reloaded hand presses again. The verb a
 * press becomes is never decided here — it is `stage.js::cast_of`'s, read by
 * the page for its sentence and by the panel for its cue.
 */
import { writable } from "svelte/store"

/** **What a page's own press bound**, waiting for the shell to send it —
 *  `{record, kind, title, session, at}` or `null`. */
export const ask$ = writable(null)

/** **Is the screens panel's popup up?** — the machine's corner, under the
 *  identity card. */
export const card$ = writable(false)

/**
 * **The screen this page last sent a cast to** (§7.12, and the owner: *"next cast
 * asks again … ≥2 available screens remember"*) — page-session, like the ask
 * beside it: no `localStorage`, nothing on the wire, and a reload asks again.
 *
 * It is a **memory, never a vote**: `@stores/queue::attached$` is the answer to
 * *which screen a hand is on* (§7.2), and this one is only the destination a
 * cast with nobody attached picks among several. The panel clears it when that
 * device stops being fresh (`ScreensPanel::forget_sent`) — a screen that went
 * away is not a place to send the next thing to.
 */
export const last_screen$ = writable("")

/**
 * **Is there a door a cast could go to?** — the words a cast press wears, or
 * `""` when the press would have nowhere to land (`cue.js::cast_door_of`).
 *
 * A page's own record button (`kurji`'s inspector, chunk's note) and the room's
 * own-sound row all read this one word, so a press that cannot act does not
 * exist anywhere — the owner: *"why is the cast button still showing for media
 * playing on this hand when there's no screens available"*. **Attached is not
 * "cannot act"**: a hand already on a screen presses another record to put
 * *that* there instead, so the attachment closes nothing — the same owner,
 * having cast a picture from a record's own page: *"the cast button of the
 * inspector grays out forever afterwards making me unable to cast anything
 * else"*. It lives here
 * rather than in `@stores/screens` for the reason `ask$` does: a record page
 * must not drag chunk's socket in to ask whether a door exists. `@stores/
 * screens` (which does own the screens) keeps it written.
 */
export const door$ = writable("")

/** **The ask a press speaks** — `{record, kind, title, session, at}`, built in
 * one place because **the card and the picker must speak the same body**:
 * `ask_cast` (a page's own press) writes it to `ask$` here, and `nominate`
 * (`@stores/hand.js:413`, beside `nomination$`, the record a picker was opened
 * for) writes it there. A field added on one side alone would make the two asks
 * different bodies, and the box matches a body. `at` is this page's clock: the
 * stamp the shell shows the wait against, never a wire field (§7.2).
 *
 * A record with no id and no session asks for nothing: a page that *is* a
 * record always has one, and an empty ask would open the card on a question
 * nobody asked.
 */
export function ask_of({ record = "", kind = "", title = "", session = null } = {}) {
	if (!record && !session) return null
	return {
		record: String(record),
		kind: String(kind ?? ""),
		title: String(title ?? ""),
		session: session ?? null,
		at: Date.now(),
	}
}

/** **A page's own press.** The ask is `ask_of`'s one body, written to `ask$` for
 * the shell; the verdict is `null` when there is nothing to ask (see `ask_of`).
 */
export function ask_cast({ record = "", kind = "", title = "", session = null } = {}) {
	const ask = ask_of({ record, kind, title, session })
	if (ask) ask$.set(ask)
	return ask
}

/** Put the card up — the sound slot's press, and the answer to an ask with no
 *  screen to send it to. */
export const open_card = () => card$.set(true)

/** Put it away, and spend a nomination the person did not use (§7.12). */
export const close_card = () => card$.set(false)

/** The sound slot's one press: the card it opened is the card it puts away —
 *  one door, not a door and a second control doing the same thing. */
export const toggle_card = () => card$.update((up) => !up)
