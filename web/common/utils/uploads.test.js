import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { get } from "svelte/store"
import notifications from "../../common/stores/notifications.ts"
import {
	batch_bytes,
	END_PATH,
	end_call,
	fence_line,
	file_bytes,
	upload_bar,
	upload_row,
	uploaded_ids,
	uploaded_line,
} from "./uploads.js"

// The real `bytes_to_pretty` — the labels' 1024-based half — and the real
// `batch_upload` — the queue every row below narrates — come off `utils.js`
// with its own imports stripped: `ingest.test.js`'s trick, because the
// module reaches for the browser at the top and plain `node --test` cannot
// import it. The labels are held against the very function the card passes
// in, and the trace below against the very batch it narrates, not a stub of
// either.
const utils_src = readFileSync(new URL("./utils.js", import.meta.url), "utf8")
	.replace(/^import .*$/gm, "")
	.replace(/^export \* from .*$/gm, "")
	.replace(/^export \{[^}]*\} from .*$/gm, "")
const { bytes_to_pretty, batch_upload } = await import(
	"data:text/javascript;base64," + Buffer.from(utils_src).toString("base64")
)

const MB = 2 ** 20
/** The batch the card is fed: three files, 1 + 2 + 5 MiB, one of them
 * already failed. `landed` is what `media.ts` accumulated as uploads
 * resolved — the sizes of files that really crossed. */
const FILES = [{ file: { size: 1 * MB } }, { file: { size: 2 * MB } }, { file: { size: 5 * MB } }]
const PLAN = { bytes: 8 * MB, landed: 0 }

// ── the row ────────────────────────────────────────────────────────────────

test("a batch at t0 is counts alone against the batch's own totals", () => {
	const row = upload_row({ done: 0, left: 3, failed: 0, total: 3 }, PLAN)
	assert.deepEqual(row, { files: 0, plan_files: 3, bytes: 0, plan_bytes: 8 * MB })
	const bar = upload_bar(row, bytes_to_pretty)
	assert.deepEqual([bar.files.frac, bar.files.label], [0, "0 / 3"])
	assert.deepEqual([bar.bytes.frac, bar.bytes.label], [0, "0 B / 8.0 MB"])
	assert.equal(bar.files.plan, true)
	assert.equal(bar.bytes.plan, true)
})

test("a file in flight moves both lanes: counts landed, plus its own loaded", () => {
	// A is on the box (1 MiB), B failed, C is crossing (1.2 MiB of 5 MiB in)
	const row = upload_row(
		{ done: 1, left: 1, failed: 1, total: 3, progress: { loaded: 1258291, total: 5 * MB } },
		{ bytes: 8 * MB, landed: 1 * MB },
	)
	assert.equal(row.files, 1, "one landed")
	assert.equal(row.plan_files, 3, "the failed file stays in the batch's total")
	assert.equal(row.bytes, 1 * MB + 1258291, "B's bytes never landed — only A's and C's so far")
	assert.equal(row.plan_bytes, 8 * MB)
	const bar = upload_bar(row, bytes_to_pretty)
	assert.equal(bar.files.label, "1 / 3")
	assert.equal(bar.bytes.label, "2.2 MB / 8.0 MB")
})

test("a file just finished (no progress) still moves the byte lane", () => {
	const row = upload_row({ done: 2, left: 1, failed: 0, total: 3 }, { bytes: 8 * MB, landed: 3 * MB })
	assert.deepEqual(row, { files: 2, plan_files: 3, bytes: 3 * MB, plan_bytes: 8 * MB })
	assert.equal(upload_bar(row, bytes_to_pretty).bytes.label, "3.0 MB / 8.0 MB")
})

test("a whole batch failed: nothing landed, and the lane stops short", () => {
	const row = upload_row({ done: 0, left: 0, failed: 3, total: 3 }, { bytes: 8 * MB, landed: 0 })
	assert.deepEqual(row, { files: 0, plan_files: 3, bytes: 0, plan_bytes: 8 * MB })
	const bar = upload_bar(row, bytes_to_pretty)
	assert.equal(bar.files.frac, 0)
	assert.equal(bar.bytes.label, "0 B / 8.0 MB")
	assert.equal(uploaded_line([], ["413 body too large", "Network error", "Network error"]), "Uploaded 0 item(s), 3 failed.")
})

