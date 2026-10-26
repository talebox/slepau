/**
 * The room's screen and the acts that move it: who is in the conversation,
 * what it is called, the people's faces, the read watermark, the set a screen
 * last made (`armed$`), the drawer — the phone's list — and the way between chats.
 *
 * `store/views.js` is the wire these read; nothing here is a view of its own.
 * The tab's notice voice is wired here ([`notices`]) because a click on a
 * bubble opens a room — the callback is handed to the views, never imported
 * back from them.
 */
import { derived, get, writable } from "svelte/store"
import { globalHistory } from "routing"

import { app_base } from "@utils/base"
import { fetchE, fetchJson } from "@utils/network"
import { user_promise } from "@stores/user"
import { assistant_in, born_title, box_thread, chat_title, door_lit, her_chat, LYRA, members_of, one_to_one_with, others, PEOPLE, pickup_for, row_unread, tab_of } from "../lib/rooms.js"
import { phone } from "../lib/env.js"
import { chat_entry, landing_screen, room_on_screen, screen_in, SETTINGS, settings_entry } from "../lib/screens.js"
import { create_marks } from "../lib/read.js"
import { room_in } from "../lib/link.js"
import { API, busy, cache, conversations, current_id, notices, on_view, schedule_cache, sync, transcript } from "./views.js"
import { clear, fail, patch_conversation } from "./errors.js"
import { born, new_chat_effort, assistant_name } from "./effort.js"
import { clear_attachments } from "./tray.js"

/** Where this island lives — `/app/tavla` in the shell, and the same answer
 *  the shell routes by (`web/common/utils/base.js`). */
const BASE = app_base("tavla")

/**
 * A notice clicked while this island is already open: the shell moves the URL
 * (the bridge clicks an `<a href>` — `app/src/bridge.js`), and the room in it
 * is the ask. A crossing *to* tavla reads the same query at boot, where the
 * landing below takes the same move.
 *
 * **A link is a crossing; a back is the phone's own road.** A pop lands on an
 * entry that still names the room — the boot's, or the chat's own — and
 * entering again there would trap the back button, so only a push lands
 * (`lib/screens.js::landing_screen`, which is also the boot's rule below).
 */
globalHistory.listen(({ location: at, action }) => {
	if (!at || at.pathname !== BASE) return
	const id = room_in(at.search)
	if (!id) return
	if (id !== get(current_id)) switch_chat(id)
	if (action === "PUSH") land(at.search)
})

// ── The room (`docs/tavla.md` §1/§3) ───────────────────────────────────
/** Who you are: the roster's own row, and the name a room's list has to hold.
 *  Auth's claims — the same object every island's `UserImg` draws from. */
export const me$ = writable("")
user_promise.then((u) => me$.set(u?.claims?.user ?? "")).catch(() => {})

/** What the box last agreed to for a room, until its own row says the same:
 *  a set's reply is a transcript, and a transcript carries no room. For a
 *  chat the box has not got yet it is the *only* word there is — the first
 *  send is the one that carries the room (`docs/tavla.md` §9 step 4). */
export const armed$ = writable(null)

// The tab's own voice, wired before the rows are watched below: a bubble's
// click opens a room, and `switch_chat` is this file's — the views take the
// callback, never import it back. `shown_room` rides beside it: the budget's
// `open` is the room *on screen*, so a room this device holds while the
// phone's list stands is still unread news.
notices(switch_chat, () => get(shown_room))

/** The box's own row for a room it holds is newer than any pickup: every
 *  pick is a `PATCH` the box answers and pings to every member, so once the
 *  row for `armed.id` is here the box's word has caught up — it stops
 *  standing in front of it. Without this a room another device changed
 *  never catches up: `members_of`/`assistant_in` return the pickup, which
 *  carries no room of its own, and the pick wins on this device forever. */
conversations.subscribe(($rows) => {
	const armed = get(armed$)
	if (armed?.id && $rows.some((c) => c.id === armed.id)) armed$.set(null)
})

/** The people in the conversation on screen, you among them — the box's own
 *  `members` off the sidebar's row wherever it has them, else what a screen
 *  just set, else nobody (`[]`: a fresh chat, which is the one-to-one). */
