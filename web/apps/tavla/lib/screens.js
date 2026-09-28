/**
 * **The phone's screens, and the browser's own back** (`lib/env.js`'s
 * `phone`).
 *
 * The owner's ruling (2026-09-27): on a phone *touch goes to chat, back goes
 * to list* — so entering a chat is a move, and the browser's own back has to
 * undo exactly that move. One entry per chat, marked with the screen it stands
 * on: `store/room.js::enter_chat` pushes it, `App.svelte`'s `popstate` reads
 * it back, and the chat header's back mark takes the same road
 * (`store/room.js::show_list`), so the mark and the browser land the same way.
 *
 * On a **desk** none of this happens: the drawer is not the history
 * (`store/views.js::keep_room` — the bar names the room, `replaceState`, never
 * `push`), and the ☰ is a toggle, not a move.
 *
 * The mark rides *inside* whatever `history.state` already holds — the shell
 * puts `overlay` there for a lightbox over a chat, and a dive must not lose it
 * — and an entry that is not ours (the one the app booted on, the shell's own)
 * stands on the **list**: home is where a back that says nothing lands.
 *
 * **The chat's settings screen is a third screen** (`SETTINGS`): it sits on
 * the chat's entry — opening it pushes one, leaving it pops back onto the
 * chat — so the browser's back and its own mark land the same way there too.
 */

/** The key our entries are marked with; its value says the screen. */
export const SCREEN = "tavla_screen"

/** The key's third value: **the chat's own settings screen** — a screen like
 *  the other two (it takes the pane whole; on a phone the chat stands under
 *  it), reached from the chat's header and left by its own back mark or the
 *  browser's back. One entry per open, popped by `store/room.js`'s
 *  `close_settings` — never a panel that slides over a chat. */
export const SETTINGS = "settings"

/** The entry a phone stands on once the chat has taken the screen. */
export const chat_entry = (state) => ({ ...state, [SCREEN]: "chat" })

/** The entry a phone stands on once the settings screen has taken the pane. */
export const settings_entry = (state) => ({ ...state, [SCREEN]: SETTINGS })

/** Which screen a popped entry lands on: the list unless it says chat — or
 *  settings, which sits *on* the chat's entry and pops back onto it. */
export const screen_in = (state) => {
	const at = state?.[SCREEN]
	return at === "chat" || at === SETTINGS ? at : "list"
}
