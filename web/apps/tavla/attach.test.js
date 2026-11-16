import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { get } from "svelte/store"
import { compile } from "svelte/compiler"

import { create_tray, chip_label, left_behind, sendable, CHAT_BUDGET, give_back, pasted, pasted_file, record_chip, tray_face, doc_face, move_to, drop_slot, tray_motion, tray_walk, TRAY_GRAB, TRAY_HIT,
	autoscroll_dx, fling_of, fling_next, reveal_scroll, more_sides,
	TRAY_EDGE, TRAY_SCROLL, TRAY_HOLD, TRAY_FLING_MAX, TRAY_FLING_MIN, TRAY_FLING_DECAY, TRAY_PEEK } from "./lib/attach.js"
import { draft_of, read as read_draft } from "./lib/draft.js"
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
		/dirty(?:\[\d+\])? & \/\*[^*]*\bbroken\b[^*]*\*\//,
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
	assert.match(js.code, /dirty(?:\[\d+\])? & \/\*[^*]*\basking\b[^*]*\*\//, "the picture's block sees the ask")
	assert.match(js.code, /dirty(?:\[\d+\])? & \/\*[^*]*\bwaiting\b[^*]*\*\//, "the spinner sees the wait")
	assert.match(js.code, /dirty(?:\[\d+\])? & \/\*[^*]*\bshown\b[^*]*\*\//, "the src sees the bytes the ask brought")
})

// ── a library record becomes an attachment (the media picker's door) ──

test("a library record is a ready chip with no upload asked", () => {
	// **The picker's door, and it is not an upload.** A record the media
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

test("a tile whispers that label, and its raw name is the title", () => {
	// The template is the pin: the whisper is `chip_label` (a function of the
	// file, so Svelte re-runs it when the file's own fields change), laid over
	// the *media* — a thumbnail, a poster, a waveform, a family's glyph — and
	// the raw name is the `title`, where a person's own file name is still read
	// whole. The name is never a text node of its own: a tile spends its width
	// on the media (the owner's report, this file's header).
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.equal(
		(src.match(/\{chip_label\(file, bytes_to_pretty\)\}/g) ?? []).length,
		1,
		"one whisper per tile"
	)
	assert.match(src, /<span class="name">\{chip_label/, "and it is the tile's small line")
	assert.ok(!/>\s*\{file\.name\}\s*</.test(src), "the raw name is never a text node")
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

// ── the tray is the media, not the names ─────────────────────────────
//
// The owner's report of the old chip row (2026-11-03): *there's a LOT of
// wasted space to the left AND literally the names are taking up MORE space
// than the media itself, the media isn't speaking*. A tile is the file's
// *face* — a thumbnail, a poster, a waveform, a family's glyph — and the word
// is a whisper (`chip_label`, above). These cells are that rule, and the
// source pins are what a template can be held to.

test("a tile's face is the record's kind, and the name only where nothing said", () => {
	// The record's own answer first (the landing patches `meta.type` on), the
	// picked file's `image` hint beside it, the uploader's extension last.
	assert.equal(tray_face({ type: "image/png" }), "image")
	assert.equal(tray_face({ type: "image/gif" }), "image")
	assert.equal(tray_face({ image: true, type: "" }), "image", "the picker's own hint")
	assert.equal(tray_face({ name: "IMG_8689.JPG" }), "image", "a view carries no mime")
	assert.equal(tray_face({ type: "video/mp4" }), "video")
	assert.equal(tray_face({ name: "clip.mov" }), "video")
	assert.equal(tray_face({ type: "audio/wav" }), "audio")
	assert.equal(tray_face({ name: "Mudvayne - Dig.flac" }), "audio", "the family reads the extension")
	assert.equal(tray_face({ name: "the lake.pdf", type: "application/pdf" }), "doc")
	assert.equal(tray_face({ name: "archive.zip", type: "application/zip" }), "doc")
	assert.equal(tray_face({}), "doc", "nothing to go on is the plain file")
	// A `doc` face is the family's hue and glyph (`apps/kurji/file_icons.js`),
	// never a generic square — and a family that has no hue draws muted.
	assert.deepEqual(doc_face({ name: "archive.zip" }), {
		family: "archive",
		hue: 85,
		glyph: ["M12 10.2v1.4", "M12 13.1v1.4", "M12 16v1.4"],
	})
	assert.equal(doc_face({ name: "the lake.pdf", type: "application/pdf" }).family, "file", "a pdf has no family of its own")
	assert.equal(doc_face({ name: "notes.txt" }).hue, 145)
	assert.equal(doc_face({ name: "voice.flac" }).hue, 265, "a sound's family is the audio one")
	assert.equal(doc_face({ name: "mystery" }).hue, undefined, "the plain family has no hue")
})

test("a re-order moves one file and nothing else", () => {
	const list = [
		{ key: 1, id: "a", name: "a.png" },
		{ key: 2, id: "b", name: "b.wav" },
		{ key: 3, id: "c", name: "c.pdf" },
		{ key: 4, id: "d", name: "d.txt" },
	]
	const order = (l) => l.map((f) => f.key)
	// `at` is the position among the *other* files — what a drop position is.
	assert.deepEqual(order(move_to(list, 2, 0)), [2, 1, 3, 4], "to the front")
	assert.deepEqual(order(move_to(list, 2, 3)), [1, 3, 4, 2], "to the end")
	assert.deepEqual(order(move_to(list, 2, 1)), [1, 2, 3, 4], "one place is no place")
	assert.deepEqual(order(move_to(list, 1, 2)), [2, 3, 1, 4], "right past two neighbours")
	// The chips themselves ride through untouched: keys and record ids are the
	// attachment's identity (`take` sends the ids, the keys are the tray's).
	const moved = move_to(list, 3, 0)
	assert.deepEqual(moved[0], { key: 3, id: "c", name: "c.pdf" })
	assert.deepEqual(new Set(moved.map((f) => f.key)), new Set([1, 2, 3, 4]), "no duplicates")
	assert.deepEqual(order(list), [1, 2, 3, 4], "the list handed in is not the list written to")
	// Out of range clamps, and a key that is not there changes nothing.
	assert.deepEqual(order(move_to(list, 1, -5)), [1, 2, 3, 4])
	assert.deepEqual(order(move_to(list, 1, 99)), [2, 3, 4, 1])
	assert.deepEqual(order(move_to(list, 99, 0)), [1, 2, 3, 4])
	assert.deepEqual(order(move_to([], 1, 0)), [])
	assert.deepEqual(order(move_to(null, 1, 0)), [])
})

test("a drop lands where the hand put it, row by row", () => {
	// Four tiles, two rows of two, 100px square at x 0/120, y 0/120: the strip
	// a wrap draws. `boxes` are the *other* tiles, in reading order.
	const boxes = [
		{ x: 0, y: 0, w: 100, h: 100 },
		{ x: 120, y: 0, w: 100, h: 100 },
		{ x: 0, y: 120, w: 100, h: 100 },
		{ x: 120, y: 120, w: 100, h: 100 },
	]
	assert.equal(drop_slot(boxes, 10, 10), 0, "before the first")
	assert.equal(drop_slot(boxes, 40, 50), 0, "left of a tile's middle")
	assert.equal(drop_slot(boxes, 60, 50), 1, "past its middle")
	assert.equal(drop_slot(boxes, 180, 50), 2, "past the row's last")
	assert.equal(drop_slot(boxes, 40, 150), 2, "the second row's first tile")
	assert.equal(drop_slot(boxes, 300, 160), 4, "past every box lands at the end")
	assert.equal(drop_slot(boxes, 0, 110), 2, "between the rows belongs to the row below")
	assert.equal(drop_slot([], 5, 5), 0)
	assert.equal(drop_slot(null, 5, 5), 0)
	// Monotone: a hand moving right never moves the answer left.
	let was = -1
	for (let x = -40; x <= 360; x += 7) {
		const at = drop_slot(boxes, x, 50)
		assert.ok(at >= was, `no shiver at x=${x} (${was} → ${at})`)
		was = at
	}
})

test("reduced motion gets the still tray, not a slower one", () => {
	assert.deepEqual(tray_motion(false), { enter: 180, exit: 140, lift: true })
	assert.deepEqual(tray_motion(true), { enter: 0, exit: 0, lift: false }, "no flight, no lift")
	// The component reads the setting before its first paint (a tile must not
	// fly in for that audience even on the first mount) and keeps it live; the
	// transforms themselves are inside a `no-preference` query in the sheet.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /matchMedia\?\.\("\(prefers-reduced-motion: reduce\)"\)/, "the setting is read")
	assert.match(src, /tray_motion\(reduced\)/, "and the durations come from the one rule")
	assert.match(src, /in:fly=\{\{[^}]*duration: motion\.enter/, "the entrance is that duration")
	assert.match(src, /out:fly=\{\{[^}]*duration: motion\.exit/, "so is the exit")
	const css = readFileSync(new URL("./index.scss", import.meta.url), "utf8")
	const tray = css.slice(css.indexOf("\n.files {"), css.indexOf("\n// ── **A message's band**"))
	assert.match(tray, /@media \(prefers-reduced-motion: no-preference\)/, "motion is opt-in in CSS")
	assert.match(tray, /@media \(prefers-reduced-motion: reduce\)/, "and stilled for the audience")
	assert.match(tray, /\.file,[\s\S]{0,40}\.face\s*\{\s*transition: none;/, "no transition at all")
})

test("a tile's face is drawn from the media: thumb, poster, wave, family", () => {
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /import \{ peaks_of \} from "@stores\/peaks"/, "the sound's numbers")
	assert.match(src, /import Waveform from "@comps\/Waveform\.svelte"/, "the sound's drawing")
	assert.match(src, /face === "audio"[\s\S]{0,600}<Waveform/, "a sound is its wave")
	assert.match(src, /thumb_url\(url_of\(file\)\)/, "a picture is its thumbnail")
	assert.match(src, /poster_at\(id\)/, "a video is its `ss=1` poster (@utils/media)")
	// **No play mark over it** (owner, 2026-11-02: *the videos still have them*):
	// a tile is one door, and nothing is drawn on top of the picture.
	assert.doesNotMatch(src, /class="play"/, "a video wears no play mark")
	assert.match(src, /\{#each OUTLINE as d\}/, "a document wears the family outline")
	assert.match(src, /\{#each doc\.glyph as d\}/, "…and the family's glyph")
	assert.match(src, /doc_face\(file\)/, "the family's hue and mark, never a generic square")
	assert.match(src, /class="wave" inert/, "the wave is a face, not a second slider in a button")
})

test("a tile is a door into the chat's own stage, and no tile is a transport", () => {
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /import \{ load_stage, open_stage \} from "\.\/lib\/gallery\.js"/, "the one stage")
	assert.match(src, /open_stage\(list, id\)/, "a tap opens the record")
	assert.match(src, /tray_face\(file\) === "audio" \|\| !can\(\)/, "a sound opens plainly")
	assert.match(src, /mark\(el\)/, "a picture grows into the stage (`@utils/expand`)")
	assert.match(
		src,
		/import \{[^}]*tray_walk[^}]*\} from "\.\/lib\/attach\.js"/,
		"the tray itself is the walk (`lib/attach.js::tray_walk`)"
	)
	// **No play button of any kind on a draft tile** (owner, 2026-11-02: *lets not
	// have any kind of play button in the draft media section* … *the videos
	// still have them*). A sound's disc and a video's overlaid mark both go: the
	// tile is one door, and the stage is where a thing is played.
	assert.doesNotMatch(src, /class="go"/, "no play disc on a sound")
	assert.doesNotMatch(src, /<audio[\s>]/, "the tray holds no element of its own to play")
	assert.doesNotMatch(src, /let heard = |heard_of\(/, "and no head for a tile to follow")
})

test("the stage walks the whole tray, in tray order, whatever the kind", () => {
	// **The owner's second report** (2026-11-04): a picture and a sound in one
	// tray, and the viewer would not leave the pictures — the walk was filtered
	// to `tray_face` image/video, so every sound beside them was unreachable by
	// ←/→. The stage already has a face for every kind (a sound's ring, a
	// document's first page and reader, a file's card), so the list is the tray
	// itself, in order, and nothing is dropped for being the wrong kind.
	const list = [
		{ key: 1, id: "a", url: "/kurji/a", type: "image/png" },
		{ key: 2, id: "b", url: "/kurji/b", type: "audio/mp4" },
		{ key: 3, id: "c", url: "/kurji/c", type: "application/pdf" },
		{ key: 4, id: "d", url: "/kurji/d", type: "application/zip" },
	]
	assert.deepEqual(tray_walk(list, list[0]), ["a", "b", "c", "d"], "from a picture: the tray")
	assert.deepEqual(tray_walk(list, list[1]), ["a", "b", "c", "d"], "from a sound: the same tray")
	assert.deepEqual(tray_walk(list, list[3]), ["a", "b", "c", "d"], "and from a file")
	// The order is the tray's own — the send's order — not a kind's.
	const moved = move_to(list, 2, 3)
	assert.deepEqual(tray_walk(moved, moved[0]), ["a", "c", "d", "b"])
	// A chip that never landed has no record and is no stop.
	assert.deepEqual(
		tray_walk([...list, { key: 5, name: "slow.png", state: "sending" }], list[0]),
		["a", "b", "c", "d"],
		"nothing without a record"
	)
	// A record the tray does not hold opens alone, and one attached twice is one
	// stop (the stage walks by id: a duplicate would be a stop already on screen).
	assert.deepEqual(tray_walk(list, { key: 9, id: "z" }), ["z"])
	assert.deepEqual(tray_walk(list, { key: 9, name: "nowhere.png" }), [])
	assert.deepEqual(tray_walk([list[0], { ...list[0], key: 6 }], list[0]), ["a"])

	// The component asks the rule, and keeps the plain-open/grow split.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /const walk_of = \(file\) => tray_walk\(files, file\)/, "one rule, the tray")
	assert.ok(!/tray_face\(f\)/.test(src), "no kind filter left in the walk")
	assert.match(src, /tray_face\(file\) === "audio" \|\| !can\(\)/, "a sound still opens plainly")
})

test("a drag re-orders the tray itself, and the store is written back", async () => {
	// The template computes the drop with the pure rule, calls `on_move` with
	// the raw key, and the store's own `move` re-spells the list (`move_to`) —
	// the list a send takes is the list the tiles draw.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /drop_slot\(boxes\(\), x, y\)/, "the drop scan, against the boxes as they stand")
	assert.ok(!/armed\.boxes/.test(src), "no snapshot of the row taken at the press")
	assert.match(src, /on_move\?\.\(was\.raw, was\.to\)/, "a drop writes the order back")
	assert.match(src, /e\.key === "ArrowLeft"/, "and a keyboard moves left")
	assert.match(src, /e\.key === "ArrowRight"/, "…and right")
	assert.match(src, /class="ghost"/, "the gap that says where it lands")
	assert.match(src, /pointerdown=\{\(e\) => on_down\(e, file\)\}/, "pointer and touch are the same road")

	const door = batch_door()
	const tray = create_tray(door.upload)
	const going = tray.add([file("a.png", "image/png"), file("b.wav", "audio/wav"), file("c.pdf", "application/pdf")])
	door.calls[0].forEach((g) => g.land({ id: `id_${g.drop.file.name}`, name: g.drop.file.name }))
	await going
	const [a, b, c] = get(tray.files$)
	tray.move(c.key, 0)
	const order = (list) => list.map((f) => f.name)
	assert.deepEqual(order(get(tray.files$)), ["c.pdf", "a.png", "b.wav"], "the tray is re-spelled")
	assert.deepEqual(
		order(tray.take()),
		["c.pdf", "a.png", "b.wav"],
		"and the send carries that order — this is the attachment order",
	)
	assert.deepEqual(get(tray.files$), [], "the taken files are gone")

	// The store's door is the one the composer hands the tray (`on_move`).
	const store = readFileSync(new URL("./store/tray.js", import.meta.url), "utf8")
	assert.match(store, /export function reorder_attachments\(key, at\) \{\s*tray\.move\(key, at\)/, "one door")
	const exports = readFileSync(new URL("./store.js", import.meta.url), "utf8")
	assert.match(exports, /\treorder_attachments,/, "the composer reaches it like every other verb")
	const composer = readFileSync(new URL("./Composer.svelte", import.meta.url), "utf8")
	assert.match(composer, /on_move=\{reorder_attachments\}/, "the tray is handed the door")
})

test("the new order survives a chat switch and a reload", () => {
	// What the composer saves a draft from is the tray's list (`draft_of`), in
	// the tray's order — and the draft comes back in that order (`create_tray`'s
	// `adopt` appends what it is handed). So a drag is kept like the rest.
	const list = [
		{ key: 3, id: "c", name: "c.pdf", type: "application/pdf", state: "ready", url: "/kurji/c" },
		{ key: 1, id: "a", name: "a.png", type: "image/png", state: "ready", url: "/kurji/a" },
		{ key: 2, id: "b", name: "b.wav", type: "audio/wav", state: "ready", url: "/kurji/b" },
	]
	const saved = draft_of({ text: "", files: list })
	assert.deepEqual(saved.chips.map((c) => c.id), ["c", "a", "b"], "the saved order is the tray's")
	// A stored draft read back (the `localStorage` round trip is JSON)…
	const back = read_draft(JSON.stringify(saved))
	assert.deepEqual(back.chips.map((c) => c.id), ["c", "a", "b"], "…keeps it")
	// …and the tray adopts it in that order, under fresh keys.
	const tray = create_tray(() => Promise.resolve([]))
	const adopted = tray.adopt(back.chips)
	assert.deepEqual(adopted.map((c) => c.id), ["c", "a", "b"], "adopt is the same order")
	assert.deepEqual(get(tray.files$).map((c) => c.id), ["c", "a", "b"])
	// A not-yet-landed file is not kept (the tray's old rule, unchanged).
	assert.deepEqual(
		draft_of({ files: [{ key: 9, name: "x", state: "sending" }] }).chips,
		[],
		"nothing without a record",
	)
})

test("both wearers still mount the one tray", () => {
	// The composer's tray (the media, removable, re-orderable) and the edit box
	// (the same tiles, no ✕, no drag: a message's order was sent) are one
	// component with one prop between them — never a forked second one.
	const composer = readFileSync(new URL("./Composer.svelte", import.meta.url), "utf8")
	assert.match(composer, /<FileChips[\s\S]{0,200}files=\{\$attachments\}[\s\S]{0,200}editable/, "the tray")
	const message = readFileSync(new URL("./UserMessage.svelte", import.meta.url), "utf8")
	assert.match(message, /<FileChips files=\{msg\.attachments\} \/>/, "the edit box's files")
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /export let editable = false/, "one prop, both poses")
	assert.match(src, /\{#if editable\}\s*<button\s+class="drop"/, "the ✕ is the editable pose's own")
	assert.match(src, /if \(!editable \|\| e\.button !== 0/, "and so is the drag")
})

// ── the tray's hand (2026-11-04: *it isn't really letting me move images
// around, the play and remove buttons are too tiny*) ──────────────────

/** The tray's block of the sheet: everything between its own heading and the
 *  message band's, so a cell reads the tray and never the whole island. */
const tray_css = () => {
	const css = readFileSync(new URL("./index.scss", import.meta.url), "utf8")
	// from the strip's own shadow wrapper through every rule the tray owns
	return css.slice(css.indexOf("\n.tray {"), css.indexOf("\n// ── **A message's band**"))
}

test("a control's box is hand-sized, and the disc inside it is only a drawing", () => {
	// The owner's report was a *size* report: the ✕ was a 1.15rem disc and the
	// play a 1.7rem one, and each was its own hit area. One number now says what
	// a control owns (`lib/attach.js::TRAY_HIT`), the component hands it to the
	// sheet, and both controls are that wide with a smaller disc drawn inside.
	assert.ok(TRAY_HIT >= 40, `a thumb-sized target (${TRAY_HIT}px)`)
	assert.equal(TRAY_HIT, 44, "44 px is the house's number, measured at 1280 and 390")
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /import \{[^}]*TRAY_HIT[^}]*\} from "\.\/lib\/attach\.js"/, "one owner")
	assert.match(src, /style="--tray-hit:\{TRAY_HIT\}px"/, "the component writes it into the sheet")

	const tray = tray_css()
	assert.match(tray, /--tray-hit: 44px/, "the sheet has the same number as its fallback")
	for (const control of ["drop"]) {
		const at = tray.indexOf(`\n\t.${control} {`)
		assert.ok(at > -1, `the ${control} has its own block`)
		const block = tray.slice(at, tray.indexOf("\n\t}", at) + 3)
		assert.match(block, /width: var\(--tray-hit\)/, `the ${control} owns the box`)
		assert.match(block, /height: var\(--tray-hit\)/, `the ${control} owns the box`)
		// the target is the 44 px box and the drawing inside it is smaller —
		// pinned on the drawing itself below (the old ✕ was 18.4 px and its own
		// target: *the remove buttons are too tiny*)
	}
	// **The ✕ is the tile's corner** (owner, 2026-11-05: *make the X button part
	// of the corner not a separate floating circle inside*). The target is still
	// the 44 px box at the tile's own (0, 0); what it draws is an ear smaller than
	// the box, wearing the tile's own outer radius, with the mark in the point.
	const corner = tray.slice(tray.indexOf("\n\t.drop {"), tray.indexOf("\n\t.ghost {"))
	const ear = corner.slice(corner.indexOf("> span {"))
	assert.match(corner, /\n\t\.drop \{\s*\n\t\tposition: absolute;\s*\n\t\ttop: 0;\s*\n\t\tleft: 0;/, "the ✕ owns the tile's corner")
	assert.match(ear, /\{[\s\S]{0,160}width: 1\.7rem;/, "the ear is smaller than the box it is hit in")
	assert.match(ear, /border-radius: 0\.6rem 0 0\.6rem 0/, "…and wears the tile's own outer radius")
	assert.doesNotMatch(ear, /border-radius: 50%/, "no disc floating in the picture")
	assert.doesNotMatch(ear, /box-shadow/, "and nothing lifted off the tile's surface")
	// …and it answers a hand and a keyboard both.
	assert.match(tray, /&:hover > span/, "the ✕ lights on hover")
	assert.match(tray, /&:focus-visible > span/, "and on focus")
	// **Nothing left that draws a play control in the tray** (owner, 2026-11-02:
	// *the videos still have them* — the mark over a poster went with the disc).
	assert.doesNotMatch(tray, /\n\t\.go \{/, "the play disc's block is gone")
	assert.doesNotMatch(tray, /\n\t\.play \{/, "the video's play mark is gone")
})

test("a strip that hides tiles says so at its edge", () => {
	// Owner, 2026-11-02: *make it clear that there's more attachments by drawing
	// a shadow on either the left and/or right side*. The rule is the scroller's
	// own three numbers and nothing else — no tile count, no guessing.
	assert.deepEqual(more_sides({ scroll: 0, width: 300, span: 900 }), { left: false, right: true });
	assert.deepEqual(more_sides({ scroll: 400, width: 300, span: 900 }), { left: true, right: true });
	// the end of the row: the far shadow goes, the near one stays
	assert.deepEqual(more_sides({ scroll: 600, width: 300, span: 900 }), { left: true, right: false });
	// a row that fits hides nothing, and neither does one nobody has measured
	assert.deepEqual(more_sides({ scroll: 0, width: 900, span: 900 }), { left: false, right: false });
	assert.deepEqual(more_sides({ scroll: 0, width: 0, span: 900 }), { left: false, right: false });
	assert.deepEqual(more_sides(), { left: false, right: false });
	// **one px of slack**: a sub-pixel scrollLeft is not a hidden tile, and a
	// shadow that appears on a rounding error is a shadow that lies
	assert.equal(more_sides({ scroll: 0.5, width: 300, span: 900 }).left, false);
	assert.equal(more_sides({ scroll: 2, width: 300, span: 900 }).left, true);
	assert.equal(more_sides({ scroll: 600, width: 300, span: 900.5 }).right, false);

	// …and the app answers to it: the component reads the row on a scroll, after a
	// draw and on a resize; the sheet pins two shadows over the strip
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8");
	const import_line = src.slice(src.indexOf('from "./lib/attach.js"') - 900, src.indexOf('from "./lib/attach.js"'));
	assert.match(import_line, /more_sides/, "one owner");
	assert.match(src, /scroll: row\.scrollLeft,[\s\S]{0,80}width: row\.clientWidth,[\s\S]{0,80}span: row\.scrollWidth,/, "the scroller's own three numbers");
	assert.match(src, /on:scroll=\{read_sides\}/, "a scroll re-reads the row");
	assert.match(src, /new ResizeObserver\(read_sides\)/, "and so does the pane changing");
	assert.match(src, /class:more-left=\{sides\.left\} class:more-right=\{sides\.right\}/, "the sheet is told which sides");

	const tray = tray_css();
	assert.match(tray, /\n\.tray \{\s*\n\tposition: relative;/, "the shadows are pinned to a wrapper");
	assert.match(tray, /&::before,\s*\n\t&::after \{[^}]*position: absolute;/, "two of them, out of the flow");
	assert.match(tray, /&::before \{\s*\n\t\tleft: 0;\s*\n\t\tbackground: linear-gradient\(to right,/, "ink to nothing on the left");
	assert.match(tray, /&::after \{\s*\n\t\tright: 0;\s*\n\t\tbackground: linear-gradient\(to left,/, "and its mirror on the right");
	assert.match(tray, /&\.more-left::before,\s*\n\t&\.more-right::after \{\s*\n\t\topacity: 1;/, "each one only while it is true");
	assert.match(tray, /pointer-events: none;/, "the shadow takes no press");
});

test("a press is a tap until the hand has moved, and the drag's own click is not a tap", () => {
	// **The grab threshold** (`TRAY_GRAB`): a tile is a door, so the re-order must
	// not begin on a press that was meant as a tap — and a finger on glass wobbles
	// a few px by itself.
	assert.ok(TRAY_GRAB >= 5 && TRAY_GRAB <= 12, `a threshold a finger can clear (${TRAY_GRAB}px)`)
	assert.equal(TRAY_GRAB, 8)
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(
		src,
		/Math\.hypot\(e\.clientX - armed\.sx, e\.clientY - armed\.sy\) < TRAY_GRAB/,
		"the lift waits for the threshold, and the number is the rule's"
	)
	// The door refuses the release that ended a drag — a drag is not a tap. (It was
	// two doors while a sound had a play disc in its corner; there is one now, and
	// the ✕ never opens anything.)
	assert.equal(
		(src.match(/if \(from_pointer && dragged\) return/g) ?? []).length,
		1,
		"the door knows a drag from a tap"
	)
	// The flag outlives the pointerup (a touch's click arrives later) and the
	// *next* press is what clears it — never a timer.
	assert.match(src, /dragged = false\n\t\t\/\/ a sweep's coast ends where a new press begins\n\t\tstop_frame\(\)/, "cleared on the next press (and a coast ends there too)")
})

test("a picture in the tray is not the browser's to drag", () => {
	// **The bug behind the owner's report.** Gecko makes an `<img>` natively
	// draggable: a mousedown-and-move on a tile started the browser's own image
	// drag, which fired `dragstart`, cancelled the pointer (`pointercancel`) and
	// took the stream the tray was riding. Measured in Firefox 157 through
	// WebDriver BiDi: before the fix the log was
	// `pointerdown, dragstart, pointercancel` and the order never changed; after
	// it, `pointerdown, pointermove ×8, pointerup`.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /draggable="false"/, "the picture says so")
	assert.match(src, /on:dragstart\|preventDefault/, "and the tile refuses a dragstart outright")
	assert.match(src, /setPointerCapture\(armed\.pointer\)/, "the hand keeps the pointer once the tile is up")
	assert.match(src, /releasePointerCapture\(armed\.pointer\)/, "and gives it back")
	// **Not a `user-select` blanket**: the message band's own rule is that the
	// browser keeps its selection (`acts.test.js`), and the fix here is that the
	// *picture* is not a draggable thing — not that the tray disarms text.
	assert.ok(!/user-select/.test(tray_css()), "the tray takes no selection away")
	assert.match(tray_css(), /\.editable \.file \{\s*touch-action: pan-y/, "the row keeps the horizontal axis, the page the vertical one")
})

test("each tile says where it stands, and a held one says where it is going", () => {
	// Borrowed from the reference (WhatsApp's numbered picks): the strip *is*
	// the send order, so the order is on the tile — and while a tile is held its
	// number is the place it would take, which is `move_to`'s answer and not a
	// second arithmetic (`placement`).
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /class="order" aria-hidden="true"/, "a mark, on the composer's tray")
	assert.match(
		src,
		/\$: placement = lift \? move_to\(files, lift\.raw, lift\.to\) : null/,
		"the order the strip would have if the hand let go"
	)
	assert.match(
		src,
		/\{\(placement \?\? files\)\.findIndex\(\(f\) => f\.key === file\.key\) \+ 1\}/,
		"and every number is read off that one list"
	)
	assert.match(src, /\{#if editable\}[\s\S]{0,400}<span class="order"/, "the edit box's pose stays quiet")
	const tray = tray_css()
	assert.match(tray, /\.order \{[\s\S]{0,700}pointer-events: none/, "never a control")
})

test("a phone lays three across, and no tile is a stamp", () => {
	// The rhythm is the target: `4.5rem` tiles were four-across on a 390 px
	// phone (a stamp under a finger). The floor is `6.5rem` now, with the
	// composer's `0.6rem` phone padding and the strip's `0.6rem` gap — three
	// must fit, four must not.
	const rem = 16
	const inner = 390 - 2 * 0.6 * rem
	const three = 3 * 6.5 * rem + 2 * 0.6 * rem
	const four = 4 * 6.5 * rem + 3 * 0.6 * rem
	assert.ok(three <= inner, `three across fit a phone (${three} ≤ ${inner})`)
	assert.ok(four > inner, `four do not (${four} > ${inner})`)
	const tray = tray_css()
	assert.match(tray, /\.file \{[\s\S]{0,400}min-width: 6\.5rem/, "the floor is the sheet's")
	assert.match(tray, /\.file \{[\s\S]{0,400}max-width: 8rem/, "and a desk's six-across is capped")
	// The gap that opened for a drop is the tile's own rhythm, not a second one.
	assert.match(tray, /\.ghost \{[\s\S]{0,120}min-width: 6\.5rem/, "the gap is a tile's size")
	// **No frame around the media** (owner, 2026-11-05: *remove those borders
	// around the items*): the hairline the tile used to wear is gone, and the
	// states that used it answer with an outline instead — the tile is the picture.
	const tile = tray.slice(tray.indexOf("\n\t.file {"), tray.indexOf("\n\t// The tile's face"))
	assert.match(tile, /\n\t\tborder: 0;/, "a tile wears no frame")
	assert.doesNotMatch(tile, /border: 1px solid/, "and no hairline anywhere in its block")
	assert.match(tile, /&\.error \{[\s\S]{0,80}box-shadow: 0 0 0 2px/, "a failed file still says so")
	assert.match(tile, /&\.lift \{[\s\S]{0,400}box-shadow:[\s\S]{0,80}0 10px 24px/, "and a held one still lifts")
})

test("the tray is one row that scrolls, however many files are on it", () => {
	// **The owner's bug** (2026-11-02, a phone with twenty-one attachments): the
	// tray wrapped, and seven rows of tiles pushed the conversation and the
	// input off the screen — *a very simple to catch bug … shameful really*.
	// A tray is a strip: one row, scrolled sideways, growing tiles while they
	// fit and never shrinking them when they do not (a shrinking tile is what
	// turned the wrap into a grid of stamps).
	const tray = tray_css()
	assert.match(tray, /\.files \{[\s\S]{0,700}flex-wrap: nowrap/, "one row, always")
	assert.match(tray, /\.files \{[\s\S]{0,700}overflow-x: auto/, "and it scrolls instead")
	assert.match(tray, /\.file \{[\s\S]{0,400}flex: 1 0 7rem/, "a tile grows, and never shrinks")
	assert.doesNotMatch(tray, /\.files \{[\s\S]{0,300}flex-wrap: wrap/, "no wrap anywhere")
})

// ── the one-row scroller's own drag (2026-11-05: *drag and drop now are
// compromised … send it to a child NOW to do it properly*) ────────────

test("the tiles' boxes are read live, never kept from the press", () => {
	// **What the one-row tray broke.** The drag kept every other tile's
	// `getBoundingClientRect` from the `pointerdown` and scanned that snapshot.
	// In a strip that scrolls under the hand the snapshot is stale from the
	// first pixel the row moves — measured in Firefox 158 at 1280: the same drag
	// that lands the first tile at place 1 with a still row lands it at place 23
	// when the row is allowed to run, and only a live scan follows it.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /const boxes = \(\) => \{/, "one function, one answer")
	assert.match(src, /for \(const n of row\?\.querySelectorAll\("\.file"\) \?\? \[\]\)/, "read off the row as it stands")
	assert.match(src, /const r = n\.getBoundingClientRect\(\)/, "…with the live rect of every tile")
	assert.match(src, /if \(n\.dataset\.key === armed\?\.key\) continue/, "the lifted tile is no box")
	assert.ok(!/armed\.boxes/.test(src), "nothing of the press's geometry is kept")
	// asked again on every move, on the pick-up, and on every frame the row
	// scrolls (the tiles under the hand are new ones by then)
	assert.equal(
		(src.match(/drop_slot\(boxes\(\)/g) ?? []).length,
		3,
		"the pick-up, the carry and the autoscroll all ask the row again"
	)
	// the pure rule it asks is `drop_slot`, and its answer is a place among the
	// other tiles — the argument `move_to` takes
	const others = [
		{ x: 0, y: 0, w: 100, h: 100 },
		{ x: 110, y: 0, w: 100, h: 100 },
		{ x: 220, y: 0, w: 100, h: 100 },
	]
	assert.equal(drop_slot(others, 5, 50), 0, "before the first")
	assert.equal(drop_slot(others, 105, 50), 1, "at the seam between two")
	assert.equal(drop_slot(others, 330, 50), 3, "past the last is the end")
})

test("the row yields at its edge, and the ramp is the yielding", () => {
	// **A hand inside the edge band scrolls the row** — that is how a tile is
	// carried to a place that is not on screen. The ramp is the whole of "the row
	// yields rather than jumping": nothing at the band's inner edge, all of
	// `TRAY_SCROLL` at the edge, and the square of the depth between them.
	assert.equal(TRAY_EDGE, 64, "a hand's band, in px")
	assert.equal(TRAY_SCROLL, 20, "twenty px a frame at 60 fps is ~1200 px/s")
	const row = { left: 0, right: 1000 }
	assert.equal(autoscroll_dx({ x: 500, left: row.left, right: row.right }), 0, "the middle does not move the row")
	assert.equal(autoscroll_dx({ x: 936, left: row.left, right: row.right }), 0, "nor does the band's own inner edge")
	assert.equal(autoscroll_dx({ x: 1000, left: row.left, right: row.right }), TRAY_SCROLL, "the edge is all of it")
	assert.equal(autoscroll_dx({ x: 1040, left: row.left, right: row.right }), TRAY_SCROLL, "a hand past the edge is the edge")
	assert.equal(autoscroll_dx({ x: 968, left: row.left, right: row.right }), 5, "half way in is a quarter of it (t²)")
	assert.ok(autoscroll_dx({ x: 30, left: row.left, right: row.right }) < 0, "the left edge runs the row back")
	assert.equal(autoscroll_dx({ x: 0, left: row.left, right: row.right }), -TRAY_SCROLL, "and the left edge is all of it")
	// the ramp never jumps and never reverses: deeper is faster, and a hand
	// crossing the row crosses one edge band at a time
	let was = Infinity
	for (let x = 1000; x >= 930; x -= 2) {
		const dx = autoscroll_dx({ x, left: 0, right: 1000 })
		assert.ok(dx <= was, `the row only ever yields less as the hand leaves the edge (x=${x}: ${was} → ${dx})`)
		was = dx
	}
	assert.equal(was, 0, "and it has let go before the band's inner edge")
	// Total: no row, no answer.
	assert.equal(autoscroll_dx(), 0)
	assert.equal(autoscroll_dx({ x: 5 }), 0)

	// **And the loop that applies it**: one frame handle, stopped by everything
	// that ends a press, re-deciding the gap each frame because the tiles under
	// the hand have changed (`FileChips::step`).
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /const dx = autoscroll_dx\(\{ x: lift\.hx, left: r\.left, right: r\.right \}\) \* k/, "the band, against the frame's own dt")
	assert.match(src, /row\.scrollLeft = was \+ dx/, "the row moves")
	assert.match(src, /if \(row\.scrollLeft !== was\) lift = \{ \.\.\.lift, to: drop_slot\(boxes\(\), lift\.hx, lift\.hy\) \}/, "and the place under the hand is re-decided")
})

test("a sweep hands the row its momentum, and the throw runs out", () => {
	// A pan that stopped dead under the finger would read as the tray resisting,
	// so the release hands the row the finger's own speed (`fling_of`, clamped)
	// and the loop eases it away (`fling_next`), stopping under half a px/frame so
	// no frame loop runs for a fraction of a pixel. Measured at 390 through the
	// harness: a 160 px sweep scrolled the row 160 px under the hand and coasted a
	// further ~160 px in 420 ms, each frame slower than the last.
	assert.equal(TRAY_FLING_MAX, 42, "a throw is clamped, so it cannot overshoot the place aimed at")
	assert.equal(fling_of(0), 0, "a still finger hands over nothing")
	assert.equal(fling_of(0.4), 0, "…and neither does a hair's movement")
	assert.equal(fling_of(12), 12, "a gentle sweep is its own speed")
	assert.equal(fling_of(-12), -12, "either way")
	assert.equal(fling_of(400), TRAY_FLING_MAX, "a flick is clamped")
	assert.equal(fling_of(undefined), 0)
	assert.equal(TRAY_FLING_DECAY, 0.92)
	assert.ok(Math.abs(fling_next(10) - 9.2) < 1e-9, "each frame is 8% slower")
	assert.ok(Math.abs(fling_next(-10) + 9.2) < 1e-9, "the same the other way")
	assert.equal(fling_next(0.5), 0, "and it stops where it can no longer be seen")
	assert.equal(fling_next(fling_next(fling_next(10))) < 10, true, "the throw only ever slows")
	// A hundred frames of the same throw never turns around and never grows.
	let v = fling_of(30)
	for (let i = 0; i < 100; i++) {
		const next = fling_next(v)
		assert.ok(Math.abs(next) <= Math.abs(v), `no faster at frame ${i}`)
		v = next
	}
	assert.equal(v, 0, "and a hundred frames is enough to stop")

	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /const sweep = armed && !was && armed\.tou?ch \? fling_of\(armed\.vx\) : 0/, "only a sweep that carried nothing coasts")
	assert.match(src, /const dx = armed\.ax - e\.clientX/, "a sweep is measured move by move")
	assert.match(src, /armed\.vx = armed\.vx \* 0\.75 \+ dx \* 0\.25/, "and smoothed, because one move can be jitter")
})

test("a finger sweeps the row, a hold carries the tile — the one axis, divided", () => {
	// **The division a one-row scroller forces.** Both of a thumb's sideways
	// gestures on this row are the same gesture until something divides them: the
	// tray is mostly tiles, so `touch-action: none` meant the row could only be
	// scrolled from the gaps between tiles (a sliver), while `auto` would hand the
	// sweep to the browser and the re-order would lose the pointer mid-gesture
	// (`pointercancel`). So the axis is split and the *time* is the division: the
	// row keeps the horizontal axis and takes the sweep itself (1:1 under the
	// finger), the page keeps the vertical one, and a finger that holds the tile
	// still for `TRAY_HOLD` has picked it up instead.
	assert.ok(TRAY_HOLD >= 250 && TRAY_HOLD <= 400, `a hold a thumb can make, and a tap cannot (${TRAY_HOLD}ms)`)
	assert.equal(TRAY_HOLD, 300)
	const tray = tray_css()
	assert.match(tray, /&\.editable \.file \{\s*\n\t\ttouch-action: pan-y;/, "the row's axis, and the page's")
	assert.doesNotMatch(tray, /touch-action: none/, "no axis is taken away from the page")
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /touch: e\.pointerType !== "mouse"/, "a finger and a pen sweep; a mouse does not")
	assert.match(src, /if \(armed\.touch\) armed\.hold = setTimeout\(pick_up, TRAY_HOLD\)/, "the hold is what picks a finger's tile up")
	assert.match(src, /if \(!armed\.touch\) return pick_up\(\)/, "a mouse's press-and-move is the drag at once")
	assert.match(src, /if \(row\) row\.scrollLeft \+= dx/, "the row scrolls under the finger by itself")
	// **A sweep is not a hold**: a thumb scrolling slowly must not have a tile
	// jump into its hand when the hold's own 300 ms lands mid-sweep.
	assert.match(src, /if \(!armed\.panning\) \{/, "the sweep marks the press")
	assert.match(src, /if \(!armed \|\| lift \|\| armed\.panning\) return/, "and a swept press cannot be picked up")
	// The touch is measured through the harness too: a 160 px sweep of a tile at
	// 390 scrolled the row exactly 160 px and re-ordered nothing, and the gap
	// between two tiles is the row's (`touch-action: auto`) and not a tile's.
})

test("the row shows the tile a keyboard just moved", () => {
	// A move that lands past the edge of the strip is a tile the keyboard lost, so
	// ←/→ moves the tile and then the row scrolls the **least it can** to show it:
	// a tile already in view leaves the strip where the person put it.
	assert.equal(TRAY_PEEK, 12, "a tile brought flush to the edge reads as cut off")
	const view = { view_left: 0, view_right: 390 }
	const tile = (left, right) => ({ left, right, ...view })
	assert.equal(reveal_scroll(tile(100, 212)), 0, "a visible tile moves no scroll")
	assert.equal(reveal_scroll(tile(378, 490)), 112, "a tile off the right edge is scrolled just into view, with its breath of room")
	assert.equal(reveal_scroll({ ...tile(-50, 62), scroll_left: 100 }), 38, "…and one off the left, the same way")
	assert.equal(reveal_scroll({ ...tile(-300, -188), scroll_left: 10 }), 0, "never past the start of the strip")
	assert.equal(reveal_scroll({ ...tile(100, 212), scroll_left: 640 }), 640, "and a scroll that is not needed is the scroll it was")
	assert.equal(reveal_scroll(), 0, "Total: nothing to show is no scroll")
	// the rule the component calls, after the re-order has been drawn
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /await tick\(\)/, "the tile is drawn in its new place first")
	assert.match(src, /row\.scrollLeft = reveal_scroll\(\{/, "and then the row shows it")
	assert.match(src, /const at = e\.key === "ArrowLeft" \? i - 1 : e\.key === "ArrowRight" \? i \+ 1 : null/, "the move is the arrow's")
})

test("every way a press ends settles everything", () => {
	// `pointerup`, `pointercancel` and the component going away all come through
	// `settle`: the hold's timer, the pointer capture and the frame loop never
	// outlive the gesture — measured in Firefox at both widths through the
	// harness (a destroyed tray went from 22 frames asked for to 22, and stayed
	// there), and a cancelled gesture commits no move at all.
	const src = readFileSync(new URL("./FileChips.svelte", import.meta.url), "utf8")
	assert.match(src, /function on_up\(\) \{\s*\n\t\tsettle\(true\)/, "a release settles, and can be a drop")
	assert.match(src, /function on_cancel\(\) \{[\s\S]{0,300}settle\(false\)/, "a cancel settles, and drops nothing")
	assert.match(src, /onDestroy\(\(\) => settle\(false\)\)/, "and so does the tray going away")
	assert.match(src, /if \(moved && commit && was && was\.to !== was\.from\) on_move\?\.\(was\.raw, was\.to\)/, "only a committed move writes the order")
	assert.match(src, /if \(armed\.hold\) clearTimeout\(armed\.hold\)/, "the hold's timer goes")
	assert.match(src, /armed\.el\.releasePointerCapture\(armed\.pointer\)/, "the pointer goes back")
	assert.match(src, /function stop_frame\(\) \{[\s\S]{0,120}cancelAnimationFrame\(frame\)/, "and the frame loop stops")
	assert.match(src, /if \(frame != null\) return\n\t\tlast_t = 0\n\t\tframe = requestAnimationFrame\(step\)/, "one loop, never two")
})
