import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { get } from "svelte/store"
import { compile } from "svelte/compiler"

import { create_tray, chip_label, left_behind, sendable, CHAT_BUDGET, give_back, pasted, pasted_file, record_chip } from "./lib/attach.js"
import { GUARD, read_clipboard } from "../../common/clipboard.js"

/** The real `bytes_to_pretty` — the label's 1024-based half — comes off
 *  `utils.js` with its own imports stripped (the note-renderer's trick,
 *  `apps/kurji/ingest.test.js`): the module reaches for the browser at the top
 *  and a plain `node --test` cannot import it. A chip's label is held against
 *  the very function `FileChips.svelte` hands it, not a stub of it. */
const utils_src = readFileSync(new URL("../../common/utils/utils.js", import.meta.url), "utf8")
	.replace(/^import .*$/gm, "")
	.replace(/^export \* from .*$/gm, "")
	.replace(/^export \{[^}]*\} from .*$/gm, "")
const { bytes_to_pretty } = await import(
	"data:text/javascript;base64," + Buffer.from(utils_src).toString("base64")
)

/** What a file carries into the tray from the picker: its name, mime and size. */
const file = (name, type = "", size) => ({ name, type, size })

const ID = "hobab_dabab_kizuz_bogab"

/**
 * A stand-in for the shared batch door (`common/stores/media.ts`'s
 * `post_many`): the tray hands it the whole add's drops and its per-file
 * report, and a cell settles one file at a time — the shape the real pool
 * reports in, completion order and all. `calls` is one entry per door call
 * (per add); each gate's `drop`, `land(record)` and `fail(reason)` are that
 * file's own.
 */
const batch_door = () => {
	const calls = []
	const upload = (drops, report) => {
		const gates = drops.map((drop) => {
			let settle
			const promise = new Promise((res) => (settle = res))
			return {
				drop,
				report,
				promise,
				land: (record) => {
					report(drop, record)
					settle(record)
				},
				fail: (error) => {
					report(drop, null, error)
					settle(null)
				},
			}
		})
		calls.push(gates)
		return Promise.all(gates.map((g) => g.promise))
	}
	return { calls, upload }
}

test("a file goes up as soon as it is picked, and is sendable when it lands", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("cat.png", "image/png")])

	const [sending] = get(tray.files$)
	assert.equal(sending.name, "cat.png")
	assert.equal(sending.state, "sending", "no record, no id, nothing to send")
	assert.equal(sending.image, true, "the name says picture — the chip may show it")
	assert.equal(tray.take().length, 0, "a file in flight is not sendable")

	door.calls[0][0].land({ id: ID, name: "cat.png" })
	await going

	const [ready] = get(tray.files$)
	assert.equal(ready.state, "ready")
	assert.equal(ready.id, ID)
	assert.equal(ready.url, `/kurji/${ID}`)
})

test("the name the message carries is the file's own", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("lake trip.jpg", "image/jpeg")])
	door.calls[0][0].land({ id: ID, name: "somebody-elses-name.jpg" })
	await going
	assert.equal(get(tray.files$)[0].name, "lake trip.jpg")
})

test("files go up together, in the order they arrived", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("a.txt", "text/plain"), file("b.txt", "text/plain")])
	assert.deepEqual(get(tray.files$).map((f) => f.name), ["a.txt", "b.txt"])
	// The second answers first: landing order is not pick order — so a chip is
	// landed by the drop it came from, never by its place in the answers.
	door.calls[0][1].land({ id: "babab_babab_babab_babab" })
	door.calls[0][0].land({ id: ID })
	await going
	assert.deepEqual(get(tray.files$).map((f) => f.id), [ID, "babab_babab_babab_babab"])
})

test("an upload that fails says why, and stays out of the way of a send", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("huge.mov", "video/quicktime")])
	door.calls[0][0].fail("413 the file is bigger than this box takes")
	await going
	const [held] = get(tray.files$)
	assert.equal(held.state, "error")
	assert.match(held.error, /413/)
	assert.equal(tray.take().length, 0)
	// Its chip is still there to show the reason (and to be taken off).
	assert.equal(get(tray.files$).length, 1)
})

test("a record that comes back without an id is a failure, not a message", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("cat.png", "image/png")])
	door.calls[0][0].land({ name: "cat.png" })
	await going
	assert.equal(get(tray.files$)[0].state, "error")
})

