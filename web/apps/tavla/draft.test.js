/**
 * **The draft that outlives its chat** (`lib/draft.js`): the key a draft is
 * kept under, what a save keeps of the box, and the ways a device's storage
 * can fail without taking the composer with it.
 *
 * No DOM: the module is the rule and `localStorage` is a parameter, so the
 * store here is a map with the three methods the browser's has (and, in the
 * failure cells, one that throws the way a sandboxed frame's does).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { get } from "svelte/store"

import { chip_label, create_tray } from "./lib/attach.js"
import { KEY_PREFIX, clear, draft_of, is_empty, key_of, load, read, save, spent } from "./lib/draft.js"

/** A `localStorage` that keeps what it is given. */
function device() {
	const held = new Map()
	return {
		held,
		getItem: (k) => (held.has(k) ? held.get(k) : null),
		setItem: (k, v) => held.set(k, String(v)),
		removeItem: (k) => held.delete(k),
	}
}

/** A store that refuses to be touched at all — a sandboxed frame's. */
const closed = {
	getItem() {
		throw new Error("denied")
	},
	setItem() {
		throw new Error("denied")
	},
	removeItem() {
		throw new Error("denied")
	},
}

/** A tray chip that landed: a record's id and the facts the label is built
 *  from (`lib/attach.js::create_tray`'s `settle`). A box-minted name (no
 *  person's word in it), so the label is the kind and the length. */
const landed = (over = {}) => ({
	key: 1,
	name: "",
	type: "audio/ogg",
	size: 2048,
	duration: 12,
	image: false,
	state: "ready",
	id: "rec_abc",
	url: "/kurji/rec_abc",
	...over,
})

test("one key per conversation, and a chat with no id has none", () => {
	// A draft must never resurrect into a different chat: the id is the key.
	assert.equal(key_of("a1"), `${KEY_PREFIX}a1`)
	assert.notEqual(key_of("a1"), key_of("a2"), "two ids never share a key")
	assert.ok(key_of("a1").startsWith(KEY_PREFIX), "the prefix is the file's own")
	assert.equal(key_of(null), null, "a fresh chat has no id to file under")
	assert.equal(key_of(undefined), null)
	assert.equal(key_of(""), null, "nor an empty one")

	// …and nothing is written for a chat that does not exist yet — no shared
	// "new chat" key that could leak one chat's words into the next.
	const store = device()
	save(null, { text: "unsent", chips: [] }, store)
	assert.equal(store.held.size, 0)
	assert.equal(load(null, store), null)
	clear(null, store)
})

test("a draft comes back to the chat it was typed in, and to no other", () => {
	const store = device()
	save("a1", draft_of({ text: "half a thought", files: [] }), store)
	assert.deepEqual(load("a1", store), { text: "half a thought", chips: [] })
	assert.equal(load("a2", store), null, "the neighbour's box is empty")
	assert.ok(store.held.has(key_of("a1")))
})

test("a landed chip is saved with every fact its label is drawn from", () => {
	const store = device()
	const chip = landed()
	save("a1", draft_of({ text: "listen", files: [chip] }), store)

	const back = load("a1", store)
	assert.equal(back.text, "listen")
	assert.equal(back.chips.length, 1)
	const one = back.chips[0]
	assert.deepEqual(one, {
		id: "rec_abc",
		name: "",
		type: "audio/ogg",
		size: 2048,
		duration: 12,
		image: false,
		url: "/kurji/rec_abc",
	})
	// Nothing a tray chip needs is invented: `state`/`key` are the tray's own
	// (the restore gives them back, with fresh keys), and a record id is the
	// whole reference — nothing is uploaded twice.
	assert.ok(!("state" in one) && !("key" in one))

	// The chip reads exactly as it did before the chat was left.
	assert.equal(chip_label(one, (n) => `${n} B`), chip_label(chip, (n) => `${n} B`))
	assert.match(chip_label(one, (n) => `${n} B`), /^Voice note · 0:12$/)
})

test("a chip that never landed is not saved: there is no record to come back as", () => {
	const [chip] = draft_of({
		text: "",
		files: [
			// Still going up, and refused: neither has a record id, so neither
			// can be a message's reference on the way back.
			landed({ key: 1, state: "sending", id: undefined, url: undefined }),
			landed({ key: 2, state: "error", id: undefined, url: undefined, error: "refused" }),
			// A chip whose state lied about its record is no better.
			landed({ key: 3, state: "ready", id: undefined, url: undefined }),
		],
	}).chips
	assert.equal(chip, undefined, "a draft of one that never landed is empty")
})

test("only the landed chips of a mixed tray are kept", () => {
	const draft = draft_of({
		text: "two files",
		files: [
			landed({ key: 1, id: "rec_1", state: "ready" }),
			landed({ key: 2, id: undefined, state: "sending" }),
			landed({ key: 3, id: "rec_3", state: "ready" }),
			landed({ key: 4, id: undefined, state: "error" }),
		],
	})
	assert.deepEqual(
		draft.chips.map((c) => c.id),
		["rec_1", "rec_3"],
	)
})

