/**
 * The room's own rules, small and pure (`rooms.test.js` holds them without a
 * browser): the mention parse, which door a message goes through, who is in
 * the room on screen, what it is called, whose dot is a dot — the drawer's
 * two partitions, by who you are talking to, and the thumb's order a phone
 * draws them in ([`thumb_rows`]).
 *
 * **The box is the one that decides.** [`mentions`] is a mirror of the box's
 * own parse (`slepau/tavla/src/proxy.rs::mentions`, `docs/tavla.md` §0): the
 * assistant's name behind an `@`, case-insensitively, ending at a word
 * boundary — `@lyraxyz` is somebody else's handle. The composer reads it to
 * pick a door *before* the box hears the message (a plain message to the
 * plain message door, which touches no model; an addressed one to the OpenAI
 * door, which is what starts a turn), and a mirror that drifts costs a door,
 * never a mention: the box parses the words itself when it chains a turn
 * after the one it just answered.
 */
import { clean, find } from "./search.js"
// **The one hash, by its own path**: `@utils/identity` is the bundler's alias and
// this module is read by `node --test` too (`rooms.test.js`), so the rule it
// carries is imported the way the house reads a shared pure module from a lib —
// the alias is for components (`lib/media_band.js` does the same with
// `@utils/media`'s rule).
import { box_hue_of, hue_of } from "../../../common/utils/identity.js"

/** The box's own word for a chat with nothing in it (`conversation::view::title`,
 *  the fallback when the head path holds no words yet). */
export const NEW_CHAT = "New chat"

/** **The People tab's floor row** (the owner's words): a group is *started* by
 *  picking people, which is not the same act as editing a room you are already
 *  in — so the drawer's list has its own small door, in the same slot as her
 *  new-thread row at the Lyra tab's foot. The picker behind it picks people
 *  and her place; nothing is saved until the first send carries the room
 *  (`store/room.js::start_room`). */
export const NEW_GROUP = "New group chat"

/** **The picker's own head** (the owner's words, 2026-09-28): the door's words
 *  name the *act*, and the act is what the confirm does — so the head says what
 *  the screen is asking for instead, the faces. Same pair as the drawer's
 *  search: a screen is titled by its question, and its button by what it does. */
export const SELECT_MEMBERS = "Select members"

/** **The same row, saying how to leave** (the owner's ruling, 2026-09-28; and
 *  2026-10-06: *exit button should always be where the new group chat button
 *  is*): the picker takes the drawer's list, so the row that opened it keeps
 *  standing where it stood — the floor on a desk, the head under the search on
 *  a phone, since that is where a phone lifted the door (`Sidebar.svelte`'s
 *  `.lifted`) — with these words instead: a tap away from the thumb that pressed
 *  it, where the ✕ at the picker's top was a reach up the screen. One row, two
 *  readings: the door, and the way back out of it. */
export const EXIT_GROUP = "Exit new group chat"

/** The drawer's two destinations, by **who you are talking to** (the owner's
 *  ruling, 2026-09-27). One list is drawn under them, and one switcher over
 *  it: *People* is the household's roster — one row per person, always
 *  standing — and *Lyra* is the box's own threads, each reading its own name.
 *  The switcher is the drawer's head, and its two words are a destination,
 *  not the chat's. */
export const PEOPLE = "people"
export const LYRA = "lyra"

/** The plain message door — a person's words, saved, no model (`docs/tavla.md`
 *  §2, `POST /conversations/{id}/messages`). */
export const DOOR_PLAIN = "plain"

/** The OpenAI-shaped door — the one that starts a turn. */
export const DOOR_TURN = "turn"

/**
 * Is `name` said in `text`? The assistant's name behind an `@`, folded both
 * ways, ending at a word boundary (`proxy::mentions`, to the letter — an
 * empty name cannot be named, and the character after the name may not be a
 * letter, a digit or `_`).
 */
