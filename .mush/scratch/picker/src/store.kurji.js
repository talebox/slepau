/**
 * **The harness's fake kurji store** — `apps/kurji/store.js`, replaced in the
 * tree copy only. The two components that reach it (`apps/kurji/Media.svelte`
 * and the picker's `MediaList.svelte`, and the old `AllSelectable.svelte` in
 * the before tree) name these exports:
 *
 *   Media.svelte        make_query, query_from_uri     (real, pure — copied)
 *   MediaList.svelte    db, home_id$, views$
 *   AllSelectable.svelte db, home_id$
 *
 * The real store is a façade over a socket, a snapshot cache and four device
 * rules. None of that is what this harness measures, so the whole wire is
 * replaced — but the **shape of the wire is kept honest**, because the shape
 * is what the picker's rules are written against (`picker.js::accepts/land`):
 *
 * - one writable **per resource string** (the socket keeps one subscription
 *   per resource and a reply lands on it whichever ask it answers);
 * - the first subscriber delivers the seeded first page — the ask it carries,
 *   or `{limit:30}` when it carries none (`subscribeTo`'s own lazy default);
 * - `db.send` answers ~150 ms later, on the same resource;
 * - the listing door greps **lowercased substrings over the name and the id**
 *   (`slepau/kurji/src/db/view.rs::cut_of`), which is why `akelake_edit.png`
 *   is in a `lake` answer and `lak3_sunset.png` is not;
 * - a query of `boom` is refused through `on_err`, the way the door's own
 *   refusal reaches `MediaList.svelte::ask`.
 */
import { derived, writable } from "svelte/store"
import { RECORDS, VIEWS, slice_for } from "./fixture.js"

export const views$ = writable(VIEWS)
export const home_id$ = derived(views$, (list) => (list ?? []).find((v) => v?.root === true)?.id)

// ── the pure query encoding, verbatim from the real store ────────────────
const query_to_uri = (query) =>
	typeof query === "object"
		? (Object.entries(query).length ? "?" : "") +
			Object.entries(query)
				.filter(([k, v]) => k && v)
				.map(([k, v]) => encodeURIComponent(k) + "=" + encodeURIComponent(v))
				.join("&")
		: query

export const query_from_uri = (query) =>
	typeof query === "string"
		? Object.fromEntries(
				query
					.replace(/^\?/, "")
					.split("&")
					.map((v) => {
						v = v.split("=")
						return [decodeURIComponent(v[0]), decodeURIComponent(v[1])]
					})
					.filter(([k, v]) => k && v)
			)
		: query

export const make_query = (query) => query_to_uri(query_from_uri(query ?? ""))

// ── the listing door ────────────────────────────────────────────────────
const PAGE = 30

/** The box's own cut, **as the box writes it** (`slepau/kurji/src/socket.rs`):
 *
 *     Sieve { search: query.search.as_deref().map(str::to_lowercase) }
 *     … m.name.to_lowercase().contains(s) || m.id.to_quint().contains(s)
 *
 * — **both sides folded**, so `lake` and `Lake` are the same question, the
 *  name is a lowercased *substring* (not a word rule), and `akelake_edit.png`
 *  is in the answer while `lak3_sunset.png` is not. A search shot is only worth
 *  taking if it answers with the rule the box really has. */
function cut_of(resource, search) {
	const id = /^views\/([^/]+)\/paged$/.exec(String(resource ?? ""))?.[1]
	if (!id) return []
	const slice = slice_for(id)
	const words = String(search ?? "").trim().toLowerCase()
	if (!words) return slice
	return slice.filter(
		(r) => String(r.name ?? "").toLowerCase().includes(words) || String(r.id).includes(words)
	)
}

/** One page of it: no cursor is the question's first page (which replaces the
 *  list), a cursor steps from the record it names. */
function page_for(resource, ask = {}) {
	const all = cut_of(resource, ask.search)
	const limit = Number(ask.limit) > 0 ? Number(ask.limit) : PAGE
	const search = ask.search ? { search: ask.search } : {}
	if (ask.cursor?.after) {
		const i = all.findIndex((r) => r.id === ask.cursor.after)
		const data = i < 0 ? [] : all.slice(i + 1, i + 1 + limit)
		return { query: { cursor: ask.cursor, ...search, limit }, data, complete: true }
	}
	return { query: { ...search, limit }, data: all.slice(0, limit), complete: true }
}

// One subscription per resource string, exactly as the socket keeps it.
const buckets = new Map()
const bucket = (resource) => {
	const key = String(resource)
	if (!buckets.has(key)) buckets.set(key, writable(null))
	return buckets.get(key)
}
const seeded = new Set()

const parse = (value, fallback) => {
	if (typeof value !== "string") return fallback
	try {
		return JSON.parse(value) ?? fallback
	} catch {
		return fallback
	}
}

export const db = {
	subscribeTo(resource, { value } = {}) {
		const b = bucket(resource)
		return {
			subscribe(run) {
				const un = b.subscribe(run)
				if (!seeded.has(String(resource))) {
					seeded.add(String(resource))
					// The first ask is the caller's own (`MediaList.svelte::open`),
					// and a bare subscription takes the door's default page.
					setTimeout(() => b.set(page_for(resource, parse(value, { limit: PAGE }))), 40)
				}
				return un
			},
		}
	},
	send({ resource, value }, on_ok, on_err) {
		const ask = parse(value, {})
		const words = String(ask.search ?? "").trim().toLowerCase()
		setTimeout(() => {
			if (words === "boom") {
				// The door's own refusal, as a sentence (never silence).
				on_err?.("The listing door refused: 429 — come back in 5 s.")
				return
			}
			bucket(resource).set(page_for(resource, ask))
			on_ok?.()
		}, 150)
	},
	maybe_request_views() {},
	maybe_refresh_snapshot() {},
}
