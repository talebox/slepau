/**
 * The composer's file tray: what has been picked, pasted or dropped, and
 * where each upload stands.
 *
 * A chat POST never carries bytes — a message carries a *reference* to a
 * media record (`slepau/tavla/src/types.rs`), so a file that hasn't landed in
 * kurji is not sendable. That is what the states are for, and why the composer
 * waits while one is still going up.
 *
 * `upload(drops, on_file)` is the one injected door: store.js passes the shared
 * batch door (`@stores/media`'s `post_many`), so **one add is one batch** —
 * the whole pick crosses under one id, with one card and one plan. The tray
 * hands it the drops and the door reports each one back by identity
 * (`on_file(drop, record)` as it lands, `on_file(drop, null, error)` as it
 * fails): `post_many` answers in completion order and a failed file leaves no
 * result, so a position and a name are both guesses — only the drop the door
 * was handed names the chip.
 */
import { get, writable } from "svelte/store"

import { media_url } from "./media.js"

/**
 * The names of the chips a send left behind: the ones that never landed, so
 * `take` took none of them (`state === "error"`).
 *
 * A failed chip does not hold the words hostage — the message is the person's
 * and goes, without the file — but it is not silently dropped either: the
 * composer says the send went without it, and the chip stays in the tray to
 * be taken back off or tried again.
 */
export const left_behind = (files = []) =>
	files.filter((f) => f.state === "error").map((f) => f.name)

/**
 * **Can this send?** One rule, read by the Send mark, by the handler behind
 * it, and by the store's own sender (`store/turns.js` asks it rather than
 * spelling it again) — with `send` keeping the last word: it takes `take()`'s
 * landed files and answers `null` when the words and the tray are both empty.
 *
 * The words are trimmed (the box stores a markdown line), and a message may
 * be files and no words — then the files are the message. **Only files that
 * landed count**: `take` keeps `state === "ready"` and nothing else, so a tray
 * of only failed files is not a message — it is a tap that would do nothing at
 * all, silently, which is the bug this rule fixes.
 */
export const sendable = ({ text = "", files = [], uploading = false, wait = false } = {}) =>
	(String(text).trim() !== "" || files.some((f) => f.state === "ready")) && !uploading && !wait

export function create_tray(upload) {
	/** The files, oldest first: `{key, name, image, state, id?, url?, error?}`. */
	const files$ = writable([])
	let next_key = 1

	const patch = (key, fields) =>
		files$.update((list) => list.map((f) => (f.key === key ? { ...f, ...fields } : f)))

	/** Is this key still in the tray? A removed file has nobody to tell. */
	const held = (key) => get(files$).some((f) => f.key === key)

	/**
	 * Take files into the tray and start **one batch** — one `upload` call for
	 * the whole add, so the door mints one id and one card for it. Resolves
	 * when every file has landed or failed, so a caller may await it; the UI
	 * does not.
	 */
	function add(files) {
		const batch = [...(files || [])].filter(Boolean)
		if (!batch.length) return Promise.resolve([])
		const keys = new Map()
		const drops = []
		const chips = []
		for (const file of batch) {
			// The drop is `post_many`'s own shape, and a shaped drop survives
			// `media.ts`'s `drop_of` *unchanged* — so the door hands this very
			// object back (`batch_upload`'s `on_file`) and a chip is landed by the
			// file it came from, never by a position in the completion list (a
			// failure shifts every answer after it).
			const drop = { file }
			const key = next_key++
			keys.set(drop, key)
			drops.push(drop)
			chips.push({
				key,
				name: file.name || "file",
				// A hint for the chip's thumbnail, nothing more: what a file
				// *is* comes from the box that holds it (`attachments.rs`).
				image: `${file.type || ""}`.startsWith("image/"),
				state: "sending",
			})
		}
		files$.update((list) => [...list, ...chips])
		/** One file of the batch settled: land it on its record, or leave its
		 *  chip in `error` with the door's own reason. A chip taken off has
		 *  nobody to tell. */
		const settle = (drop, record, error) => {
			const key = keys.get(drop)
			if (key == null || !held(key)) return
			if (error) return patch(key, { state: "error", error: error?.message || String(error) })
			if (!record?.id) return patch(key, { state: "error", error: "no id came back" })
			patch(key, {
				state: "ready",
				id: record.id,
				url: media_url(record.id),
				// The file's own name is what the transcript will carry (the
				// label the message is sent with).
				name: drop.file.name || record.name || "file",
			})
		}
		return upload(drops, settle)
	}

	/** Take the landed files off the tray: a send's own snapshot. */
	function take() {
		const landed = get(files$).filter((f) => f.state === "ready")
		files$.update((list) => list.filter((f) => f.state !== "ready"))
		return landed
	}

	/** A POST that failed: the files are the user's again (rule 4's undo). */
	function restore(files) {
		if (!files?.length) return
		files$.update((list) => [...files, ...list])
	}

	/**
	 * Drop one, landing or not. An upload already on its way keeps going:
	 * nothing ends up referencing the record, so it is the collector's
	 * (`claims.rs` — the registry is what keeps bytes alive).
	 */
	function remove(key) {
		files$.update((list) => list.filter((f) => f.key !== key))
	}

	/**
	 * Drop everything, landing or not — the tray leaving with the chat it was
	 * filled in. An upload already on its way keeps going: nothing ends up
	 * referencing the record, so it is the collector's (`claims.rs`), exactly as
	 * one chip taken off by hand (`remove`).
	 */
	function clear() {
		files$.set([])
	}

	return { files$, add, take, restore, remove, clear }
}
