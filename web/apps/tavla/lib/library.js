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
 */
import { derived } from "svelte/store"

import { in_app, make_socket, on_resume } from "@stores/bridge"
import { SocketDB } from "@stores/socket"

import { home_of } from "../../kurji/views.js"

class ListingDB extends SocketDB {
	/** A bare ping is the box saying a view or a listing moved — ask the read
	 *  that names it again (`SocketDB::maybe_request_update`), exactly as
	 *  tavla's own store does for its conversations. */
	on_message(text) {
		const m = super.on_message(text)
		if (m.resource && !m.id && !m.type && typeof m.value === "undefined") {
			this.maybe_request_update(m.resource)
		}
		return m
	}
}

/** The picker's own socket: kurji's stream, the bridge's wire inside the
 *  shell (`carried` — the core never closes one it carries, so a resume has
 *  no `on_open` to re-ask the open reads; `on_resume` below does). */
export const db = new ListingDB("/kurji/stream", make_socket, { carried: in_app })

on_resume(() => db.wake())

/** The person's views, kurji's own list door — what `home_id$` reads, and
 *  what the picker's view chips show. */
export const views$ = db.subscribeTo("views", { request_on: "subscription" })

/** The home view's id — the listing with no view of its own asks this one
 *  (`@comps/picker.js`'s head says the rest). */
export const home_id$ = derived(views$, (list) => home_of(list)?.id)
