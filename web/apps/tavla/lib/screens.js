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
 *
 * **And which screen a link lands on, and which room is on it** — the two
 * halves of the ruling behind the phone's own back (*touch goes to chat, back
 * goes to list*): a link that names a room **enters** it, and a room this
 * device merely holds stops being an open one the moment the list takes the
 * screen. Both are pure and hold no component's shape: the cells are
 * `screens.test.js`, and the stores that call them are `store/room.js`.
 */
import { room_in } from "./link.js"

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

/** **A panel's own entry** — the key, and what a pop reads off it.
 *
 * A panel is a *picker over the chat*: the media picker and the emoji picker
 * (`MediaPicker.svelte`, `Attach.svelte`), both of them a full-screen modal
 * `dialog` on a phone. It is one history entry deep like a screen, because on
 * a phone the system back gesture *is* the browser's back (`app`'s
 * `MainActivity.kt` walks the webview's list), and a picker that swallows it
 * takes the chat's entry with it: the list came up, the chat stood down under
 * it, and the picker stayed up in the browser's top layer — painting, with
 * `pointer-events: none` inherited from the stood-down chat, over a document
 * `:modal` had already made inert. Nothing on the screen answered a touch
 * (the owner's report, 2026-11-10).
 *
 * The value is **which** panel, because the surface is drawn from the entry
 * (`store/panels.js`: `panel$` is the one store the App's `popstate` and the
 * two doors agree on): what is on screen and what stands over it are then one
 * fact, and cannot disagree. */
export const PANEL = "tavla_panel"

/** The entry a phone stands on while a panel is up — the chat's own, with the
 *  panel's name beside its screen, so the pop that closes the picker leaves
 *  the chat exactly where it was. */
export const panel_entry = (state, name) => ({ ...state, [PANEL]: name })

/** Which panel a popped entry says is up; `null` for every entry that is not
 *  a panel's — the list's, the chat's, the shell's own. */
export const panel_in = (state) => {
	const name = state?.[PANEL]
	return typeof name === "string" && name ? name : null
}

/**
 * **Which screen a room's link lands on.** A link into tavla names a room in
 * its query (`lib/link.js::room_in`) or names nothing, and a phone's list is
 * home — so a named room is that room **entered**, the same move a row's tap
 * makes (`store/room.js::enter_chat`), read at a boot and on every link that
 * lands while the island already stands. A link that names nothing leaves the
 * list where it is, which is where a phone already is; a **desk** draws the
 * room beside the drawer either way, so its landing owes the screen nothing.
 * Never a width: the shape is `lib/env.js`'s `phone`.
 */
export function landing_screen(search = "", is_phone = false) {
	return is_phone && room_in(search) ? "chat" : "list"
}

/**
 * **The room on screen**, or `null` when none is. `id` is the room this device
 * *holds* (`store/views.js::current_id` — the address bar's, the blob's, a
 * row's tap); what is *drawn* is the second fact, and on a phone the list is
 * the screen — a chat is entered and its back returns — so while the list
 * stands no room is being looked at. A **desk** draws the drawer as a column
 * *beside* the chat, so its chat is on screen at every width.
 *
 * Everyone who treats a room as **looked at** — the read mark (`App.svelte`),
 * the drawer's dot and its lit row (`Sidebar.svelte`), the tab's count
 * (`store/views.js::notices`) — asks this and never the held id: **a held room
 * is not an open one.**
 */
export function room_on_screen(id, is_phone = false, list_open = false) {
	return is_phone && list_open ? null : id ?? null
}
