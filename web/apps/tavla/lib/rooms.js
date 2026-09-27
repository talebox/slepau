/**
 * The room's own rules, small and pure (`rooms.test.js` holds them without a
 * browser): the mention parse, which door a message goes through, who is in
 * the room on screen, what it is called, and whose dot is a dot.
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

/** The box's own word for a chat with nothing in it (`conversation::view::title`,
 *  the fallback when the head path holds no words yet). */
export const NEW_CHAT = "New chat"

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
 * — the picker's set, whose reply is a transcript and carries no room — and it
 * stands only until the box's word catches up with it.
 */
export function members_of(row, armed) {
	const from_row = Array.isArray(row?.members) ? row.members : null
	if (!armed) return from_row ?? []
	if (!from_row || !same_names(from_row, armed)) return armed
	return from_row
}

/**
 * The pickup a room is holding: the picker's last set (`{id, members,
 * assistant}`) stands only for the room it was made for — a draft's (`id` null,
 * which is the draft screen's own id) belongs to no room yet, and a room's
 * screen never wears another room's people.
 */
export const pickup_for = (armed, id) => (armed?.id === id ? armed : null)

/** Whether the box is in the room on screen. The picker's own word is the
 *  first: what you just set is fresher than any row. Behind it is the row's
 *  own `assistant` (`Summary`, `docs/tavla.md` §3) — the box's word, so a room
 *  whose box was taken out on another device reads the same here. A chat the
 *  box's rows do not know at all is the fold's default — **in** (§1).
 *
 *  `armed` is the picker's last set (`{id, members, assistant}`), `id` the room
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
 * What the panel's head says (`Picker.svelte`): the one list that builds a
 * room, and whether it is building a fresh one or editing the room on screen.
 * The words are the head's, a surface a person deliberately opened
 * (`docs/ui/plan.md` §The chat's own silence).
 */
export function picker_head(fresh) {
	return fresh ? "Start a chat with…" : "Who's in this chat?"
}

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
 * The roster's people you have **no thread with yet** — the drawer's dim
 * doors, one per person, each a tap from a fresh draft (the row the picker's
 * old doors mode held, where a person looks now). In the roster's own order.
 * You are never one, and nor is anybody you already have a one-to-one with
 * ([`one_to_one_with`]): a room you share with somebody is a room, and the
 * person still has no chat of their own with you to continue.
 */
export function threadless(people = [], rows = [], me = "") {
	return people.filter((p) => p?.user && p.user !== me && !one_to_one_with(rows, me, p.user))
}

/**
 * Does the box's own door stand in the drawer? **Always, while she has a
 * name** — whatever threads she already has, and it takes nothing else into
 * account on purpose: the box is a place to work, many threads, so a thread of
 * hers is a row to continue and this dim door is where another begins. A
 * person's door waits for a thread they have none of ([`threadless`]) — a
 * one-to-one with a person is one thread by nature; hers are not.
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
 * What a room is called where the box has no name for it: **the people in it**
 * (`docs/tavla.md` §0 — a conversation is titled by who is in it). The box
 * names a chat after its first words; a room the picker has just started has
 * none yet, and "New chat" there would hide the very thing the picker did.
 */
export function room_title(title, people = []) {
	if (title && title !== NEW_CHAT) return title
	return people.length ? people.join(", ") : title || NEW_CHAT
}

/**
 * Does the room carry a name of its own, or is what the header shows the
 * people in it ([`room_title`])? A room the picker just started has no words
 * yet, and the chips would say the members twice.
 */
export const named_room = (title) => !!title && title !== NEW_CHAT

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
