/**
 * The composer's file tray: what has been picked, pasted or dropped, and
 * where each upload stands.
 *
 * A chat POST never carries bytes — a message carries a *reference* to a
 * media record (`slepau/tavla/src/types.rs`), so a file that hasn't landed in
 * kurji is not sendable. That is what the states are for, and why the composer
 * waits while one is still going up.
 *
 * **A paste arrives here three ways**, all of them the household rule's
 * (`common/clipboard.js`'s `decide`, asked with this chat's own guard): a
 * pasted file, a pasted path list the shell read (`stores/bridge.ts`'s
 * `read_path`), and a pasted **text too long for a chat** — the words are
 * handed here as one record of their own (`pasted_file`), because a chat is
 * not a note with a page-sized textarea. A paste that fits the guard never
 * comes here at all: it is the message.
 *
 * `upload(drops, on_file)` is the one injected door: store.js passes the shared
 * batch door (`@stores/media`'s `post_many`), so **one add is one batch** —
 * the whole pick crosses under one id, with one card and one plan. The tray
 * hands it the drops and the door reports each one back by identity
 * (`on_file(drop, record)` as it lands, `on_file(drop, null, error)` as it
 * fails): `post_many` answers in completion order and a failed file leaves no
 * result, so a position and a name are both guesses — only the drop the door
 * was handed names the chip.
 *
 * **A picked record is a chip with nothing to wait for.** The other door into
 * the tray is a *library record* the media picker chose — already in kurji,
 * because that is what a record is — so it never touches `upload`: [`hold`]
 * lands it `ready` on arrival and the send carries its id, the same tray and
 * the same `take` ([`record_chip`]).
 */
import { get, writable } from "svelte/store"

import { PASTED, decide, refine } from "../../../common/clipboard.js"
import { duration_pretty } from "../../../common/utils/media.js"
import { label_of } from "../../kurji/file_icons.js"
import { media_url } from "./media.js"

/**
 * **The chat's own guard**, refined from the household base
 * (`common/clipboard.js`'s `GUARD`, the note's two thousand lines and two
 * hundred kilobytes).
 * A chat is not a note: a message is a few lines of talk, and anything longer
 * is a file that the model can ask for by name. `lines` twelve is a paragraph
 * or two before the bubble has swallowed the conversation; `bytes` a thousand
 * is the same paragraph spelled in UTF-8. Tavla's own POST cap (`BODY_MAX`,
 * `slepau/tavla/src/serve.rs`, 2 MiB) is not this number: it is what the box
 * will *accept*, and this is what a message should *be*.
 */
export const CHAT_BUDGET = refine({ lines: 12, bytes: 1000 })

/** **What a paste into the composer is** — the household rule, asked with the
 *  chat's guard and whether a shell is here to read a path (a browser page has
 *  no `read_path` at all). */
export const pasted = (clip, { can_read_paths = false } = {}) =>
	decide({ clip, budget: CHAT_BUDGET, can_read_paths })

/** The file a long pasted text becomes: the words, as a record — the chip is
 *  the message then, and the words are not also typed into the bubble. */
export const pasted_file = (words) =>
	new File([words], PASTED.name, { type: PASTED.type })

/**
 * **The box's own record names are not words.** A picture a tool drew is
 * `tavla_<uuid>_1.png` (`slepau/tavla/src/tools/gen_image.rs`), and a
 * recording the box named is no better: as a chip label that is a wall of
 * characters in a pill, and the row crops off the one part that still says
 * what the file is — its extension. A uuid, bare or prefixed, is no more a
 * person's word.
 */
const GENERATED = [
	/^tavla_/i,
	/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-/i,
	/^[0-9a-f]{16,}(\.\w+)?$/i,
]

const generated = (name) => GENERATED.some((re) => re.test(`${name ?? ""}`.trim()))

/** A chip's label, at most this many characters: a name longer than this is
 *  clipped **around its extension** (`the lake trip of that after…png`),
 *  because the extension is the part that still says what the file is. */
const LABEL_MAX = 26

const clipped = (name) => {
	if (name.length <= LABEL_MAX) return name
	const ext = /\.([a-z0-9]{1,8})$/i.exec(name)
	const tail = ext ? `.${ext[1]}` : ""
	return name.slice(0, LABEL_MAX - tail.length - 1).trimEnd() + "…" + tail
}

/** The kinds a chat has a person's word for, where kurji's tile has room for
 *  `label_of`'s extension instead. Sound is the one kind whose *length* is the
 *  fact worth a glance — a voice note is `0:12` before it is a byte count. */
