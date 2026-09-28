/**
 * The room's own rules, small and pure (`rooms.test.js` holds them without a
 * browser): the mention parse, which door a message goes through, who is in
 * the room on screen, what it is called, whose dot is a dot — and the
 * drawer's two partitions, by who you are talking to.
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
 * What a row is called in the tab it stands in: in People **who the chat is
 * with** ([`row_title`] — a pair its person, a group its people), in Lyra
 * **the thread's own name** ([`lyra_title`]) — never the repeated `Lyra` a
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
 * **The People tab's rows** (the owner's ruling): **one row per person,
 * always standing** — the channel you have with them where there is one, a
 * fresh draft where there is not (a tap opens or starts it, and nothing is
 * saved until the first send) — with the group chats riding under them in the
 * drawer's own order (newest first: a group is not a person and has no roster
 * slot). The people keep the roster's own order (auth's list, as it came);
 * somebody you have a channel with but the roster does not know still stands,
 * after its own — a roster that has not answered must not hide a chat you
 * have.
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
	const out = users.map((user) => ({
		key: `u:${user}`,
		user,
		photo: face_of(user, roster).photo,
		conv: one_to_one_with(list, me, user),
		title: user,
	}))
	for (const conv of list) {
		if (stands_alone(conv, me))
			out.push({ key: conv.id, conv, title: tab_title(conv, PEOPLE, me, assistant) })
	}
	out.push({ key: "new-group", group: true, title: NEW_GROUP })
	return out
}

/**
 * **The Lyra tab's rows**: the box's own threads ([`box_thread`]), in the
 * drawer's own order (newest first), each named by the thread itself
 * ([`lyra_title`]) — and, always standing while she has a name
 * ([`box_door`]), the **fresh-thread row** at the list's foot: her mark and
 * **what the tap does**, `New thread with Lyra`, a tap starts a new chat, and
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
		out.push({ key: "new", draft: true, title: `New thread with ${String(assistant).trim()}` })
	return out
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
 * What the drawer calls a chat: **who it is with** (`docs/tavla.md` §0/§3),
 * never the box's title for it — that name belongs to the chat's header and
 * the export. A one-to-one is the person; the box's own thread is the box; a
 * room is its people, said out loud ([`and_names`]), with the box among them
 * only when it is in the room (`assistant !== false`). `""` when there is
 * nobody at all to name — the caller's fallback, and not a topic title.
 */
export function row_title(conv, me = "", assistant = "") {
	const members = Array.isArray(conv?.members) ? conv.members : []
	if (box_thread(members, conv?.assistant, me)) return assistant
	const people = others(members, me)
	// A room's name is its people, and the box is one of them when it is in
	// the room; a one-to-one stays the person's, box or no box.
	if (people.length > 1 && conv?.assistant !== false && assistant) people.push(assistant)
	return and_names(people)
}

/**
 * Can this chat's **own name** mean anything — is it a name you can give?
 * (`docs/tavla.md` §0, the owner's ruling: a group can be renamed, a chat with
 * another person cannot.) A **direct channel** is named by the person it is
 * with ([`row_title`]), so a name typed onto it would be read by nothing but
 * its own header — and a pair has one channel, so there is no second one to
 * tell apart by name either. A group is called by its `TitleSet`
 * ([`room_title`]), and the box's own threads are yours alone: both take a
 * name.
 */
export function renamable(members = [], me = "") {
	return others(members, me).length !== 1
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
export function chat_title(title, others = []) {
	if (others.length === 1) return others[0]
	return room_title(title, others)
}

/**
 * Does the room carry a name of its own, or is what the header shows its
 * people ([`chat_title`], [`room_title`])? A room just started has
 * no words yet, and the chips would say the members twice — and a **pair's**
 * line *is* the person, so there is nothing for the chips to add either.
 * (`lib/notices.js::words` still passes the title alone: it holds a row's
 * `members`, which include you, and no `me` — a stated gap, not a silent one.)
 */
export const named_room = (title, others = []) =>
	others.length !== 1 && !!title && title !== NEW_CHAT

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
