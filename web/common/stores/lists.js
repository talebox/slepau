/**
 * **The list behind a bed** (`docs/vidni.md` §7.2) — what an index is and what
 * it is called, resolved by the service that owns the list and by nothing else.
 *
 * A row names a list (`{kind, source}`) and carries no catalogue: an album's
 * items are **rilti's shelf** (the box's own grouping, over kurji's audio rows),
 * a playlist's are **rilti's playlists**, and a reel's are **kurji's album
 * note** (`apps/kurji/albums.js::reel_of`'s `album:<id>`). One answer per list
 * per page: the promise is cached, so a bed that is watched for an hour asks
 * once, and two hands' screens on one page share it.
 *
 * **A cache is a copy, so something must be allowed to move it** (`docs/vidni.md`
 * §7.2). A list is the owner's — a playlist is edited, a reel's note is saved —
 * and the page can *see* the events that move one: a playlist change the page
 * itself wrote (`apps/rilti/lists.js::save`), a cast naming the list again, a
 * bed's list kind changing. Each of those says [`forget_list`] (or
 * [`forget_lists`]) and the next ask is a new question. **A failure is never
 * cached**: a read that was refused while offline is not an answer about the
 * list, and a page that kept it kept a bed dead until reload.
 *
 * **Both halves of the room need it** — the device to know which record an
 * index is, the hand to say `2 of 9` and to carry a list out with *take it with
 * me* — and neither owns it, so it lives here, beside the wire and under both:
 * a function both call, holding a cache both read.
 *
 * **The shelf is a seam** (`back_shelf`): rilti's shelf is a POST over
 * **kurji's** socket (`apps/rilti/shelf.js::load_shelf`), and a module that
 * imported that would drag kurji's socket — and chunk's — into every page that
 * merely draws a list's name, and into every test of the room. The app backs it
 * at boot (`@stores/screens`); a page that never backs it resolves no album,
 * while a playlist and a reel still ask their own owner. That is the same
 * bargain [`./wire.js`] makes: an owner is a call, never an import of somebody
 * else's socket.
 */
import { CHUNK } from "./resources/chunk.ts"
import { fetchJson } from "../utils/network.ts"
import { lists_of } from "../../apps/rilti/playlists.js"
import { parse_album } from "../../apps/kurji/albums.js"
import { subscribeTo } from "./wire.js"

/** **The shelf's reader**, backed by the app (`@stores/screens`) — see above. */
let shelf = null
export const back_shelf = (read) => {
	shelf = read
}

// ── the list behind a bed ────────────────────────────────────────────────
/**
 * **A list, resolved by its owner** (`docs/vidni.md` §7.2) — what an index is
 * and what it is called. The row names a list (`{kind, source}`) and carries no
 * catalogue: an album's items are **rilti's shelf** (the box's own grouping, over
 * kurji's audio rows), a playlist's are **rilti's playlists**, and a reel's are
 * **kurji's album note** (`reel_of`'s `album:<id>`).
 *
 * One answer per list per page: the promise is cached, so a bed that is watched
 * for an hour asks once, and two hands' screens on one page share it. What may
 * never be cached is a *failure* — see [`items_of`] and [`forget_list`].
 */
const lists = new Map()

/** **The listeners a forgotten list wakes** — the per-device copies above a
 *  claim (`@stores/screens::held_lists`) and any surface that keeps a resolved
 *  list of its own. One event, one list of readers, so an invalidation cannot
 *  reach one mirror and miss another. */
const heard = new Set()

/** **Hear when a list is forgotten** — `fn(key)`, with the cache's own
 *  `kind:source` key. Returns the unsubscribe. */
export function watch_lists(fn) {
	heard.add(fn)
	return () => heard.delete(fn)
}

/** **Forget one list's answer** — the events that move it (`docs/vidni.md` §7.2):
 *  a playlist change this page wrote (`apps/rilti/lists.js::save`), a cast that
 *  names the list again (`@stores/screens::cast`), and a bed's list kind
 *  changing (the claim drops its own mirror in `open_claim`). The next
 *  [`items_of`] is a new question to the list's owner. */
export function forget_list(list) {
	const kind = String(list?.kind ?? "")
	const source = String(list?.source ?? "")
	if (!source) return
	forget(`${kind}:${source}`)
}

/** **Forget every list of one kind** (`"playlist"` after a playlist write), or
 *  every list at all when `kind` is empty. */
export function forget_lists(kind = "") {
	const prefix = String(kind ?? "")
	for (const key of [...lists.keys()])
		if (!prefix || key.startsWith(`${prefix}:`)) forget(key)
}

