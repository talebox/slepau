/**
 * **A draft that outlives the chat it was typed in.** The words in the
 * composer and the file chips waiting in its tray are kept under the
 * conversation's own id, so coming back to a chat finds what you left there —
 * and a draft can never resurrect into a different chat, because the key
 * carries the id.
 *
 * It is **device state, never household state**: it rides `localStorage`, not
 * the socket, and the shape is `common/comps/emoji_recent.js`'s — a bare rule
 * this file owns (`draft.test.js`), the store a parameter so a sandboxed frame
 * where touching `localStorage` throws degrades to "no draft" instead of taking
 * the composer down with it.
 *
 * **What is saved is what can come back.** A chat POST never carries bytes
 * (`lib/attach.js`: a message carries a *reference* to a media record), so a
 * chip that landed is a record id and nothing is uploaded again. A chip that
 * is still `sending` or already `error` has no record to point at — there is
 * nothing to restore it from — so **neither is saved**: a draft restores only
 * the records that landed. (The failed chip stays on screen for as long as the
 * box is open; it just does not survive the trip.) The chip's own facts ride
 * along — `name`, `type`, `size`, `duration`, `image`, `url` — so
 * `lib/attach.js::chip_label` draws `Voice note · 0:12` on the way back exactly
 * as it did on the way in.
 *
 * **A fresh chat has no draft.** `current_id` is `null` until the first send
 * mints a conversation (`store/turns.js`), and a conversation that does not
 * exist yet has no id to file a draft under — so there is no key, and no shared
 * "new chat" key that could leak one chat's words into the next. The words
 * typed before the first send are the box's alone, as they always were.
 */

/** Where the drafts live: one key per conversation. */
export const KEY_PREFIX = "tavla:draft:"

/** The key a conversation's draft is kept under — or `null` for a chat that
 *  has no id yet, which is a chat with no draft to keep. */
export const key_of = (id) => (id == null || id === "" ? null : `${KEY_PREFIX}${id}`)

/** A chip's facts, the shape [`create_tray`](../lib/attach.js)'s chips carry
 *  and the ones `FileChips.svelte`/`chip_label` read. Anything without a
 *  record id is not a chip that can come back. */
function chip_of(chip) {
	if (!chip || typeof chip !== "object" || !chip.id) return null
	return {
		id: chip.id,
		name: typeof chip.name === "string" ? chip.name : "",
		type: typeof chip.type === "string" ? chip.type : "",
		size: typeof chip.size === "number" ? chip.size : undefined,
		duration: typeof chip.duration === "number" ? chip.duration : undefined,
		image: !!chip.image,
		url: typeof chip.url === "string" ? chip.url : undefined,
	}
}

/** **What a save writes**: the words as they stand, and the tray's chips that
 *  landed (`state === "ready"` and a record id). `files` is the tray's own
 *  list, so the caller hands over `$attachments` and nothing else. */
export function draft_of({ text = "", files = [] } = {}) {
	return {
		text: typeof text === "string" ? text : String(text ?? ""),
		chips: (files || []).filter((f) => f?.state === "ready" && f.id).map(chip_of).filter(Boolean),
	}
}

/** Nothing to keep: a save of this clears the key rather than storing an empty
 *  draft (a draft that is not there and a draft with nothing in it are the
 *  same box). */
export const is_empty = (draft) => !draft || (!draft.text && !(draft.chips || []).length)

/** What a stored value means: `{text, chips}`, or `null` for none. Garbage — a
 *  truncated write, a neighbour's key — reads as **no draft**, never a throw. */
export function read(raw) {
	if (!raw) return null
	let held
	try {
		held = JSON.parse(raw)
	} catch {
		return null
	}
	if (!held || typeof held !== "object" || Array.isArray(held)) return null
	const draft = {
		text: typeof held.text === "string" ? held.text : "",
		chips: Array.isArray(held.chips) ? held.chips.map(chip_of).filter(Boolean) : [],
	}
	return is_empty(draft) ? null : draft
}

/** The conversation's draft, or `null` where it has none — and `null` where
 *  there is no store to ask (a sandboxed frame). */
export function load(id, store = globalThis.localStorage) {
	const key = key_of(id)
	if (!key) return null
	try {
		return read(store?.getItem(key))
	} catch {
		return null
	}
}

/** Keep a conversation's draft, or clear its key when there is nothing left to
 *  keep. A store that refuses the write (closed, out of room, sandboxed) simply
 *  keeps no draft: the words are still on screen, which is where they were. */
export function save(id, draft, store = globalThis.localStorage) {
	const key = key_of(id)
	if (!key) return
	const held = { text: draft?.text ?? "", chips: (draft?.chips || []).map(chip_of).filter(Boolean) }
	try {
		if (is_empty(held)) store?.removeItem(key)
		else store?.setItem(key, JSON.stringify(held))
	} catch {
		/* nothing to keep it in */
	}
}

/** Forget a conversation's draft — a send that landed has spent it. */
export function clear(id, store = globalThis.localStorage) {
	const key = key_of(id)
	if (!key) return
	try {
		store?.removeItem(key)
	} catch {
		/* nothing kept it */
	}
}

/** **A send spends the draft.** `store/turns.js` answers `{ok}` for a message
 *  the box took and `{queued}` for one the transport never answered a door
 *  with — a queued message is in the log, not a failure (`docs/tavla.md` §9,
 *  P8) — and only a refusal leaves the words in the box (rule 4). */
export const spent = (sent) => !!(sent?.ok || sent?.queued)