test("take() hands the landed files over and leaves the ones that failed", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const one = tray.add([file("cat.png", "image/png")])
	door.calls[0][0].land({ id: ID, name: "cat.png" })
	await one
	const two = tray.add([file("huge.mov", "video/quicktime")])
	door.calls[1][0].fail("500 nope")
	await two
	const taken = tray.take()
	assert.equal(taken.length, 1, "only what landed")
	assert.equal(get(tray.files$).length, 1, "the failure is the user's to see and clear")
	// A send's snapshot is the log's own shape: the view's fields and all
	// (`sync.js` narrows it to `{id, name}` for the wire). The label's facts
	// (`type`/`size`/`duration`) ride along, and hurt nothing there.
	assert.deepEqual(Object.keys(taken[0]).sort(), [
		"duration",
		"id",
		"image",
		"key",
		"name",
		"size",
		"state",
		"type",
		"url",
	])
})

test("a POST that failed hands the files back", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("cat.png", "image/png")])
	door.calls[0][0].land({ id: ID, name: "cat.png" })
	await going
	const files = tray.take()
	tray.restore(files)
	const held = get(tray.files$)
	assert.equal(held.length, 1)
	assert.equal(held[0].id, ID, "the record still exists — nothing to upload again")
})

test("taking a file off the tray takes it off for good, landing or not", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("cat.png", "image/png")])
	const [key] = get(tray.files$).map((f) => f.key)
	tray.remove(key)
	door.calls[0][0].land({ id: ID, name: "cat.png" })
	await going
	assert.deepEqual(get(tray.files$), [], "a removed file has nobody to tell")
})

test("an empty pick, a null file: nothing to upload, nothing to show", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	assert.deepEqual(await tray.add([]), [])
	assert.deepEqual(await tray.add([null]), [])
	assert.deepEqual(get(tray.files$), [])
	assert.equal(door.calls.length, 0, "no files, no batch")
})

test("a send says which chips it left behind — the failures, by name", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	// The slow file's door call never settles: it is still crossing at the send.
	tray.add([file("slow.png", "image/png")])
	const cat = tray.add([file("cat.png", "image/png")])
	door.calls[1][0].land({ id: ID, name: "cat.png" })
	await cat
	const huge = tray.add([file("huge.mov", "video/quicktime")])
	door.calls[2][0].fail("413 the file is bigger than this box takes")
	await huge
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
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("cat.png", "image/png")])
	tray.clear()
	assert.deepEqual(get(tray.files$), [], "the tray is blank")
	door.calls[0][0].land({ id: ID, name: "cat.png" })
	await going
	assert.deepEqual(get(tray.files$), [], "the late landing has nobody to tell")
})

// ── one add is one batch ──────────────────────────────────────────────

// The owner's own words for the shared door (`common/stores/media.ts`): "a
// batch of one is one card, one lane, one id". A pick, a paste and a drop are
// each **one add**, so each is one door call carrying that whole add — never a
// call per file, and never two adds sharing one batch.

test("one add is one batch: the whole pick crosses under a single door call", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("a.txt"), file("b.txt"), file("c.txt")])
	assert.equal(door.calls.length, 1, "one add, one batch — one id, one card, one plan")
	assert.deepEqual(
		door.calls[0].map((g) => g.drop.file.name),
		["a.txt", "b.txt", "c.txt"],
		"and every file of it, in the order it was picked",
	)
	door.calls[0].forEach((g) => g.land({ id: `id_${g.drop.file.name}` }))
	await going
	const two = tray.add([file("d.txt")])
	assert.equal(door.calls.length, 2, "a second add is a second batch")
	door.calls[1][0].land({ id: "id_d.txt" })
	await two
	assert.deepEqual(
		get(tray.files$).map((f) => f.id),
		["id_a.txt", "id_b.txt", "id_c.txt", "id_d.txt"],
	)
})

test("a failure lands on its own chip, and the rest of the batch lands", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("a.txt"), file("big.mov", "video/quicktime"), file("c.txt")])
	const [a, big, c] = door.calls[0]
	// Out of completion order, and the middle one fails: a positional patch
	// would put a.txt on c's record and lose big.mov's reason.
	c.land({ id: "id_c" })
	big.fail("413 the file is bigger than this box takes")
	a.land({ id: "id_a" })
	await going
	assert.deepEqual(
		get(tray.files$).map((f) => [f.name, f.state, f.id ?? f.error]),
		[
			["a.txt", "ready", "id_a"],
			["big.mov", "error", "413 the file is bigger than this box takes"],
			["c.txt", "ready", "id_c"],
		],
		"each chip on its own record; the failure keeps its own reason",
	)
	assert.equal(tray.take().length, 2, "the two that landed are the message")
})

