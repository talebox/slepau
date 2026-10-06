/**
 * **The editor's address** (`docs/notes.md`, "The touch editor"): the query
 * the note editor lives at, and the watcher that keeps the address bar and
 * the open editor saying the same thing.
 *
 * The editor is an **overlay**, not a route: it is mounted across every screen
 * (`pages/Views.svelte`) and opened by setting `editing_id$` (`store.js`).
 * That is why its address is a **query on the page you are already on** —
 * `?edit=<id>` — and not a path. chunk already holds that a query landing on
 * the same pathname is the same page (`route.js`'s `owes_reset`), so writing
 * it neither resets the well's scroll nor remounts the page under the overlay.
 * A path could not carry it: the editor also opens from the well's root
 * (`/well/`, a card's left half), where the path names no note, while
 * `/well/<id>` is the note's own page and means something else. The query
 * means the same on both, and a reload of `/well/?edit=<id>` comes back with
 * the well **and** the editor open on that note.
 *
 * Opening and closing are **moves** — a `pushState` each — so Back closes the
 * editor and lands where the reader was, and Forward reopens it. A `replace`
 * would hide the tap from Back, and tapping a card's half is a real move the
 * reader expects Back to undo.
 *
 * Pure and DOM-free, like `route.js`: the history and the store are
 * parameters, so `edit_url.test.js` drives the rule against fakes — the only
 * way a Back button gets checked without a browser.
 */

/** The query key the editor's id rides under. */
export const EDIT_KEY = "edit"

/**
 * `config/regex.toml`'s PROQUINT — one or more quints — inlined by Parcel and
 * spelled here with the same fallback `kurji/albums.js` keeps, so `node
 * --test` runs without the env. A **note is `Proquint<u32>`**: two quints
 * joined by one underscore (`babab_dabab`), which is what `store.js`'s
 * `mint_id` writes and what `@utils/resolve`'s `kind_of` calls "note".
 */
const PROQUINT = process.env.REGEX_PROQUINT ?? "(?:_?[aioubdfghjklmnprstvz]{5})+"
const PROQUINT_ONE = new RegExp(`^${PROQUINT}$`)

/** Is `value` a note's id — `Proquint<u32>`, `babab_dabab`? */
export const note_id = (value) =>
	typeof value === "string" &&
	PROQUINT_ONE.test(value) &&
	value.split("_").length === 2
		? value
		: undefined

/** The id a `search` string names under `edit`, or nothing. */
export function id_of(search) {
	for (const part of String(search ?? "").replace(/^\?/, "").split("&")) {
		const eq = part.indexOf("=")
		if (eq < 0 || part.slice(0, eq) !== EDIT_KEY) continue
		return note_id(part.slice(eq + 1))
	}
	return undefined
}

/**
 * `search` with its `edit=` replaced by `id` — or removed when `id` is
 * nothing — keeping every other parameter as it was. Returns `""` for an
 * empty search, so `url_for` never leaves a dangling `?`.
 */
export function search_with(search, id) {
	const kept = String(search ?? "")
		.replace(/^\?/, "")
		.split("&")
		.filter((part) => part && part.split("=")[0] !== EDIT_KEY)
	if (id) kept.push(`${EDIT_KEY}=${id}`)
	return kept.length ? `?${kept.join("&")}` : ""
}

/** The URL that shows `id` on `pathname`+`search`: the same page, query said. */
export const url_for = (pathname, search, id) =>
	`${pathname ?? ""}${search_with(search, id)}`

/** Does `location`'s query name `id`? */
export const names = (location, id) => id_of(location?.search) === id

/**
 * Keep the address bar and the open editor saying the same thing, for the
 * island's life. Returns the unlistener, for `onDestroy`.
 *
 * Two directions, each idempotent — which is what stops them fighting:
 *
 *   the URL says    a boot or a Back/Forward that names a note opens it, and
 *                   one that names none closes it. The reader's own move is
 *                   read, never answered with a push of its own.
 *   the store says  opening a note, or opening another, or closing one
 *                   (`editing_id$`) is a move: when the URL no longer names
 *                   the id, it follows with a push, so Back undoes it and
 *                   Forward redoes it.
 *
 * `history` is `routing`'s `globalHistory`; `editing_id$` is `store.js`'s
 * store — real in the app, a fake in the cell.
 */
export function watch_edit_url(history, editing_id$) {
	let store_id
	// The URL speaks first: read it at boot (no listener has fired yet) and on
	// every move after. What it sets is the id it names, so the follow below
	// sees agreement and pushes nothing back.
	const from_url = ({ location } = {}) => {
		const id = id_of(location?.search)
		if (id !== store_id) editing_id$.set(id)
	}
	const stop_listening = history.listen(from_url)
	from_url(history)

	// Then the store: a change the URL does not name is a move to make.
	const stop_following = editing_id$.subscribe((id) => {
		store_id = id
		if (names(history.location, id)) return
		history.navigate(
			url_for(history.location?.pathname, history.location?.search, id),
		)
	})
	return () => {
		stop_listening()
		stop_following()
	}
}
