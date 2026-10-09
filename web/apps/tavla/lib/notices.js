/**
 * The chat's notifications (`docs/tavla.md` §6) — the one row this app adds to
 * `docs/notifications.md`'s projection contract, and the budget that goes with
 * it.
 *
 * A notification is a projection, never a store: nothing here is kept, and
 * every word is composed locally from the rows the sidebar already shows —
 * `last` says who spoke last, `unread` says whether anything did, and the
 * room's title says where. The rules, all of them:
 *
 *   - **The words** (§8): `Lyra finished in Groceries.` when the box's last
 *     word is what turned the room unread, `Anna wrote in the kitchen.` when a
 *     person's is. One room names who spoke; several are counted —
 *     `3 chats have new messages.` — under one stable id, so a second bubble
 *     **replaces** the first instead of stacking behind it.
 *   - **Coalesced**: a rise waits out a two-second window, so a burst is one
 *     sentence and not five (`docs/notifications.md`, "The budget").
 *   - **A room this device already knew** (`docs/tavla.md` §5): a row that
 *     arrives for the first time — a fresh install, the first look at the
 *     sidebar — is a dot and never a bubble, however many arrive at once. A
 *     device that held the room before does bubble it. That is the whole
 *     bubble budget, and it is device-local on purpose.
 *   - **In front is quiet *and* read**: the same scene that advances the
 *     watermark (`lib/read.js`) is what clears the bubble — a room whose row
 *     comes back read leaves the sentence, and the last one leaving closes it.
 *     A bubble and a dot can never disagree, because both read the box.
 *
 * Pure: the clock is handed in and the speaking is an injected `speak`, so
 * `notices.test.js` holds the whole budget without a browser. The tab's own
 * voice — title, favicon dot, Web Notification — is `lib/tab.js`.
 */
import { named_room, others, row_unread } from "./rooms.js"
import { counted } from "./tab.js"

/** The window a rise waits out: the app's own two seconds, one number. */
export const NOTICE_WINDOW = 2000

/** One stable id per kind: the name a bubble stands under. */
export const CHATS_TAG = "tavla-chats"

/**
 * One sentence for what rose. `rooms` are `{id, who, box, room}` — who spoke,
 * whether it was the box, and where.
 *
 * A row with no name at all is "Someone": a person who cannot be named still
 * said something, and only the box may be said to have finished. **A room with
 * no name to say is not named**: `room` is empty — a pair's row is the other
 * person (`rooms.js::row_title`), and `milo wrote in milo.` names the very
 * person the sentence already names — so the room clause is dropped whole and
 * the sentence is `milo wrote.`. `box` is the caller's word — the room's own
 * people are what tell the two apart, and both ends of this app read it the same
 * way (`create_chats` below, and `notify::chat_notice` on the app's side, which
 * says `milo said something.` for the same room: one rule, each surface's own
 * prose).
 */
export function sentence(rooms = []) {
	if (rooms.length === 1) {
		const { who = "", box, room = "" } = rooms[0]
		const said = String(who).trim()
		const where = String(room).trim()
		const verb = box ? "finished" : "wrote"
		if (!said) return where ? `Someone wrote in ${where}.` : "Someone wrote."
		return where ? `${said} ${verb} in ${where}.` : `${said} ${verb}.`
	}
	return `${rooms.length} chats have new messages.`
}

/**
 * The budget, held in the device's memory for as long as the page lives.
 *
 * `knew` is what this device held before now (store.js seeds it from the
 * cache); `speak` is the voice (`{badge, show, close}`, `lib/tab.js`); `open`
 * and `front` answer what the address bar shows and whether the person is
 * looking, so the count the tab wears is the same truth the drawer's dots are.
 */