export const room = derived(
	[conversations, current_id, armed$, me$],
	([$rows, $id, $armed, $me]) => {
		const row = $rows.find((c) => c.id === $id)
		const members = members_of(row, pickup_for($armed, $id)?.members)
		return {
			members,
			others: others(members, $me),
			assistant: assistant_in($armed, $id, row),
		}
	},
)

/** A room with people in it: there the box answers **only when named**
 *  (`docs/tavla.md` §0). A room of one is the assistant's own chat, where
 *  every message is addressed to it and nothing changes. */
export const in_room = derived(room, ($room) => $room.members.length > 1)

/** **What the chat on screen is called** (`lib/rooms.js::chat_title`): the
 *  box's own title wherever it can be a name — her threads, and a room you
 *  named — and who the chat is with anywhere else, a pair above all: the box's
 *  title for a one-to-one is only ever its first line, and a chat you have
 *  with somebody is named by them (`docs/tavla.md` §0). **A room the box has
 *  not minted yet has no title at all**, so the one a picker typed at the
 *  birth is what the header reads until that send's view lands
 *  (`lib/rooms.js::born_title`). */
export const current_title = derived(
	[transcript, room, armed$, current_id, assistant_name],
	([$t, $room, $armed, $id, $assistant]) =>
		chat_title(
			born_title($t?.title, pickup_for($armed, $id)?.title),
			$room.others,
			$assistant,
		),
)

/** Sidebar rows, named by the **tab they stand in** (`lib/rooms.js`,
 * `tab_title` — the caller's, because People names a row by who the chat is
 * with and Lyra by the thread's own name), dotted only where the box says
 * unread — never for the room you are reading, and never from a device's own
 * cache (§5) — wearing the box's mark where the thread is the box's own, and
 * carrying the newest message as the row's second line (§3: `Summary.last`,
 * a notice's sentence and the drawer's own line). */
export function row_view(conv, $me, $current, front, title) {
	return {
		title,
		dot: row_unread(conv.unread, conv.id, $current, front),
		preview: conv.last?.preview ?? "",
		at: conv.last?.at ?? 0,
		box: box_thread(conv.members, conv.assistant, $me),
	}
}

/** Does the composer have to wait? A one-to-one does: a second send while the
 *  box answers is the 409 the sync contract keeps (`docs/tavla_sync.md`),
 *  nothing saved. **A room does not** (`docs/tavla.md` §4): a plain message is
 *  saved at once even mid-turn and a mention is saved and queued, so there is
 *  nothing to wait for. */
export const composer_wait = derived([busy, in_room], ([$busy, $room]) => $busy && !$room)

/** Is something answering? A turn in flight says yes — and so does the
 *  assistant's own chat's just-sent ghost, which is a turn on its way. A
 *  room's ghost is not: a plain message starts no turn (`docs/tavla.md` §2/§4),
 *  so Stop has nothing to stop there. */
export const answering = derived(
	[transcript, sync.ghosts$, current_id, in_room],
	([$t, $ghosts, $id, $room]) => !!$t?.pending || (!$room && !!$id && $ghosts.has($id)),
)

/**
 * The household's people, with the faces auth holds for them (`GET /auth/fed`'s
 * `members` — **the roster is auth's, always has been**; nothing new is
 * stored). Asked once a session and kept: one request draws every face on the
 * screen, and a face per request is not a budget this island has (auth answers
 * 2/s per address).
 */
export const people$ = writable({ state: "idle", list: [] })
let people_request = null

export function load_people() {
	const held = get(people$)
	if (held.state === "here") return Promise.resolve(held.list)
	if (people_request) return people_request
	people$.set({ state: "loading", list: [] })
	people_request = fetchE("/auth/fed")
		// A box with no federation still answers the roster — the people are
		// the DB's, not the record's (auth's `get_doc`).
		.then((r) => r.json())
		.then((doc) => {
			const list = Array.isArray(doc?.members) ? doc.members : []
			people$.set({ state: "here", list })
			return list
		})
		.catch(() => {
			// Nothing to show, and the next open may ask again.
			people_request = null
			people$.set({ state: "failed", list: [] })
			return []
		})
	return people_request
}

