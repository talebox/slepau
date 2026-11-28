/**
 * **The room, in two halves and one door** (`docs/vidni.md` §7.1–§7.14) — the
 * façade every surface already imports. It keeps every name it ever had, so
 * `Shell.svelte`, `Vidni.svelte`, `Screens.svelte`, `ScreensPanel.svelte`, rilti's bar,
 * the picker's rows and the pixel walk are unchanged; behind it the store is
 * three modules with one owner each.
 *
 *   `./hand.js`    **the hand's hold on the room** — the roster, the
 *                  attachment, the claim's reading, the acts a hand writes.
 *   `./screen.js`  **the room's row, performed** — the device's own row, its
 *                  element, and the drawings a row asks for.
 *   `./lists.js`   **the list behind a bed** — an index resolved by the service
 *                  that owns it, read by both halves and owned by neither.
 *   `./wire.js`    **one door to the box** — read, write, ask again; the app
 *                  backs it with chunk's `db`, a test with a fake.
 *
 * **Nothing is shared through a module global.** Each half keeps its own cells
 * (`hand.js`'s claims and acts, `screen.js`'s row and element); what both need
 * is a function (`./lists.js::items_of`, `./screen.js::me`) or a store with one
 * writer (`@stores/queue::attached$`, `@stores/pose::device$`). So a device's
 * clock can never be read from a hand's cell, and a hand's press can never draw
 * the device's element — the two machines are only ever introduced.
 *
 * **This file is the seam the app has to tie**, and it ties exactly three
 * knots: it pulls the app's socket in (`apps/chunk/store.js` — which is what
 * backs `./wire.js`, so importing the room still dials the box the room speaks
 * to), it backs the shelf reader (`rilti`'s `load_shelf`), and it opens the hand
 * (`hand.js::boot`) so the cast door is live on every page that draws a bar.
 */
import "../../apps/chunk/store.js"
import { load_shelf } from "../../apps/rilti/shelf.js"
import { back_shelf } from "./lists.js"
import { boot } from "./hand.js"
// **The bar's presses are published where a common surface can reach them**
// (`@stores/bar::bar_acts`): the four acts stay this store's (`hand.js`), and a
// viewer's player hands its transport here instead of spelling a fourth road to
// the room (§7.2: attached, a press is an act at the screen). They are one fold
// (`./press.js`) shared with the screen's own page (`screen.js::screen_press`),
// so a hand's bar and the room's arrows cannot answer one state two ways.
import { bar_prev, bar_seek, bar_skip, bar_toggle } from "./hand.js"
import { route_bar } from "./bar.js"

back_shelf(load_shelf)
boot()
route_bar({ toggle: bar_toggle, seek: bar_seek, prev: bar_prev, skip: bar_skip })

export { items_of } from "./lists.js"
export {
	attach,
	bar_prev,
	bar_seek,
	bar_skip,
	bar_toggle,
	cast,
	claim,
	claimed$,
	detach,
	drop_nomination,
	flight_of,
	holders$,
	let_go_here,
	nominate,
	nomination$,
	present_step,
	present_toggle,
	refresh_screens,
	remote$,
	screens$,
	take_with_me,
	watch_holders,
} from "./hand.js"
export {
	adopt_picture,
	bed_toggle,
	me,
	present$,
	release_picture,
	rewind,
	screen_press,
	showing$,
	skip,
	watch,
} from "./screen.js"
