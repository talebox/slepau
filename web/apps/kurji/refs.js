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
 * Two questions live here, and they are not the same one:
 *
 * - the **delete ask** names *notes* (`named_notes`): its sentence says
 *   so, and anything else claiming is counted, never named;
 * - the **"Used by" row** names *every place* a record sits (`used_by_shape`)
 *   — a note with its title and editor, a chat with its own name and the
 *   chat itself — because "2 places" with nothing to press is a dead end
 *   (the owner's report, 2026-09-22).
 *
 * Both are CAPPED: a dialog or an inspector line stays the same size
 * whether one note points here or a thousand do — the rest is one number,
 * and the row's number is a press that opens the rest in place.
 */
import { attic_path } from "./attic.js"

/** How many places the row names before the fold takes over. */
export const NAME_CAP = 4

/**
 * A name kept short enough to sit in a row: trimmed, and capped with an
 * honest ellipsis — four of them can never grow a dialog. `null` for
 * anything that isn't a name (a missing field, a view another service owns).
 */
export function short_name(text, cap = 40) {
	if (typeof text !== "string") return null
	const name = text.trim()
	if (!name) return null
	return name.length > cap ? name.slice(0, cap - 1).trimEnd() + "…" : name
}

/**
 * A note's name: the `props.title` **field** of the note's view — the title
 * is what the server read off line 1, and no line is read here
 * (`docs/notes.md`, "One grammar, Rust once, and nothing in JS"). `null`
 * when the view has no title to give.
 */
export function title_of(view, cap = 40) {
	return short_name(view?.props?.title, cap)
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
 * The rooms a claim can live in, by the service that makes it: the word a
 * person reads, the id the app itself knows it by, and the app path its door
 * walks (`app_href`'s `/app` stand-in, so the shell rebases it onto the
 * island's own prefix).
 *
 * chunk claims as notes (`slepau/chunk/src/claims.rs`: one set per note, its
 * id a note id) and tavla as chats (`slepau/tavla/src/claims.rs`: one set per
 * conversation, and the registry's id is `<member>/<conversation>` — the
 * claims' set key, because each member keeps the chat's own file — so only
 * the part after the slash is a room a door can open).
 */
const ROOMS = {
	chunk: { kind: "note", room: (id) => id, path: (id) => `/app/edit/${id}` },
	tavla: {
		kind: "chat",
		room: (id) => id.slice(id.indexOf("/") + 1),
		path: (id) => `/app?c=${id}`,
	},
}

/**
 * One claim as the row reads it: what it is (`kind`), the id the app knows it
 * by (`room` — what its name door is asked with), where its door walks
 * (`path`, `null` for a service this row has no room for), and the wire's
 * own id.
 */
export function place_of({ service, id }) {
	const door = ROOMS[service]
	const room = door ? door.room(id) : id
	return { service, id, room, kind: door?.kind ?? service, path: door ? door.path(room) : null }
}

/** The same place said twice is one place — a chat both its people claim. */
export const dedup_places = (places = []) => {
	const seen = new Set()
	return places.filter((p) => {
		const k = `${p.service}\n${p.room}`
		if (seen.has(k)) return false
		seen.add(k)
		return true
	})
}

/** `6 places` — the row's count, before it says which. */
export const places_label = (n) => `${n} ${n === 1 ? "place" : "places"}`

/**
 * The "Used by" row's shape: every place that points here, in the
 * registry's order, each with what it is and where it walks. `shown` is the
 * first `cap` (named by the caller), `folded` the rest — one press opens
 * them all — and `count` is every place, which is what the row says first.
 */
export function used_by_shape(refs = [], cap = NAME_CAP) {
	const places = dedup_places(dedup_sources(refs).map(place_of))
	return {
		count: places.length,
		shown: places.slice(0, cap),
		folded: places.slice(cap),
	}
}

/**
 * The notes a conscience line names: chunk claims up to `cap` (their ids —
 * the caller fetches titles), everything else — past the cap, or another
 * service's — counted into `more`. The delete ask's own question: it says
 * "notes", so a chat is a voice it counts and never names.
 */
export function named_notes(refs = [], cap = NAME_CAP) {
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
	const { named, more } = named_notes(Object.values(refs_by_id).flat(), cap)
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