// ── Marking read (`docs/tavla.md` §5) ─────────────────────────────────
/**
 * The watermark: this device says which node it has rendered, and the box
 * writes down the member's place. The scene — mounted, in front, debounced,
 * on open, on each new view while in front, and on the way out — is
 * `App.svelte`'s; `lib/read.js` is the rule, tested bare.
 *
 * A read is a position, not an action the person took, so this one write rides
 * `quiet` and never ticks the gear (`@utils/network`). A refusal keeps the
 * mark: a dot that stays is the honest direction of a failure.
 */
export const marks = create_marks({
	post: (id, node) =>
		fetchJson(`${API}/conversations/${id}/seen`, { body: { node }, quiet: true }),
})

// ── The room's own acts (`docs/tavla.md` §1/§9 step 4) ─────────────────
/**
 * **The names a room list has to carry, and who we are.**
 *
 * The two doors want different things, and the difference is the box's own
 * (`slepau/tavla/src/ends.rs`): `PATCH /conversations/{id}` **refuses** a list
 * without its sender ("a room you are not in is one you cannot open"), while
 * the door that *mints* a chat puts the owner in itself (`born_room` — the
 * sender always in it). So an existing chat needs your name and a draft does
 * not, and a page that never learned the name (a session that ended under it,
 * a door that answered without one) can still put a room together for the
 * send that will carry it.
 *
 * Your name is `me$`'s, with the one ask behind it as a fallback — and `""`
 * when neither knows, which only `set_room` has to refuse.
 */
async function my_name() {
	return (
		get(me$) ||
		(await user_promise
			.then((u) => u?.claims?.user ?? "")
			.catch(() => ""))
	)
}

/** The people picked, canonical-ish: you first where we know you, no name
 *  twice (a roster row that is your own name must not be counted twice). */
const room_list = (me, names) => [
	...(me ? [me] : []),
	...new Set((names || []).filter((name) => name && name !== me)),
]

/**
 * Set a conversation's people, on the box, for everyone: the room's list is
 * whole — a name left out is out of the room — and **you are always in it**
 * (a room you are not in is one you cannot open, and this is not how you
 * leave your own; the box's door refuses a list without you). `assistant` is
 * the box's own place among them (§0): taken out, it does not answer here.
 *
 * A conversation the box already has takes this as a `PATCH`. One it has not
 * got yet holds the pickup on this device instead ([`start_room`]): the room is
 * born by the first send, which carries it.
 */
export async function set_room(id, names, assistant) {
	const me = await my_name()
	// This door signs the list as yours, and the box refuses one that does not
	// name you. Better a sentence here than a panel button that does nothing.
	if (!me) {
		fail(id, "Couldn't tell who you are just now — reload and try again.")
		return null
	}
	const members = room_list(me, names)
	try {
		const view = await fetchJson(`${API}/conversations/${id}`, {
			method: "PATCH",
			body: { members, assistant },
		}).then((r) => r.json())
		// What the box just agreed to stands until its own rows say the same.
		armed$.set({ id, members, assistant })
		on_view(id, view)
		return view
	} catch (e) {
		fail(get(current_id) ?? id, e)
		return null
	}
}

/**
 * **Start a room** (`docs/tavla.md` §9 step 4): the people a screen picked,
 * and whether the box is one of them. A chat the box already has is edited on
 * the spot ([`set_room`]); one it has not got yet is only held here — the very
 * next send carries the room in its body, and that send is what mints the
 * chat (`ChatRequest`'s `members`/`assistant`, read exactly where a door
 * creates a conversation). Nothing is saved before you say something, so an
 * abandoned pick leaves no empty room behind on every device.
 *
 * A draft needs no name of our own: what the box is handed is the people
 * picked, and it puts the sender in when it mints the chat — and the *name*,
 * when the picker's field carried one ([`hold_room`]'s `title`, read where the
 * door mints: `ends::born_title`).
 *
 * **Her place is an argument, never a default** (the owner's report: tapping a
 * person's name started the chat with the box already in it). A conversation
 * with a person begins with the two of you; asking for her is the settings
 * screen's own tick (`ChatSettings.svelte`), and that is the only caller that
 * says yes.
 *
 * Resolves the box's view (a transcript) or the held pickup — truthy either
 * way, so the caller closes its panel; null when it was refused.
 */