export function mentions(text, name) {
	const wanted = String(name ?? "").trim().toLowerCase()
	if (!wanted) return false
	const said = String(text ?? "").toLowerCase()
	let from = 0
	while (from <= said.length) {
		const at = said.indexOf("@", from)
		if (at === -1) return false
		const start = at + 1
		if (said.startsWith(wanted, start)) {
			const rest = said.slice(start + wanted.length)
			const next = rest.codePointAt(0)
			if (next === undefined || !AFTER_A_NAME.test(String.fromCodePoint(next))) return true
		}
		from = start
	}
	return false
}

/** A word continues here: the box's `!c.is_alphanumeric() && c != '_'`, said
 *  in unicode properties. */
const AFTER_A_NAME = /[\p{Alphabetic}\p{Nd}\p{Nl}\p{No}_]/u

/**
 * Which door this message goes through (`docs/tavla.md` §0/§2).
 *
 * In the assistant's own chat — a room of one — every message is addressed to
 * the box, so everything takes the OpenAI door, exactly as it always has. In a
 * room with people the box speaks **only when named**: a message that names it
 * goes through the OpenAI door (the box has to see it to answer), and a plain
 * one takes the plain message door, which starts no turn at all. A bot that
 * answers every human line is not a chat, it is a firehose.
 *
 * A room the box was taken out of (`assistant: false`, §1) is people only:
 * nothing there is addressed to it, so everything goes plain — a mention
 * included, which is the honest reading of "not in the room".
 *
 * `people` is the room's people with you among them — `[]` when nobody knows
 * (a fresh chat), which reads as the one-to-one it is.
 */
export function door(text, { name = "", people = [], assistant = true } = {}) {
	if (!assistant) return DOOR_PLAIN
	return people.length > 1 && !mentions(text, name) ? DOOR_PLAIN : DOOR_TURN
}

/**
 * Who is in the room the composer is about to speak into. `row` is the box's
 * own answer (the sidebar's `members`), `armed` is what the box just agreed to
 * — the set a screen just made, whose reply is a transcript and carries no room — and it
 * stands only until the box's word catches up with it.
 */
export function members_of(row, armed) {
	const from_row = Array.isArray(row?.members) ? row.members : null
	if (!armed) return from_row ?? []
	if (!from_row || !same_names(from_row, armed)) return armed
	return from_row
}

/**
 * The pickup a room is holding: the last set made for it (`{id, members,
 * assistant}`) stands only for the room it was made for — a draft's (`id` null,
 * which is the draft screen's own id) belongs to no room yet, and a room's
 * screen never wears another room's people.
 */
export const pickup_for = (armed, id) => (armed?.id === id ? armed : null)

/** Whether the box is in the room on screen. The last set's own word is the
 *  first: what you just set is fresher than any row. Behind it is the row's
 *  own `assistant` (`Summary`, `docs/tavla.md` §3) — the box's word, so a room
 *  whose box was taken out on another device reads the same here. A chat the
 *  box's rows do not know at all is the fold's default — **in** (§1).
 *
 *  `armed` is the last set made for a room (`{id, members, assistant}`), `id` the room
 *  on screen, `row` its sidebar row when there is one. */
export const assistant_in = (armed, id, row) => {
	const pickup = pickup_for(armed, id)
	if (pickup) return pickup.assistant !== false
	if (row?.id === id && typeof row.assistant === "boolean") return row.assistant
	return true
}

/** Two rooms' worth of names, order aside (the box writes the canonical order,
 *  a device's own list is as it was picked). */
export const same_names = (a = [], b = []) =>
	a.length === b.length && a.every((name) => b.includes(name))

/** The room's people besides you — what a header draws as faces, in the box's
 *  order. */
export const others = (members = [], me = "") => members.filter((name) => name !== me)

// ── The drawer's two partitions (docs/tavla.md §3) ─────────────────────
// **One switcher over two lists, by who you are talking to** (the owner's
// ruling, 2026-09-27): People is the household — one row per person, always
// standing, the channel you have with them or a fresh draft — and Lyra is the
// box's own threads, each reading its own name. What is gone with the old
// drawer: the dim door (a person with no thread was a second-class row) and
// `+ New group` with the picker's fresh mode (a group is started by picking
// people — `NEW_GROUP`, the floor row below — and edited afterwards on the
// room's own settings screen).

