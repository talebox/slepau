/**
 * The lightbox's conscience — backlinks, provenance and the delete ask
 * (docs/anchor.md, wave 2b) — as pure shapes, kept out of the components
 * so `node --test` can hold them without a DOM.
 *
 * The server side:
 * - `GET /kurji/kurji/{id}/refs` — `[{service, id}, …]`: what still
 *   points at a record
 * - `POST /kurji/refs` `{ids: […]}` — `{id: [{service, id}], …}`,
 *   claimed ids only, at most 512 ids per ask
 * - `GET /kurji/kurji/{id}/spots` — `{spots: [{host, dirs, name,
 *   entry}]}`: where the bytes sit in your machines' trees
 *
 * One rule everything here obeys: names are CAPPED. A dialog or an
 * inspector line stays the same size whether one note points here or a
 * thousand do — the rest is one number.
 */
import { attic_path } from "./attic.js"

/** How many sources get a name before "…and N more" takes over. */
export const NAME_CAP = 4

/**
 * A note's name: the `props.title` **field** of the note's view — the title
 * is what the server read off line 1, and no line is read here
 * (`docs/notes.md`, "One grammar, Rust twice, and nothing in JS"). `null`
 * when the view has no title to give, and kept short, so four of them can
 * never grow a dialog.
 */
export function title_of(view, cap = 40) {
	const title = String(view?.props?.title ?? "").trim()
	if (!title) return null
	return title.length > cap ? title.slice(0, cap - 1).trimEnd() + "…" : title
}

/** Distinct sources, order kept — a note that claims twice is one voice. */
export const dedup_sources = (refs = []) => {
	const seen = new Set()
	return refs.filter((r) => {
		const k = `${r.service}\n${r.id}`
		if (seen.has(k)) return false
		seen.add(k)
		return true
	})
}

/**
 * The "Used by" line's shape: up to `cap` chunk sources named (their
 * ids — the caller fetches titles and builds links), everything else —
 * past the cap, or another service's — counted into `more`.
 */
export function used_by_shape(refs = [], cap = NAME_CAP) {
	const sources = dedup_sources(refs)
	const named = sources
		.filter((s) => s.service === "chunk")
		.map((s) => s.id)
		.slice(0, cap)
	return { named, more: sources.length - named.length }
}

/**
 * The delete ask's shape, from the batched refs answer: how many of the
 * asked files are claimed, which notes to name (deduped across the whole
 * batch, capped), how many voices go unnamed.
 */
export function delete_shape(ids = [], refs_by_id = {}, cap = NAME_CAP) {
	const claimed = ids.filter((id) => refs_by_id[id]?.length).length
	const { named, more } = used_by_shape(Object.values(refs_by_id).flat(), cap)
	return { count: ids.length, claimed, named, more }
}

/** The dialog's one question. */
export const delete_ask = (count) =>
	count === 1 ? "Delete this file?" : `Delete ${count} files?`

/**
 * The conscience line under it. `titles` are the named notes' names —
 * `null` where the ask refused (someone else's note). Bounded whatever
 * the batch was: names arrive already capped, the rest is one number.
 *
 * The tail tells the truth the registry keeps (docs/anchor.md): a claim
 * keeps the record alive, so deleting here only clears your library —
 * the notes and albums keep their pictures. No holes.
 */
export function claims_line({ count, claimed, titles = [], more = 0 }) {
	if (!claimed) return ""
	const names = titles.filter(Boolean).map((t) => `"${t}"`)
	const unseen = titles.filter((t) => !t).length
	if (unseen)
		names.push(
			unseen === 1 ? "a note you can't see" : `${unseen} notes you can't see`
		)
	const stays =
		claimed === 1
			? "It'll stay there — this only clears your library."
			: "They'll stay there — this only clears your library."
	if (!names.length) {
		const who =
			count === 1
				? "It's"
				: claimed === count
					? "All of them are"
					: `${claimed} of them are`
		return `${who} still in use. ${stays}`
	}
	const who =
		count === 1
			? "It lives"
			: claimed === count
				? "All of them live"
				: `${claimed} of them live`
	const where = claimed === 1 && names.length === 1 && !more ? "a note" : "notes"
	const tail = more ? ` …and ${more} more.` : "."
	return `${who} in ${where}: ${names.join(", ")}${tail} ${stays}`
}

/** Where a spot's link walks: the Attic, at its folder. */
export const spot_path = (s) => attic_path(["hosts", s.host, ...(s.dirs ?? [])])

/** `anna-laptop › Documents/taxes/` — the machine, then the folders. */
export const spot_label = (s) =>
	(s.dirs ?? []).length ? `${s.host} › ${s.dirs.join("/")}/` : s.host
