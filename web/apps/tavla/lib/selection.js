/**
 * **Selection mode** — the finger's acts, as a rule.
 *
 * A desk has a hand: hover finds the gutter `⋯` and a right-click opens the
 * menu. A finger has neither, and the ruling's answer is not a long-press on
 * every message (prose keeps the platform's own long-press — that is the
 * whole of "ii") but a **mode**: `Select messages…` in the header's `⋯` menu
 * turns taps into picks, the header turns into the selection surface (a count
 * and the act marks), and Escape, `✕` or an act that lands leaves it.
 *
 * The rules are here, pure, so they can be tested without a browser: what a
 * tap does to the picked set, what a set can carry, and what leaving answers.
 * `App.svelte` holds the state; `lib/acts.js` owns what a *single* message
 * carries, and this file is the set's own reading of it.
 */
import { acts_of } from "./acts.js"

/** How the log renders a message (`App.svelte`'s `{#each}` key): the node it
 *  will be saved as, the id a ghost is owed under, or the one live ghost. */
export const key_of = (msg) => msg?.node ?? msg?.client_id ?? "ghost"

/** A tap: pick the message, or put a picked one back. A new list, never the
 *  one handed in — Svelte's reactivity is what draws the header's count. */
export function toggle(keys, key) {
	return keys.includes(key) ? keys.filter((k) => k !== key) : [...keys, key]
}

/** The messages the picked keys name, in the log's own order. */
export function chosen(msgs, keys) {
	return msgs.filter((m) => keys.includes(key_of(m)))
}

/** What Escape, `✕` and every act that lands answer: selection is off. */
export const leave = () => null

/**
 * The acts a selection carries.
 *
 * **One message is its own message**: the picks carry exactly what that
 * message carries — Copy, and Retry (the box's answer) or Edit (your own
 * words), and Delete where it is yours to drop.
 *
 * **A set carries what every one of its messages can**: Copy where all of
 * them have words, Delete where all of them are the device's to drop. The
 * forks are not a set's — retry and edit are one message's history rewrite,
 * and a set that offered them would have to guess which message. So a mixed
 * selection (somebody else's message among yours) drops Delete rather than
 * quietly deleting what it can: the shape says what will happen.
 *
 * `mine` is the caller's `lib/acts.js::mine_of`, so the rule needs no room
 * and no roster.
 */
export function selection_acts(msgs, { in_room = false, mine = () => false, busy = false } = {}) {
	if (!msgs.length) return []
	const each = msgs.map((m) => acts_of(m, { in_room, mine: mine(m), busy }))
	if (msgs.length === 1) return each[0]
	const carries = (id) => each.every((list) => list.some((a) => a.id === id))
	const acts = []
	if (carries("copy"))
		acts.push({
			id: "copy",
			word: "Copy",
			said: "Copy the selected messages",
			off: false,
			why: "",
		})
	if (carries("delete"))
		acts.push({
			id: "delete",
			word: "Delete",
			said: "Delete the selected messages",
			off: false,
			why: "",
		})
	return acts
}