/**
 * What a row is called in the tab it stands in: in People **the room's own name
 * where it wears one, else who the chat is with** ([`row_title`] — a pair its
 * person, a group its name or its people), in Lyra **the thread's own name** ([`lyra_title`]) — never the repeated `Lyra` a
 * whole tab of her threads would read. `row_title`'s rule for a box row still
 * stands where one sits among people; her own tab says what each thread *is*.
 */
export function tab_title(conv, tab, me = "", assistant = "") {
	if (tab === LYRA) return lyra_title(conv)
	return row_title(conv, me, assistant) || conv?.title || NEW_CHAT
}

/**
 * What the Lyra tab calls one of her threads: **its own name**, or its first
 * line when it has none — the box's `title`, which is exactly that
 * (`conversation::view::title`: the name you gave it, else the first thing
 * said; a message of files only is named for its file) — and the row's own
 * line as the last fallback, for a thread even the box has no word for. Never
 * `Lyra`: a tab of threads all called `Lyra` tells nobody which is which.
 */
export function lyra_title(conv) {
	const named = String(conv?.title ?? "").trim()
	if (named && named !== NEW_CHAT) return named
	return String(conv?.last?.preview ?? "").trim() || named || NEW_CHAT
}

/**
 * **A conversation that stands as its own row in People** — a group (two
 * besides you, or more), or a room of your own the box was taken out of. A
 * single person's channel does not: that person's own row *is* the channel
 * ([`one_to_one_with`]), and one of the box's own threads belongs to her tab
 * ([`box_thread`]).
 */
const stands_alone = (conv, me) =>
	!box_thread(conv?.members, conv?.assistant, me) && others(conv?.members, me).length !== 1

/**
 * **The People tab's rows** (the owner's ruling): **one row per person, always
 * standing** — the channel you have with them where there is one, a fresh draft
 * where there is not (a tap opens or starts it, and nothing is saved until the
 * first send) — and the group chats, which are not people and have no roster
 * slot. **The chats stand by recency, newest first** (the owner's ask,
 * 2026-09-28: *order the chats on the pane by most recent at the top, same as
 * conversations with Lyra*): groups and people in one list, by the stamp of
 * their newest message (`Summary.last.at`), so the drawer is one answer to
 * "what is moving". **A person you have never spoken to has no message to be
 * recent by** — their row stands after the chats, in the roster's own order
 * (which is also the order the roster is drawn in), just above the floor; a
 * roster that has not answered must not hide a chat you have, and somebody the
 * roster does not know still stands with their own stamp.
 *
 * The tab's floor is **the group door** ([`NEW_GROUP`]): a group is started by
 * picking people, which is not the same act as editing a room you are in — so
 * the door stands here, and the room's own settings screen edits it afterwards.
 */
export function people_rows(rows = [], roster = [], me = "", assistant = "") {
	const list = Array.isArray(rows) ? rows : []
	const users = []
	const add = (user) => {
		if (!user || user === me || users.includes(user)) return
		users.push(user)
	}
	for (const person of Array.isArray(roster) ? roster : []) add(person?.user)
	for (const conv of list) {
		const people = others(conv?.members, me)
		if (people.length === 1) add(people[0])
	}
	const out = users.map((user) => {
		const conv = one_to_one_with(list, me, user)
		return {
			key: `u:${user}`,
			user,
			photo: face_of(user, roster).photo,
			conv,
			/** When this row last said anything: the channel's own newest message,
			 *  and 0 for a person you have never spoken to. */
			at: conv?.last?.at ?? 0,
			title: user,
		}
	})
	for (const conv of list) {
		if (stands_alone(conv, me))
			out.push({
				key: conv.id,
				conv,
				at: conv?.last?.at ?? 0,
				title: tab_title(conv, PEOPLE, me, assistant),
			})
	}
	// Newest first, one list for people and rooms alike. The sort is **stable**,
	// so the rows that share a stamp — the roster's own people, whose `at` is 0,
	// and any two chats said at the same second — keep the order they were built
	// in. The door is pushed after the sort: it is not a chat and has no stamp.
	out.sort((a, b) => b.at - a.at)
	out.push({ key: "new-group", group: true, title: NEW_GROUP })
	return out
}

