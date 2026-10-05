/**
 * The room's own rules, held without a browser (`lib/rooms.js`): the mention
 * parse (a mirror of the box's own — `slepau/tavla/src/proxy.rs::mentions`),
 * which door a message goes through, who is in the room on screen, what it is
 * called, and whose dot is a dot.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import {
	and_names,
	assistant_in,
	box_door,
	box_thread,
	chat_title,
	born_title,
	door,
	door_lit,
	DOOR_PLAIN,
	DOOR_TURN,
	face_of,
	faces_of,
	spoken_last,
	LYRA,
	lyra_hits,
	lyra_rows,
	lyra_title,
	mentions,
	members_of,
	mention_hint,
	named_room,
	NEW_CHAT,
	NEW_GROUP,
	group_ready,
	one_to_one_with,
	others,
	pair,
	pane_hue,
	PEOPLE,
	people_matching,
	people_rows,
	her_chat,
	pickup_for,
	renamable,
	roster_of,
	room_hue_name,
	room_title,
	row_title,
	row_unread,
	same_names,
	SETTINGS_HEAD,
	tab_of,
	tab_title,
	thumb_rows,
} from "./lib/rooms.js"
// **Her band, from the one hash** (`common/utils/identity.js`): imported by its own
// path, the way the rule's own module is from here (`rooms.js` does the same).
import { BOX_HUES } from "../../common/utils/identity.js"

// ── The mention parse: the box's rule, mirrored ────────────────────────
test("a mention is the box's name behind an @, whatever the case", () => {
	for (const yes of [
		"@lyra",
		"@Lyra",
		"@LYRA",
		"hey @lyra",
		"@lyra, morning",
		"what about @lyra?",
		"@lyra\nnext line",
		"is it @lyra's job?",
	])
		assert.ok(mentions(yes, "Lyra"), `${JSON.stringify(yes)} is a mention`)

	// A longer handle that only starts with the name is somebody else's, and
	// so is a name that runs into anything a word is made of.
	for (const no of [
		"@lyraxyz",
		"@lyra_",
		"@lyra3",
		"lyra",
		"@ another",
		"email me",
		"",
	])
		assert.ok(!mentions(no, "Lyra"), `${JSON.stringify(no)} is not`)

	// The name is trimmed the way the box trims it, and an assistant with no
	// name cannot be named at all.
	assert.ok(mentions("@lyra", "  Lyra  "))
	assert.ok(!mentions("@anything", "   "))
	assert.ok(!mentions("@anything", ""))
	// The box looks for the name after *any* `@`, not only after a space —
	// which is what makes an address a mention there, and here.
	assert.ok(mentions("write to hi@lyra.example", "lyra"))
})

// ── Which door (`docs/tavla.md` §0/§2) ─────────────────────────────────
test("the assistant's own chat takes the OpenAI door, whoever it was written to", () => {
	// A room of one: every message is addressed to the box, as it always was.
	assert.equal(door("morning", { name: "Lyra", people: ["me"] }), DOOR_TURN)
	assert.equal(door("morning", { name: "Lyra", people: [] }), DOOR_TURN)
	assert.equal(door("@lyra morning", { name: "Lyra", people: ["me"] }), DOOR_TURN)
})

test("a room with people: a plain message goes plain, a mention goes through", () => {
	const room = { name: "Lyra", people: ["me", "anna"] }
	// The plain door touches no model — the box answers in a room only when
	// it is named, and a bot that answers every line is a firehose.
	assert.equal(door("morning Anna", room), DOOR_PLAIN)
	assert.equal(door("look at this", room), DOOR_PLAIN)
	// An addressed message has to reach the box to be answered at all.
	assert.equal(door("@lyra what's the weather?", room), DOOR_TURN)
	assert.equal(door("Anna, @Lyra?", room), DOOR_TURN)
	// A box with no name cannot be addressed, so nothing is ever a mention.
	assert.equal(door("@lyra?", { name: "", people: ["me", "anna"] }), DOOR_PLAIN)
	// Three people are as much a room as two.
	assert.equal(door("hi", { name: "Lyra", people: ["me", "anna", "john"] }), DOOR_PLAIN)
})

test("a room the box was taken out of is people only, a mention included", () => {
	// `assistant: false` is the settings screen's other act (`docs/tavla.md` §1): the box
	// is not in the room, so nothing here is addressed to it — and naming it
	// anyway must not start a turn in a room it is not in.
	const quiet = { name: "Lyra", people: ["me", "anna"], assistant: false }
	assert.equal(door("@lyra, are you there?", quiet), DOOR_PLAIN)
	assert.equal(door("morning Anna", quiet), DOOR_PLAIN)
	// …and a room of one with the box out is people only too: plain, whatever
	// it says.
	assert.equal(door("@lyra?", { people: ["me"], assistant: false }), DOOR_PLAIN)
	// The assistant's own chat, where the box is in by default, is untouched.
	assert.equal(door("morning", { name: "Lyra", people: ["me"] }), DOOR_TURN)
})

// ── Who is in the room on screen ───────────────────────────────────────
test("the box's own row is the room, and the settings screen's word stands until it lands", () => {
	// The row's word, wherever it agrees.
	assert.deepEqual(members_of({ members: ["anna", "me"] }, null), ["anna", "me"])
	assert.deepEqual(members_of({ members: ["anna", "me"] }, ["anna", "me"]), ["anna", "me"])
	// Just picked: the rows have not heard the ping yet, and the composer must
	// not guess from a room the box has already left behind.
	assert.deepEqual(members_of({ members: ["me"] }, ["anna", "me"]), ["anna", "me"])
	// …and the row's own word wins as soon as it says the same thing, however
	// it spells it.
	assert.deepEqual(members_of({ members: ["me", "anna"] }, ["anna", "me"]), ["me", "anna"])
	// Nobody has answered yet: a fresh chat, which is the one-to-one.
	assert.deepEqual(members_of(undefined, null), [])
	assert.deepEqual(members_of({}, ["anna", "me"]), ["anna", "me"])
	assert.ok(same_names([], []))
	assert.ok(!same_names(["me"], ["me", "anna"]))
	assert.ok(same_names(["me", "anna"], ["anna", "me"]))
})

// ── The stale pick: a room another device changed ───────────────────────
// The owner's live symptom: after another device added the box to the room,
// the second device's screen kept the old room (no icon). The box's pings and
// `Summary` were right — the fault was the screen's pickup outliving the row
// it was waiting for.

test("a pickup the box's row has outgrown is dropped, never left standing", () => {
	// **What the stale pickup does while it stands.** The row the box now
	// answers carries the newer room; `members_of` and `assistant_in` prefer
	// the pickup, which carries no room of its own (`lib/rooms.js`) — so the
	// device shows the room as it was picked, forever.
	const row = { id: "r1", members: ["me", "anna"], assistant: true }
	const pick = { id: "r1", members: ["me"], assistant: false }
	assert.deepEqual(members_of(row, pick.members), ["me"], "the stale pick's people")
	assert.equal(
		assistant_in(pick, "r1", row),
		false,
		"…and no box — though the row this device just received says it is in"
	)

	// **The fix is the pickup going.** Once the rows carry `armed.id` the box's
	// word has caught up (`store.js` clears `armed$` on the subscription below),
	// and both facts come off the row — the narrower fix, `assistant_in`
	// preferring the row when the names agree, would have righted the icon and
	// left the room's people stale.
	assert.deepEqual(members_of(row, null), ["me", "anna"], "the row's own people")
	assert.equal(assistant_in(null, "r1", row), true, "and the box's place from the row")
	// Every other row is as it was: the pickup is not for another room.
	assert.deepEqual(members_of({ id: "r2", members: ["me"] }, pick.members), ["me"])
})

test("the store keeps that promise: the pickup goes when the rows carry its room", () => {
	const src = readFileSync(new URL("./store/room.js", import.meta.url), "utf8")
	const at = src.indexOf("const armed$ = writable(null)")
	assert.ok(at > -1, "the pickup is in the store's room")
	assert.match(
		src,
		/import \{[^}]*conversations[^}]*\} from "\.\/views\.js"/,
		"and the rows it is watched against are the views' own store"
	)
	assert.match(
		src.slice(at),
		/conversations\.subscribe\(\(\$rows\) => \{\n\tconst armed = get\(armed\$\)\n\tif \(armed\?\.id && \$rows\.some\(\(c\) => c\.id === armed\.id\)\) armed\$\.set\(null\)\n\}\)/,
		"a top-level subscription, the file's own idiom (`current_id`, `busy`)"
	)
})

test("the room's people besides you, as faces", () => {	assert.deepEqual(others(["anna", "me", "john"], "me"), ["anna", "john"])
	assert.deepEqual(others(["me"], "me"), [])
	assert.deepEqual(others(undefined, "me"), [])
	// A photo where auth holds one; the name alone where it does not — the
	// mark `UserImg` draws is the same disc that person has everywhere.
	const roster = [
		{ user: "anna", photo: "hobab_dabab" },
		{ user: "john" },
	]
	assert.deepEqual(faces_of(["anna", "john"], roster), [
		{ user: "anna", photo: "hobab_dabab" },
		{ user: "john", photo: undefined },
	])
	// One face is the same rule (a message's author draws theirs this way).
	assert.deepEqual(face_of("john", roster), { user: "john", photo: undefined })
	assert.deepEqual(face_of("nobody", roster), { user: "nobody", photo: undefined })
	// A line with no name is nobody: no name, no disc.
	assert.deepEqual(face_of("", roster), { user: "", photo: undefined })
})

test("the box's place is the screen's word, then the row's, and in is the default", () => {
	// A room this device edited: it knows.
	assert.ok(assistant_in({ id: "c1", members: ["me", "anna"], assistant: true }, "c1"))
	assert.ok(!assistant_in({ id: "c1", members: ["me", "anna"], assistant: false }, "c1"))
	// The screen's word is for the room it was made in, never another.
	assert.ok(assistant_in({ id: "c1", assistant: false }, "c2"))
	// A room another device took the box out of: the row says so, and it wins
	// over the fold's default (`Summary.assistant`, docs/tavla.md §3).
	assert.ok(!assistant_in(null, "c1", { id: "c1", assistant: false }))
	assert.ok(assistant_in(null, "c1", { id: "c1", assistant: true }))
	// …and the row it names is the row on screen, never another's.
	assert.ok(assistant_in(null, "c1", { id: "c2", assistant: false }))
	// A draft's pickup is for the chat being started, and nothing picked yet —
	// the fold's own default, the box in (`docs/tavla.md` §1).
	assert.ok(!assistant_in({ id: null, assistant: false }, null))
	assert.ok(assistant_in(null, "c1"))
	assert.ok(assistant_in(null, null))
})

test("a pickup belongs to the room it was made for, and to no other", () => {
	const pick = { id: "c1", members: ["me", "anna"], assistant: false }
	assert.equal(pickup_for(pick, "c1"), pick, "the room it was made in wears it")
	assert.equal(pickup_for(pick, "c2"), null, "another room's screen does not")
	assert.equal(pickup_for(pick, null), null)
	// A draft's pickup (`id` null) matches the draft screen (`id` null) — null
	// is the draft's own key, not a wildcard, and no pickup at all matches none.
	const draft = { id: null, members: ["me"] }
	assert.equal(pickup_for(draft, null), draft)
	assert.equal(pickup_for(null, "c1"), null)
	assert.equal(pickup_for(null, null), null)
	assert.equal(pickup_for(undefined, null), null)
})

// ── A person's door, and the box's own thread ─────────────────────────

test("a person's door opens their one-to-one, the newest the drawer holds", () => {
	const me = "alice"
	const room = { id: "r1", members: ["alice", "anna", "bob"] }
	const anna = { id: "c1", members: ["alice", "anna"] }
	const anna_older = { id: "c0", members: ["anna", "alice"] }
	const box = { id: "b1", members: ["alice"] }
	// The drawer's own order is newest first (`store.js::conversations`), so the
	// first match is the thread a person's tap should open.
	assert.equal(one_to_one_with([room, anna, anna_older, box], me, "anna"), anna)
	assert.equal(one_to_one_with([anna_older, anna], me, "anna"), anna_older)
	// Only an exact pair of you: a room with three is not a one-to-one, and
	// neither is the box's own thread.
	assert.equal(one_to_one_with([room, box], me, "anna"), null)
	assert.equal(one_to_one_with([box], me, "bob"), null)
	// Nobody to open one with, or nobody who knows your name.
	assert.equal(one_to_one_with([room, box], me, "bob"), null)
	assert.equal(one_to_one_with([room, box], "", "anna"), null)
	assert.equal(one_to_one_with([room, box], me, ""), null)
	assert.equal(one_to_one_with([room, box], me, me), null)
	assert.equal(one_to_one_with([], me, "anna"), null)
	assert.equal(one_to_one_with(undefined, me, "anna"), null)
})

// ── Which partition a chat is at home in ──────────────────────────────
test("the drawer's head follows the chat you are in", () => {
	// Her own thread is her list's, a person's or a group's the roster's —
	// the same rule the two lists are built on (`box_thread`), so a row
	// cannot stand in one partition and send the drawer to the other.
	assert.equal(tab_of({ members: ["alice"], assistant: true }, "alice"), LYRA)
	assert.equal(tab_of({ members: ["alice"], assistant: undefined }, "alice"), LYRA)
	assert.equal(tab_of({ members: ["alice", "bob"], assistant: true }, "alice"), PEOPLE)
	// A room the box was taken out of is the people's, and a room we know
	// nothing about is nobody's (the drawer's own default).
	assert.equal(tab_of({ members: ["alice"], assistant: false }, "alice"), PEOPLE)
	assert.equal(tab_of(undefined, "alice"), PEOPLE)
	// Nobody is looking yet: no opinion, not the wrong one.
	assert.equal(tab_of({ members: ["alice"], assistant: true }, ""), PEOPLE)
})

test("the pane with nothing open is the box's chat, and a person's draft is not", () => {
	// `her_chat` is `tab_of` one step earlier: there is no row yet, so the
	// room on screen answers — a draft nobody else was named in is hers (the
	// box is in it by the fold's default), a draft with a person is theirs,
	// and a room is its people's.
	assert.equal(her_chat({ members: [], assistant: true }, "alice"), true)
	assert.equal(her_chat({ members: ["alice"], assistant: true }, "alice"), true)
	assert.equal(her_chat({ members: ["alice", "bob"], assistant: true }, "alice"), false)
	assert.equal(her_chat({ members: ["alice", "bob"], assistant: false }, "alice"), false)
	// A draft with somebody in it names them, even before the box is asked.
	assert.equal(her_chat({ members: ["alice", "bob"], assistant: undefined }, "alice"), false)
})

test("a door lights when the draft it opened is the chat on screen", () => {
	// Nothing is saved before the first send (`docs/tavla.md` §1), so a draft
	// has no conversation row to wear the lit class: the row that put it in the
	// pane does — her own new chat, or a person you have no channel with.
	assert.equal(door_lit({ draft: true }, { members: [], assistant: true }, null, "alice"), true)
	assert.equal(
		door_lit({ user: "sara" }, { members: ["alice", "sara"], assistant: true }, null, "alice"),
		true,
	)
	// Her door is not alight over a person's draft, and neither is a person's
	// over hers: the pane is one chat, and the door onto it is one row.
	assert.equal(
		door_lit({ draft: true }, { members: ["alice", "sara"], assistant: true }, null, "alice"),
		false,
	)
	assert.equal(
		door_lit({ user: "bob" }, { members: ["alice", "sara"], assistant: true }, null, "alice"),
		false,
	)
	// The group door is nobody's draft (its picker takes the list's place,
	// `Sidebar.svelte`), and a conversation that exists has its own row.
	assert.equal(
		door_lit({ group: true }, { members: ["alice", "sara", "bob"], assistant: true }, null, "alice"),
		false,
	)
	assert.equal(door_lit({ draft: true }, { members: [], assistant: true }, "b2", "alice"), false)
})

test("only the box's own thread wears the box's mark", () => {
	// A chat of one: you and the box, which is what a fresh thread is.
	assert.ok(box_thread(["alice"], true, "alice"))
	// A room with people keeps whatever it has today — no mark.
	assert.ok(!box_thread(["alice", "bob"], true, "alice"))
	// A room the box was taken out of (`assistant: false`) is nobody's answer.
	assert.ok(!box_thread(["alice"], false, "alice"))
	// No members is no thread, and the fold's default is *in*.
	assert.ok(!box_thread([], true, "alice"))
	assert.ok(!box_thread(undefined, true, "alice"))
	assert.ok(box_thread(["me"], undefined, "me"))
})

// ── The settings screen's one head ────────────────────────────────────
test("the settings screen's head says what the surface is", () => {
	// A surface a person deliberately opened may name its items
	// (`docs/ui/plan.md` §The chat's own silence): the screen is the chat's own,
	// and its head says so. The ticks that used to share one panel with a second
	// head are inside it now (`Members.svelte`), and the old `Who's in this
	// chat?` — the panel's one mode — went with the `+` that opened it.
	assert.equal(SETTINGS_HEAD, "Chat settings")
})

// ── What the drawer calls a chat ───────────────────────────────────────
test("the drawer names a chat by its own name where it wears one, else by who it is with", () => {
	const me = "alice"
	const topic = "what's the weather doing for the ride home?"
	// A one-to-one is the person, whatever the box titled the thread — the
	// topic title belongs to the header and the export.
	assert.equal(row_title({ members: ["alice", "bob"], title: topic }, me, "Lyra"), "bob")
	// …and it stays the person's with the box in it: the box answers in every
	// one-to-one, and the chat is still bob's. **A pair takes no name at all**
	// (`renamable`): the box's `title` for one is its first line, and a drawer
	// never wears that.
	assert.equal(row_title({ members: ["bob", "alice"], assistant: true }, me, "Lyra"), "bob")
	assert.equal(
		row_title({ members: ["alice", "bob"], title: "The Trio", named: true }, me, "Lyra"),
		"bob"
	)
	// A room is its people, said out loud (`and_names`).
	assert.equal(
		row_title({ members: ["alice", "bob", "milo"], assistant: false }, me, "Lyra"),
		"bob and milo"
	)
	// …and the box is one of them only when she is in the room.
	assert.equal(
		row_title({ members: ["alice", "bob", "milo"], assistant: true }, me, "Lyra"),
		"bob, milo and Lyra"
	)
	assert.equal(row_title({ members: ["alice", "bob", "milo"] }, me, "Lyra"), "bob, milo and Lyra")
	// **A room that wears a name of its own says it** (the owner's ask,
	// 2026-09-28: the name picked in the group door never showed up in the
	// drawer): `Summary::named` is the box's own word that the title is the name
	// the room wears — the picker's at the birth, a `rename`, or the one line a
	// box 1:1 gave itself (`slepau/tavla/src/naming.rs`) — and the row is that
	// name, whoever is in the room.
	assert.equal(
		row_title({ members: ["alice", "bob", "milo"], title: "The Trio", named: true }, me, "Lyra"),
		"The Trio"
	)
	assert.equal(
		row_title(
			{ members: ["alice", "bob", "milo"], assistant: false, title: "The Trio", named: true },
			me,
			"Lyra"
		),
		"The Trio"
	)
	// …and a room **nobody** named is still who it is with: the box's title there
	// is its derivation from the first thing said (`view::title`), and a drawer
	// that wore it would read `hi guys` where every other group reads its people.
	assert.equal(
		row_title({ members: ["alice", "bob", "milo"], title: "hi guys", named: false }, me, "Lyra"),
		"bob, milo and Lyra"
	)
	assert.equal(
		row_title({ members: ["alice", "bob", "milo"], title: NEW_CHAT, named: true }, me, "Lyra"),
		"bob, milo and Lyra"
	)
	// The box's own thread is the box — her mark rides the row with the name.
	assert.equal(row_title({ members: ["alice"], assistant: true }, me, "Lyra"), "Lyra")
	assert.equal(row_title({ members: ["alice"], title: topic }, me, "Lyra"), "Lyra")
	// A box with no name, or a row with nobody in it: no name to give — the
	// caller's fallback, and never this function's topic title.
	assert.equal(row_title({ members: ["alice", "bob", "milo"], title: topic }, me, ""), "bob and milo")
	assert.equal(row_title({ members: [] }, me, "Lyra"), "")
	assert.equal(row_title(undefined, me, "Lyra"), "")
})

test("her fresh-thread row stands whether or not she has threads", () => {
	// The regression this pins: it was drawn only while she had no thread at
	// all, and a second thread with the box stopped being reachable. `box_door`
	// takes **no rows** on purpose, and the row it makes is the last of her
	// tab's (`lyra_rows`) — the box is a place to work, many threads.
	const threads = [
		{ id: "b1", members: ["alice"], assistant: true, title: "one" },
		{ id: "b2", members: ["alice"], assistant: true, title: "two" },
	]
	const out = lyra_rows(threads, "alice", "Lyra")
	assert.equal(out.at(-1).key, "new")
	assert.equal(out.at(-1).draft, true)
	// **A door, not a thread**: the row says what the tap does, and the name a
	// second time would tell nobody which thread they are looking at.
	assert.equal(out.at(-1).title, "New chat with Lyra")
	// A box with no name cannot be named, so there is no row to draw.
	assert.ok(!lyra_rows(threads, "alice", "").some((r) => r.draft))
	assert.ok(box_door("Lyra"))
	assert.ok(!box_door(""))
	assert.ok(!box_door("   "))
	assert.ok(!box_door(undefined))
})

// ── The drawer's two partitions (docs/tavla.md §3) ─────────────────────

test("People is one row per person, always standing, the rooms among them", () => {
	const me = "alice"
	const rows = [
		{ id: "b1", members: ["alice"], assistant: true }, // the box's own thread
		{ id: "r1", members: ["alice", "bob", "milo"], assistant: true }, // a group
		{ id: "c1", members: ["alice", "bob"] }, // bob's channel
	]
	const roster = [{ user: "alice" }, { user: "bob" }, { user: "milo" }, { user: "zoe" }]
	const out = people_rows(rows, roster, me, "Lyra")
	// **Nothing here carries a stamp** (no `last` on any row): with nothing to sort
	// by — every `at` is 0 — the rows stand as they were built, which is the
	// roster's own people first (`lib/rooms.js::people_rows`), then the rooms.
	// You are never a row, and a person with a channel carries it — `bob`'s
	// one-to-one; milo and zoe have none, and their rows a tap starts a draft
	// from.
	assert.deepEqual(
		out.slice(0, 3).map((r) => [r.user, r.conv?.id ?? null]),
		[
			["bob", "c1"],
			["milo", null],
			["zoe", null],
		]
	)
	// …and the group stands among them, named by its people, the box among them
	// because she is in that room.
	assert.deepEqual(
		out.slice(3, 4).map((r) => [r.conv.id, r.title]),
		[["r1", "bob, milo and Lyra"]]
	)
	// **The tab's floor is the group door** (`NEW_GROUP`, the owner's words):
	// a group is started by picking people — a different act from editing a room
	// you are already in — so the door stands at the list's foot, in the same
	// slot as her new-thread row at the Lyra tab's (`lyra_rows`).
	assert.equal(NEW_GROUP, "New group chat")
	assert.deepEqual(out.at(-1), { key: "new-group", group: true, title: NEW_GROUP })
	// **The partitions are absolute**: her thread never stands among people.
	assert.ok(!out.some((r) => r.conv?.id === "b1"))
	// A person you have a channel with but the roster does not know still
	// stands, after the roster's own — a roster that has not answered must not
	// hide a chat you have. The door is the one row even then.
	assert.deepEqual(
		people_rows(rows, [], me, "Lyra").map((r) => [r.key, r.conv?.id ?? null]),
		[
			["u:bob", "c1"],
			["r1", "r1"],
			["new-group", null],
		]
	)
	// A roster that has not answered, or one with a nameless entry: no rows to
	// draw from it, and no crash — only the door.
	assert.deepEqual(people_rows(undefined, undefined, me).map((r) => r.key), ["new-group"])
	assert.deepEqual(people_rows([], [{ photo: "hobab_dabab" }], me).map((r) => r.key), ["new-group"])
	// The roster's own order is the people's — auth's list, as it came.
	assert.deepEqual(
		people_rows([], [{ user: "zoe" }, { user: "milo" }], me).map((r) => r.user),
		["zoe", "milo", undefined]
	)
})

test("the drawer's chats stand newest first, whoever they are with", () => {
	// The owner's ask, 2026-09-28: *order the chats on the pane by most recent at
	// the top, same as conversations with Lyra.* One list — a person's channel and
	// a group alike — by the stamp of its newest message (`Summary.last.at`), and
	// a person you have never spoken to (no message, `at` 0) stands under the
	// chats, in the roster's own order, above the door. Which order the box sent
	// its rows in is not the drawer's rule any more.
	const me = "alice"
	const rows = [
		{ id: "r1", members: ["alice", "bob", "milo"], assistant: true, last: { at: 300 } },
		{ id: "c1", members: ["alice", "bob"], last: { at: 500 } },
		{ id: "c2", members: ["alice", "milo"], last: { at: 300 } },
	]
	const roster = [{ user: "alice" }, { user: "bob" }, { user: "milo" }, { user: "zoe" }]
	assert.deepEqual(
		people_rows(rows, roster, me, "Lyra").map((r) => [r.key, r.at]),
		[
			["u:bob", 500],
			["u:milo", 300],
			["r1", 300], // the same second as milo: built order, which is stable
			["u:zoe", 0], // never spoken to: under the chats, and no stamp
			["new-group", undefined], // the door is not a chat and carries none
		]
	)
	// A row that lost its `last` (a view the box has not answered, a cache from
	// another build) is simply a row with no stamp: it falls under the chats,
	// and nothing crashes.
	assert.deepEqual(
		people_rows([{ id: "c1", members: ["alice", "bob"] }], roster, me, "Lyra").map((r) => r.key),
		["u:bob", "u:milo", "u:zoe", "new-group"]
	)
})

test("the thumb's order: the chats turned over, the doors still at the floor", () => {
	// The owner's ask, 2026-10-05: *make the most recent chats start at the bottom
	// … I just don't want my finger to hurt every time I want to open my most
	// recent chat.* The list `people_rows`/`lyra_rows` built is newest first (the
	// desk's); on a phone it is drawn the other way up — oldest first, the newest
	// chat at the content's end — and the two door rows keep the floor (a *begin*
	// belongs where it already stands, whichever way the chats run). The desk
	// keeps `rows` as it was: this is the phone's list alone (`Sidebar.svelte`
	// asks it of `$phone` only).
	const me = "alice"
	const rows = [
		{ id: "c1", members: ["alice", "bob"], last: { at: 500 } },
		{ id: "r1", members: ["alice", "bob", "milo"], assistant: true, last: { at: 100 } },
		{ id: "c2", members: ["alice", "milo"], last: { at: 300 } },
	]
	const roster = [{ user: "alice" }, { user: "bob" }, { user: "milo" }, { user: "zoe" }]
	// The People tab, newest first: bob's channel, milo's, the group, then the one
	// person never spoken to, then the door.
	assert.deepEqual(
		people_rows(rows, roster, me, "Lyra").map((r) => r.key),
		["u:bob", "u:milo", "r1", "u:zoe", "new-group"]
	)
	// The thumb's order is that list turned over — the oldest chat at the top, the
	// newest above the floor — with the door still last.
	assert.deepEqual(
		thumb_rows(people_rows(rows, roster, me, "Lyra")).map((r) => r.key),
		["u:zoe", "r1", "u:milo", "u:bob", "new-group"]
	)
	// The Lyra tab's door is a different key (`draft`, not `group`) and keeps the
	// floor just the same.
	assert.deepEqual(
		thumb_rows(lyra_rows([{ id: "b1", members: [me], assistant: true, title: "one" }], me, "Lyra")).map(
			(r) => r.key
		),
		["b1", "new"]
	)
	// A list of one chat and its door: the door stays put, and nothing is turned
	// over that is not a chat.
	assert.deepEqual(thumb_rows([{ key: "a", conv: {} }]).map((r) => r.key), ["a"])
	assert.deepEqual(thumb_rows([{ key: "new", draft: true }]).map((r) => r.key), ["new"])
	// A list with no door at all is simply turned over — and an empty list, or one
	// that is not here, is no crash.
	assert.deepEqual(
		thumb_rows([{ key: "a", conv: {} }, { key: "b", conv: {} }]).map((r) => r.key),
		["b", "a"]
	)
	assert.deepEqual(thumb_rows(undefined), [])
	assert.deepEqual(thumb_rows([]), [])
})

test("a group needs two people besides you — the door's own rule", () => {
	// `docs/tavla.md` §0: a pair has one channel, so a pick of one person in a
	// fresh chat *is* the channel you have with them — not what the group door
	// does. The confirm waits for the second name (`NewGroup.svelte`).
	assert.ok(!group_ready([]), "nobody picked")
	assert.ok(!group_ready(["bob"]), "one person is a pair")
	assert.ok(!group_ready(["bob", "bob"]), "the same name twice is still one person")
	assert.ok(!group_ready(["bob", ""]), "a nameless row is nobody")
	assert.ok(group_ready(["bob", "milo"]), "two people besides you")
	assert.ok(group_ready(["bob", "milo", "zoe"]))
})

test("the people a screen can tick: the roster, you out, plus the room's own", () => {
	// A roster that has not answered (or does not know somebody) must not hide
	// the people you are with — the screens that edit a room tick from the union
	// (`roster_of`), the same way the drawer's People tab draws it.
	assert.deepEqual(
		roster_of([{ user: "zoe" }, { user: "alice" }, { user: "bob" }], ["alice", "bob"], "alice"),
		["zoe", "bob"]
	)
	assert.deepEqual(roster_of([], ["alice", "milo"], "alice"), ["milo"], "nobody to ask, still a row")
	assert.deepEqual(roster_of([{ photo: "p" }], [], "alice"), [], "a nameless entry is nobody")
	assert.deepEqual(roster_of(undefined, ["alice"], "alice"), [], "and no crash when the roster is not here")
	assert.deepEqual(roster_of([{ user: "zoe" }], ["zoe"], "alice"), ["zoe"], "no name twice")
})

test("Lyra is her threads, each reading its own name, and a fresh one at the foot", () => {
	const me = "alice"
	const rows = [
		{ id: "b2", members: ["alice"], assistant: true, title: NEW_CHAT },
		{ id: "b1", members: ["alice"], assistant: true, title: "what's the weather doing" },
		{ id: "c1", members: ["alice", "bob"], assistant: true, title: "Hi" },
		{ id: "r1", members: ["alice", "bob", "milo"], assistant: true, title: "the van" },
	]
	const out = lyra_rows(rows, me, "Lyra")
	// Her threads, the drawer's own order (newest first), each its own name —
	// never the repeated `Lyra` a whole tab of them would read.
	assert.deepEqual(
		out.map((r) => [r.conv?.id ?? r.key, r.title]),
		[
			["b2", "New chat"],
			["b1", "what's the weather doing"],
			["new", "New chat with Lyra"],
		]
	)
	// **A person's or a group's row never stands here** either.
	assert.ok(!out.some((r) => r.conv?.id === "c1" || r.conv?.id === "r1"))
	// A box with no name has no fresh row (`box_door`); her threads stay hers.
	assert.deepEqual(
		lyra_rows(rows, me, "").map((r) => r.key),
		["b2", "b1"]
	)
	assert.deepEqual(lyra_rows(undefined, me, "Lyra").map((r) => r.key), ["new"])
})

test("a Lyra thread reads its own name, or its first line when it has none", () => {
	// The box's `title` is exactly that (`conversation::view::title`: the name
	// you gave it, else the first thing said), and the row's own line is the
	// last fallback for a thread even the box has no word for.
	assert.equal(lyra_title({ title: "A name I gave it" }), "A name I gave it")
	assert.equal(lyra_title({ title: " what's the weather doing " }), "what's the weather doing")
	assert.equal(
		lyra_title({ title: NEW_CHAT, last: { preview: "morning — are we bringing the amp?" } }),
		"morning — are we bringing the amp?"
	)
	assert.equal(lyra_title({}), NEW_CHAT)
	assert.equal(lyra_title(undefined), NEW_CHAT)
})

test("a row's own shape is the drawer's sheet's, because two writers draw a row", () => {
	// **A component's `<style>` scopes its classes to that component's own
	// markup** (`svelte-…`), so a class *two* components write cannot live in
	// either one's block: the chats' rows (`ConvRow.svelte`) and the search's
	// hits (`Sidebar.svelte`) both draw a `.conv-text` and a
	// `<time class="conv-at">`, and the sheet that scopes to nobody is the
	// drawer's own. The regression this pins: a scoped `.conv-text` is a row
	// that lays its name and its last line out side by side, past the drawer's
	// edge — the shape serving neither of the two writers that spell it, and
	// only the pixel lane's clip count saying so.
	const sheet = readFileSync(new URL("./index.scss", import.meta.url), "utf8")
	assert.match(sheet, /\.conv-text \{/, "the text block is the drawer sheet's")
	assert.match(sheet, /\.conv-at \{/, "and the stamp at the row's outer edge")
	for (const f of ["./Sidebar.svelte", "./ConvRow.svelte"]) {
		const one = readFileSync(new URL(f, import.meta.url), "utf8")
		assert.ok(!/^\s*\.conv-text \{|^\s*\.conv-at \{/m.test(one), `${f} keeps no copy`)
	}
})

test("a row is named for the tab it stands in", () => {
	const me = "alice"
	const box = { members: ["alice"], assistant: true, title: "what's the weather doing" }
	const pair = { members: ["alice", "bob"], assistant: true, title: "Hi" }
	const group = { members: ["alice", "bob", "milo"], assistant: true, title: "the van" }
	// The box's own thread is `Lyra` among people (`row_title`) and itself in
	// her own tab; a pair is its person in both; a group is its people.
	assert.equal(tab_title(box, PEOPLE, me, "Lyra"), "Lyra")
	assert.equal(tab_title(box, LYRA, me, "Lyra"), "what's the weather doing")
	assert.equal(tab_title(pair, PEOPLE, me, "Lyra"), "bob")
	assert.equal(tab_title(pair, LYRA, me, "Lyra"), "Hi")
	assert.equal(tab_title(group, PEOPLE, me, "Lyra"), "bob, milo and Lyra")
	// The box's own word for a thread with nothing in it, when there is nothing
	// else to read.
	assert.equal(tab_title({ members: ["alice"], assistant: true }, LYRA, me, "Lyra"), NEW_CHAT)
})

test("People's search is local, over the rows' own names", () => {
	const rows = [
		{ key: "u:bob", user: "bob", title: "bob" },
		{ key: "u:milo", user: "milo", title: "milo" },
		{ key: "r1", conv: { id: "r1" }, title: "anne-marie and Jonas" },
	]
	assert.deepEqual(people_matching(rows, "bob").map((r) => r.key), ["u:bob"])
	assert.deepEqual(people_matching(rows, "MARIE").map((r) => r.key), ["r1"], "folded")
	assert.deepEqual(
		people_matching(rows, "  ").map((r) => r.key),
		["u:bob", "u:milo", "r1"],
		"a whitespace query is no query"
	)
	assert.deepEqual(people_matching(rows, "nobody"), [])
	assert.deepEqual(people_matching(undefined, "bob"), [])
	assert.deepEqual(people_matching(rows, "").map((r) => r.key), ["u:bob", "u:milo", "r1"])
})

test("Lyra's search is the box's own, narrowed to her threads", () => {
	const me = "alice"
	const rows = [
		{ id: "b1", members: ["alice"], assistant: true },
		{ id: "c1", members: ["alice", "bob"], assistant: true },
	]
	const hits = [
		{ id: "b1", title: "weather", snippet: "the ride home" },
		{ id: "c1", title: "bob", snippet: "the amp" },
		{ id: "gone", title: "x", snippet: "y" },
	]
	// A hit that is not one of hers, or whose row the drawer does not hold, is
	// not this tab's to show.
	assert.deepEqual(
		lyra_hits(hits, rows, me).map((h) => h.id),
		["b1"]
	)
	assert.deepEqual(lyra_hits(undefined, rows, me), [])
	assert.deepEqual(lyra_hits(hits, undefined, me), [])
})

// ── What a room is called ──────────────────────────────────────────────
test("a room with no name of its own is called by who is in it", () => {
	assert.equal(room_title("Groceries", ["anna"]), "Groceries")
	assert.equal(room_title("New chat", ["anna", "john"]), "anna, john")
	assert.equal(room_title("New chat", []), "New chat")
	assert.equal(room_title("", ["anna"]), "anna")
	assert.equal(room_title(undefined, []), "New chat")
	assert.equal(and_names(["anna"]), "anna")
	assert.equal(and_names(["anna", "john"]), "anna and john")
	assert.equal(and_names(["anna", "john", "maria"]), "anna, john and maria")
	assert.equal(and_names([]), "")
	// The header's own line: a name the room carries, or the people themselves.
	// **A name's own reader is a notice now** — the header draws the faces alone
	// (the owner's ruling, 2026-09-28: *faces YES, usernames no on that header*),
	// so this rule is what a notice's sentence asks (`lib/notices.js::words`)
	// before it names a room by its title.
	assert.ok(named_room("Groceries"))
	assert.ok(!named_room("New chat"))
	assert.ok(!named_room(""))
	assert.ok(!named_room(undefined))
})

test("the room's faces, the one who spoke last first", () => {
	// The owner's ask, 2026-09-28: *order top/bottom by whoever messaged last,
	// animating their position when a new message is sent and the order changes.*
	// The stack's order is newest-first (`FaceStack.svelte` takes the count off
	// this order, so the freshest voice is always drawn), and the box's own order
	// is what the rest keep.
	const me = "alice"
	const roster = [
		{ user: "bob", photo: "p1" },
		{ user: "milo" },
		{ user: "sara" },
	]
	const faces = faces_of(["bob", "milo", "sara"], roster)
	assert.deepEqual(
		faces,
		[
			{ user: "bob", photo: "p1" },
			{ user: "milo", photo: undefined },
			{ user: "sara", photo: undefined },
		],
		"the box's order, and auth's photos where auth has them"
	)
	// The last speaker leads — and the same faces, nothing added or dropped.
	assert.deepEqual(
		spoken_last(faces, "sara").map((f) => f.user),
		["sara", "bob", "milo"],
		"the newest voice first, the rest as they were"
	)
	assert.deepEqual(
		spoken_last(faces, "bob").map((f) => f.user),
		["bob", "milo", "sara"],
		"already leading: the order stands"
	)
	assert.equal(spoken_last(faces, "milo")[0].photo, undefined, "a face comes whole")
	// **Nobody spoke, nobody leads**: the box's own answers are the box's
	// (`ConversationNode::author` — her name is not a face in the room), an empty
	// room has no word at all, and a name no member wears is not this room's.
	assert.equal(spoken_last(faces, "Lyra"), faces, "her answer leaves the order alone")
	assert.deepEqual(
		spoken_last(faces, "Lyra").map((f) => f.user),
		["bob", "milo", "sara"]
	)
	assert.equal(spoken_last(faces, ""), faces)
	assert.equal(spoken_last(faces, undefined), faces)
	assert.equal(spoken_last(faces, "  "), faces, "whitespace is nobody")
	assert.equal(spoken_last(faces, "nobody"), faces)
	assert.equal(spoken_last([], "bob").length, 0)
	assert.deepEqual(spoken_last(undefined, "bob"), [], "no faces, no order to give")
	// A pair's own channel: one face, and nothing moves.
	assert.deepEqual(spoken_last([{ user: "bob" }], "bob"), [{ user: "bob" }])
})

test("a chat with another person is called by them, never by what was first said", () => {
	// The box's `title` is the name you gave a chat, *else the first thing said*
	// in it (`conversation::view::title`) — and a pair cannot be renamed at all
	// (`renamable`), so for a one-to-one that title is always the derivation:
	// `Hi` over a chat whose person is milo. It belongs to **her** threads, the
	// one chat you pick out by what was said in it (`lyra_title`).
	assert.equal(chat_title("Hi", ["milo"]), "milo")
	assert.equal(chat_title("Groceries", ["anna"]), "anna", "a pair takes no name at all")
	assert.equal(chat_title("Hi", []), "Hi", "her thread keeps the box's own line")
	assert.equal(chat_title("Groceries", ["anna", "john"]), "Groceries", "a named group keeps it")
	assert.equal(chat_title("Hi", ["anna", "john"]), "Hi")
	assert.equal(chat_title("New chat", ["anna", "john"]), "anna, john")
	assert.equal(chat_title(undefined, ["milo"]), "milo")
	// **The box's own chat says who it is with** where nobody has named it (the
	// owner's ask): `New chat` is a drawer row's word for a chat that has not
	// begun, and the header is not that row.
	assert.equal(chat_title(undefined, [], "Lyra"), "Chat with Lyra")
	assert.equal(chat_title("New chat", [], "Lyra"), "Chat with Lyra")
	assert.equal(chat_title("", [], "Lyra"), "Chat with Lyra")
	// A name a person gave it still stands, and a box nobody can name has no
	// *with whom* to say.
	assert.equal(chat_title("Groceries", [], "Lyra"), "Groceries")
	assert.equal(chat_title(undefined, [], ""), "New chat")
	// **A pair is never named**: its line is the person, and `named_room` — a
	// notice's reader now — says so too.
	assert.ok(!named_room("Hi", ["milo"]))
	assert.ok(named_room("Groceries", ["anna", "john"]))
	assert.ok(named_room("Hi", []))
})

test("a room reads the name it was given at its birth until the box has one of its own", () => {
	// The owner's ask (2026-09-28): *the group chat name selected doesn't show up
	// on the first message screen.* A group is born by its first send — the name
	// rides the pickup (`store/room.js::hold_room` → `store/turns.js`), and the
	// box reads it where it mints the room (`ends.rs::born_title`) — so until
	// that send's view lands there is no transcript to read a title off, and the
	// header says the name it was given rather than the people it is not yet
	// named after.
	assert.equal(born_title(undefined, "The Trio"), "The Trio")
	assert.equal(born_title("", "The Trio"), "The Trio")
	assert.equal(born_title("  ", "The Trio"), "The Trio", "whitespace is the box's to clean, not a name")
	// **The box's own word wins** the moment it is here: a name set elsewhere, or
	// cleared there, is read as the box has it.
	assert.equal(born_title("The Trio 2", "The Trio"), "The Trio 2")
	assert.equal(born_title("The Trio 2", undefined), "The Trio 2")
	assert.equal(born_title("The Trio 2", null), "The Trio 2")
	// Nothing anywhere: nothing is said — `chat_title`'s own fallback (a pair
	// its person, a room its people) takes it from there.
	assert.equal(born_title(undefined, undefined), "")
	assert.equal(born_title(null, ""), "")
})

test("the pane wears the room's own name, never mine — and hers only once named", () => {
	// The owner's ruling, 2026-10-03: the ground is painted by the *room*, not by
	// the reader, and the four cases are the four kinds of room there are. The
	// fourth is the one with a trap in it: her 1:1 has no people, so it reads her
	// own stable words — `named` is the box's flag (`view.rs::Summary.named`:
	// true only where a title was *decided*), and the box's derived first line
	// (`conversation::view::title`) must not drive a colour.
	assert.equal(room_hue_name("Hi", false, ["bob"], "Lyra"), "bob", "a pair is called by them")
	assert.equal(
		room_hue_name("The Trio", true, ["bob", "milo"], "Lyra"),
		"The Trio",
		"a name somebody gave"
	)
	assert.equal(
		room_hue_name("Hi", false, ["bob", "milo"], "Lyra"),
		"bob, milo",
		"a group nobody has named reads its people"
	)
	// A pair keeps its person whatever the title says — the box's title for one
	// is only ever its first line, and a pair cannot be renamed.
	assert.equal(room_hue_name("Hi", true, ["bob"], "Lyra"), "bob")
	// **Her chat, before the name is decided**: the derived title is *right
	// there* — the box titled the thread after its first line — and it still
	// reads `Chat with Lyra`, because `named` is false.
	assert.equal(room_hue_name("Hi", false, [], "Lyra"), "Chat with Lyra")
	assert.equal(room_hue_name("", false, [], "Lyra"), "Chat with Lyra", "and with no title at all")
	// …and it moves **once**, when the title is decided, to the name itself (a
	// face and a name, `lib/face.js`) — never back.
	assert.equal(room_hue_name("🌊 Sea shanties", true, [], "Lyra"), "🌊 Sea shanties")
	// A box nobody can name has no word of its own (`box_chat`): the caller
	// paints nothing then (`App.svelte`, `ground`).
	assert.equal(room_hue_name("Hi", false, [], ""), NEW_CHAT)
})

test("the pane wears a number, and a chat of hers wears one out of her band", () => {
	// The owner's ruling, 2026-10-04: *I want her in the hue range 240 to 300,
	// everything else from <230 and >310 is everyone else's range.* The word comes
	// from `room_hue_name`; **which wheel it is hashed onto** is the whole rule —
	// a conversation with nobody else in it is hers (`box_thread`'s own reading,
	// on the same `others`), so it is painted from her band however the chat is
	// called and whether or not the box has named it yet.
	const [low, high] = BOX_HUES
	for (const [title, named] of [
		["🌊 Sea shanties", true],
		["Hi", false],
		["🐱 Cat Meow", true],
		["", false],
	]) {
		const h = pane_hue(title, named, [], "Lyra")
		assert.ok(
			h >= low && h < high,
			`${JSON.stringify(title)} is one of hers: ${h} is in ${low}..${high}`
		)
	}
	// Two of her chats are two colours — the fold's own risk, named in
	// `identity.js`: a wheel with a band cut out of it collides as often as a
	// smaller wheel always does, and the chat's own emoji face is what tells two
	// of hers apart when it does.
	assert.notEqual(
		pane_hue("🌊 Sea shanties", true, [], "Lyra"),
		pane_hue("Hi", false, [], "Lyra")
	)
	// **Everyone else is out of the band** — a pair is its person, a named room
	// its name, a group nobody has named its people, and none of the three may
	// land in hers (that is the rule the fold buys: not a nudge out of the band,
	// a wheel that does not contain it).
	for (const [title, named, others] of [
		["Hi", false, ["bob"]],
		["The Trio", true, ["bob", "milo"]],
		["Hi", false, ["bob", "milo"]],
	]) {
		const h = pane_hue(title, named, others, "Lyra")
		assert.ok(h < low || h >= high, `${others.join(", ")} draws ${h}, out of her band`)
	}
	// A box nobody can name has no word of its own to paint with (`box_chat`),
	// and the sheet's own `--h` stands then (`App.svelte`, `ground`).
	assert.equal(pane_hue("Hi", false, [], ""), null)
	assert.equal(pane_hue(NEW_CHAT, false, [], ""), null)
})

test("the room's one sentence about the box, and none when it has no name", () => {
	assert.match(mention_hint("Lyra"), /^Lyra is in here too — say @Lyra when you want a word\.$/)
	assert.equal(mention_hint(""), "")
	assert.equal(mention_hint(undefined), "")
	assert.equal(mention_hint("  "), "")
})

test("a direct channel is a pair: one thread, no list to edit, no name to give", () => {
	// The owner's ruling, 2026-09-28: **a chat with one other person cannot
	// change its participants.** The pair is keyed person-to-person — nobody to
	// add (a third name is a group, which is a different chat, `one_to_one_with`
	// the door it goes through) and nobody to remove (a room of one is no pair) —
	// so the one thing its settings screen can change is whether the box answers
	// in it (`assistant_in`, the screen's own checkmark).
	assert.ok(pair(["me", "bob"], "me"), "two people are a pair")
	assert.ok(pair(["bob", "me"], "me"), "the pair, whichever order")
	assert.ok(!pair(["me"], "me"), "you alone are not a pair")
	assert.ok(!pair([], "me"), "nor a room with nobody in it")
	assert.ok(!pair(["me", "bob", "milo"], "me"), "a third name is a group")
	assert.ok(!pair(undefined, "me"), "and a room the box has not answered for is not one either")
	// **One rule, not two.** The name question *is* the pair question
	// (`renamable` reads `pair`), so a direct channel cannot grow a list any more
	// than it can grow a name — and the pair rule is the one the screen hands to
	// `Members.svelte` as `pick={!direct}` (`settings.test.js`).
	const src = readFileSync(new URL("./lib/rooms.js", import.meta.url), "utf8")
	assert.match(src, /return !pair\(members, me\)/)
	for (const people of [["me", "bob"], ["bob", "me"], ["me"], [], ["me", "bob", "milo"]])
		assert.equal(
			renamable(people, "me"),
			!pair(people, "me"),
			`renamable is !pair, for ${JSON.stringify(people)}`
		)
})

test("a name is only given where a name is read: a group's, or the box's thread", () => {
	// The owner's ruling, WhatsApp's and ours: **a group can be renamed, a chat
	// with another person cannot.** A direct channel is named by who it is with
	// (`row_title`), so a name typed onto it is read by nothing but its own
	// header — and a pair has one channel, so there is no second one to tell
	// apart by name either.
	assert.ok(!renamable(["me", "bob"], "me"), "a direct channel has no name to give")
	assert.ok(renamable(["me", "bob", "milo"], "me"), "a group does")
	assert.ok(renamable(["me"], "me"), "the box's own thread is yours alone")
	assert.ok(renamable([], "me"), "and a room with nobody in it but you")
	assert.ok(!renamable(["bob", "me"], "me"), "the pair, whichever order")
})

test("a pick of one person opens the channel you have — never a second", () => {
	// **A pair has one channel** (`docs/tavla.md` §0): her place in it is a flag
	// on that channel, so "assistant off" is the same direct channel with her
	// taken out, not another room for the same two people. The rule stands where
	// a room is made (`store/room.js::start_room`), before a pickup is held.
	const src = readFileSync(new URL("./store/room.js", import.meta.url), "utf8")
	assert.match(src, /import \{[^}]*one_to_one_with[^}]*\} from "\.\.\/lib\/rooms\.js"/, "the pair's own rule")
	const at = src.indexOf("export async function start_room(")
	assert.ok(at > -1, "the room's start is the store's own")
	const body = src.slice(at, src.indexOf("\n}", at))
	assert.match(body, /names\.length === 1/, "asked of a pick that is one person")
	assert.match(
		body,
		/one_to_one_with\(get\(conversations\), get\(me\$\), names\[0\]\)/,
		"…finds the channel you have with them"
	)
	assert.match(body, /await set_room\(one\.id, names, assistant\)/, "edits it — her flag and all")
	assert.match(body, /if \(view\) switch_chat\(one\.id\)/, "and opens it, once the box agreed")
	assert.match(body, /return hold_room\(names, assistant, title\)/, "everything else is only *held* — the name with it")
})

test("the group door's confirm is the one act; nothing is held on a tick", () => {
	// The old panel held a pick on every tick (`hold_room`) so the chat behind it
	// showed the room being built. The group picker has nothing behind it to show:
	// the ticks are its own state, and `Start` is the one act — it leaves for a
	// fresh draft (`Sidebar.svelte`'s `start_group`) and the room follows the
	// first send. `hold_room` stays exactly where it was: the *unborn* half of
	// `start_room`, never a door of its own.
	const store = readFileSync(new URL("./store/room.js", import.meta.url), "utf8")
	const at = store.indexOf("export async function hold_room(")
	assert.ok(at > -1, "the hold is the store's own")
	const hold = store.slice(at, store.indexOf("\n}", at))
	assert.ok(
		!/one_to_one_with|switch_chat|set_room\(/.test(hold),
		"holding opens no channel and PATCHes no room"
	)
	assert.match(hold, /armed\$\.set\(\{ id, members, assistant, title: String\(title \?\? ""\)\.trim\(\) \}\)/, "it holds the pickup, and only that")
	const picker = readFileSync(new URL("./NewGroup.svelte", import.meta.url), "utf8")
	assert.ok(!/on_tick/.test(picker), "a tick holds nothing: the confirm is the one act")
	assert.ok(!/hold_room\(/.test(picker), "and the picker holds no room of its own")
	assert.match(picker, /disabled=\{!group_ready\(chosen\)\}/, "and it waits for the second name")
	const drawer = readFileSync(new URL("./Sidebar.svelte", import.meta.url), "utf8")
	assert.match(drawer, /start_room\(names, assistant, title\)/, "the confirm goes through the start, name and all")
	assert.ok(!/arm_pick|hold_room\(/.test(drawer), "the drawer holds nothing of its own")
})

test("a tap's room lands in the tap's own task", () => {
	// **The pickup is set without yielding** where your name is already in hand
	// (`me$`, `store/room.js::my_name`): a draft nobody is named in yet reads as
	// the box's own (`lib/rooms.js::her_chat`), so one microtask between the tap
	// and the hold is a pane the drawer draws and takes back — the list moves
	// under it and every face re-decodes (the owner's report, 2026-10-02:
	// *every user icon flashes when selecting sara to start a new conversation*).
	const store = readFileSync(new URL("./store/room.js", import.meta.url), "utf8")
	const at = store.indexOf("export async function hold_room(")
	const hold = store.slice(at, store.indexOf("\n}", at))
	assert.match(hold, /const held = get\(me\$\)/, "the name in hand is read first")
	assert.match(
		hold,
		/room_list\(held \|\| \(await my_name\(\)\), names\)/,
		"and the ask is only the fallback: nothing awaits when it is known"
	)
})

test("a person's own chat begins with the two of you — her place is an argument", () => {
	// The owner's report: tapping a name in the drawer started a conversation
	// with the box already in it. A chat with a person is *them*; asking for her
	// is the room's own settings screen (`ChatSettings.svelte`), so no door may
	// assume her — the rule is the signature's, so the next caller cannot forget
	// it.
	const store = readFileSync(new URL("./store/room.js", import.meta.url), "utf8")
	assert.match(
		store,
		/export async function start_room\(names, assistant, title = ""\)/,
		"no default for her place: it is asked for at every door (the name is optional)"
	)
	assert.match(store, /export async function set_room\(id, names, assistant\)/, "and the same where a room is edited")
	const drawer = readFileSync(new URL("./Sidebar.svelte", import.meta.url), "utf8")
	assert.match(drawer, /start_room\(\[person\], false\)/, "a person's door starts people only")
	assert.match(
		drawer,
		/start_room\(names, assistant, title\)/,
		"and the group's door passes what its ticks — and its name field — say"
	)
})

// ── The dot ────────────────────────────────────────────────────────────
test("a dot is the box's unread, minus the room you are reading right now", () => {
	// Unread, not on screen: a dot.
	assert.ok(row_unread(true, "c1", "c2", true))
	assert.ok(row_unread(true, "c1", null, true))
	// The room on screen, in front: its mark is being written as you look, so
	// the dot and the watermark agree ("in front is quiet and read").
	assert.ok(!row_unread(true, "c1", "c1", true))
	// On screen but not in front — a hidden tab, another window: nothing is
	// marked, so the dot stands.
	assert.ok(row_unread(true, "c1", "c1", false))
	// Read, no dot anywhere.
	assert.ok(!row_unread(false, "c1", "c2", true))
})
