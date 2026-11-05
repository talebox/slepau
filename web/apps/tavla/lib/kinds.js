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
 * session; **a refusal is kept only when it is the box's own word about the
 * record** (a record since deleted, one it may not serve). *Nothing answered*
 * — a phone with no address for the host, the core's own `503 Offline`, a
 * `5xx` — is not a verdict and leaves the id re-askable on the no-box cadence
 * (`common/utils/backoff.js`), so a blip costs a picture a beat, not the
 * session (`final`).
 */
import { writable } from "svelte/store"

import { make_no_box } from "../../../common/utils/backoff.js"
import { media_url, raw_url } from "./media.js"
import { sides_of } from "./sizes.js"

/** `HEAD` on the record's own bytes: its type, its length, its drawn shape, a
 *  pdf's pages. A refusal carries the answer's `status` and `statusText`, which
 *  is what tells "gone" from "nothing answered" ([`final`]). */
export async function probe(id) {
	const res = await fetch(raw_url(media_url(id)), { method: "HEAD" })
	if (!res.ok)
		throw Object.assign(new Error(`${res.status}${res.statusText ? ` ${res.statusText}` : ""}`), {
			status: res.status,
			statusText: res.statusText,
		})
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
 * **Is this refusal the box's own word about the record — answered, and
 * final?** A `4xx` about the record is: it is gone (`404`, `410`), it is not
 * ours to read (`403`), it is not a thing we can render (`415`, `422`).
 *
 * Everything else is **"nothing answered yet"**, and a blip is not a verdict:
 * a transport failure (no `status` at all — DNS, a bridge that threw, the
 * phone's *No address associated with hostname*), the core's own fabricated
 * `503` (`@utils/network`'s `is_offline`/`core_offline`: status `503`,
 * statusText `Offline` — two of its three facts, the third being a body a
 * `HEAD` has not got to read), any `5xx`, and a `408`/`429` — a door saying
 * "not now", never "no".
 */
export function final(e) {
	const status = Number(e?.status)
	return (
		Number.isFinite(status) &&
		status >= 400 &&
		status < 500 &&
		status !== 408 &&
		status !== 429
	)
}

/**
 * The cache. `head` is injected so the asks can be counted without a box
 * (`kinds.test.js`) — the one thing about this module worth holding to — and
 * so are the clock and its timer, so a cell can hold still the waits a
 * `node --test` run must not sit through.
 */
export function create_kinds(
	head = probe,
	{ now = Date.now, later = (fn, ms) => setTimeout(fn, ms) } = {},
) {
	/** `id → {type, size, pages}`, or `{failed: true}` for a record the box
	 *  itself said no to. */
	const kinds$ = writable({})
	/** Ids already asked — or on the clock for the next ask — so a burst of
	 *  messages asks once. */
	const asked = new Set()

	/** One no-box clock per record (`common/utils/backoff.js`): *this* record's
	 *  consecutive misses, not its neighbours' — a message of eight pictures that
	 *  met a dead wire retries all eight on the first wait, and each slows only
	 *  for its own misses. */
	const clocks = new Map()

	function ask(id) {
		head(id).then(
			(known) => {
				clocks.delete(id)
				kinds$.update((all) => ({ ...all, [id]: known }))
			},
			(e) => {
				if (final(e)) {
					clocks.delete(id)
					kinds$.update((all) => ({ ...all, [id]: { failed: true } }))
					return
				}
				// Nothing answered: ask again on the cadence, 2 s → 5 → 15 → 30.
				// An answer — or the box's own word — drops the clock, so a box that
				// came back is not still serving the wait its absence earned.
				const clock = clocks.get(id) ?? make_no_box(now)
				clocks.set(id, clock)
				later(() => ask(id), clock.refused())
			},
		)
	}

	function want(id) {
		if (!id || asked.has(id)) return
		asked.add(id)
		ask(id)
	}

	return { kinds$, want }
}

/** One door, one cache, for the whole island: the same record rides many messages. */
export const kinds = create_kinds()