test("a lane never fills past its plan, and an event without a whole makes none up", () => {
	const over = upload_row({ done: 3, left: 0, failed: 0, total: 3 }, { bytes: 8 * MB, landed: 9 * MB })
	const bar = upload_bar(over, bytes_to_pretty)
	assert.equal(bar.files.frac, 1)
	assert.equal(bar.files.label, "3 / 3", "the words still say the truth")
	assert.equal(bar.bytes.frac, 1, "an over-run is not a width past the bar")
	assert.equal(bar.bytes.label, "9.0 MB / 8.0 MB")
	// No `total` is no denominator: the lane says the count alone, never the
	// `done + left + failed` sum (short by one while a file is in flight).
	const bare = upload_bar(upload_row({ done: 1, left: 2, failed: 1 }), bytes_to_pretty)
	assert.deepEqual([bare.files.plan, bare.files.label], [false, "1"], "no whole, no made-up total")
	assert.deepEqual([bare.bytes.plan, bare.bytes.label], [false, "0 B"], "no known bytes, no made-up total")
	for (const lane of [bar.files, bar.bytes]) assert.ok(lane.frac >= 0 && lane.frac <= 1)
})

// ── the batch's own whole ─────────────────────────────────────────────────

// `batch_upload` is fully sequential and splices the in-flight file out of
// the queue **before** awaiting it (`utils.js`), so `done + left` is short by
// one for exactly the time a file crosses — the owner's `0 / 2` for three
// files. Every event carries the batch's announced whole instead, and this
// drives the real queue to pin the whole lane's trace, not one event.

const tick = () => new Promise((resolve) => setTimeout(resolve, 0))

/** One real three-file batch, one file at a time. Each file waits on a gate;
 * the test fires it after a tick, the file reports `on_progress`, then lands
 * or fails (`decide(index)`). Returns the file lane's label at every status
 * event, in order. */
const run_batch = async (decide) => {
	const gates = []
	const labels = []
	const files = [{ name: "a" }, { name: "b" }, { name: "c" }]
	const batch = batch_upload(
		files,
		(file, on_progress) =>
			new Promise((resolve, reject) => {
				gates.push(() => {
					on_progress(1, 1)
					if (decide(gates.length - 1)) resolve({ id: file.name })
					else reject(new Error("gate refused"))
				})
			}),
		(event) => labels.push(upload_bar(upload_row(event, {}), bytes_to_pretty).files.label)
	)
	for (let i = 0; i < files.length; i++) {
		await tick()
		gates[i]()
		await tick()
	}
	await batch
	return labels
}

test("the file lane's whole never shrinks while a file is in flight", async () => {
	assert.deepEqual(await run_batch(() => true), [
		"0 / 3", // the queue opens: the batch's own whole
		"0 / 3", // file 1 is in flight — spliced out, but still part of the whole
		"1 / 3", // file 1 landed
		"1 / 3", // file 2 is in flight
		"2 / 3", // file 2 landed
		"2 / 3", // file 3 is in flight
		"3 / 3", // file 3 landed
	])
})

test("a failed file never shrinks the whole either", async () => {
	assert.deepEqual(await run_batch((i) => i !== 1), [
		"0 / 3",
		"0 / 3",
		"1 / 3",
		"1 / 3",
		"1 / 3", // file 2 failed — it still counts in the batch's whole
		"1 / 3",
		"2 / 3",
	])
})

test("the two formats never collide on one card", () => {
	const row = upload_row({ done: 1, left: 1, failed: 0, total: 2 }, { bytes: 4 * MB, landed: 1 * MB })
	const bar = upload_bar(row, bytes_to_pretty)
	assert.equal(bar.files.label, "1 / 2", "counts are grouped digits")
	assert.equal(bar.bytes.label, "1.0 MB / 4.0 MB", "bytes are 1024-based and suffixed")
	assert.equal(bar.files.label.includes("MB"), false)
	assert.equal(bar.bytes.label.includes(","), false)
})

test("one file's size, and the batch's, off the objects a drop really has", () => {
	assert.equal(file_bytes({ file: { size: 5 } }), 5, "a `{file, path}` drop")
	assert.equal(file_bytes({ size: 5 }), 5, "a bare File's shape")
	assert.equal(file_bytes(undefined), 0)
	assert.equal(file_bytes({ file: { size: NaN } }), 0, "a size nobody could read is nothing landed")
	assert.equal(batch_bytes(FILES), 8 * MB)
	assert.equal(batch_bytes(undefined), 0)
})

// ── the finished batch ─────────────────────────────────────────────────────

test("the finished sentence keeps the words the plain toast always said", () => {
	assert.equal(uploaded_line([{ id: "a" }, { id: "b" }]), "Uploaded 2 items successfully!")
	assert.equal(uploaded_line([{ id: "a" }], ["Network error"]), "Uploaded 1 item(s), 1 failed.")
	assert.equal(uploaded_line(), "Uploaded 0 items successfully!")
})

