/**
 * The chat's notification budget, held without a browser (`lib/notices.js`):
 * the words, the two rules about *which* room is worth a bubble, and the
 * window that makes a burst one sentence. The clock is hand-wound, and the
 * voice is a recorder, so a test says exactly what was said and when.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { CHATS_TAG, NOTICE_WINDOW, create_chats, sentence } from "./lib/notices.js"

/** A hand-wound clock, as `read.test.js` has one. */
function clock() {
	let next = 0
	const timers = new Map()
	return {
		set: (fn) => {
			timers.set(++next, fn)
			return next
		},
		clear: (id) => timers.delete(id),
		wind: () => {
			const all = [...timers]
			timers.clear()
			for (const [, fn] of all) fn()
		},
		waiting: () => timers.size,
	}
}

/** The voice, recorded: every badge, every bubble, every close. */
function voice() {
	const said = []
	return {
		said,
		badge: (n) => said.push(["badge", n]),
		show: (n) => said.push(["show", n]),
		close: () => said.push(["close"]),
	}
}

/** A sidebar row, in the box's own shape (`Summary`). */
const row = (id, { unread = false, title = "Groceries", who = "", members = [], last = true } = {}) => ({
	id,
	title,
	unread,
	members,
	last: last ? { author: who, name: who, preview: "…", at: 1 } : null,
})

/** Chats the tab is not looking at, and a page that is somewhere else. */
const budget = (over = {}) => {
	const c = clock()
	const v = voice()
	return {
		c,
		v,
		chats: create_chats({ speak: v, set: c.set, clear: c.clear, me: "me", ...over }),
	}
}

// ── The words (§8) ─────────────────────────────────────────────────────
test("one room names who spoke and where; the box finished, a person wrote", () => {
	assert.equal(
		sentence([{ id: "c", who: "Lyra", box: true, room: "Groceries" }]),
		"Lyra finished in Groceries.",
	)
	assert.equal(
		sentence([{ id: "c", who: "anna", box: false, room: "the kitchen" }]),
		"anna wrote in the kitchen.",
	)
	// Nobody we can name: the room is still worth naming, and the verb cannot
	// claim the box answered.
	assert.equal(sentence([{ id: "c", who: "", box: true, room: "Groceries" }]), "Someone wrote in Groceries.")
	// **No name to say is no room clause**: a pair's row is the person
	// (`words` below reads that from `members` and `me`), and `milo wrote in
	// milo.` names the very person the sentence already names.
	assert.equal(sentence([{ id: "c", who: "anna", box: false, room: "" }]), "anna wrote.")
	assert.equal(sentence([{ id: "c", who: "Lyra", box: true, room: "" }]), "Lyra finished.")
	assert.equal(sentence([{ id: "c", who: "", box: false, room: "" }]), "Someone wrote.")
})

test("many rooms are counted, never listed", () => {
	assert.equal(sentence([{ id: "a" }, { id: "b" }, { id: "c" }]), "3 chats have new messages.")
	// Two is already "many": one sentence per kind, not one per room.
	assert.equal(sentence([{ id: "a" }, { id: "b" }]), "2 chats have new messages.")
})

// ── A room this device already knew ────────────────────────────────────
test("a room the device never held is a dot, never a bubble — the fresh install", () => {
	const b = budget()
	// Fifty unread rooms arriving at a device that had never seen the sidebar:
	// the count is honest (dots are the box's truth), the bubble is nobody's.
	b.chats.view([
		row("a", { unread: true }),
		row("b", { unread: true, title: "the kitchen", who: "anna" }),
	])
	assert.equal(b.c.waiting(), 0, "nothing is owed a sentence")
	assert.deepEqual(b.v.said, [["badge", 2]], "the tab wears the count")
})

test("a room the device held, now unread, is one bubble — in `last`'s own words", () => {
	const b = budget({ knew: [row("a", { unread: false }), row("b", { unread: false })] })
	const said = b.chats.view([
		row("a", { unread: true, title: "Groceries", who: "", last: false }),
		row("b", { unread: true, title: "the kitchen", who: "anna", members: ["me", "anna"] }),
	])
	assert.deepEqual(said, { rose: true, fell: false })
	b.c.wind()
	const shown = b.v.said.find(([what]) => what === "show")
	assert.equal(shown[1].tag, CHATS_TAG, "one stable id, so a second replaces the first")
	assert.equal(shown[1].title, "2 chats have new messages.")
	assert.equal(shown[1].chat, null, "several rooms: nothing in particular to open")
})

