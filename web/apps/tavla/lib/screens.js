/**
 * **The phone's two screens, and the browser's own back** (`lib/env.js`'s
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
 */

/** The key our entries are marked with; its one value says the chat. */
export const SCREEN = "tavla_screen"

/** The entry a phone stands on once the chat has taken the screen. */
export const chat_entry = (state) => ({ ...state, [SCREEN]: "chat" })

/** Which screen a popped entry lands on: the list unless it says chat. */
export const screen_in = (state) => (state?.[SCREEN] === "chat" ? "chat" : "list")