export async function start_room(names, assistant, title = "") {
	const id = get(current_id)
	if (id && born(id)) return set_room(id, names, assistant)
	// **A pair has one channel** (`docs/tavla.md` §0): a pick that is exactly one
	// person *is* the conversation you have with them — her place in it is a flag
	// on that channel, not a reason for a second (`one_to_one_with` counts the
	// people, not the box) — so confirming that pick opens the channel and sets
	// her as asked, instead of holding another room for the same two people. A
	// group is two people besides you or more, and is its own conversation; the
	// box's own threads are hers to have many of.
	if (names.length === 1) {
		const one = one_to_one_with(get(conversations), get(me$), names[0])
		if (one) {
			const view = await set_room(one.id, names, assistant)
			if (view) switch_chat(one.id)
			return view
		}
	}
	return hold_room(names, assistant, title)
}

/**
 * **Hold a pick** — the room a first message will carry, on this device and
 * nowhere else: no request, nothing saved, no chat changed. This is the
 * panel's *live* half (`Sidebar.svelte`'s `arm_pick`, one call per tick), so it
 * resolves nothing: a tick that answered a pair's pick by opening the channel
 * they already have would move the chat out from under the person's hand — and
 * leave the panel editing a room nobody confirmed (the pixels lane's
 * `tavla-drawer`, waiting 30s for a panel that could no longer be closed).
 * Resolving is [`start_room`]'s, and that is the confirm's.
 */
export async function hold_room(names, assistant, title = "") {
	const id = get(current_id)
	// **The room lands in the tap's own task where your name is in hand**
	// (`me$`): `my_name` is a promise, and one microtask is long enough for the
	// drawer to draw a pane nobody asked for — a fresh chat reads as the box's
	// (`lib/rooms.js::her_chat`) until the pickup is set, so the list under it
	// moves and every face in it re-decodes (the owner's report, 2026-10-02:
	// *every user icon flashes when selecting sara*). The ask is the fallback,
	// never the road.
	const held = get(me$)
	const members = room_list(held || (await my_name()), names)
	// The name rides the pick like the people do (`store/turns.js`, and the box's
	// `born_title` where the room is minted). Whitespace is the box's to read: an
	// empty field is nothing to carry, and anything else it cleans itself
	// (`view::clean_title`), the same rule a rename obeys.
	armed$.set({ id, members, assistant, title: String(title ?? "").trim() })
	return { id, members, assistant, title: String(title ?? "").trim() }
}

// ── The drawer / the phone's list ─────────────────────────────────────
/** **Whichever the drawer is, it stands at boot** (the owner's ruling: the
 *  phone opens on the list, and a desk's column is the chat's furniture). On a
 *  **fine pointer** this is the drawer column beside the chat; on a **coarse
 *  one** it is the phone's list — in front, or the chat has taken the screen.
 *  `lib/env.js`'s `phone` is the one predicate between the two. */
export const sidebar_open = writable(true)

/**
 * **The room on screen** (`lib/screens.js::room_on_screen`) — the room being
 * *looked at*, which is `current_id` except while a phone's list is what is
 * drawn. The two facts are the middle of the argument: a held room survives a
 * trip to the list (the row's tap enters it again, the URL keeps naming it),
 * and *held* is not *open*, so everything that would treat the room as read,
 * dotted, lit or spoken about reads this and never `current_id`.
 */
export const shown_room = derived(
	[current_id, phone, sidebar_open],
	([$id, $is_phone, $list]) => room_on_screen($id, $is_phone, $list),
)

/** **The phone's back mark, and its screens** (`lib/screens.js`): the list is
 *  home, so a chat is entered and left — never overlaid. The entry is written
 *  only on a phone and only when we are not already standing on one (a screen
 *  opened over the list leaves the chat's entry current, and entering again
 *  must not stack a second: one visit, one back).
 *
 *  **The chat is always *stacked*, link or tap alike.** The entry the person
 *  is standing on when a chat opens is a **list** screen — the boot's own URL,
 *  or the entry the shell's delegator pushed for a link — so pushing the
 *  chat's entry leaves the list *under* it and *back* returns there, which is
 *  the whole ruling. The old rule let a link **mark** that entry as the chat
 *  instead (`replace`), on the theory that the shell had already moved the URL
 *  and a second entry would be a second visit — but the entry is the list, not
 *  the chat, and marking it left nothing beneath: *back* ran past tavla into
 *  the shell, whose `open_notes` read the stored room URL back and returned the
 *  member to the same chat.
 *
 *  **The `pushed`-vs-boot distinction survives only where a desk wants it**, and
 *  a desk wants no entry at all: this guard means a fine pointer never writes
 *  the history (its drawer is a column *beside* the chat, `lib/screens.js`), so
 *  the distinction has no desk caller to serve. A phone is a phone whether the
 *  URL arrived by a boot or a link.
 *
 *  A refused `pushState` is **logged, never swallowed**: the entry *is* the
 *  promise of this line, and an app that cannot see the refusal cannot tell a
 *  broken back from a working one (the shape `app/src/bridge.js` already
 *  keeps). */
