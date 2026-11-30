/**
 * **Kurji's own read of tavla's conversation list** — the lightbox's one
 * question for another app: what a chat is called.
 *
 * A tavla claim's id is a conversation id (`slepau/tavla/src/claims.rs` — the
 * sets are per conversation), and the name a chat goes by is the row tavla's
 * drawer draws: `Summary.title`, the viewer-aware one
 * (`conversation::view::list_conversations`). That list rides **tavla's own
 * socket** — `GET /tavla/conversations/{id}` is a 307 to the shell, not a
 * name — so this is the smallest client that opens the one read: a socket of
 * kurji's own against tavla's stream, one subscription to `conversations`,
 * and nothing else. Not tavla's store, which carries a transcript, a turn
 * queue, a composer and a cache no inspector wants (the same ruling as
 * `apps/tavla/lib/library.js`, read the other way round — the owner,
 * 2026-10-09: one app does not drag another's store into its island).
 *
 * The subscription is **lazy**: the ask goes out when the first "Used by"
 * row needs a name, not when the kurji page boots. A chat that isn't in the
 * member's own list — somebody else's conversation, one deleted since the
 * claim was stated — is `null`, and the row says "a chat you can't see" while
 * keeping its door.
 */
import { get } from "svelte/store"

import { in_app, make_socket, on_resume } from "@stores/bridge"
import { SocketDB } from "@stores/socket"
// the row's own patience, the one `place_name` gives every name door
import { NAME_WAIT_MS } from "./viewer.js"

class ChatsDB extends SocketDB {
	/** A bare ping is the box saying a conversation moved (a save, a rename,
	 *  a turn) — ask the list again, exactly as tavla's own store does. */
	on_message(text) {
		const m = super.on_message(text)
		if (m.resource && !m.id && !m.type && typeof m.value === "undefined") {
			this.maybe_request_update(m.resource)
		}
		return m
	}
}

/** The name door's socket: tavla's stream, the bridge's wire inside the
 *  shell (`carried` — the core never closes one it carries, so a resume has
 *  no `on_open` to re-ask the open reads; `on_resume` below does). */
export const db = new ChatsDB("/tavla/stream", make_socket, { carried: in_app })

on_resume(() => db.wake())

/** The member's own conversations, tavla's list door — `null` until it
 *  answers, so "no such chat of yours" and "not asked yet" stay apart. */
const rows$ = db.subscribeTo("conversations", { request_on: "subscription" })

/** The row's name for `id`: the string, `null` for a chat that isn't in the
 *  list, `undefined` while the list has not answered. */
function name_in(rows, id) {
	if (!Array.isArray(rows)) return undefined
	const row = rows.find((r) => r?.id === id)
	return row?.title || null
}

/**
 * A chat's name, as the drawer draws it — or `null` when it isn't yours to
 * see. Never a rejection: the lightbox's row must keep its door either way
 * (`viewer.js::place_name` gives the wait).
 *
 * The list this page holds is asked again whenever the chat isn't in it — a
 * chat born after the first read (another tab, another device) is in the
 * box's answer, not in this page's copy, and "a chat you can't see" is a lie
 * about a chat that is yours.
 */
export const chat_title = (id) =>
	new Promise((yes) => {
		const held = name_in(get(rows$), id)
		if (held !== undefined) return yes(held)
		// Not in the copy this page holds (a new chat, or nothing asked yet):
		// hold the read once — `subscribe` is what sends the ask — and skip the
		// synchronous first value, which is the copy just judged.
		let first = true
		let stop
		// **The read is the row's patience, not the page's.** `viewer.js::place_name`
		// gives a name `NAME_WAIT_MS` and then goes with "a chat you can't see"; a
		// subscription still standing after that is a socket held open for a
		// promise nobody is waiting on. So the never-arrives path stops too — the
		// unsubscribe outlives the answer, not the caller.
		const wait = setTimeout(() => {
			stop?.()
			yes(null)
		}, NAME_WAIT_MS)
		stop = rows$.subscribe((rows) => {
			if (first) return void (first = false)
			const name = name_in(rows, id)
			if (name === undefined) return
			clearTimeout(wait)
			stop?.()
			yes(name)
		})
	})
