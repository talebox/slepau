/**
 * The composer's file tray (`lib/attach.js` holds the rule): what has been
 * picked, pasted or dropped, and where each upload stands.
 *
 * The bytes never ride the chat POST: a file goes to kurji as a media record
 * (through the shared batch door — `@stores/media`'s `post_many` — so an
 * upload inside the shell takes the bridge and ticks the gear like any other
 * write, and the whole add draws one card), and the message carries the
 * record's id. Until it lands there is nothing to send.
 */
import { derived } from "svelte/store"

import media, { drop_id } from "@stores/media"
import { create_tray } from "../lib/attach.js"

/** The tray itself: **one add is one batch**, through the shared door — one
 *  `drop_id()`, one card, one plan (`@stores/media`'s `post_many`), whose
 *  per-file report lands each chip on its own record (`lib/attach.js`). */
export const tray = create_tray((drops, on_file) => media.post_many(drops, drop_id(), on_file))

/** What the composer is holding: `{key, name, image, state, id?, url?}`. */
export const attachments = tray.files$

/** A file still going up: the composer waits for it (its id has to exist). */
export const uploading = derived(attachments, ($files) =>
	$files.some((f) => f.state === "sending"),
)

/** Pick, paste or drop files in — each starts uploading right away.
 *  Resolves with this add's own chips (`lib/attach.js`'s `add`), which is how
 *  a caller that pasted words knows whether they landed (`give_back`). */
export function attach(files) {
	return tray.add(files)
}

/** Take one back out (an upload already on its way keeps going). */
export function unattach(key) {
	tray.remove(key)
}

/** **The tray's order, changed by hand** (`FileChips.svelte`'s drag and its
 *  arrow keys): `at` is where the tile landed, counted among the other files
 *  (`lib/attach.js::move_to`). The order is the attachment order a send carries
 *  — the store's list *is* the message's list — and because a tray change is
 *  what the composer saves a draft from, the new order survives a chat switch
 *  and a reload like the rest of the tray. */
export function reorder_attachments(key, at) {
	tray.move(key, at)
}

/** **A library record becomes an attachment** (`lib/attach.js::record_chip`):
 *  a record the media picker chose is already in kurji, so nothing crosses —
 *  the chip is ready at once and the send carries its id. The same tray and
 *  the same `take` as a file's own landing; no second tray, no second send. */
export function attach_records(records) {
	return tray.hold(records)
}

/** Blank the tray — the draft leaving the chat it was filled in: the
 *  composer's own `drop()` and the room's switches (`store/room.js` asks this
 *  one door) both blank it, so a file picked in one chat rides no next send.
 *  The chips themselves are not lost: they were saved under the old chat's own
 *  key first (`lib/draft.js`), and [`restore_attachments`] is how they come
 *  back. */
export function clear_attachments() {
	tray.clear()
}

/** **A saved draft's chips come back into the tray** (`lib/draft.js`'s
 *  `chips`). Each is a media record that already landed, so nothing is
 *  uploaded again — the chip is `ready` with the record's id, under a fresh
 *  key — and a send carries the same reference it would have carried before.
 *  Only a chip with an id is one that can come back (`create_tray`'s `adopt`). */
export function restore_attachments(chips) {
	return tray.adopt(chips)
}
