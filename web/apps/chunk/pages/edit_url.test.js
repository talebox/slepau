/**
 * **The editor's address, held without a browser** (`edit_url.js`): the query
 * a note's editor lives at, and the two-way watcher that keeps it and
 * `editing_id$` saying the same thing.
 *
 * The history is a fake in the shape `routing/history.js` presents — a
 * location, listeners, and a `navigate` that moves the URL before the
 * listeners hear it — so a Back button is a function call (`pop`) and "did it
 * push a URL back onto the reader's move?" is a countable fact. The store is
 * the real `svelte/store` `writable`, because that is what `store.js` exports
 * and the subscription's immediate call is half the rule. One cell wires the
 * scroller's own watcher (`../route.js`) in beside this one, which is how the
 * "a query on the same pathname is the same page" rule gets checked for the
 * editor's address specifically.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { writable, get } from "svelte/store"

import { watch_scroller } from "../route.js"
import {
	EDIT_KEY,
	id_of,
	names,
	note_id,
	search_with,
	url_for,
	watch_edit_url,
} from "./edit_url.js"

/**
 * As much of `routing/history.js` as these rules ask of one: a location,
 * listeners, a `navigate` that pushes then announces (`PUSH`), and a `pop`
 * that moves the URL the way Back does and announces it (`POP`). `pushes`
 * records what the code under test wrote, so "it fought Back" is visible.
 */
function fake_history(path = "/well/", search = "") {
	const listeners = []
	const history = {
		location: { pathname: path, search },
		pushes: [],
		listen: (fn) => {
			listeners.push(fn)
			return () => listeners.splice(listeners.indexOf(fn), 1)
		},
		navigate: (to, { replace = false } = {}) => {
			const [pathname, rest = ""] = to.split("?")
			history.location = { pathname, search: rest ? `?${rest}` : "" }
			history.pushes.push({ to, replace })
			for (const fn of [...listeners])
				fn({ location: history.location, action: replace ? "REPLACE" : "PUSH" })
		},
		pop: (to) => {
			const [pathname, rest = ""] = to.split("?")
			history.location = { pathname, search: rest ? `?${rest}` : "" }
			for (const fn of [...listeners])
				fn({ location: history.location, action: "POP" })
		},
	}
	return history
}

const A = "babab_dabab"
const B = "dabab_babab"

// ── The address: the key, the id's shape, and the rest kept ───────────────

test("an id is a note's shape, and only a note's", () => {
	assert.equal(EDIT_KEY, "edit")
	assert.equal(note_id(A), A)
	assert.equal(note_id("babab"), undefined, "one quint is no note")
	assert.equal(note_id("babab_dabab_babab_dabab"), undefined, "four is media")
	assert.equal(note_id(""), undefined)
	assert.equal(note_id("nope"), undefined)
})

test("the query is read, and written with its neighbours kept", () => {
	assert.equal(id_of("?edit=" + A), A)
	assert.equal(id_of("?page=2&edit=" + A), A)
	assert.equal(id_of("?edit=nope"), undefined, "a non-note id is no editor")
	assert.equal(id_of(""), undefined)
	assert.equal(id_of(undefined), undefined)

	assert.equal(search_with("?edit=" + A, undefined), "")
	assert.equal(search_with("?page=2&edit=" + A, undefined), "?page=2")
	assert.equal(search_with("?page=2&edit=" + A, B), "?page=2&edit=" + B)
	assert.equal(search_with("?editor=1", A), "?editor=1&edit=" + A, "a key is a key")
	assert.equal(url_for("/well/", "?page=2", A), "/well/?page=2&edit=" + A)
	assert.equal(url_for("/well/", "", undefined), "/well/")

	assert.ok(names({ search: "?edit=" + A }, A))
	assert.ok(!names({ search: "" }, A))
	assert.ok(names({ search: "" }, undefined), "nothing names nothing")
})

// ── The boot read ─────────────────────────────────────────────────────────