export function enter_chat() {
	if (get(phone) && screen_in(history.state) !== "chat") {
		try {
			history.pushState(chat_entry(history.state), "", location.href)
		} catch (err) {
			console.error("tavla: history.pushState was refused — no entry under the chat:", err)
		}
	}
	sidebar_open.set(false)
}

/** **Back goes to list.** The mark takes the browser's own road — `history.back()`
 *  onto the entry the chat stands on (the one `enter_chat` pushed) — so the two
 *  agree by construction rather than by a second set of rules. A device that
 *  cannot push (iOS Safari's cap) has no entry to pop; there the list simply
 *  stands, which is where the back was going anyway. */
export function show_list() {
	sidebar_open.set(true)
	if (get(phone) && screen_in(history.state) === "chat") {
		try {
			history.back()
		} catch (err) {
			console.error("tavla: history.back was refused — the chat's entry was not popped:", err)
		}
	}
}

/**
 * **A room's link lands on the room** (`lib/screens.js::landing_screen`): on a
 * phone the list steps aside for it — the same move a row's tap makes
 * (`enter_chat`). A desk draws the room beside the drawer and owes nothing.
 *
 * A link and a boot take the **same** move, and it is always a push: the entry
 * a link landed on is a **list** screen, so the chat stacks on it and *back*
 * returns to the list. There is no "the shell already moved the URL" case any
 * more — that was the mark that left nothing beneath (`enter_chat`).
 */
function land(search) {
	if (landing_screen(search, get(phone)) !== "chat") return
	enter_chat()
}

/**
 * **The boot's own landing.** One beat after the module loads: the shell is
 * mounting this island as we speak (`apps/talebox/shell.js`), and a history
 * entry pushed from inside that mount would wake the shell's own history seam
 * mid-swap (`apps/talebox/seam.js`). A boot's URL is a link like any other, so
 * it takes the same move a notice's click does — nothing more.
 */
setTimeout(() => land(location.search), 0)

/** Which of the drawer's two partitions is in front (`lib/rooms.js`, `PEOPLE`
 *  and `LYRA`): the household's roster, or the box's own threads. One list is
 *  drawn under it, and the switcher that moves it is the drawer's head
 *  (`Sidebar.svelte`); the state lives here, beside the drawer's own toggle,
 *  because the drawer is unmounted while it is shut on a phone and the
 *  destination you left it in is not a thing to forget. */
export const drawer_tab = writable(PEOPLE)

/** **And the head follows the chat you are in** (the owner's ask, 2026-10-02):
 *  the list beside a conversation is the one that conversation belongs to
 *  (`lib/rooms.js::tab_of`) — one of the box's own threads leaves you looking
 *  at her list, a person's or a group's at the household's. **With nothing open
 *  at all** it is the room on screen that answers, draft and all
 *  (`lib/rooms.js::her_chat`): the pane is her new chat, so her list stands.
 *
 *  A tap on the switcher still wins for as long as that chat is on screen: this
 *  speaks only when the chat moves to a partition the drawer is not already
 *  showing, and says nothing at all before the box has told us who is looking. */
const follows = derived(
	[conversations, current_id, me$, room],
	([$rows, $id, $me, $room]) => {
		if (!$me) return null
		const row = $rows.find((conv) => conv.id === $id)
		return row ? tab_of(row, $me) : her_chat($room, $me) ? LYRA : PEOPLE
	},
)
follows.subscribe((tab) => {
	if (tab && tab !== get(drawer_tab)) drawer_tab.set(tab)
})

