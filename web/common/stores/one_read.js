/**
 * **The smallest client for another app's one read** — one island opening a
 * different app's stream for the one list it needs, and nothing of that app's
 * store. Two callers, the same machine read both ways round:
 *
 * - `apps/tavla/lib/library.js:23-52` — the media picker's socket against
 *   kurji's `/kurji/stream`, one subscription to `views`, so a chat composer
 *   never drags kurji's store (snapshot, pull, the runs and naming legs) into
 *   its island;
 * - `apps/kurji/chats.js:30-53` — the lightbox's socket against tavla's
 *   `/tavla/stream`, one subscription to `conversations`, so a "Used by" row
 *   can name a chat without tavla's store (transcript, turn queue, composer,
 *   cache).
 *
 * The owner's ruling (2026-10-09) is the same on both sides: *one app does not
 * drag another's store into its island*. Each caller keeps its own **resource
 * names** (the stream and the list) and its own **verdict words** (`read_row`'s
 * `find` and `none`); what is shared is the machine — the store-less socket,
 * the ping that re-asks the one read, the bridge's `carried` wire (a carried
 * socket never sees its own wire lapse, so `on_resume` re-asks what a real
 * socket's `on_open` would), and the lazy wait a name door makes. The wait's
 * timeout is the fix that stopped a subscription outliving its promise
 * (`apps/kurji/chats.js:85-99` at audit time) — one body, so the next client
 * gets it too.
 */
import { get } from "svelte/store"

import { in_app, make_socket, on_resume } from "./bridge.ts"
import { is_ping, SocketDB } from "./socket.ts"

/**
 * Open the one read: `stream` is the other app's socket (`/kurji/stream`) and
 * `resource` is the one list asked over it (`views`, `conversations`). The
 * returned `rows$` is a **lazy** subscription — subscribing is what sends the
 * ask (`subscribeTo`'s `request_on: "subscription"`), so a module that never
 * reads it never dials the wire. `db` is the socket itself, for a caller whose
 * read is not a list (`library.js` exports it to the picker's paging door).
 */
export function one_read({ stream, resource, carried = in_app }) {
	/** A bare ping is the box saying the read moved — a view published, a
	 *  conversation saved — ask the list that names it again
	 *  (`SocketDB::maybe_request_update`), exactly as the app's own store does. */
	class ReadDB extends SocketDB {
		on_message(text) {
			const m = super.on_message(text)
			if (is_ping(m)) this.maybe_request_update(m.resource)
			return m
		}
	}
	const db = new ReadDB(stream, make_socket, { carried })
	on_resume(() => db.wake())
	const rows$ = db.subscribeTo(resource, { request_on: "subscription" })
	return { db, rows$ }
}

/**
 * **One row's name, asked when it is owed** — the lazy wait a name door makes
 * over the list `one_read` opened. `find(rows)` is the caller's verdict, and
 * the two words are the caller's too:
 *
 * - `undefined` — not in the copy this page holds (or nothing has answered
 *   yet): keep waiting. The subscription *is* the ask, so it must stand.
 * - anything else — the answer, and a `null` is an answer too ("a chat you
 *   can't see" still keeps its door). The read stops and the deadline clears.
 *
 * `wait_ms` is the row's patience, named by the caller
 * (`apps/kurji/viewer.js:100` is kurji's `NAME_WAIT_MS`); `none` is its
 * verdict when the wait runs out (`null`, the same "can't see it" word).
 * **Every way out calls the one unsubscribe** — the fix that stopped a
 * subscription outliving its promise: a read that never answers would otherwise
 * hold its socket open for the life of the page.
 */
export function read_row(rows$, find, { wait_ms, none = null } = {}) {
	return new Promise((yes) => {
		const held = find(get(rows$))
		if (held !== undefined) return yes(held)
		// Not in the copy this page holds (a new chat, or nothing asked yet):
		// hold the read once — `subscribe` is what sends the ask — and skip the
		// synchronous first value, which is the copy just judged.
		let first = true
		let stop
		const wait = setTimeout(() => {
			stop?.()
			yes(none)
		}, wait_ms)
		stop = rows$.subscribe((rows) => {
			if (first) return void (first = false)
			const row = find(rows)
			if (row === undefined) return
			clearTimeout(wait)
			stop?.()
			yes(row)
		})
	})
}