test("garbage reads as no draft, never as a throw", () => {
	assert.equal(read(null), null)
	assert.equal(read(""), null, "a key with nothing in it")
	assert.equal(read('{"text":"half'), null, "a truncated write")
	assert.equal(read("null"), null)
	assert.equal(read("[1,2,3]"), null, "a neighbour's array")
	assert.equal(read('"words"'), null)
	assert.equal(read('{"text":42,"chips":{}}'), null, "nothing readable in it")
	assert.equal(read('{"text":"","chips":[]}'), null, "an empty draft is no draft")
	assert.equal(read('{"chips":[{"nope":1}]}'), null, "a chip with no record id")
	// A well-formed one still reads.
	assert.deepEqual(read('{"text":"hi"}'), { text: "hi", chips: [] })
	assert.equal(read(JSON.stringify({ text: "", chips: [landed()] })).chips.length, 1)
})

test("a store that throws degrades to no draft — load, save and clear alike", () => {
	assert.equal(load("a1", closed), null)
	assert.equal(save("a1", { text: "hi", chips: [] }, closed), undefined)
	assert.equal(clear("a1", closed), undefined)

	// And a device with no storage at all is the same "none".
	assert.equal(load("a1", null), null)
	assert.equal(save("a1", { text: "hi", chips: [] }, null), undefined)
	assert.equal(clear("a1", null), undefined)
})

test("an emptied draft clears its key rather than storing an empty one", () => {
	const store = device()
	save("a1", { text: "hi", chips: [] }, store)
	assert.ok(store.held.has(key_of("a1")))

	// The person took the words back out: the key goes with them.
	save("a1", { text: "", chips: [] }, store)
	assert.ok(!store.held.has(key_of("a1")))

	// The same for a tray emptied by hand: nothing left to keep.
	save("a1", { text: "hi", chips: [landed()] }, store)
	save("a1", { text: "", chips: [] }, store)
	assert.ok(!store.held.has(key_of("a1")))
})

test("a send spends the draft; a refusal does not", () => {
	// `store/turns.js` answers `ok` for a message the box took and `queued` for
	// one the transport never got a door's answer for — a queued message is in
	// the log (`docs/tavla.md` §9, P8) and is not a failure.
	assert.ok(spent({ ok: true }))
	assert.ok(spent({ ok: true, queued: false }))
	assert.ok(spent({ queued: true }))
	assert.ok(!spent({ ok: false, error: "no" }), "a refusal keeps the words in the box")
	assert.ok(!spent({}), "and a door that answered nothing is no landing either")
	assert.ok(!spent(null), "a send that never went is not a spent draft")

	// A spent draft's key is gone — the same `clear` the composer calls.
	const store = device()
	save("a1", { text: "sent soon", chips: [] }, store)
	clear("a1", store)
	assert.equal(load("a1", store), null)
})

test("restored chips take fresh keys and are ready — and nothing is uploaded", () => {
	// The tray's own half of a restore (`create_tray`'s `adopt`, asked through
	// `store/tray.js`'s `restore_attachments`): a saved chip is a landed record
	// and comes back `ready`, under a key the tray has never used.
	let uploads = 0
	const tray = create_tray(() => {
		uploads++
		return Promise.resolve()
	})
	tray.add([{ name: "live.txt", type: "text/plain", size: 3 }])
	assert.equal(get(tray.files$)[0].key, 1, "the tray starts its own count")

	const back = tray.adopt([
		{ id: "rec_1", name: "a.png", type: "image/png", size: 9, image: true, url: "/kurji/rec_1" },
		{ id: "rec_2", name: "", type: "audio/ogg", duration: 12, image: false, url: "/kurji/rec_2" },
	])
	assert.deepEqual(
		back.map((c) => c.key),
		[2, 3],
		"fresh keys — a live chip's key is never re-used",
	)
	assert.ok(
		back.every((c) => c.state === "ready"),
		"a record that already landed has nothing to wait for",
	)
	assert.equal(uploads, 1, "only the live file went up: a restored chip uploads nothing")
	assert.equal(get(tray.files$).length, 3, "the two came back beside the one that was there")

	// The next arrival carries on from there.
	const [next] = tray.hold([{ id: "rec_3", name: "b" }])
	assert.equal(next.key, 4)

	// A chip with no record id is not one that can come back.
	assert.deepEqual(tray.adopt([{ name: "nothing", state: "error" }]), [])
	assert.deepEqual(tray.adopt(null), [])
})

test("the composer files the draft before it blanks the box, and on every move", () => {
	// The component's own wiring (`Composer.svelte`), the way `reply.test.js`
	// pins the chip: the rules above are pure and tested; this is that they are
	// *asked* — leaving saves before it blanks, and a move the App did not make
	// is still a move.
	const src = readFileSync(new URL("./Composer.svelte", import.meta.url), "utf8")
	const drop = src.slice(src.indexOf("export function drop()"))
	assert.ok(drop.indexOf("flush()") > -1, "leaving saves what the box holds")
	assert.ok(
		drop.indexOf("flush()") < drop.indexOf('input = ""'),
		"…before it blanks it",
	)
	assert.match(src, /current_id\.subscribe\(\(id\) => \{/, "the move the App did not make")
	assert.match(src, /if \(was != null\) save_draft\(was, draft_of\(/, "still files the old chat")
	assert.match(src, /restore\(id\)/, "and puts the next one's draft in the box")
	assert.match(src, /if \(chat != null && !input\) clear_draft\(chat\)/, "a send spends it")
	assert.match(src, /on:input=\{on_input\}/, "the words are kept on a pause")
})

test("the empties: what a save of nothing means", () => {	assert.ok(is_empty(null))
	assert.ok(is_empty({ text: "", chips: [] }))
	assert.ok(is_empty({}))
	assert.ok(!is_empty({ text: "x", chips: [] }))
	assert.ok(!is_empty({ text: "", chips: [landed()] }))
})
