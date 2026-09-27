/**
 * The composer's file tray (`lib/attach.js` holds the rule): what has been
 * picked, pasted or dropped, and where each upload stands.
 *
 * The bytes never ride the chat POST: a file goes to kurji as a media record
 * (through the web tree's own uploader, so an upload inside the shell takes
 * the bridge and ticks the gear like any other write), and the message
 * carries the record's id. Until it lands there is nothing to send.
 */
import { derived } from "svelte/store"

import { post_progress } from "@utils/network"
import { create_tray } from "../lib/attach.js"

/** The tray itself: `store/turns.js` takes its files and gives them back. */
export const tray = create_tray((file) => post_progress("/kurji/kurji", file))

/** What the composer is holding: `{key, name, image, state, id?, url?}`. */
export const attachments = tray.files$

/** A file still going up: the composer waits for it (its id has to exist). */
export const uploading = derived(attachments, ($files) =>
	$files.some((f) => f.state === "sending"),
)

/** Pick, paste or drop files in — each starts uploading right away. */
export function attach(files) {
	return tray.add(files)
}

/** Take one back out (an upload already on its way keeps going). */
export function unattach(key) {
	tray.remove(key)
}

/** Blank the tray — the draft leaving with the chat it was filled in: the
 *  composer's own `drop()` and the room's switches (`store/room.js` asks this
 *  one door) both blank it, so a file picked in one chat rides no next send. */
export function clear_attachments() {
	tray.clear()
}
