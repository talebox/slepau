/**
 * **The list behind a bed is invalidated, and a failure is never cached**
 * (`docs/vidni.md` §7.2) — the room's half of the fix list's first item.
 *
 * The bug: `@stores/lists` cached one promise per list **for the page's life**,
 * and cached a *refused* read as `null`; above it, a claim kept its own copy
 * (`hand.js::held_list`, since deleted) that only re-asked when the bed's
 * `kind:source` string
 * changed. So normal use — a playlist edited while a screen is on it — left the
 * screen's titles, its `of` and its next index stale until reload, and one
 * resolve made while offline left the bed dead just as long.
 *
 * The events that move a list are the page's own and can be named: a playlist
 * change the page wrote (`apps/rilti/lists.js::save`), a cast that names the
 * list again, and a bed changing the list it is on. Each one speaks
 * `@stores/lists::forget_list`/`forget_lists`; the page's one copy hears it
 * (`@stores/bar::bed_at`, the `(kind, source)` cache both halves read) and
 * drops its entry. The owner's copy is the cell's own stub —
 * a list is a reference, and its items stay with the service.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { get } from "svelte/store"

import { SCREEN, room } from "./room.js"
import { playing_on } from "./bar.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
}

/** **A room whose playlist stub the cell can move** — the same array the room's
 *  `answer` hands every read, so an edit is one assignment, exactly as the
 *  owner's fold would answer it after a save. **One list per cell** (`lists.js`
 *  caches per page, and a node process is one page): a shared id would hand the
 *  next cell the answer this one changed, which is the bug these cells are
 *  about, not the way to test it. */
let rooms = 0
function room_with_list(t, tracks = ITEMS) {
	const id = `ruben/p${++rooms}`
	const playlists = [{ id, name: "Kitchen list", tracks: tracks.map((one) => one.id) }]
	const r = room({ facts: FACTS, playlists })
	const session = { kind: "playlist", key: `playlist:${id}`, title: "Kitchen list", items: tracks, index: 0 }
	t.after(() => r.close())
	r.element()
	return { r, playlists, session }
}

test("a re-cast of the same list asks its owner again", async (t) => {
	const { r, playlists, session } = room_with_list(t)
	await r.flush()
	r.play_list(session)
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	assert.equal(get(r.hand.remote$).id, "kama_tulip")
	assert.equal(r.bar().of, 2, "the bar draws the list the owner answered")

	// **the owner's copy moves**: the kitchen list is reordered, and the album
	// the screen was on is not its first item any more
	playlists[0].tracks = ["sopa_lirun"]
	// **a cast to the same list is the page's word to ask again** — the screen's
	// row does not move, and the hand's bar must
	await r.hand_press(() => r.hand.cast(SCREEN, "load", { session }))
	await r.flush()

	assert.equal(get(r.hand.remote$).id, "sopa_lirun", "the new first item, not the one the page remembered")
	assert.equal(r.bar().of, 1, "and the list is the length the owner answered")
})

test("a refused read is not an answer: the list is asked again, never poisoned", async (t) => {
	const { r, session } = room_with_list(t)
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()

	// **the owner's door is down for exactly one read** — a page that resolved a
	// list while offline used to keep the `null` for the life of the tab
	const real = globalThis.fetch
	let refused = 1
	globalThis.fetch = (url, init) =>
		String(url).includes("/rilti/playlists") && refused-- > 0
			? Promise.reject(new Error("offline"))
			: real(url, init)
	t.after(() => (globalThis.fetch = real))

	r.play_list(session)
	await r.flush()
	assert.equal(r.bar().of, 0, "the read was refused: the room draws no list")
	assert.equal(get(r.hand.remote$).id, "", "and no item")

	// the next cast is the next question (`@stores/lists::items_of` drops a
	// failure, and a cast forgets the entry), and the owner's door is up again
	await r.hand_press(() => r.hand.cast(SCREEN, "load", { session }))
	await r.flush()

	assert.equal(r.bar().of, 2, "the refused read did not outlive its request")
	assert.equal(get(r.hand.remote$).id, "kama_tulip")
})

test("a bed that leaves a list and comes back asks the owner again", async (t) => {
	const { r, playlists, session } = room_with_list(t)
	await r.flush()
	r.play_list(session)
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	assert.equal(get(r.hand.remote$).id, "kama_tulip")

	// **the bed leaves the list for a lone record** — a hand playing one song
	await r.hand_press(() => r.hand.cast(SCREEN, "play", { record: "kama_tulip", kind: "audio" }))
	await r.flush()
	assert.equal(r.box.row(SCREEN).bed.kind, "", "the bed is a record now")
	assert.equal(r.box.row(SCREEN).bed.record, "kama_tulip")

	// the owner's list moves while the screen is on something else
	playlists[0].tracks = ["sopa_lirun"]
	// …and the same list is cast again: its cached answer belonged to the bed
	// before the record, and a mirror that outlived that trip is the stale list
	await r.hand_press(() => r.hand.cast(SCREEN, "load", { session }))
	await r.flush()

	assert.equal(get(r.hand.remote$).id, "sopa_lirun", "the list's current first item")
	assert.equal(r.bar().of, 1, "and its current length")
})

