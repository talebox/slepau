/**
 * Albums (docs/anchor.md, wave 2c) — notes surfaced as galleries, as pure
 * shapes kept out of the component so `node --test` can hold them without
 * a DOM (like `attic.js` and `refs.js`).
 *
 * An album is not a new data type: it is a note with a title, the marker
 * line below, and media embeds — the product-page mechanic zarci already
 * uses. Only notes the "New album" flow makes count: a note that merely
 * embeds a photo is a note, not an album. The marker is a property line
 * (config/regex.toml `PROPERTY`, `^([a-z0-9_]+): (.*)$` — key `album`,
 * one space, value `v1`), so the notes side reads it like any other prop.
 *
 * The doors (all chunk's, all existing):
 * - `POST /chunk/search` (plain-text term, a quiet read) → up to 10 hits
 *   `{id, value, created, modified, props, …}`; `value` is a *preview*
 *   (10 lines / 200 chars), so a big album's embeds are cut off in it
 * - `GET /chunk/chunks/{id}` → the whole note `{id, value, owner, …}`
 * - `PUT /chunk/chunks` `{id?, value}` → 200 with an *empty* body — which
 *   is why `create_album` mints the id itself (an unknown id creates)
 */

/** The line that makes a note an album. `v1` so the shape can grow. */
export const MARKER = "album: v1"

/** The tool's route: the shelf, and `/albums/<note id>` for one album.
 * (The route def lives in Index.svelte.) */
export const ALBUMS_PATH = "/albums"
export const album_path = (id) => `${ALBUMS_PATH}/${id}`

// The shared proquint shape (config/regex.toml). Parcel inlines the env at
// build time; the fallback keeps `node --test` running without one — same
// pattern, spelled once there and once here.
const PROQUINT =
	process.env.REGEX_PROQUINT ?? "(?:_?[aioubdfghjklmnprstvz]{5})+"

// One regex for every embed kind — `(media/…)`, `(image/…)`, `(video/…)`,
// the same shapes `REGEX_MEDIA`/`REGEX_IMAGE`/`REGEX_VIDEO` match — so
// document order is simply match order.
const RE_EMBED = new RegExp(`\\((?:media|image|video)\\/(${PROQUINT})\\)`, "g")

/** Every media id a value embeds, in document order, repeats folded. */
export function embeds_of(value) {
	const seen = new Set()
	const out = []
	for (const m of (value ?? "").matchAll(RE_EMBED)) {
		if (!seen.has(m[1])) {
			seen.add(m[1])
			out.push(m[1])
		}
	}
	return out
}

/**
 * A value → `{title, ids, cover}`, or `null` when it isn't an album.
 *
 * Strict on purpose — all three or nothing: a `# Title` first line, the
 * marker on a line of its own, and at least one embed. A note that quotes
 * the marker mid-sentence stays a note.
 */
export function parse_album(value) {
	if (typeof value !== "string") return null
	const lines = value.split("\n")
	// The title is the first line's, cut where the notes' own title syntax
	// would cut it (`# Title -> parent` links the note under a parent).
	const title = /^# +(.+)$/.exec(lines[0] ?? "")?.[1]?.split(/[-=]>/)[0].trim()
	if (!title) return null
	if (!lines.some((l) => l.trim() === MARKER)) return null
	const ids = embeds_of(value)
	if (!ids.length) return null
	return { title, ids, cover: ids[0] }
}

/** The predicate: is this note one the "New album" flow made? */
export const is_album = (value) => parse_album(value) != null

/**
 * The name an album gets when nobody gave one — `clean_title`'s fallback,
 * and the name the room's own naming dialog opens with (`Room.svelte`),
 * so the field's default and the saved title cannot drift.
 */
export const ALBUM_FALLBACK = "New album"

/**
 * A title that survives as the note's first line: no newlines, and none
 * of the characters the title syntax reads as structure (`=`, `>` — a
 * stray `->` would file the album under a parent).
 */
const clean_title = (title) =>
	(title ?? "")
		.split(/[-=]>/)[0]
		.replace(/[\n=>]+/g, " ")
		.replace(/\s+/g, " ")
		.trim()
		.replace(/[-\s]+$/, "") || ALBUM_FALLBACK