test("the send waits while a chip crosses, and goes when the batch settles", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	/** Exactly what `store/tray.js`'s `uploading` derives (pinned below). */
	const crossing = (files) => files.some((f) => f.state === "sending")
	const going = tray.add([file("a.txt"), file("b.txt")])
	assert.ok(crossing(get(tray.files$)), "a file is still going up")
	assert.ok(
		!sendable({ text: "hi", files: get(tray.files$), uploading: crossing(get(tray.files$)) }),
	)

	door.calls[0][0].land({ id: "id_a" })
	assert.ok(crossing(get(tray.files$)), "one landed, one still crossing — the send still waits")
	assert.ok(
		!sendable({ text: "hi", files: get(tray.files$), uploading: crossing(get(tray.files$)) }),
	)

	door.calls[0][1].fail("500 nope")
	await going
	assert.ok(!crossing(get(tray.files$)), "nothing is on the wire any more")
	assert.ok(
		sendable({ text: "hi", files: get(tray.files$), uploading: crossing(get(tray.files$)) }),
		"the landed file is sendable; the failed chip does not hold the words",
	)
})

// ── tavla's door is the shared batch door ─────────────────────────────

test("tavla uploads through post_many: one batch id per add, no single-file path", () => {
	// The owner, 2026-10-06: *lets get rid of that single upload path
	// completely so no-one can use it in the future*. Tavla was the last
	// island on it — `post_progress("/kurji/kurji", file)`, one ad-hoc XHR per
	// file, no headers, no batch. The one door it now passes is the shared
	// batch door, and the id is minted **once per add** (inside the door), so
	// one add gets one `drop_id()`, one card and one plan — and nothing else
	// in tavla can reach the bare uploader.
	//
	// Read as text: `store/tray.js` imports `@stores/media`, whose closure
	// reaches the browser, so a plain `node --test` cannot load it.
	const src = readFileSync(new URL("./store/tray.js", import.meta.url), "utf8")
	assert.match(
		src,
		/media\.post_many\(drops, drop_id\(\), on_file\)/,
		"the shared batch door, one call per add (one drop_id, one plan)"
	)
	assert.match(
		src,
		/files\.some\(\(f\) => f\.state === "sending"\)/,
		"the composer waits while any chip of the batch still crosses"
	)
	assert.ok(!/post_progress/.test(src), "the per-file upload path is gone")
})

