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
	door,
	DOOR_PLAIN,
	DOOR_TURN,
	face_of,
	faces_of,
	mentions,
	members_of,
	mention_hint,
	named_room,
	one_to_one_with,
	others,
	pickup_for,
	picker_head,
	room_title,
	row_title,
	row_unread,
	same_names,
	threadless,
} from "./lib/rooms.js"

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
	// `assistant: false` is the picker's other act (`docs/tavla.md` §1): the box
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
test("the box's own row is the room, and the picker's word stands until it lands", () => {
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
// `Summary` were right — the fault was the picker's pickup outliving the row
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

test("the box's place is the picker's word, then the row's, and in is the default", () => {
	// A room this device edited: it knows.
	assert.ok(assistant_in({ id: "c1", members: ["me", "anna"], assistant: true }, "c1"))
	assert.ok(!assistant_in({ id: "c1", members: ["me", "anna"], assistant: false }, "c1"))
	// The picker's word is for the room it was made in, never another.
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

// ── The panel's one head ─────────────────────────────────────────────
test("the panel's head says which list this is", () => {
	// Ticks: a fresh room is started, the room on screen is edited — the head
	// a person already knows from the room's own picker. (The drawer's list is
	// where a tap opens a chat now, so there is no doors mode to tell apart.)
	assert.equal(picker_head(true), "Start a chat with…")
	assert.equal(picker_head(false), "Who's in this chat?")
})

// ── What the drawer calls a chat ───────────────────────────────────────
test("the drawer names a chat by who it is with, never by its topic", () => {
	const me = "alice"
	const topic = "what's the weather doing for the ride home?"
	// A one-to-one is the person, whatever the box titled the thread — the
	// topic title belongs to the header and the export.
	assert.equal(row_title({ members: ["alice", "bob"], title: topic }, me, "Lyra"), "bob")
	// …and it stays the person's with the box in it: the box answers in every
	// one-to-one, and the chat is still bob's.
	assert.equal(row_title({ members: ["bob", "alice"], assistant: true }, me, "Lyra"), "bob")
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
	// The box's own thread is the box — her mark rides the row with the name.
	assert.equal(row_title({ members: ["alice"], assistant: true }, me, "Lyra"), "Lyra")
	assert.equal(row_title({ members: ["alice"], title: topic }, me, "Lyra"), "Lyra")
	// A box with no name, or a row with nobody in it: no name to give — the
	// caller's fallback, and never this function's topic title.
	assert.equal(row_title({ members: ["alice", "bob", "milo"], title: topic }, me, ""), "bob and milo")
	assert.equal(row_title({ members: [] }, me, "Lyra"), "")
	assert.equal(row_title(undefined, me, "Lyra"), "")
})

test("the box's own door stands whether or not she has threads", () => {
	// The rule takes **no rows**, and that is the claim: a person's door waits
	// for a thread they have none of (`threadless`), but the box is a place to
	// work, many threads — each thread of hers is a row to continue, and this
	// dim door is where another begins.
	assert.ok(box_door("Lyra"))
	// …and a box with no name cannot be named, so there is no row to draw.
	assert.ok(!box_door(""))
	assert.ok(!box_door("   "))
	assert.ok(!box_door(undefined))
})

test("App's drawer draws that door from the rule, never from a thread count", () => {
	// The regression this pins: her door was once drawn only while she had no
	// thread at all, and a second thread with the box stopped being reachable.
	const src = readFileSync(new URL("./Sidebar.svelte", import.meta.url), "utf8")
	const markup = src.slice(src.lastIndexOf("</script>") + "</script>".length, src.indexOf("<style>"))
	assert.match(markup, /\{#if box_door\(\$assistant_name\)\}/)
	assert.ok(!/box_here/.test(src), "no thread-count condition stands in front of her door")
})

test("the people you have no thread with yet are the drawer's doors", () => {
	const me = "alice"
	const rows = [
		{ id: "c1", members: ["alice", "bob"] }, // a one-to-one with bob
		{ id: "r1", members: ["alice", "bob", "milo"] }, // a room with both
		{ id: "b1", members: ["alice"] }, // the box's own thread
	]
	const roster = [{ user: "alice" }, { user: "bob" }, { user: "milo" }, { user: "zoe" }]
	// You are never a row (`me`); bob has a thread to continue; milo only
	// shares a room — a room is its own row, and milo has no chat of their own
	// with you to continue — and zoe has nothing at all.
	assert.deepEqual(
		threadless(roster, rows, me).map((p) => p.user),
		["milo", "zoe"]
	)
	// A roster that has not answered, or one with a nameless entry: no doors.
	assert.deepEqual(threadless([], rows, me), [])
	assert.deepEqual(threadless(undefined, rows, me), [])
	assert.deepEqual(threadless([{ photo: "hobab_dabab" }], rows, me), [])
	// The roster's own order is the doors' order — auth's list, as it came.
	assert.deepEqual(
		threadless([{ user: "zoe" }, { user: "milo" }], rows, me).map((p) => p.user),
		["zoe", "milo"]
	)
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
	// The header's own line: a name the room carries, or the people themselves
	// — which is the one case the chips do not say again (`named_room`).
	assert.ok(named_room("Groceries"))
	assert.ok(!named_room("New chat"))
	assert.ok(!named_room(""))
	assert.ok(!named_room(undefined))
})

test("the room's one sentence about the box, and none when it has no name", () => {
	assert.match(mention_hint("Lyra"), /^Lyra is in here too — say @Lyra when you want a word\.$/)
	assert.equal(mention_hint(""), "")
	assert.equal(mention_hint(undefined), "")
	assert.equal(mention_hint("  "), "")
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
