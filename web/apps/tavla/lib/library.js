/**
 * **Tavla's own read of kurji's listing door** — the media picker's socket,
 * and nothing else of kurji's.
 *
 * The picker browses a view (`views/{id}/paged`, kurji's one listing door,
 * `slepau/kurji/src/socket.rs`) and needs the person's views only to know
 * which one is home (`kurji/views.js::home_of`, pure). It is the **same
 * door** chunk's picker asks, and the owner's ruling (2026-10-09) is that
 * tavla does not drag kurji's store into its island for it: that module
 * carries a snapshot, a pull, the runs and the naming legs, none of which a
 * chat composer wants. So this is the smallest client that opens the one
 * door — a socket of tavla's own against the same stream, one subscription to
 * `views`, one derivation of the home id. The listing's *rules* are
 * `@comps/picker.js`, shared and pure; this file opens the wire.
 *
 * **The client is `@stores/one_read`'s** (`one_read.js`): the same machine
 * kurji's `chats.js` uses against tavla's stream, the other way round. This
 * file names tavla's resources (`/kurji/stream`, `views`), and keeps the
 * picker's own exports.
 */
import { derived } from "svelte/store"

import { one_read } from "@stores/one_read"

import { home_of } from "../../kurji/views.js"

/** The picker's own socket: kurji's stream, the one read `views` (`db` is the
 *  socket the picker's paging door sends on; `views$` is the person's views —
 *  what `home_id$` reads, and what the picker's view chips show). */
export const { db, rows$: views$ } = one_read({ stream: "/kurji/stream", resource: "views" })

/** The home view's id — the listing with no view of its own asks this one
 *  (`@comps/picker.js`'s head says the rest). */
export const home_id$ = derived(views$, (list) => home_of(list)?.id)