const KIND = [
	[/^audio\//, "Voice note"],
	[/^video\//, "Video"],
	[/^application\/(x-)?pdf$/, "PDF"],
]

/**
 * **What a chip says** — the label a tray chip wears, from what the record
 * *is* and never from parsing its name.
 *
 * A chip is a glance, not a datasheet. The name is the label only when a
 * person's hand wrote it (clipped around the extension, above); a name the box
 * minted says nothing a reader can use, so the chip says the kind and the one
 * honest fact instead:
 *
 *   - a picture is its thumbnail, so its label is only the size (`1.2 MB`) —
 *     never a word beside a picture — or `Picture` before a record answers,
 *     because a chip is never empty (the ✕ would stand alone);
 *   - `Voice note · 0:12` (the duration when the record has one, else its
 *     size), `Video · 1:04`, `PDF · 1.2 MB`;
 *   - anything else is the size and the extension: `1.2 MB · .zip`.
 *
 * The raw name is not lost — it is the chip's `title` (`FileChips.svelte`).
 *
 * `bytes` is the caller's formatter (`@utils/utils`'s `bytes_to_pretty`),
 * handed in so this file stays importable by `node --test` — the shape of a
 * size is that module's business and is not restated here, exactly as the
 * message band's `card_of` hands it over (`lib/media_band.js`).
 */
export function chip_label(file, bytes = String) {
	const name = `${file?.name ?? ""}`.trim()
	if (name && !generated(name)) return clipped(name)
	const type = `${file?.type ?? ""}`.toLowerCase()
	const size = file?.size > 0 ? bytes(file.size) : undefined
	if (type.startsWith("image/") || file?.image) return size ?? "Picture"
	const length = duration_pretty(file?.duration)
	const kind = KIND.find(([re]) => re.test(type))?.[1]
	if (kind) return [kind, length ?? size].filter(Boolean).join(" · ")
	const word = label_of(type, name)
	const ext = word && word !== "file" ? `.${word}` : ""
	return [size, ext].filter(Boolean).join(" · ") || "file"
}

/**
 * **A library record, already in kurji, as a tray chip.** The attach path's
 * other kind of arrival: the media picker chose a record, so there are no
 * bytes to send and no `sending` state — the chip is `ready` the moment it is
 * held. Its shape is the tray's own (`create_tray`'s chips), and its name is
 * the record's, never invented: a record the box didn't name falls back to
 * its id, the way the box itself labels it. The facts the chip's label is
 * built from ([`chip_label`]) come off the record the picker handed over.
 */
export const record_chip = (record, key) => ({
	key,
	name: record?.name || record?.id || "file",
	type: record?.meta?.type || "",
	size: record?.meta?.size,
	duration: record?.meta?.probe?.duration,
	image: `${record?.meta?.type ?? ""}`.startsWith("image/"),
	state: "ready",
	id: record.id,
	url: media_url(record.id),
})

/**
 * **The words a failed attach owes back.** A long paste is the person's words;
 * if the door refused the record they must come back to the box rather than
 * leaving a failed chip and a silence (`left_behind`'s rule, one step further:
 * there the words were still on screen, here they were the paste).
 *
 * `chips` is what that add resolved with (`add` answers with the batch's own
 * chips), so this is about the paste's own file and not a neighbour's.
 */
export const give_back = (words, chips = []) =>
	(chips || []).some((f) => f.state === "error") ? words : ""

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
	/** The files, oldest first: `{key, name, type, size, duration, image, state,
	 *  id?, url?, error?}` — the facts the chip's label is built from
	 *  (`chip_label`) ride on the chip, so nothing parses a name to draw one. */
	const files$ = writable([])
	let next_key = 1

	const patch = (key, fields) =>
		files$.update((list) => list.map((f) => (f.key === key ? { ...f, ...fields } : f)))

	/** Is this key still in the tray? A removed file has nobody to tell. */
	const held = (key) => get(files$).some((f) => f.key === key)

	/**
	 * Take files into the tray and start **one batch** — one `upload` call for
	 * the whole add, so the door mints one id and one card for it. Resolves
	 * when every file has landed or failed — with **this add's own chips**, so a
	 * caller can ask what happened to what it handed in (`give_back`) — and the
	 * UI does not wait at all.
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
				// The picked file's own guess at what it is, which the record's
				// answer replaces when it lands (`settle`): what a file *is*
				// comes from the box that holds it (`attachments.rs`).
				type: file.type || "",
				size: file.size,
				// A hint for the chip's thumbnail, nothing more.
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
				// …and the record is the one answer for what the file *is*, its
				// size and its length: the chip's label is built from these
				// (`chip_label`), never from the name.
				type: record.meta?.type || drop.file.type || "",
				size: record.meta?.size ?? drop.file.size,
				duration: record.meta?.probe?.duration,
			})
		}
		return upload(drops, settle).then(() =>
			get(files$).filter((f) => [...keys.values()].includes(f.key))
		)
	}

	/** Take the landed files off the tray: a send's own snapshot. */
	function take() {
		const landed = get(files$).filter((f) => f.state === "ready")
		files$.update((list) => list.filter((f) => f.state !== "ready"))
		return landed
	}

	/**
	 * **A library record becomes an attachment.** A record the picker chose is
	 * already in kurji — that is what a record *is* — so nothing goes up and
	 * the upload door is never called: the chip is `ready` on arrival and
	 * `take` sends it with its id. Only a record with an id is an attachment
	 * (an id is the message's whole reference); anything else is dropped.
	 */
	function hold(records) {
		const chips = [...(records || [])]
			.filter((r) => r?.id)
			.map((r) => record_chip(r, next_key++))
		if (chips.length) files$.update((list) => [...list, ...chips])
		return chips
	}

	/** A POST that failed: the files are the user's again (rule 4's undo). */
	function restore(files) {
		if (!files?.length) return
		files$.update((list) => [...files, ...list])
	}

	/**
	 * **A saved draft's chips come back** (`lib/draft.js`): each one is a media
	 * record that already landed, so *nothing is uploaded here* — the message it
	 * rides carries the same reference it would have carried before the chat was
	 * left. They take **fresh keys** (`next_key` is never re-used, so a restored
	 * chip cannot collide with a live one) and are `ready` on arrival. A chip
	 * without a record id is not one that can come back: it is dropped here
	 * rather than drawn as a chip whose send would fail.
	 */
	function adopt(chips) {
		const back = [...(chips || [])]
			.filter((c) => c?.id)
			.map((c) => ({
				key: next_key++,
				name: c.name || c.id,
				type: c.type || "",
				size: c.size,
				duration: c.duration,
				image: !!c.image,
				state: "ready",
				id: c.id,
				url: c.url || media_url(c.id),
			}))
		if (back.length) files$.update((list) => [...list, ...back])
		return back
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

	return { files$, add, hold, take, restore, adopt, remove, clear }
}