test("a finished batch fences as one list of the ids that landed", () => {
	assert.deepEqual(uploaded_ids([{ id: "a" }, { id: "b" }]), ["a", "b"])
	assert.deepEqual(uploaded_ids([{ id: "a" }, { name: "no id" }, { id: null }]), ["a"])
	assert.deepEqual(uploaded_ids(undefined), [], "a batch that never ran names nothing")
	assert.deepEqual(uploaded_ids([]), [])
})

// ── the folded refusal ────────────────────────────────────────────────────

// The fence door refuses one id at a time on purpose (`views.js`'s
// `fence_refusals`), but a person gets **one** sentence per call — and it
// never buries a landed majority under a pile of per-id toasts.

test("a pile of identical refusals folds into one sentence", () => {
	const whys = ["That one's gone.", "That one's gone.", "That one's gone."]
	assert.equal(
		fence_line(3, whys),
		"3 files are on record, but this view won't hold them — That one's gone.",
	)
})

test("a partial refusal names itself against the whole", () => {
	assert.equal(
		fence_line(3, ["That one's gone."]),
		"1 of 3 files couldn't be put in this view — That one's gone.",
	)
	assert.equal(
		fence_line(3, ["That one's gone.", "The view is full."]),
		"2 of 3 files couldn't be put in this view — That one's gone.",
		"differing reasons quote only the first — the count says the rest",
	)
})

test("one asked, one refused: the singular, in the verb the room says", () => {
	assert.equal(
		fence_line(1, ["That one's gone."]),
		"That one couldn't be put in this view — That one's gone.",
	)
	assert.equal(
		fence_line(1, ["That one's gone."], "be taken out of this view"),
		"That one couldn't be taken out of this view — That one's gone.",
	)
})

test("nothing refused says nothing, and no asked means the refused count is the whole", () => {
	assert.equal(fence_line(3, []), null)
	assert.equal(fence_line(3, undefined), null)
	assert.equal(fence_line(3), null)
	assert.equal(
		fence_line(undefined, ["That one's gone.", "The view is full.", "Third."]),
		"3 files are on record, but this view won't hold them — That one's gone.",
	)
})

// ── the drop's own end ────────────────────────────────────────────────────

// A finished batch tells the run's own end door, so the box's run row turns
// to `sent`/`done` without waiting out its quiet window. Best-effort by
// construction: the call is quiet (it must not tick the chrome's gear for a
// bookkeeping line the upload card already narrated) and keepalive (a page
// that navigates away still delivers it). Losing it is safe — the box's
// quiet window converges — and sending it twice is safe too.
test("a finished drop says goodbye at the end door: its own batch, quietly", () => {
	assert.equal(END_PATH, "/kurji/ingest/end")
	assert.deepEqual(end_call("drop_mf3k_a1b2c3"), [
		"/kurji/ingest/end",
		{
			method: "POST",
			headers: { "X-Batch": "drop_mf3k_a1b2c3" },
			keepalive: true,
			quiet: true,
		},
	])
	const [path, init] = end_call("")
	assert.equal(path, END_PATH)
	assert.deepEqual(init.headers, { "X-Batch": "" }, "an empty batch string still sends the header as sent")
})

// ── the card in the stack ─────────────────────────────────────────────────

// `media.ts` is the shell (it can't be imported by plain `node --test`), so
// the contract it hands the notification stack is held here directly: the
// batch's own id is the card's key — every event replaces the same node —
// and the finished sentence takes the card down with it. Same idiom as
// `ingest.test.js`'s lifecycle test, one stack.
test("the upload card replaces by the batch's id, and the sentence clears it", (t) => {
	t.mock.timers.enable({ apis: ["setTimeout"] })
	const batch = "drop_mf3k_a1b2c3"
	const live = () => Object.keys(get(notifications))
	notifications.add({
		id: batch,
		value: upload_row({ done: 0, left: 3, failed: 0, total: 3 }, PLAN),
		timeout: 0,
		card: "upload",
	})
	assert.deepEqual(live(), [batch], "the batch's id is the node's key")
	notifications.add({
		id: batch,
		value: upload_row({ done: 1, left: 2, failed: 0, total: 3, progress: { loaded: 512 } }, PLAN),
		timeout: 0,
		card: "upload",
	})
	assert.equal(live().length, 1, "a second event replaces the same card")
	assert.deepEqual(get(notifications)[batch].value.files, 1)
	notifications.add({
		id: batch,
		value: uploaded_line([{ id: "a" }, { id: "b" }]),
		timeout: 10000,
		card: undefined,
	})
	assert.equal(get(notifications)[batch].value, "Uploaded 2 items successfully!")
	assert.equal(get(notifications)[batch].card, undefined, "a finished batch is the plain toast again")
	t.mock.timers.tick(10000)
	assert.deepEqual(live(), [], "10 s of silence and it leaves, as the sentence always did")
})