/**
 * **The Lyra tab's rows**: the box's own threads ([`box_thread`]), in the
 * drawer's own order (newest first), each named by the thread itself
 * ([`lyra_title`]) — and, always standing while she has a name
 * ([`box_door`]), the **fresh-thread row** at the list's foot: her mark and
 * **what the tap does**, `New chat with Lyra`, a tap starts a new chat, and
 * the first send makes it a thread like the others (`store/room.js`'s
 * `hold_room`, nothing saved before then). The row is a *door*, not a thread:
 * a bare `Lyra` there would name her a second time, above a list where every
 * thread already reads its own name.
 */
export function lyra_rows(rows = [], me = "", assistant = "") {
	const out = (Array.isArray(rows) ? rows : [])
		.filter((conv) => box_thread(conv?.members, conv?.assistant, me))
		.map((conv) => ({ key: conv.id, conv, title: lyra_title(conv) }))
	if (box_door(assistant))
		out.push({ key: "new", draft: true, title: `New chat with ${String(assistant).trim()}` })
	return out
}

/**
 * **The thumb's order — the drawer's list on a touch device** (the owner's ask,
 * 2026-10-05: *make the most recent chats start at the bottom … I just don't
 * want my finger to hurt every time I want to open my most recent chat*). The
 * rows [`people_rows`] and [`lyra_rows`] build are **newest first** — the desk's
 * list, where the eye starts at the top; a thumb holds the phone at its floor,
 * so the same list is drawn **the other way up**, oldest first, and the newest
 * chat stands where the hand already is. The scroller opens at its floor to
 * match (`lib/pin.js`).
 *
 * **The doors keep the floor** ([`NEW_GROUP`], her fresh-thread row): they are
 * the drawer's own chrome — a *begin*, not a conversation — and a begin-action
 * belongs where it already stands, under the chats whichever way they are
 * drawn. A row that is a door wears `group` or `draft` (`people_rows`,
 * `lyra_rows`); every other row is a place (a person, a room) and is what turns
 * over. A desk keeps the rows it was given, unchanged.
 */
export function thumb_rows(rows = []) {
	const list = Array.isArray(rows) ? rows : []
	const chats = []
	const doors = []
	for (const row of list) (row?.group || row?.draft ? doors : chats).push(row)
	return [...chats.reverse(), ...doors]
}

/**
 * The People tab's search, **local** (the whole household is already in the
 * roster and the rows): the rows whose **name** holds the query — a person's
 * name, a group's people — folded the way the box folds one
 * (`lib/search.js::find`). No request: there is nobody to ask.
 */
export function people_matching(rows = [], q = "") {
	const list = Array.isArray(rows) ? rows : []
	const needle = clean(q)
	if (!needle) return list
	return list.filter((row) => find(row?.title, needle))
}

/**
 * The Lyra tab's search: the box's own answers (`search_chats` — a value in,
 * titles, snippets and stamps out), **narrowed to her threads** — this tab's
 * partition. A hit whose row the drawer does not hold, or one that is not one
 * of hers, is not this tab's to show: the list the drawer holds is the truth
 * about what is a thread of hers.
 */
export function lyra_hits(hits = [], rows = [], me = "") {
	const by_id = new Map((Array.isArray(rows) ? rows : []).map((conv) => [conv?.id, conv]))
	return (Array.isArray(hits) ? hits : []).filter((h) => {
		const conv = by_id.get(h?.id)
		return box_thread(conv?.members, conv?.assistant, me)
	})
}

/**
 * The drawer's row for a one-to-one with `person`: the newest conversation
 * whose `members` are exactly the two of you (the box's own list, canonical
 * order aside). `rows` is the drawer's own order — newest first — so the
 * thread a person's tap opens is the one the drawer would draw first, never
 * an older one that happens to be listed earlier. Null when there is none.
 */
export function one_to_one_with(rows = [], me = "", person = "") {
	if (!me || !person || person === me) return null
	return (
		rows.find((row) => {
			const members = Array.isArray(row?.members) ? row.members : []
			return members.length === 2 && members.includes(me) && members.includes(person)
		}) ?? null
	)
}