test("one room, one sentence, and a click that names it", () => {
	const b = budget({ knew: [row("babab_dabab", { unread: false })] })
	b.chats.view([row("babab_dabab", { unread: true, title: "Groceries", who: "Lyra" })])
	b.c.wind()
	const [, shown] = b.v.said.find(([what]) => what === "show")
	assert.equal(shown.title, "Lyra finished in Groceries.")
	assert.equal(shown.chat, "babab_dabab", "a click opens the room")
})

test("who spoke is the room's people, not a guess: a member wrote, anything else finished", () => {
	const b = budget({ knew: [row("c", { unread: false })] })
	// The box's own name is nobody in the room — it is not a member of it.
	b.chats.view([row("c", { unread: true, who: "Lyra", members: ["me", "anna", "bo"] })])
	b.c.wind()
	assert.equal(b.v.said.find(([w]) => w === "show")[1].title, "Lyra finished in Groceries.")
	// A person is in `members`, whoever they are.
	const c = budget({ knew: [row("c", { unread: false })] })
	c.chats.view([row("c", { unread: true, who: "anna", members: ["me", "anna", "bo"] })])
	c.c.wind()
	assert.equal(c.v.said.find(([w]) => w === "show")[1].title, "anna wrote in Groceries.")
})

// ── A pair is the person, never a room ────────────────────────────────
test("a pair's sentence names no room: the row is the person, and the words say so", () => {
	// The bug (the owner's, 2026-10-09): the row is `milo`, and the sentence
	// named the room after him — `milo wrote in milo.` A row's `members` include
	// you, so `me` is what tells the pair from the group `named_room` refuses.
	const b = budget({ knew: [row("c", { unread: false })] })
	b.chats.view([
		row("c", { unread: true, title: "milo", who: "milo", members: ["me", "milo"] }),
	])
	b.c.wind()
	const [, shown] = b.v.said.find(([w]) => w === "show")
	assert.equal(shown.title, "milo wrote.")
	assert.equal(shown.chat, "c")

	// The box speaking in that pair is no place either.
	const c = budget({ knew: [row("c", { unread: false })] })
	c.chats.view([
		row("c", { unread: true, title: "milo", who: "Lyra", members: ["me", "milo"] }),
	])
	c.c.wind()
	assert.equal(c.v.said.find(([w]) => w === "show")[1].title, "Lyra finished.")

	// A group keeps its room clause — the pair rule is a pair's alone.
	const g = budget({ knew: [row("c", { unread: false })] })
	g.chats.view([
		row("c", { unread: true, title: "the kitchen", who: "anna", members: ["me", "anna", "bo"] }),
	])
	g.c.wind()
	assert.equal(g.v.said.find(([w]) => w === "show")[1].title, "anna wrote in the kitchen.")
})

// ── The window: a burst is one sentence ────────────────────────────────
test("a burst inside the window is one bubble, and it waits", () => {
	// The device held all three rooms, and one view arrives saying all three are
	// unread — a phone back from a day away, or three messages landing together.
	const b = budget({
		knew: [row("a", { unread: false }), row("b", { unread: false }), row("c", { unread: false })],
	})
	assert.equal(NOTICE_WINDOW, 2000, "the app's own two seconds")
	b.chats.view([
		row("a", { unread: true }),
		row("b", { unread: true }),
		row("c", { unread: true }),
	])
	assert.equal(b.c.waiting(), 1, "one timer, one sentence to come — not three")
	// Pings behind the rise keep arriving (a title, a running turn): the same
	// rooms say the same thing, and nothing is owed a second time.
	b.chats.view([
		row("a", { unread: true }),
		row("b", { unread: true }),
		row("c", { unread: true }),
	])
	assert.equal(b.c.waiting(), 1)
	b.c.wind()
	const shown = b.v.said.filter(([what]) => what === "show")
	assert.equal(shown.length, 1, "one bubble, not three")
	assert.equal(shown[0][1].title, "3 chats have new messages.")
	// The same tag again: the browser replaces the standing bubble.
	assert.equal(shown[0][1].tag, CHATS_TAG)
})

