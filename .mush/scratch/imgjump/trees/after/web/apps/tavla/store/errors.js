/**
 * tavla's toast: a bubble at the log's end. One sentence per conversation, read
 * off the box's own refusal (`lib/acts.js::refusal_text`) — the island's one
 * reading of a failed write — and the two doors whose refusals land here: the
 * PATCH (`patch_conversation` below) and the page ask
 * (`store/views.js::open_around`, wired by `failures_said_by`).
 */
import { derived, writable } from "svelte/store"

import { fetchJson } from "@utils/network"
import { refusal_text } from "../lib/acts.js"
import { set_in } from "../lib/sync.js"
import { API, current_id, failures_said_by, on_view } from "./views.js"

const errors = writable(new Map())

export const error = derived([errors, current_id], ([$errors, $id]) => ($id ? $errors.get($id) ?? null : null))

/** Forget a room's error — a send that finally went, a chat that left. */
export const clear = (id) => set_in(errors, id, undefined)

export function fail(id, e) {
	// `fetchE` rejects with "<status> <body>": the table is the box's business,
	// the sentence is the person's (docs/tavla.md §8 — no HTTP jargon on a
	// screen). One reading of that rule for the whole island (`lib/acts.js`).
	const text = refusal_text(e)
	if (id) set_in(errors, id, text)
	else console.error(text)
}

/** PATCH the conversation. The reply is the view — through the same door
 *  as the socket's (`on_view`), so it shows without waiting for the ping —
 *  and null when the box refused (the sentence is already in the toast; a
 *  surface that was deliberately opened reads it to say it where the act
 *  was, `ChatSettings.svelte`). */
export async function patch_conversation(id, body) {
	try {
		const view = await fetchJson(`${API}/conversations/${id}`, { method: "PATCH", body }).then(
			(r) => r.json(),
		)
		on_view(id, view)
		return view
	} catch (e) {
		fail(id, e)
		return null
	}
}

// **The window door's refusal is said here too** (`store/views.js::failures_said_by`):
// one toast per conversation is this module's, so the page ask's own sentence
// (`No message <key> in this conversation`) lands beside the PATCH door's. The
// wire runs the way the import already does — `store/errors.js` reads
// `store/views.js`, never the other way round.
failures_said_by(fail)
