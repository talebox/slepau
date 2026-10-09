/**
 * What kurji says a record is — one door, and its cache.
 *
 * The tree keeps no mime and the name is the uploader's word, so the box that
 * holds a file answers for it (`types.rs`'s `Attachment`: "what a file *is*
 * comes from the box that holds it"). The cheapest honest ask is the record's
 * own `HEAD`, and `?raw=true` is the *right* one of the two spellings: it is
 * the bytes the uploader sent, so the content type is the record's own — a gif
 * reports `image/gif`, where the bare URL's default artifact is a still webp —
 * the length is the file's own, and no planner rung is queued behind it. The
 * same door is what the box itself knocks on for an attachment's type
 * (`slepau/tavla/src/attachments.rs`'s `Resolver::head`).
 *
 * **One file this door cannot type is an svg**: it is text, so nothing
 * magic-byte reads it, and the answer is `text/plain` (kurji's own read of an
 * untyped file is a sniff, `slepau/kurji/src/ends.rs`). A *chart* is therefore
 * never recognised here — the call that drew it says so
 * (`lib/work.js::chart_ids_of`, `charts.test.js`), and the chat inlines it from
 * there.
 *
 * A record renders in many messages, so the answer is kept by id for the
 * session; a *refusal* is kept too — a box that is down, or a record since
 * deleted, is not re-asked per message, and the band falls back to the name
 * where it stands.
 */
import { writable } from "svelte/store"

import { media_url, raw_url } from "./media.js"
import { sides_of } from "./sizes.js"

/** `HEAD` on the record's own bytes: its type, its length, its drawn shape, a
 *  pdf's pages. */
export async function probe(id) {
	const res = await fetch(raw_url(media_url(id)), { method: "HEAD" })
	if (!res.ok) throw new Error(`${res.status}`)
	const type = (res.headers.get("content-type") ?? "").split(";")[0].trim().toLowerCase()
	return {
		type,
		size: Number(res.headers.get("content-length")) || undefined,
		pages: Number(res.headers.get("x-doc-pages")) || undefined,
		w: Number(res.headers.get("x-media-width")) || undefined,
		h: Number(res.headers.get("x-media-height")) || undefined,
	}
}

/**
 * **The shape the box's own answer carries** — `x-media-width`/`-height`,
 * measured off the record's probe (`db::probe`) — or `null` where the box
 * measured nothing (a legacy row, a codec nobody opened, a refusal).
 *
 * This is what a picture's box is reserved from *before its bytes*, on any
 * device: the box owns the record's shape, so a fresh browser need learn
 * nothing to hold the column still. `lib/sizes.js` is only the fallback for a
 * shape nothing knows (a chart that is not a record, a box that is down).
 *
 * The pair itself is the one shape rule ([`lib/sizes.js::sides_of`]): both
 * sides finite and positive, or no shape.
 */
export function dims_of(known) {
	if (!known || known.failed) return null
	return sides_of(known)
}

/**
 * The cache. `head` is injected so the asks can be counted without a box
 * (`kinds.test.js`) — the one thing about this module worth holding to.
 */
export function create_kinds(head = probe) {
	/** `id → {type, size, pages}`, or `{failed: true}` for a record nobody answered for. */
	const kinds$ = writable({})
	/** Ids already on their way, so a burst of messages asks once. */
	const asked = new Set()

	function want(id) {
		if (!id || asked.has(id)) return
		asked.add(id)
		head(id).then(
			(known) => kinds$.update((all) => ({ ...all, [id]: known })),
			() => kinds$.update((all) => ({ ...all, [id]: { failed: true } })),
		)
	}

	return { kinds$, want }
}

/** One door, one cache, for the whole island: the same record rides many messages. */
export const kinds = create_kinds()