/**
 * Is this row the box's own thread — you and it, nobody else (`docs/tavla.md`
 * §0: the box is a member, and a chat of one is its room)? The drawer draws
 * its mark at such a row's leading edge, so a chat with the box reads as the
 * box's at a glance. A room with people is not it, and neither is a room the
 * box was taken out of (`assistant: false` — that one is nobody's answer).
 */
export function box_thread(members, assistant, me = "") {
	if (assistant === false || !Array.isArray(members) || !members.length) return false
	return others(members, me).length === 0
}

/**
 * **Which of the drawer's two partitions a conversation is at home in** — the
 * roster's ([`PEOPLE`]) or the box's own threads ([`LYRA`], `store/room.js`'s
 * `drawer_tab`). It is [`box_thread`] itself, so a row cannot stand in one
 * partition and send the drawer to the other; the drawer's head follows the
 * chat on screen by default with it (the owner's ask, 2026-10-02).
 *
 * `me` is who is looking: without it nobody's thread is anybody's (an empty
 * name answers `PEOPLE`, the drawer's own default).
 */
export function tab_of(conv, me = "") {
	return box_thread(conv?.members, conv?.assistant, me) ? LYRA : PEOPLE
}

/**
 * **Is the pane on screen the box's own chat** — one step earlier than
 * [`box_thread`], before there is a row to read: a **draft** (the room
 * `store/room.js` holds until the first send, `docs/tavla.md` §1) is hers when
 * nobody else was named in it, and the box is in it by the fold's own default
 * (`assistant_in`) — which is exactly the greeting screen a boot with nothing
 * open lands on. A draft with a person in it is that person's chat, a room is
 * its people's, and a thread of hers is hers.
 *
 * It is what the drawer's head follows when there is no conversation yet (the
 * owner's ask, 2026-10-02: *when there's no conversation selected we default
 * to the New chat with Lyra screen* — so the list beside it is her list, not
 * the household's).
 */
export const her_chat = (room, me = "") =>
	!!room?.assistant && others(room?.members, me).length === 0

/**
 * **Is this fresh row the drawer's door onto the chat on screen?** — the pane
 * is a **draft**, nothing saved (`docs/tavla.md` §1): the box's own new chat
 * ([`her_chat`], the greeting screen) or a person you have no channel with.
 * A tap on that row put the draft there, so the door lights like the chat it
 * opens (the owner's ask, 2026-10-02: *the left drawer item doesn't light up
 * when a chat hasn't begun yet and the header says `sara`*).
 *
 * `row` is the drawer's own fresh row (`people_rows` / `lyra_rows`), `room`
 * the room on screen and `id` the conversation opened — a draft has none.
 * The group door is not one of these: its picker takes the list's place
 * (`Sidebar.svelte`), and the row that stands there wears the lit class while
 * it does.
 */
export function door_lit(row, room, id, me = "") {
	if (id) return false
	if (row?.draft) return her_chat(room, me)
	if (!row?.user) return false
	const beside = others(room?.members, me)
	return beside.length === 1 && beside[0] === row.user
}

/**
 * What the room's settings screen says it is (`ChatSettings.svelte`) — a
 * surface a person deliberately opened, and those may name their items
 * (`docs/ui/plan.md` §The chat's own silence). The screen is **the chat's
 * own**, reached from the header's `⋯` menu (`Settings`), and it holds what
 * was scattered: who is in the room, her place among them, the name where a
 * name is read ([`renamable`]) and the room's own deletion.
 */
export const SETTINGS_HEAD = "Chat settings"

/**
 * Can the ticks behind [`NEW_GROUP`] start a group? **Two people besides you
 * or more** (`docs/tavla.md` §0: a pair has one channel — a pick of one
 * person in a fresh chat opens the channel you have with them, which is not
 * what this door does).
 */
export const group_ready = (names = []) => new Set(names.filter(Boolean)).size >= 2

