/**
 * **The picker's own rules** — what opening the panel takes from the drawer,
 * and what closing gives back.
 *
 * The panel lives *in* the drawer (`Sidebar.svelte`): opening it from the
 * header's `+` therefore opens the drawer too — on a phone the chat is the
 * other screen, so it must — and when the panel is done, the drawer it had to
 * open for itself goes back with it.
 *
 * The state itself is the sidebar's; these two are the judgements, pure, so
 * `picker.test.js` holds them without a browser. **`phone` is the drawer's own
 * predicate** (`lib/env.js`): a fine pointer's drawer is a column beside the
 * chat and never goes anywhere it was not asked to.
 */

/** Opening the panel from the header: did *we* open the drawer for it? */
export const took_drawer = (open) => !open

/** A panel done: the drawer we opened for it goes back — on a phone only. A
 *  desk's drawer is a column beside the chat, and dropping it would move the
 *  chat for no reason. */
export const gives_drawer = (phone, took) => !!phone && !!took
