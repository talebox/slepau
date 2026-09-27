/**
 * **The picker's own rules** — what opening the panel takes from the drawer,
 * and what closing gives back.
 *
 * The panel lives *in* the drawer (`Sidebar.svelte`): opening it from the
 * header's `+` therefore opens the drawer too — a phone keeps the chat behind
 * a takeover, so it must — and when the panel is done, the drawer it had to
 * open for itself goes back with it. Opened from the drawer's own list
 * (`+ New group`) the drawer was already standing, and stays.
 *
 * The state itself is the sidebar's; these three are the judgements, pure, so
 * `picker.test.js` holds them without a browser.
 */

/** Opening the panel from the header: did *we* open the drawer for it? */
export const took_drawer = (open) => !open

/** A panel done: the drawer we opened for it goes back — on a phone only. A
 *  wide drawer is a column beside the chat, and dropping it would move the
 *  chat for no reason. */
export const gives_drawer = (narrow, took) => !!narrow && !!took

/** The ✕ stands you back in the chat the panel was started from — not the
 *  empty room a fresh group made. A panel started from the drawer's own list
 *  stands you nowhere: the chat under it never left. */
export const stands_back = (from) => from !== null && from !== undefined
