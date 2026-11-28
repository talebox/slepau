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
 * **A list has a sleeve, and it is a record's id.** An album's is the shelf's own
 * `Album::cover` (`slepau/rilti/src/shelf.rs:59-71`), a playlist's its first
 * record's album (`apps/rilti/playlists.js::cover_of`), a reel's its first slide
 * (`apps/kurji/albums.js::parse_album`'s `cover`). Each owner already names it;
 * [`list_cover_of`] is the one place it becomes an element's URL.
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
import { get, writable } from "svelte/store"
import { CHUNK } from "./resources/chunk.ts"
import { fetchJson } from "../utils/network.ts"
import { poster_at } from "../utils/media.js"
import { cover_of, lists_of } from "../../apps/rilti/playlists.js"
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

/** **The listeners a forgotten list wakes** — the bar's bed cache
 *  (`@stores/bar::watch_lists`) and any surface that keeps a resolved list of
 *  its own. One event, one list of readers, so an invalidation cannot reach one
 *  mirror and miss another. */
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
	// **a sleeve is the list's too** — a playlist that gained a picture, or lost the
	// track whose album had one, must not keep the one this page drew. The key is
	// *deleted*, never blanked: a blank in [`list_covers$`] is an answer, and
	// [`list_cover_of`] would read it as this list's for the page's life
	if (get(list_covers$).has(key))
		list_covers$.update((map) => {
			const next = new Map(map)
			next.delete(key)
			return next
		})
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
		// **the album's own picture, kept** (`shelf.rs`'s `Album::cover`: the first
		// track by filename that carries one). This field arrived from the shelf and
		// was dropped here, so every sleeve downstream had to re-derive the album's
		// art from its tracks — and a room's row could not derive it at all
		cover: String(album.cover ?? ""),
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
	// **a playlist's sleeve is the album of the first record it still names** —
	// `cover_of`'s fold, the same one the Playlists tab draws, so the room's row and
	// rilti's rail cannot wear two pictures for one list. The shelf is the only
	// thing that maps a record id to its album, so a page that never backed it
	// (`back_shelf`) has no sleeve for a playlist while its *items* still read: the
	// items are rilti's own POST.
	//
	// **A shelf that fails is not a playlist that fails**: the sleeve is decoration,
	// the items are the bed — [`shelf_for_cover`] swallows the shelf's refusal, and
	// that is the one failure this file is allowed to swallow (a *list's* refused
	// read is dropped, never answered — [`ask`], and `room_lists.test.js` pins it).
	const read = shelf ? await shelf_for_cover() : null
	return {
		kind: "playlist",
		key: source,
		title: String(list.name ?? ""),
		artist: "",
		cover: String(cover_of(list, read?.albums, read?.rows) ?? ""),
		items: (list.tracks ?? []).map((track) => ({ id: String(track ?? ""), title: "" })),
	}
}

/** **The shelf, for a sleeve's sake** — `null` when it cannot answer. A playlist's
 *  picture is an album's, so a page that never backed the shelf reader has none;
 *  so does a shelf the box refused, and neither is a reason to lose the list. */
const shelf_for_cover = () =>
	shelf().then(
		(one) => one,
		() => null,
	)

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
		// **a reel's sleeve is its first slide** (`parse_album`'s own `cover`, its
		// `ids[0]`): the note names the records it holds, and the first is the one a
		// person sees — the same picture the device draws for a pinned reel
		// (`screen.js:1455-1475`'s `item_of(list, 0)`)
		cover: String(album.cover ?? ""),
		items: (album.ids ?? []).map((one) => ({ id: String(one), title: "" })),
	}
}

// ── a list's sleeve ──────────────────────────────────────────────────────
/**
 * **Every list's sleeve, per list, for the page's life** — `kind:source` → the
 * record's poster URL, `""` for a list with no picture. The same key
 * [`items_of`] caches by, so the sleeve and the items can never be two lists.
 *
 * **`""` is an answer, and it is also the ask's own reservation.** A room's row
 * repaints on every turn of its one-second clock, so a cache that forgot a blank
 * would be a fetch per second. The first call writes `""` and starts the read;
 * every call after it — a repaint, a second screen resting on the same album —
 * reads that blank and asks nothing. A landing writes the URL over it.
 *
 * **A failure keeps the blank too**, and that is where this parts from
 * [`items_of`]: a list the page could not read is a bed nobody can start, so it
 * is asked again; a *sleeve* is decoration, and a row that asks every second
 * because a box is offline is worse than a row with no picture.
 * [`forget_list`] is what clears either.
 */
export const list_covers$ = writable(new Map())

/**
 * **The sleeve of a list**, read from the cache and never from the wire: `""`
 * while the ask is out, `""` for a list with no picture, the URL once it lands.
 * Never a second ask — see [`list_covers$`] for why the blank is kept.
 *
 * `seen` is the caller's own copy of [`list_covers$`] (`$list_covers$` in a
 * component). Svelte re-runs a `{@const}` on the names it mentions, so a fold
 * handed the map repaints the moment an answer lands — and a fold that is not
 * is only ever right on a repaint something else caused.
 */
export function list_cover_of(list, seen = get(list_covers$)) {
	const key = cover_key_of(list)
	if (!key) return ""
	if (seen.has(key)) return seen.get(key)
	list_covers$.update((map) => new Map(map).set(key, ""))
	read_cover(list).then((url) => list_covers$.update((map) => new Map(map).set(key, url)))
	return ""
}

/** the cache's key — the one [`forget_list`] clears, spelled once */
const cover_key_of = (list) => {
	const source = String(list?.source ?? "")
	return source ? `${String(list?.kind ?? "")}:${source}` : ""
}

/** **The record a list's sleeve is drawn from, joined into a URL** — the list's
 *  own read (never a second catalogue), and `@utils/media::poster_at`, which is
 *  the one place a record's id and its ladder's key become a path. `""` for a
 *  list with no record to draw: nothing is asked of a door that can only refuse
 *  (`poster_at` is `""` without an id, as `cue_read.js::poster_of`'s gate says). */
async function read_cover(list) {
	const items = await items_of(list)
	return poster_at(String(items?.cover ?? ""))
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