// ── In front is quiet *and* read ───────────────────────────────────────
test("in front says nothing — the dot and the tab are the truth", () => {
	const b = budget({ knew: [row("c", { unread: false })], front: () => true })
	b.chats.view([row("c", { unread: true, who: "anna" })])
	b.c.wind()
	assert.equal(b.v.said.filter(([w]) => w === "show").length, 0)
	// Not held for later either: the room on screen is being marked read in the
	// same breath (`read.js`), and a bubble about it would be stale news.
	assert.equal(b.v.said.filter(([w]) => w === "close").length, 0, "there was nothing to close")
	assert.deepEqual(b.v.said[0], ["badge", 1])
})

	test("reading the room clears the bubble; the last room read closes it", () => {
	const b = budget({ knew: [row("c", { unread: false })] })
	b.chats.view([row("c", { unread: true, who: "anna", members: ["me", "anna"] })])
	b.c.wind()
	assert.equal(b.v.said.filter(([w]) => w === "show").length, 1)
	// The watermark advanced; the box's next view says so.
	b.chats.view([row("c", { unread: false, who: "anna", members: ["me", "anna"] })])
	assert.equal(b.v.said.filter(([w]) => w === "close").length, 1, "the bubble went with the dot")
	assert.deepEqual(b.v.said.at(-2), ["badge", 0], "and the tab let the count go")
	// And the read room is not news again if it merely comes back in the list.
	b.chats.view([row("c", { unread: false, who: "anna", members: ["me", "anna"] })])
	assert.equal(b.v.said.filter(([w]) => w === "show").length, 1)
})

test("a room read while another is still unread keeps the sentence honest", () => {
	const b = budget({
		knew: [row("a", { unread: false }), row("b", { unread: false })],
	})
	b.chats.view([
		row("a", { unread: true, title: "Groceries", who: "Lyra" }),
		row("b", { unread: true, title: "the kitchen", who: "anna" }),
	])
	b.c.wind()
	assert.equal(b.v.said.find(([w]) => w === "show")[1].title, "2 chats have new messages.")
	// One of them read: the sentence is about what is left.
	b.chats.view([
		row("a", { unread: false, title: "Groceries", who: "Lyra", members: ["me", "anna", "bo"] }),
		row("b", { unread: true, title: "the kitchen", who: "anna", members: ["me", "anna", "bo"] }),
	])
	const shown = b.v.said.filter(([w]) => w === "show")
	assert.equal(shown.at(-1)[1].title, "anna wrote in the kitchen.")
	assert.equal(shown.at(-1)[1].chat, "b")
})

// ── The tab's count ────────────────────────────────────────────────────
test("the count is the box's own dots, minus the room being read right now", () => {
	const b = budget({
		knew: [row("a", { unread: false }), row("b", { unread: false })],
		open: () => "a",
		front: () => true,
	})
	b.chats.view([row("a", { unread: true }), row("b", { unread: true })])
	assert.deepEqual(b.v.said, [["badge", 1]], "the room on screen is being read, not announced")
	// The same rows with the tab elsewhere: both count.
	const c = budget({ open: () => "a", front: () => false })
	c.chats.view([row("a", { unread: true }), row("b", { unread: true })])
	assert.deepEqual(c.v.said, [["badge", 2]])
	// A view that moved nothing writes nothing.
	c.chats.view([row("a", { unread: true }), row("b", { unread: true })])
	assert.deepEqual(c.v.said, [["badge", 2]])
})

test("a deleted room leaves the sentence; nothing is said about it", () => {
	const b = budget({ knew: [row("a", { unread: false })] })
	b.chats.view([row("a", { unread: true, who: "anna", members: ["me", "anna"] })])
	b.c.wind()
	// The bubble is up, and the room leaves the box's list entirely.
	b.chats.view([])
	assert.equal(b.v.said.filter(([w]) => w === "close").length, 1)
	assert.equal(b.v.said.filter(([w]) => w === "show").length, 1)
})