// ── the bar's list-bed truth: not yet is not nothing ─────────────────────

test("a cast list is never the room's nothing, and a record's player follows its item", async (t) => {
	// **the owner's defect** (`docs/vidni.md` §7.2): a hand casts an album, the
	// screen plays its second track — and the bar drew the screen's name and its
	// `home` row, because a list bed carries no record and its item lives at the
	// list's owner. The resolution is `@stores/bar`'s, once per `(kind, source)`,
	// and both the bar and a record's own face read it.
	const { r, session } = room_with_list(t)
	await r.flush()
	r.play_list({ ...session, index: 1 })
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	const bar = r.bar()
	assert.equal(bar.blank, false, "a screen on an album is never *nothing at all*")
	assert.equal(bar.unresolved, false, "its list was read")
	assert.equal(bar.gone, false)
	assert.equal(bar.id, "sopa_lirun", "the item the screen stands on")
	assert.equal(bar.place, "2 of 2")
	assert.equal(bar.of, 2)
	assert.equal(bar.session, "playlist:playlist:" + session.key.slice("playlist:".length), "the ring's own key")
	// **the roster, as the shell's picker draws it** — the same cache answers a
	// record's own face, so a player standing beside the screen follows the track.
	// (`screens$` never offers a hand its own device, so the roster is read on the
	// hand's turn — which is the page that stands beside the screen in life.)
	let roster = []
	await r.as_hand(async () => {
		const off = r.hand.screens$.subscribe((next) => (roster = next ?? []))
		await r.box.flush()
		await r.settle()
		off()
	})
	assert.equal(playing_on(roster, "sopa_lirun", Date.now())?.device, SCREEN, "the item's own player follows it")
	assert.equal(playing_on(roster, "kama_tulip", Date.now()), null, "and not the item before the screen's")
	// **and a landing list repaints the roster** (`@stores/bar::beds$`): a bed's
	// read landing is news to every surface that names it, not a wire beat away
	const HAND_SRC = readFileSync(new URL("./hand.js", import.meta.url), "utf8")
	assert.match(HAND_SRC, /const stop_beds = beds\$\.subscribe\(push\)/, "the roster re-emits when a bed's list lands")
})

test("before its list is read the room says *not yet*, and a refusal when it cannot be", async (t) => {
	const { r, session } = room_with_list(t)
	await r.flush()
	// **the owner's door never answers**: the bed names a list this page has not
	// read — the state that used to masquerade as the gear
	globalThis.fetch = () => new Promise(() => {})
	r.play_list(session)
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	const waiting = r.bar()
	assert.equal(waiting.blank, false, "the bed names a list: never *nothing at all*")
	assert.equal(waiting.unresolved, true)
	assert.equal(waiting.loud.name, "reading the list…")
	assert.equal(waiting.faint.said, "", "never `home: the gear`")
	assert.equal(waiting.transport, false, "nothing to press on a name nobody holds")
	assert.equal(waiting.id, "", "and no record for an element to inherit")
})

test("a list the owner has not got is the room's refusal, never its nothing", async (t) => {
	const { r, playlists } = room_with_list(t)
	await r.flush()
	// a list the owner really does not have — the page asked and was answered
	r.play_list({ kind: "playlist", key: "playlist:ruben/gone", title: "Gone", items: [{ id: "kama_tulip", title: "Kama" }], index: 0 })
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	const bar = r.bar()
	assert.equal(bar.blank, false, "a bed that named a list is not the screen's gear")
	assert.equal(bar.gone, true, "the owner answered nothing")
	assert.equal(bar.unresolved, false)
	assert.equal(bar.loud.name, "the list is gone", "a refusal, said")
	assert.equal(bar.faint.said, "")
	assert.notEqual(bar.faint.said, "home: the gear", "which is the gear's word, and this is not a gear")
	assert.ok(playlists.length, "the owner's own page is still there — this list is not")
})

test("the playlist store speaks the room's one invalidation when it saves", () => {
	// **the page's own write is the event** (`docs/vidni.md` §7.2): a playlist
	// saved by this page must drop the room's resolved copy, or a screen already
	// on the list keeps the fold before the press. The wiring is one call, and a
	// source cell is what pins it (a store with no unit-test host of its own).
	const RILTI = readFileSync(new URL("../../apps/rilti/lists.js", import.meta.url), "utf8")
	assert.match(RILTI, /import \{ forget_lists \} from "\.\.\/\.\.\/common\/stores\/lists\.js"/)
	assert.match(
		RILTI,
		/await fetchJson\("\/rilti\/playlist", \{ body \}\);[\s\S]*?forget_lists\("playlist"\)/,
		"a saved playlist forgets the room's resolved playlists",
	)
	// …and the cache itself never keeps a failure (`@stores/lists::ask`)
	const LISTS = readFileSync(new URL("./lists.js", import.meta.url), "utf8")
	assert.doesNotMatch(LISTS, /\.catch\(\(\) => null\)/, "a refused read is dropped, not cached as an answer")
	assert.match(LISTS, /export function forget_list\(/)
	assert.match(LISTS, /export function watch_lists\(/)
})