test("a URL that names a note opens it at boot, and writes nothing", () => {
	const history = fake_history("/well/", "?edit=" + A)
	const editing_id$ = writable()
	watch_edit_url(history, editing_id$)
	assert.equal(get(editing_id$), A, "the query opened the editor")
	assert.deepEqual(history.pushes, [], "reading the URL is not a move")

	const none = writable()
	watch_edit_url(fake_history("/well/"), none)
	assert.equal(get(none), undefined, "no query, no editor")

	const junk = writable()
	watch_edit_url(fake_history("/well/", "?edit=nope"), junk)
	assert.equal(get(junk), undefined, "a query that is not a note is ignored")
})

// ── The open push ─────────────────────────────────────────────────────────

test("opening a note moves the URL onto the page you were on", () => {
	const history = fake_history("/well/", "")
	const editing_id$ = writable()
	watch_edit_url(history, editing_id$)

	editing_id$.set(A)
	assert.deepEqual(history.pushes, [{ to: "/well/?edit=" + A, replace: false }])
	assert.equal(history.location.pathname, "/well/", "the same page")
	assert.equal(id_of(history.location.search), A, "…named by its query")

	editing_id$.set(B)
	assert.deepEqual(history.pushes[1], { to: "/well/?edit=" + B, replace: false })
	assert.equal(id_of(history.location.search), B, "another note replaces the query")
})

// ── The close ─────────────────────────────────────────────────────────────

test("closing removes the query, and keeps the rest of it", () => {
	const history = fake_history("/well/", "?edit=" + A)
	const editing_id$ = writable()
	watch_edit_url(history, editing_id$)

	editing_id$.set(undefined)
	assert.deepEqual(history.pushes, [{ to: "/well/", replace: false }])
	assert.equal(history.location.search, "")

	const paged = fake_history("/notes/", "?page=2&edit=" + A)
	const other = writable()
	watch_edit_url(paged, other)
	other.set(undefined)
	assert.deepEqual(paged.pushes, [{ to: "/notes/?page=2", replace: false }])
})

// ── The one that matters: the same pathname is the same page ──────────────

test("the editor's query is the same page — opening it resets nothing", () => {
	const history = fake_history("/well/", "")
	const box = { scrollTop: 0 }
	watch_scroller(history, () => box)
	const editing_id$ = writable()
	watch_edit_url(history, editing_id$)

	box.scrollTop = 800 // read down the well
	editing_id$.set(A)
	assert.equal(id_of(history.location.search), A, "the URL named the note")
	assert.equal(box.scrollTop, 800, "…without taking the reader's place away")
	// And a reload of that URL comes back on the well, editor open.
	const reload = fake_history("/well/", "?edit=" + A)
	const store = writable()
	watch_edit_url(reload, store)
	assert.equal(get(store), A, "a reload reopens the editor")
	assert.deepEqual(reload.pushes, [], "…from the URL alone")

	// The scroller is really wired to this history: a *path* move does reset,
	// so the assertion above is not vacuous.
	history.navigate("/notes/")
	assert.equal(box.scrollTop, 0, "a real move still opens at the top")
})

// ── Back and Forward: the URL decides, and nothing is written back ────────

test("Back closes and Forward reopens, with no push of their own", () => {
	const history = fake_history("/well/", "?edit=" + A)
	const editing_id$ = writable()
	watch_edit_url(history, editing_id$)
	assert.equal(get(editing_id$), A)

	history.pop("/well/")
	assert.equal(get(editing_id$), undefined, "Back closed the editor")
	assert.deepEqual(history.pushes, [], "…and the store did not push it back")

	history.pop("/well/?edit=" + A)
	assert.equal(get(editing_id$), A, "Forward reopened it")
	assert.deepEqual(history.pushes, [], "…with no push either")
})

test("a destroyed island leaves the URL alone", () => {
	const history = fake_history("/well/", "")
	const editing_id$ = writable()
	const stop = watch_edit_url(history, editing_id$)
	stop()
	editing_id$.set(A)
	assert.deepEqual(history.pushes, [], "a destroyed island writes nothing")
})

// ── The wiring: the island's own furniture ───────────────────────────────

test("the watcher is mounted where the overlay lives, across screens", () => {
	const views = readFileSync(new URL("./Views.svelte", import.meta.url), "utf8")
	assert.match(
		views,
		/onMount\(\(\) => watch_edit_url\(globalHistory, editing_id\$\)\)/,
		"the address and the overlay are one, for the island's life",
	)
})