/** `title + ids` → the note value the "New album" flow saves. */
export function build_album(title, ids = []) {
	const embeds = embeds_of(ids.map((id) => `(media/${id})`).join("\n"))
	return `# ${clean_title(title)}\n${MARKER}\n\n${embeds
		.map((id) => `(media/${id})`)
		.join("\n")}\n`
}

/**
 * **An album as a reel** (`docs/vidni.md` §7.12) — what the corner act casts
 * when the person is in an album, and the owner's own answer: *"id say the
 * album if the user is in an album (kurji view) if he's on a single image on
 * the inspector then a single still"*.
 *
 * The session's items carry **ids only**: the kind is a hint (§4), a record's
 * own probe is the truth, and an album may hold a picture, a film and a song —
 * each drawn on its own channel as the reel reaches it. `null` when there is no
 * album or nothing in it to show.
 */
export function reel_of(album) {
	const ids = Array.isArray(album?.ids) ? album.ids.filter(Boolean) : []
	if (!album?.id || !ids.length) return null
	return {
		id: `reel:${album.id}`,
		kind: "reel",
		key: `album:${album.id}`,
		title: album.title ?? "",
		items: ids.map((id) => ({ id })),
		index: 0,
	}
}

// A fresh 32-bit note id in the node's own alphabet (`babab_dabab`) —
// the same mint chunk's store uses, here because the create door's reply
// carries no id back.
const QUINT_C = "bdfghjklmnprstvz"
const QUINT_V = "aiou"
const quint16 = (n) =>
	QUINT_C[(n >> 12) & 15] +
	QUINT_V[(n >> 10) & 3] +
	QUINT_C[(n >> 6) & 15] +
	QUINT_V[(n >> 4) & 3] +
	QUINT_C[n & 15]
export const mint_id = () => {
	const b = new Uint16Array(2)
	crypto.getRandomValues(b)
	return `${quint16(b[0])}_${quint16(b[1])}`
}

// The network layer, loaded only when a helper is actually called: this
// module runs under plain `node --test`, where the `@utils` alias (and the
// stores `@utils/network` pulls in) don't resolve.
const net = () => import("@utils/network")

/**
 * The shelf: search for the marker line, then read each hit whole — the
 * search preview cuts a big album's embeds off, and the strict predicate
 * wants the real value anyway. A note that vanished between the search
 * and the read just drops off the shelf; newest work comes first.
 * (The search door answers at most 10 notes — the shelf's reach, today.)
 */
export async function list_albums() {
	const { fetchJson } = await net()
	const hits = await fetchJson("/chunk/search", {
		body: `^${MARKER}$`,
		quiet: true,
		headers: { "content-type": "text/plain" },
	}).then((v) => v.json())
	hits.sort((a, b) => (b.modified ?? 0) - (a.modified ?? 0))
	const albums = await Promise.all(
		hits.map((h) => read_album(h.id).catch(() => null))
	)
	return albums.filter(Boolean)
}

/** One album, whole: `{id, title, ids, cover}` — or `null` when the note
 * isn't an album (rejects when it's gone). */
export async function read_album(id) {
	const { fetchE } = await net()
	const note = await fetchE(`/chunk/chunks/${id}`).then((v) => v.json())
	const album = parse_album(note.value)
	return album && { id: note.id, ...album }
}

/**
 * The "New album" flow: builds the value, saves it, answers the new id.
 *
 * The save door's reply is empty, so the id is minted here — and since a
 * save under a taken id *edits* that note, each candidate is asked about
 * first: a not-found answer means the id is free.
 */
export async function create_album(title, ids) {
	const { fetchE, fetchJson } = await net()
	let id
	for (let i = 0; i < 3 && !id; i++) {
		const candidate = mint_id()
		const taken = await fetchE(`/chunk/chunks/${candidate}`).then(
			() => true,
			() => false
		)
		if (!taken) id = candidate
	}
	if (!id) throw "Couldn't start the album, try again."
	await fetchJson("/chunk/chunks", {
		method: "PUT",
		body: { id, value: build_album(title, ids) },
	})
	return id
}