/**
 * What the drawer calls a chat (`docs/tavla.md` §0/§3): **the name the room was
 * given** where it wears one, else **who it is with** — never the box's
 * derivation. A one-to-one is the person; the box's own thread is the box; a
 * room is its own name, or its people said out loud ([`and_names`]), with the
 * box among them only when it is in the room (`assistant !== false`). `""` when
 * there is nobody at all to name — the caller's fallback, and not a topic
 * title.
 *
 * **`named` is what tells the two apart** (`Summary::named`, the box's own
 * `Op::TitleSet`): a room's `title` is the name it wears — the picker's field
 * at the birth, a person's rename, or the one line a **box 1:1** gave itself
 * from its first exchange (`slepau/tavla/src/naming.rs`) — *else the first
 * thing said in it* (`view::title`), and only the first of those is a name a
 * drawer can wear: a group nobody named would otherwise read `hi guys` at the
 * drawer, where every other group reads its people.
 */
export function row_title(conv, me = "", assistant = "") {
	const members = Array.isArray(conv?.members) ? conv.members : []
	if (box_thread(members, conv?.assistant, me)) return assistant
	const people = others(members, me)
	const named = String(conv?.title ?? "").trim()
	if (people.length > 1 && conv?.named && named && named !== NEW_CHAT) return named
	// A room's name is its people, and the box is one of them when it is in
	// the room; a one-to-one stays the person's, box or no box.
	if (people.length > 1 && conv?.assistant !== false && assistant) people.push(assistant)
	return and_names(people)
}

/**
 * **Is this a direct channel — two people, and nothing else** (the owner's
 * ruling, 2026-09-28): a pair has **one thread, no name, and no list to
 * edit**. The person is keyed to the person, so there is no one to add (a
 * third name is a group, which is a different chat) and nobody to remove (a
 * room of one is not a pair). The one thing a direct channel *can* change is
 * whether the box answers in it (`assistant_in` — the settings screen's own
 * checkmark), which is what `docs/tavla.md` §0 says of it.
 */
export const pair = (members = [], me = "") => others(members, me).length === 1

/**
 * Can this chat's **own name** mean anything — is it a name you can give?
 * (`docs/tavla.md` §0, the owner's ruling: a group can be renamed, a chat with
 * another person cannot.) A **direct channel** ([`pair`]) is named by the
 * person it is with ([`row_title`]), so a name typed onto it would be read by
 * nothing but its own header — and a pair has one channel, so there is no
 * second one to tell apart by name either. A group is called by its `TitleSet`
 * ([`room_title`]), and the box's own threads are yours alone: both take a
 * name.
 */
export function renamable(members = [], me = "") {
	return !pair(members, me)
}

/**
 * Does the box's own row stand in her tab? **Always, while she has a name** —
 * whatever threads she already has, and it takes nothing else into account on
 * purpose: the box is a place to work, many threads, so a thread of hers is a
 * row to continue and this row is where another begins. A person's fresh row
 * waits for a channel they have none of ([`people_rows`] — a one-to-one with a
 * person is one thread by nature); hers does not.
 */
export const box_door = (assistant = "") => !!String(assistant ?? "").trim()

/**
 * A person as a face: the username, and the photo auth holds for it when the
 * roster has one (`GET /auth/fed`'s `members`). No photo is the normal state —
 * `UserImg` draws the mark the name itself picks, the same disc that person has
 * in every other room. An empty name is nobody.
 */
export const face_of = (user = "", roster = []) => ({
	user,
	photo: roster.find((p) => p?.user === user)?.photo,
})

/** The room's people as faces, in the box's order. */
export const faces_of = (members = [], roster = []) =>
	members.map((user) => face_of(user, roster))

/**
 * **The room's faces, the one who spoke last first** (the owner's ask,
 * 2026-09-28: *order top/bottom by whoever messaged last, animating their
 * position when a new message is sent and the order changes*). The stack reads
 * newest-first: the face of whoever just said something leads it, and the rest
 * stand as the box has them.
 *
 * `last_author` is the newest message's own author (`Summary.last.author`, §3)
 * — a **name**, so the box's own answers leave the order alone: an assistant
 * node is the box's (`ConversationNode::author`), and hers is not a face in the
 * room. The same goes for an empty room, a name the roster does not know, and a
 * name nobody in this room wears — nobody spoke, so nobody leads.
 */
export function spoken_last(faces = [], last_author = "") {
	const who = String(last_author ?? "").trim()
	const at = (Array.isArray(faces) ? faces : []).findIndex((face) => face?.user === who)
	if (!who || at <= 0) return faces
	return [faces[at], ...faces.slice(0, at), ...faces.slice(at + 1)]
}