function forget(key) {
	lists.delete(key)
	for (const fn of [...heard]) fn(key)
}

export function items_of(list) {
	const kind = String(list?.kind ?? "")
	const source = String(list?.source ?? "")
	if (!source) return Promise.resolve(null)
	const key = `${kind}:${source}`
	if (!lists.has(key)) lists.set(key, ask(key, kind, source))
	return lists.get(key)
}

/** **The one read, and the one rule about caching it** (`docs/vidni.md` §7.2):
 *  an owner's answer is kept for the page's life; a **failure is not an answer**
 *  — a read that was refused (offline, a 5xx, a torn socket) says nothing about
 *  the list, so it is dropped and the next ask is a new one. A *null* answer
 *  (the owner says it has no such list) is dropped too: a list can be created
 *  or a note saved after the page asked, and a page-long "no" is a bed nobody
 *  can start until reload. */
async function ask(key, kind, source) {
	try {
		const list = await read_list(kind, source)
		if (!list) lists.delete(key)
		return list
	} catch {
		lists.delete(key)
		return null
	}
}

/** The list's own session shape (`session.js`), so `item_of`/`place_of`/`next_of`
 *  read it like any queue. */
async function read_list(kind, source) {
	if (kind === "reel") return reel_items(source)
	if (kind === "playlist") return playlist_items(source)
	return album_items(source)
}

/** **An album, by the shelf's key** — `["Artist", "Album"]` (the shelf's own
 *  spelling, `slepau/rilti/src/shelf.rs`). A page that never backed the shelf
 *  reader (a test's room, a page with no socket) resolves no album — not a throw
 *  from a socket nobody opened. */
async function album_items(source) {
	if (!shelf) return null
	const { albums } = await shelf()
	const album = (albums ?? []).find((one) => String(one?.key) === source)
	if (!album) return null
	return {
		kind: "album",
		key: source,
		title: String(album.title ?? ""),
		artist: String(album.artist ?? ""),
		items: (album.tracks ?? []).map((track) => ({
			id: String(track.id ?? ""),
			title: String(track.title ?? ""),
			artist: String(album.artist ?? ""),
			duration: Number(track.duration) || 0,
		})),
	}
}

/** **A playlist, by its id** — `playlist:<id>`, the same spelling the queue
 *  carries. Its stored rows are ids, so the words come from the facts door that
 *  draws the record (`@stores/facts`) rather than from here. */
async function playlist_items(source) {
	const id = source.startsWith("playlist:") ? source.slice("playlist:".length) : source
	const answer = await fetchJson("/rilti/playlists", { method: "GET", quiet: true }).then((r) => r.json())
	const list = lists_of(answer).find((one) => String(one?.id) === id)
	if (!list) return null
	return {
		kind: "playlist",
		key: source,
		title: String(list.name ?? ""),
		artist: "",
		items: (list.tracks ?? []).map((track) => ({ id: String(track ?? ""), title: "" })),
	}
}

/** **A reel, by the album note it was made from** — `album:<note id>`
 *  (`apps/kurji/albums.js::reel_of`), whose embeds are the slideshow. An item's
 *  kind is not stored: a reel may hold a picture, a film and a song, and each is
 *  drawn on the channel its own probe decides (§4). */
async function reel_items(source) {
	const id = source.startsWith("album:") ? source.slice("album:".length) : source
	const view = await note_of(id)
	const album = view ? parse_album(String(view.body ?? "")) : null
	if (!album) return null
	return {
		kind: "reel",
		key: source,
		title: String(album.title ?? ""),
		artist: "",
		items: (album.ids ?? []).map((one) => ({ id: String(one), title: "" })),
	}
}
/** One note's own view over chunk's socket (`chunks/{id}`: `props.title` and
 *  `body`, never a text to parse). `null` when the box refuses it, and a
 *  timeout so a reading screen is never stuck on a note that will not come.
 *  Read by both halves: the device draws a note (`screen.js::truth_of`) and a
 *  reel's items come from one (`reel_items` above). */
export function note_of(id) {
	return new Promise((resolve) => {
		let done = false
		let stop = () => {}
		let timer = 0
		const finish = (view) => {
			if (done) return
			done = true
			clearTimeout(timer)
			stop()
			resolve(view)
		}
		const sub = subscribeTo(CHUNK.note(id), { init_with: undefined })
		stop = sub.subscribe((view) => {
			if (view !== undefined) finish(view)
		})
		timer = setTimeout(() => finish(null), 5000)
	})
}
