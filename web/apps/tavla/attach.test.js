import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { get } from "svelte/store"
import { compile } from "svelte/compiler"

import { create_tray, left_behind, sendable } from "./lib/attach.js"

/** Only `name` and `type` are ever read off a file (and `size`, by nothing here). */
const file = (name, type = "") => ({ name, type })

const ID = "hobab_dabab_kizuz_bogab"

test("a file goes up as soon as it is picked, and is sendable when it lands", async () => {
	let land
	const tray = create_tray((f) => new Promise((res) => (land = res)))
	const going = tray.add([file("cat.png", "image/png")])

	const [sending] = get(tray.files$)
	assert.equal(sending.name, "cat.png")
	assert.equal(sending.state, "sending", "no record, no id, nothing to send")
	assert.equal(sending.image, true, "the name says picture — the chip may show it")
	assert.equal(tray.take().length, 0, "a file in flight is not sendable")

	land({ id: ID, name: "cat.png" })
	await going

	const [ready] = get(tray.files$)
	assert.equal(ready.state, "ready")
	assert.equal(ready.id, ID)
	assert.equal(ready.url, `/kurji/${ID}`)
})

test("the name the message carries is the file's own", async () => {
	const tray = create_tray(async () => ({ id: ID, name: "somebody-elses-name.jpg" }))
	await tray.add([file("lake trip.jpg", "image/jpeg")])
	assert.equal(get(tray.files$)[0].name, "lake trip.jpg")
})

test("files go up together, in the order they arrived", async () => {
	const lands = []
	const tray = create_tray((f) => new Promise((res) => lands.push([f.name, res])))
	const going = tray.add([file("a.txt", "text/plain"), file("b.txt", "text/plain")])
	assert.deepEqual(get(tray.files$).map((f) => f.name), ["a.txt", "b.txt"])
	// The second answers first: landing order is not pick order.
	lands[1][1]({ id: "babab_babab_babab_babab" })
	lands[0][1]({ id: ID })
	await going
	assert.deepEqual(get(tray.files$).map((f) => f.id), [ID, "babab_babab_babab_babab"])
})

test("an upload that fails says why, and stays out of the way of a send", async () => {
	const tray = create_tray(async () => {
		throw "413 the file is bigger than this box takes"
	})
	await tray.add([file("huge.mov", "video/quicktime")])
	const [held] = get(tray.files$)
	assert.equal(held.state, "error")
	assert.match(held.error, /413/)
	assert.equal(tray.take().length, 0)
	// Its chip is still there to show the reason (and to be taken off).
	assert.equal(get(tray.files$).length, 1)
})

test("a record that comes back without an id is a failure, not a message", async () => {
	const tray = create_tray(async () => ({ name: "cat.png" }))
	await tray.add([file("cat.png", "image/png")])
	assert.equal(get(tray.files$)[0].state, "error")
})

test("take() hands the landed files over and leaves the ones that failed", async () => {
	let uploads = 0
	const tray = create_tray(async (f) => {
		if (++uploads === 2) throw "500 nope"
		return { id: ID, name: f.name }
	})
	await tray.add([file("cat.png", "image/png")])
	await tray.add([file("huge.mov", "video/quicktime")])
	const taken = tray.take()
	assert.equal(taken.length, 1, "only what landed")
	assert.equal(get(tray.files$).length, 1, "the failure is the user's to see and clear")
	// A send's snapshot is the log's own shape: the view's fields and all
	// (`sync.js` narrows it to `{id, name}` for the wire).
	assert.deepEqual(Object.keys(taken[0]).sort(), ["id", "image", "key", "name", "state", "url"])
})

test("a POST that failed hands the files back", async () => {
	const tray = create_tray(async () => ({ id: ID, name: "cat.png" }))
	await tray.add([file("cat.png", "image/png")])
	const files = tray.take()
	tray.restore(files)
	const held = get(tray.files$)
	assert.equal(held.length, 1)
	assert.equal(held[0].id, ID, "the record still exists — nothing to upload again")
})