/**
 * **The people a screen can tick**: the household's roster, you out — and
 * every name the room already holds, so a roster that has not answered (or
 * does not know somebody) never hides the people you are with. The same
 * union the drawer's People tab draws (`people_rows`), in the roster's own
 * order, no name twice.
 */
export function roster_of(roster = [], members = [], me = "") {
	const users = []
	const add = (user) => {
		if (!user || user === me || users.includes(user)) return
		users.push(user)
	}
	for (const person of Array.isArray(roster) ? roster : []) add(person?.user)
	for (const member of Array.isArray(members) ? members : []) add(member)
	return users
}

/**
 * What a room is called where the box has no name for it: **the people in it**
 * (`docs/tavla.md` §0 — a conversation is titled by who is in it). The box
 * names a chat after its first words; a room just started has
 * none yet, and "New chat" there would hide the very thing the start did.
 */
export function room_title(title, people = []) {
	if (title && title !== NEW_CHAT) return title
	return people.length ? people.join(", ") : title || NEW_CHAT
}

/**
 * **What the chat on screen is called** — the header's own line, the export's
 * filename (`store/room.js::current_title`) and the drawer's topics. The
 * box's `title` is the name you gave the chat, *else the first thing said in
 * it* (`conversation::view::title`): half of that is a name, and half of it is
 * a derivation that belongs to **the box's own threads** — a thread of hers is
 * the one chat you pick out by what was said in it, and there is nothing else
 * to call it. A chat **with another person** is named by who it is with, in the
 * header exactly as in the drawer ([`row_title`]): the derivation would put
 * `Hi` over a chat called milo, and a pair cannot be renamed at all
 * ([`renamable`]), so the box's title for one is *never* a name you gave.
 * `others` is the room's people besides you.
 */
export function chat_title(title, others = [], assistant = "") {
	if (others.length === 1) return others[0]
	const named = room_title(title, others)
	// **The box's own chat says who it is with** (the owner's ask, 2026-10-02):
	// there is nobody else to name it by, `New chat` is a drawer row's word for
	// a chat that has not begun, and the header is where the greeting screen
	// says what it is.
	if (!others.length && named === NEW_CHAT) return box_chat(assistant)
	return named
}

/**
 * **What the box's own chat is called** where nobody has named it — the
 * greeting screen, and a thread of hers the box has not titled yet. Her name
 * is the keeper's own knob (`assistant.name`); a box nobody can name says
 * `New chat`, because there is no *with whom* to say (`docs/tavla.md` §0).
 */
export const box_chat = (assistant = "") => {
	const name = String(assistant ?? "").trim()
	return name ? `Chat with ${name}` : NEW_CHAT
}

/**
 * **The name a room was given at its birth, until the box has a name of its
 * own** (`docs/tavla.md` §9 step 4): a group is born by its first send, which
 * carries the picker's own field with the people (`store/room.js::hold_room` →
 * `store/turns.js`, read by `ends.rs::born_title`) — so between the picker and
 * that send's view there is **no transcript to read a title off**, and the room
 * on screen has to say the name it was given rather than the people it is not
 * yet named after. The box's own word wins the moment it is here; the pickup
 * stops standing when the box's row lands (`store/room.js`).
 */
export const born_title = (title, held) =>
	String(title ?? "").trim() || String(held ?? "").trim()

/**
 * Does the room carry a name of its own, or is what the header shows its
 * people ([`chat_title`], [`room_title`])? A room just started has no words
 * yet, and a **pair's** line *is* the person, so neither has a name to say —
 * and a notice's sentence is the one reader left of this rule
 * (`lib/notices.js::words`: it passes the title alone, holding a row's
 * `members`, which include you, and no `me` — a stated gap, not a silent one).
 */
export const named_room = (title, others = []) =>
	others.length !== 1 && !!title && title !== NEW_CHAT

