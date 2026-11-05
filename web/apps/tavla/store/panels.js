/**
 * **The chat's own panel** — a picker standing over the conversation, and the
 * one history entry the phone's back closes it by (`lib/screens.js::PANEL`).
 *
 * The state lives here rather than in the two components that draw it
 * (`Composer.svelte`'s attach surface, `Attach.svelte`'s emoji door) because
 * the browser's back is a **window's** event and a component cannot hear it
 * from inside itself. `App.svelte` has the one `popstate` reader, and it reads
 * the panel off the entry it landed on (`pop_panel`): one store, so what is
 * drawn and what the back closes are the same fact. A local `picker_open` was
 * exactly the bug — the back gesture popped the chat's entry instead, the list
 * took the screen, and the picker stayed up over it with every touch dead
 * (the owner's report, 2026-11-10).
 *
 * A **desk** is not the history at all (`lib/screens.js`: `keep_room` replaces,
 * never pushes), so no entry is written there; a pop closes the panel where it
 * stands, which is what a browser's back over a plate means anyway.
 *
 * The entry is **pushed** and **popped**, never marked in place, the way the
 * chat's own entry and its settings screen are (`store/room.js`): a panel that
 * closed by `replaceState` would leave its entry on the stack for a later Back
 * to close something already closed.
 */
import { get, writable } from "svelte/store"

import { phone } from "../lib/env.js"
import { panel_entry, panel_in } from "../lib/screens.js"

/** Which panel is up — `"media"`, `"emoji"`, or `null` for none. One at a
 *  time and never two: the modal dialog either one opens makes the other door
 *  unreachable while it stands. */
export const panel$ = writable(null)

/** Open one. A phone gets one history entry under it, so the back gesture
 *  closes the picker rather than carrying the chat away under it — and **one
 *  entry, never a stack of them**: an entry that already carries a panel (a
 *  reload landed on one, and the store is empty again) is reused, so the door
 *  that opens next is closed by the same single back. */
export function open_panel(name) {
	if (get(panel$) === name) return
	panel$.set(name)
	if (get(phone) && !panel_in(history.state)) {
		try {
			history.pushState(panel_entry(history.state, name), "", location.href)
		} catch (err) {
			console.error("tavla: history.pushState was refused — no entry under the panel:", err)
		}
	}
}

/** The picker's own way out — its ×, a chosen record, a picked emoji: the
 *  state goes and the entry we pushed is popped, so the two agree by
 *  construction. Idempotent — a second call in the same navigation pops
 *  nothing. */
export function close_panel() {
	if (!get(panel$)) return
	panel$.set(null)
	if (get(phone) && panel_in(history.state)) {
		try {
			history.back()
		} catch (err) {
			console.error("tavla: history.back was refused — the panel's entry was not popped:", err)
		}
	}
}

/** **The browser's own back**, and the whole of a pop's effect on a panel: the
 *  entry it landed on says whether one is up, so no pop can leave a picker
 *  standing over a screen that moved out from under it. */
export function pop_panel(state) {
	panel$.set(panel_in(state))
}