// ── The chat's own settings screen ────────────────────────────────────
/** **The screen behind the header's `Settings` item** — a screen, not a panel
 *  (`lib/screens.js`): on a phone it takes the pane whole and the chat stands
 *  under it, one history entry deep, so the browser's own back and its back
 *  mark land on the chat again; on a desk it *is* the pane, the drawer a
 *  column beside it. The store owns the state and the entry; the surface is
 *  `ChatSettings.svelte`, and the App draws it in the pane. */
export const settings_open = writable(false)

/** Open it: the screen belongs to the chat on screen, so the phone's list goes
 *  behind the chat (a screen cannot stand over another screen), and a phone
 *  pushes the one entry `close_settings` pops. */
export function open_settings() {
	if (get(phone)) sidebar_open.set(false)
	if (!get(settings_open)) {
		settings_open.set(true)
		if (get(phone) && screen_in(history.state) !== SETTINGS) {
			try {
				history.pushState(settings_entry(history.state), "", location.href)
			} catch {}
		}
	}
}

/** **The screen is done**, by its own mark, Escape, the browser's back or a
 *  chat that moved under it (`switch_chat`/`new_chat`/`delete_chat`): the state
 *  goes, and the entry we pushed is popped so the two agree by construction.
 *  Idempotent — a second call in the same navigation pops nothing. */
export function close_settings() {
	if (!get(settings_open)) return
	settings_open.set(false)
	if (get(phone) && screen_in(history.state) === SETTINGS) {
		try {
			history.back()
		} catch {}
	}
}

// ── Navigation ────────────────────────────────────────────────────────
/** **A pickup belongs to the chat it was made for**: a draft's does not travel
 *  with the screen (a room the box already has keeps its word — its own rows
 *  cannot carry the box's place, `lib/rooms.js`). A screen's ✕ is not a
 *  confirm: the pickup its ticks held goes (`Sidebar.svelte`), and a room the
 *  box already has was never held at all (`arm_pick`). */
export function drop_pickup() {
	if (get(armed$)?.id == null) armed$.set(null)
}

/**
 * **A draft belongs to the chat it was made in.** The composer's words are the
 *  component's: on the way out it files them and its chips under the chat's own
 *  id (`lib/draft.js`) and blanks the box — so they come back when you return
 *  to that chat, and never ride the next send into another one. The tray is the
 *  store's, and the ways into another room all cross here — a notice's link, a
 *  row's click, the fallback after a delete, a new chat — so a file picked in
 *  one chat cannot ride the next send into another.
 *
 * The send's own mint is no switch: `store/turns.js` sets the id a message is
 *  already going to, with the files `take()` just took.
 */
export function new_chat() {
	close_settings()
	new_chat_effort.set(null)
	drop_pickup()
	clear_attachments()
	current_id.set(null)
}

export function switch_chat(id) {
	close_settings()
	new_chat_effort.set(null)
	drop_pickup()
	clear_attachments()
	current_id.set(id)
}

/** Name a conversation, on the box: the settings screen shows it on every
 *  device. Empty clears the name, and the first question is the title again.
 *  Answers the view the box saved, or null when it refused (the caller says
 *  the sentence — `store/errors.js` has already read it into the toast). */
export function rename_chat(id, title) {
	return patch_conversation(id, { title })
}

/** **Delete the room, for every member** (`docs/tavla.md` §2: the tombstone).
 *  Answers true when it landed, false when the box refused — the refusal's
 *  sentence is already in the toast (`fail`), and the settings screen keeps
 *  its confirm standing on it. The screen was the act's room, so it goes with
 *  the room (`close_settings`); the chat on screen then falls to the next
 *  row, or to a fresh draft when there is none. */
export async function delete_chat(id) {
	try {
		await fetchE(`${API}/conversations/${id}`, { method: "DELETE" })
	} catch (e) {
		fail(get(current_id), e)
		return false
	}
	sync.forget(id)
	clear(id)
	delete cache.transcripts[id]
	schedule_cache()
	close_settings()
	if (get(current_id) === id) {
		const remaining = get(conversations).filter((c) => c.id !== id)
		if (remaining.length > 0) switch_chat(remaining[0].id)
		else new_chat()
	}
	return true
}