/**
 * **The name the pane is painted after** (`index.scss`, `.chat-area`: the wash
 * and the marks take `--ground-h` from [`pane_hue`], which is this word through
 * the wheel) — **the room's own name, never
 * mine** (the owner's ruling, 2026-10-03). A pane that wore the reader's hue
 * said *this room is you*, which is the one thing it is not: in a pair it is
 * the other person, in a named room the name somebody gave it, in a group
 * nobody has named the people themselves, and in her own chat her own words
 * (`box_chat`).
 *
 * `named` is the box's own flag on the sidebar row
 * (`view.rs::Summary.named`: true where a title was *decided* — a rename, the
 * picker's field, the one line a box 1:1 gave itself — and false where the
 * only title is the box's own derivation from the first thing said). It is
 * what keeps **her 1:1 stable**: her room is painted `Chat with Lyra` until
 * the title is decided, and moves **once**, when it is — never after the first
 * message, which is `conversation::view::title`'s derived half and exactly
 * what must not drive a colour.
 *
 * `title` is the chat's own name as the header reads it
 * (`store/room.js::current_title`); `others` the room's people besides you
 * (`room.others`); `assistant` the name the box answers to
 * (`$assistant_name`).
 */
export function room_hue_name(title, named, others, assistant) {
	if (others.length === 1) return others[0] // a pair is called by them
	if (named && title) return title // a name somebody gave
	if (others.length) return others.join(", ") // a group nobody has named
	return box_chat(assistant) // her chat: "Chat with Lyra"
}

/**
 * **The hue the pane is painted** — [`room_hue_name`]'s word, through the wheel
 * (`@utils/identity`), and **her own range is kept for her** (the owner's ruling,
 * 2026-10-04: *I want her in the hue range 240 to 300, everything else from <230
 * and >310 is everyone else's range*).
 *
 * A conversation with nobody else in it is **hers** — [`box_thread`]'s own
 * reading, on the same `others` — so it wears a hue out of her band and
 * [`box_hue_of`] of the name she gave it (each of her chats a colour of its own,
 * all of them recognisably hers, which is what makes the pane answer *at a
 * glance* whether there are other people here). Every other conversation draws
 * from the wider wheel, which does not contain her band at all ([`hue_of`]).
 *
 * `null` where there is no name to paint — `New chat` (a box nobody can name)
 * and a wordless one — and the caller paints nothing then, so a ground is never a
 * colour that is nobody's.
 */
export function pane_hue(title, named, others = [], assistant = "") {
	const word = room_hue_name(title, named, others, assistant)
	if (word === NEW_CHAT) return null
	return others.length ? hue_of(word) : box_hue_of(word)
}

/** `anna, john and maria` — names said out loud, the way a person would. */
export function and_names(names = []) {
	if (names.length <= 1) return names[0] ?? ""
	return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`
}

/**
 * **A name is owed only where it is the only thing that tells two speakers
 * apart** (the human's own ruling): in a conversation between two people the
 * side a bubble stands on *is* the speaker, so the other person's name over
 * every run is a line of noise — and the box's answer against a person's is
 * the one case left, because "left" there is two voices.
 *
 * `others` is the room's people besides you (`room.others`).
 */
export const person_name_owed = (others = []) => others.length > 1

/** The box's name, owed wherever a person's line could be mistaken for it —
 *  a room with anybody in it. In the box's own chat nobody else speaks, so
 *  its words need no name either. */
export const box_name_owed = (others = []) => others.length >= 1

/**
 * The room's one sentence about the box (`docs/tavla.md` §0): it is in every
 * room, and in a room with people it answers when named. One spelling, used
 * wherever a room explains itself. Empty when the box has no name — then it
 * cannot be named at all, and promising `@` would be a lie.
 */
export function mention_hint(name) {
	const said = String(name ?? "").trim()
	if (!said) return ""
	return `${said} is in here too — say @${said} when you want a word.`
}

/**
 * The dot in the drawer: the box's own `unread` for the row (`docs/tavla.md`
 * §3/§5), minus the room you are looking at right now. Its watermark is being
 * advanced as you read it (the scene in `read.js`), so the dot and the mark
 * agree — "in front is quiet *and* read", §6 — and never disagree for longer
 * than the mark's own debounce.
 */
export function row_unread(unread, id, current, front) {
	return !!unread && !(front && id === current)
}