export function create_chats({
	knew = [],
	speak = {},
	open = () => null,
	front = () => false,
	me = "",
	delay = NOTICE_WINDOW,
	set = (fn, ms) => setTimeout(fn, ms),
	clear = (t) => clearTimeout(t),
} = {}) {
	/** id → unread, as of the last view this device held. */
	let held = new Map(
		(knew || []).filter((row) => row?.id).map((row) => [row.id, !!row.unread]),
	)
	/** id → the words for a room that rose and is still unread: the bubble. */
	let rising = new Map()
	let shown = false
	let timer = null

	/** What one row says, in the notice's own terms. The room's people are its
	 *  `members`; anything else that can speak here is the box (`docs/tavla.md`
	 *  §0 — it is in every room), which is the one word a sentence cannot
	 *  recover from. `me` is the signed-in person, so the room's others are
	 *  `rooms.js::others` and a pair's room is read as no room at all
	 *  (`rooms.js::named_room`) — the title alone cannot say. */
	const words = (row) => {
		const who = String(row?.last?.name ?? "").trim()
		const people = Array.isArray(row?.members) ? row.members : []
		return {
			id: row.id,
			who,
			box: !!who && !people.includes(who),
			room: named_room(row?.title, others(people, me)) ? row.title : "",
		}
	}

	/** The tab's count: every room the box says is unread, minus the one being
	 *  read right now — `row_unread`'s own rule, one notion for the app. */
	const count = (rows) =>
		rows.filter((row) => row?.id && row_unread(row.unread, row.id, open(), front()))
			.length

	const badge = counted((n) => speak.badge?.(n))

	function flush() {
		timer = null
		const rooms = [...rising.values()]
		if (!rooms.length) return close()
		if (front()) {
			// The person is looking at the app: the dot — and the tab — is the
			// truth, and a bubble about something already on screen is noise.
			// It is not held for later: the same scene is advancing the
			// watermark as they read (`docs/tavla.md` §5/§6).
			rising.clear()
			return close()
		}
		speak.show?.({
			tag: CHATS_TAG,
			title: sentence(rooms),
			// A click opens the room when there is one to open; several are
			// several, and the list is what the person wants next.
			chat: rooms.length === 1 ? rooms[0].id : null,
		})
		shown = true
		return rooms
	}

	function close() {
		if (!shown) return null
		shown = false
		speak.close?.()
		return null
	}

	const schedule = () => {
		if (timer) clear(timer)
		timer = set(flush, delay)
	}

	/**
	 * A view arrived: the sidebar's rows, whole (`docs/tavla_sync.md` — views
	 * replace views). A room the device held and did not hold unread **now does**
	 * is news; one it never held is a first sight, a dot and never a bubble; one
	 * that comes back read clears whatever it had said.
	 *
	 * Returns what changed, for the tests and for a caller that wants to know.
	 */
	function view(rows) {
		const list = Array.isArray(rows) ? rows.filter((row) => row?.id) : []
		const next = new Map()
		let rose = false
		let fell = false
		for (const row of list) {
			const unread = !!row.unread
			next.set(row.id, unread)
			const was = held.get(row.id)
			if (!unread) {
				if (rising.delete(row.id)) fell = true
				continue
			}
			if (was === false) {
				// **A room this device already knew, now unread** — the diff the
				// row is written for. `undefined` (never held) is the fresh
				// install's fifty-chat case: a dot, never a bubble.
				rising.set(row.id, words(row))
				rose = true
			} else if (rising.has(row.id)) {
				// Still unread and still owed a sentence: the words keep up with
				// whoever spoke last.
				rising.set(row.id, words(row))
			}
		}
		// A room the box no longer lists (deleted here or elsewhere): nothing to
		// say and nothing to keep.
		for (const id of [...rising.keys()]) {
			if (!next.has(id)) {
				rising.delete(id)
				fell = true
			}
		}
		held = next
		badge(count(list))
		// A rise waits out the window; a read is not held back — the bubble
		// clears with the watermark, now.
		if (rose) schedule()
		else if (fell) flush()
		return { rose, fell }
	}

	/** What the bubble is about, for a caller that wants to know (tests). */
	const pending = () => new Map(rising)

	return { view, flush, pending }
}