test("a crossing chip draws no spinner — the batch card carries the upload", () => {
	// The card (`common/comps/Upload.svelte`, through `media.ts`'s `post_many`)
	// now carries the count and the byte lanes, so the chip saying "uploading"
	// with its own spinner was the same fact twice. What stays on the chip is
	// what the card cannot know: the ✕ (`editable`), the failed mark with its
	// reason in `title`, and the plain, unlinked name a file with no record yet
	// has. The spinner is only the box *building a thumbnail* after a landing.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(
		src,
		/\{#if waiting\.includes\(of\(file\)\)\}\s*<span class="spinner"/,
		"the spinner is the thumbnail wait alone"
	)
	assert.ok(!/state === "sending"[\s\S]{0,40}spinner/.test(src), "the upload is told once")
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

// ── a library record becomes an attachment (the media picker's door) ──

test("a library record is a ready chip with no upload asked", () => {
	// **The picker's door, and it is not the file door.** A record the media
	// picker chose is already in kurji — that is what a record is — so holding
	// it must not mint a batch, not cross the wire, and not wait: the chip is
	// `ready` the moment it is held, and the same `take` sends its id.
	const door = batch_door()
	const tray = create_tray(door.upload)
	const record = { id: ID, name: "lake.png", meta: { type: "image/png" } }

	const chips = tray.hold([record])
	assert.equal(door.calls.length, 0, "nothing goes up: the record is already there")
	assert.equal(chips.length, 1)
	const [chip] = get(tray.files$)
	assert.deepEqual(chip, {
		key: chip.key,
		name: "lake.png",
		type: "image/png",
		size: undefined,
		duration: undefined,
		image: true,
		state: "ready",
		id: ID,
		url: `/kurji/${ID}`,
	})
	assert.ok(sendable({ files: get(tray.files$) }), "a held record is a message")

	const taken = tray.take()
	assert.equal(taken.length, 1, "the send takes it like any landed file")
	assert.equal(taken[0].id, ID, "…carrying the record's id")
	assert.equal(get(tray.files$).length, 0)
})

test("a record with no id is not an attachment, and a named one keeps its name", () => {
	const tray = create_tray(() => Promise.resolve([]))
	assert.deepEqual(tray.hold([{ name: "ghost.png" }, null, undefined]), [], "no id, no reference")
	assert.equal(get(tray.files$).length, 0)

	// The name falls back to the id — the box's own label for an unnamed
	// record — and a non-picture does not claim the chip's thumbnail.
	assert.deepEqual(record_chip({ id: ID }, 1), {
		key: 1,
		name: ID,
		type: "",
		size: undefined,
		duration: undefined,
		image: false,
		state: "ready",
		id: ID,
		url: `/kurji/${ID}`,
	})
	assert.equal(record_chip({ id: ID, meta: { type: "video/mp4" } }, 2).image, false)
})

// ── what a chip *says* (`chip_label`: the label, from the record not the name) ──

const MB12 = 1258291 // `bytes_to_pretty`'s "1.2 MB"

test("a box-named record says its kind and one honest fact, not its name", () => {
	// The owner's screenshot: `tavla_35950695-…_1` in a pill across the row,
	// the extension cropped off. A chip is a glance, so the label is built from
	// the facts carried on the chip (`type`/`size`/`duration`) — never parsed
	// out of the name — and the raw name is the chip's `title`.
	const box = "tavla_35950695-5923-4d77-995e-13a56fa3f0_1"
	assert.equal(
		chip_label({ name: `${box}.wav`, type: "audio/wav", size: MB12, duration: 12 }, bytes_to_pretty),
		"Voice note · 0:12",
		"a recording is its length — the one fact worth a glance in a chat"
	)
	assert.equal(
		chip_label({ name: `${box}.pdf`, type: "application/pdf", size: MB12 }, bytes_to_pretty),
		"PDF · 1.2 MB"
	)
	assert.equal(
		chip_label({ name: `${box}.zip`, type: "application/zip", size: MB12 }, bytes_to_pretty),
		"1.2 MB · .zip",
		"an unknown kind is the size and the extension — the part the pill used to crop"
	)
	assert.equal(
		chip_label({ name: `${box}.png`, type: "image/png", size: MB12, image: true }, bytes_to_pretty),
		"1.2 MB",
		"a picture is its thumbnail: nothing beside it but how big it is"
	)
	// A record that has not answered yet is never an empty chip (the ✕ would
	// stand alone); a bare uuid is no more a word than a prefixed one, so a
	// chip with nothing else to say says `file`.
	assert.equal(chip_label({ name: "35950695-5923-4d77-995e-13a56fa3f0" }, bytes_to_pretty), "file")
	assert.equal(chip_label({ image: true }, bytes_to_pretty), "Picture")
	assert.equal(chip_label({}, bytes_to_pretty), "file")
	// An audio chip with no duration yet (still going up) says its size instead.
	assert.equal(
		chip_label({ name: `${box}.webm`, type: "audio/webm", size: MB12 }, bytes_to_pretty),
		"Voice note · 1.2 MB"
	)
})

test("a name a person wrote is the label, clipped around its extension", () => {
	assert.equal(chip_label({ name: "lake trip.jpg", type: "image/jpeg" }), "lake trip.jpg")
	assert.equal(chip_label({ name: "pasted.txt", type: "text/plain" }), "pasted.txt")
	// Longer than a chip's own cap: the middle goes, the extension stays — that
	// clip is the rule's job, because CSS can only cut the end off and the end
	// is where the extension is.
	const long = "the lake trip of that whole afternoon.png"
	const label = chip_label({ name: long })
	assert.ok(label.length <= 26, `a chip's label is capped (${label})`)
	assert.ok(label.endsWith(".png") && label.includes("…"), `the extension survives the clip (${label})`)
	assert.ok(long.startsWith(label.slice(0, 8)), "and it is still the front of the name")
	assert.equal(chip_label({ name: "a name with no extension at all and then some" }).endsWith("…"), true)
})

test("landing a file carries the record's own facts onto the chip", async () => {
	// The label is only as good as what the chip carries: a picked file knows
	// its mime, but a voice recording's *length* is the record's answer
	// (`meta.probe`), so the landing patches the facts the chip draws from.
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("tavla_35950695-5923-4d77-995e-13a56fa3f0_1.wav", "audio/webm", 4096)])
	const [sending] = get(tray.files$)
	assert.equal(sending.type, "audio/webm", "the picked file's own guess, before the record answers")
	assert.equal(sending.size, 4096)
	door.calls[0][0].land({
		id: ID,
		name: "tavla_35950695-5923-4d77-995e-13a56fa3f0_1.wav",
		meta: { type: "audio/wav", size: MB12, probe: { duration: 12 } },
	})
	await going
	const [ready] = get(tray.files$)
	assert.equal(ready.type, "audio/wav", "the record is the one answer for what the file is")
	assert.equal(ready.size, MB12)
	assert.equal(ready.duration, 12)
	assert.equal(chip_label(ready, bytes_to_pretty), "Voice note · 0:12")
})