test("taking a file off the tray takes it off for good, landing or not", async () => {
	let land
	const tray = create_tray((f) => new Promise((res) => (land = res)))
	const going = tray.add([file("cat.png", "image/png")])
	const [key] = get(tray.files$).map((f) => f.key)
	tray.remove(key)
	land({ id: ID, name: "cat.png" })
	await going
	assert.deepEqual(get(tray.files$), [], "a removed file has nobody to tell")
})

test("an empty pick, a null file: nothing to upload, nothing to show", async () => {
	const tray = create_tray(async () => assert.fail("nothing should be uploaded"))
	assert.deepEqual(await tray.add([]), [])
	assert.deepEqual(await tray.add([null]), [])
	assert.deepEqual(get(tray.files$), [])
})

test("a send says which chips it left behind — the failures, by name", async () => {
	const tray = create_tray((f) =>
		f.name === "slow.png"
			? new Promise(() => {})
			: f.name === "huge.mov"
				? Promise.reject("413 the file is bigger than this box takes")
				: Promise.resolve({ id: ID, name: f.name })
	)
	tray.add([file("slow.png", "image/png")])
	await tray.add([file("cat.png", "image/png")])
	await tray.add([file("huge.mov", "video/quicktime")])
	const taken = tray.take()
	assert.deepEqual(left_behind(get(tray.files$)), ["huge.mov"], "the failed chip, by name")
	assert.equal(taken.length, 1, "the landed file rode the message, the one in flight did not")
	assert.deepEqual(left_behind(taken), [], "nothing about the message is left behind")
	assert.deepEqual(left_behind([]), [])
})

test("blanking the tray takes a file mid-flight with it, whoever it was landing for", async () => {
	// A draft belongs to the chat it was filled in: switching chats blanks the
	// tray (store.js's `clear_attachments`), and a file already on its way — its
	// chip gone, its record unreferenced — has nobody left to tell.
	let land
	const tray = create_tray((f) => new Promise((res) => (land = res)))
	const going = tray.add([file("cat.png", "image/png")])
	tray.clear()
	assert.deepEqual(get(tray.files$), [], "the tray is blank")
	land({ id: ID, name: "cat.png" })
	await going
	assert.deepEqual(get(tray.files$), [], "the late landing has nobody to tell")
})

test("a chip whose thumbnail fails drops the picture", async () => {
	// The chip's own promise (its header): a picture the box can't serve is
	// dropped and the name stays. `{#if file.image && !broken.includes(…)}` is
	// what draws it, and Svelte re-evaluates a block only when the identifiers
	// *it can see* change — behind a helper the set changed and nothing
	// redrew, leaving the browser's torn-image glyph on screen. The compiled
	// block is the pin: its dirty mask must name `broken`.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	const { js } = compile(src, { generate: "dom", filename: "FileChips.svelte" })
	assert.match(
		js.code,
		/dirty & \/\*[^*]*\bbroken\b[^*]*\*\//,
		"the picture goes when `broken` changes"
	)
})