test("the chip wears that label, and its raw name is the title", () => {
	// The template is the pin: the label is `chip_label` (a function of the
	// chip, so Svelte re-runs it when the chip's own fields change), the raw
	// name is the `title` — where a person's own file name is still read whole
	// — and the ✕ is the chip's own end, drawn whether or not a link is.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.equal(
		(src.match(/\{chip_label\(file, bytes_to_pretty\)\}/g) ?? []).length,
		2,
		"both roads (linked and plain) wear the label"
	)
	assert.ok(!/\{file\.name\}/.test(src), "the raw name is never the chip's text")
	assert.match(src, /title=\{file\.error \|\| file\.name\}/, "the raw name is the title")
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

// ── what a paste into the chat is (the household rule, refined) ──────

/** A `DataTransfer` with the flavours a browser answers for. */
const clipboard = (flavors = {}, files = []) => ({
	files,
	types: Object.keys(flavors),
	getData: (type) => flavors[type] ?? "",
})

/** The composer's own call (`Composer.svelte::on_paste`). */
const on_paste = (flavors, { files = [], can_read_paths = false } = {}) =>
	pasted(read_clipboard(clipboard(flavors, files)), { can_read_paths })

test("the chat's guard is the household base, refined and no further", () => {
	assert.deepEqual(CHAT_BUDGET, { lines: 12, columns: 6, bytes: 1000 })
	assert.deepEqual(GUARD, { lines: 2000, columns: 6, bytes: 200000 }, "the base is not touched")
})

test("a pasted file is the tray's, whatever words came with it", () => {
	const png = file("cat.png", "image/png")
	const call = on_paste({ "text/plain": "look at this" }, { files: [png] })
	assert.equal(call.action, "attach")
	assert.deepEqual(call.files, [png])
})

test("a pasted path list is the shell's to read", () => {
	const call = on_paste({ "text/uri-list": "file:///home/me/a.png\n" }, { can_read_paths: true })
	assert.equal(call.action, "attach")
	assert.deepEqual(call.paths, ["file:///home/me/a.png"])
})

test("a path list with no shell is said, never swallowed", () => {
	const call = on_paste({ "text/uri-list": "file:///home/me/a.png\n" })
	assert.equal(call.action, "say")
	assert.equal(call.why, "paths_no_shell")
})

test("a text that fits a chat is the message; a long one is a record", () => {
	assert.deepEqual(on_paste({ "text/plain": "hi there" }), { action: "words", text: "hi there" })
	const long = Array.from({ length: 13 }, () => "talk").join("\n")
	const call = on_paste({ "text/plain": long })
	assert.equal(call.action, "insert", "thirteen lines is not a chat message")
	assert.equal(call.text, long)
})

test("a long paste goes up as a record of its own, and the chip is the message", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const words = "a\n".repeat(20)
	const going = tray.add([pasted_file(words)])
	const [sending] = get(tray.files$)
	assert.equal(sending.name, "pasted.txt", "the words are a file, not a bubble")
	assert.equal(sending.state, "sending")
	door.calls[0][0].land({ id: ID, name: "pasted.txt" })
	const chips = await going
	assert.deepEqual(chips.map((c) => c.state), ["ready"], "add answers with its own chips")
	assert.equal(get(tray.files$)[0].id, ID)
	// …and the words came back nowhere: nothing typed them into a bubble
	assert.equal(give_back(words, chips), "")
})

test("a paste the door refuses gives the words back", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const words = "the words the person had\n".repeat(60)
	const going = tray.add([pasted_file(words)])
	door.calls[0][0].fail(new Error("the box is full"))
	const chips = await going
	assert.equal(get(tray.files$)[0].state, "error", "the chip says what failed")
	assert.equal(give_back(words, chips), words, "and the words are the person's again")
})

test("a pasted record is taken back off like any chip", async () => {
	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([pasted_file("x\n".repeat(99))])
	door.calls[0][0].land({ id: ID, name: "pasted.txt" })
	await going
	const [chip] = get(tray.files$)
	tray.remove(chip.key)
	assert.deepEqual(get(tray.files$), [], "a paste is the person's to take back")
})