test("the chip's waiting state is read in the template, never behind a helper", () => {
	// The three new pieces (`asking`/`waiting`/`shown`) are read *in the
	// template* for the same reason `broken` is: a `{#if}` or a `class:` behind
	// a helper never re-ran. The compiled masks are the pin — `asking` takes
	// the picture out while the door is asked, `waiting` shows the spinner, and
	// `shown` the src — or a build that landed would leave the chip on "name +
	// spinner" for ever (the defect the `@utils/derives` ask exists to cure).
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	const { js } = compile(src, { generate: "dom", filename: "FileChips.svelte" })
	assert.match(js.code, /dirty & \/\*[^*]*\basking\b[^*]*\*\//, "the picture's block sees the ask")
	assert.match(js.code, /dirty & \/\*[^*]*\bwaiting\b[^*]*\*\//, "the spinner sees the wait")
	assert.match(js.code, /dirty & \/\*[^*]*\bshown\b[^*]*\*\//, "the src sees the bytes the ask brought")
})

// ── the send guard (`sendable`, read by the Send mark and by `submit`) ──

test("the words are the message, trimmed; whitespace is not words", () => {
	assert.ok(sendable({ text: "hello" }))
	assert.ok(sendable({ text: "  hello  " }), "the box stores a markdown line: the trim is the rule's")
	assert.ok(!sendable({ text: "   " }), "a box of spaces sends nothing")
	assert.ok(!sendable({ text: "" }))
	assert.ok(!sendable(), "nothing at all is not a message")
})

test("a message may be files and no words — and only files that landed count", () => {
	const ready = { key: 1, name: "cat.png", state: "ready" }
	const failed = { key: 2, name: "huge.mov", state: "error" }
	const sending = { key: 3, name: "slow.png", state: "sending" }

	assert.ok(sendable({ text: "", files: [ready] }), "a landed file is a message")
	// **The live bug**: a tray holding only failed files enabled Send, and the
	// tap did nothing at all — `take` keeps `state === "ready"` and nothing else.
	assert.ok(!sendable({ files: [failed] }), "a tray of only failed files is not a message")
	assert.ok(!sendable({ files: [sending] }), "nor is one still going up")
	assert.ok(!sendable({ files: [] }))
	// The words are the person's and are not held hostage to a file: a failed
	// chip rides beside them, and the tray says the send went without it.
	assert.ok(sendable({ text: "the lake", files: [failed, ready] }))
})

test("a send waits for a file in flight, and for the box's own hold", () => {
	const ready = { key: 1, name: "cat.png", state: "ready" }
	assert.ok(!sendable({ text: "hi", files: [ready], uploading: true }), "a file still going up holds it")
	assert.ok(!sendable({ text: "hi", wait: true }), "and a one-to-one mid-turn (409) holds it")
	assert.ok(sendable({ text: "hi", files: [ready] }), "with neither, it sends")
})

// ── the tray and the chat it was filled in ─────────────────────────

test("a switch of chat drops the tray, wherever the switch came from", () => {
	// **A draft belongs to the chat it was made in.** The store's own ways into
	// another room (`store/room.js`) are the seam, not the gestures that reach
	// them — a notice's link, a row's click, a delete's fallback and a new chat
	// all cross here — so a file picked in the chat just left cannot ride the
	// next send into the next one. The tray's own door is `store/tray.js`'s
	// (`create_tray().clear`), one home beside the composer's `drop()` for the
	// words.
	const src = readFileSync(new URL("./store/room.js", import.meta.url), "utf8")
	assert.match(src, /import \{[^}]*clear_attachments[^}]*\} from "\.\/tray\.js"/, "the tray's own door")
	for (const way of ["new_chat", "switch_chat"]) {
		const at = src.indexOf(`export function ${way}(`)
		assert.ok(at > -1, `${way} is the room's own`)
		const body = src.slice(at, src.indexOf("\n}", at))
		assert.match(body, /clear_attachments\(\)/, `${way} leaves the tray behind`)
	}
})

test("the send guard has one home: the store asks `sendable`", () => {
	// `store/turns.js`'s sender hand-spelled "words trimmed or files" beside
	// this file's `sendable`; the audit's finding was the same rule in two
	// places. The store asks the rule (`lib/attach.js`) and never re-spells it.
	// (`edit_user`'s own `!text && !files.length` is a *different* rule: those
	// files are a message's landed attachments, without a tray's `state`.)
	const src = readFileSync(new URL("./store/turns.js", import.meta.url), "utf8")
	assert.match(src, /import \{[^}]*sendable[^}]*\} from "\.\.\/lib\/attach\.js"/, "the rule, not a copy of it")
	const at = src.indexOf("export async function send(")
	assert.ok(at > -1, "the sender is the store's own")
	const head = src.slice(at, src.indexOf("\n}", at))
	assert.match(head, /sendable\(\{ text, files: get\(attachments\) \}\)/, "the store asks the rule itself")
	assert.ok(!/!\s*text\s*&&\s*!files\.length/.test(head), "and never spells the send guard again")
})
