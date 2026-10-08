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
const { bytes_to_pretty, batch_upload, UPLOAD_POOL } = await import(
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
	// `done + left + failed` sum (a second drop joining the queue runs that
	// sum past the plan).
	const bare = upload_bar(upload_row({ done: 1, left: 2, failed: 1 }), bytes_to_pretty)
	assert.deepEqual([bare.files.plan, bare.files.label], [false, "1"], "no whole, no made-up total")
	assert.deepEqual([bare.bytes.plan, bare.bytes.label], [false, "0 B"], "no known bytes, no made-up total")
	for (const lane of [bar.files, bar.bytes]) assert.ok(lane.frac >= 0 && lane.frac <= 1)
})

// ── the batch's own whole ─────────────────────────────────────────────────

// `batch_upload` keeps `UPLOAD_POOL` files in flight and counts the
// crossing ones in `left`, so `done + left + failed` is exact for a plain
// batch — but the lane draws against the batch's announced whole (`total`)
// all the same, because a second drop joining the same queue runs that sum
// past the plan it opened with. Every event carries the whole, and this
// drives the real queue to pin the whole lane's trace, not one event.

const tick = () => new Promise((resolve) => setTimeout(resolve, 0))

/** One real three-file batch, the whole pool at once. Each file waits on a
 * gate; the test fires them in order after a tick, the file reports
 * `on_progress`, then lands or fails (`decide(index)`, the file's own
 * position in the batch). Returns the file lane's label at every status
 * event, in order. */
const run_batch = async (decide) => {
	const gates = []
	const labels = []
	const files = [{ name: "a" }, { name: "b" }, { name: "c" }]
	const batch = batch_upload(
		files,
		(file, on_progress) =>
			new Promise((resolve, reject) => {
				const at = gates.length
				gates.push(() => {
					on_progress(1, 1)
					if (decide(at)) resolve({ id: file.name })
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
		"0 / 3", // a reports progress — all three are on the wire
		"1 / 3", // a landed
		"1 / 3", // b reports progress — b and c still crossing
		"2 / 3", // b landed
		"2 / 3", // c reports progress
		"3 / 3", // c landed
	])
})

test("a failed file never shrinks the whole either", async () => {
	assert.deepEqual(await run_batch((i) => i !== 1), [
		"0 / 3",
		"0 / 3",
		"1 / 3",
		"1 / 3",
		"1 / 3", // b failed — it still counts in the batch's whole
		"1 / 3", // c reports progress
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

// ── the pool ──────────────────────────────────────────────────────────────

// `batch_upload` keeps `UPLOAD_POOL` files in flight at once (`utils.js`) —
// a drop of sixty photos pays three round trips at a time, not sixty — and
// the pool is rolling: a file that lands frees its worker for the next off
// the queue. These cells drive the real pump through gates a test fires by
// hand, which is the only way to see *when* a file starts.

/** A fake door: each started file's promise is settled by hand, so the cell
 * sees how many files the pump truly put on the wire (`started`) and in what
 * order they finish. `gate(name).report(loaded, total)` is that file's own
 * `on_progress`. */
const door = () => {
	const started = []
	const gates = new Map()
	const upload = (file, on_progress) =>
		new Promise((resolve, reject) => {
			started.push(file.name)
			gates.set(file.name, {
				resolve: (r = { id: file.name }) => resolve(r),
				reject,
				report: (loaded, total) => on_progress(loaded, total),
			})
		})
	return { started, gate: (name) => gates.get(name), upload }
}

const named = (...names) => names.map((name) => ({ name }))

// Each cell takes its own `UPLOADS` key: a batch that fails its cell never
// reaches the pump's `delete`, so a shared key would leave the store behind
// for the next cell to find (`utils.js`'s first-call-wins contract) — and one
// red cell would redden the rest.

test("at most UPLOAD_POOL files are in flight at once", async () => {
	// Three: the neighbourhood a browser's six connections per host and a box
	// that seals each upload on its own leave (`utils.js`'s constant).
	assert.equal(UPLOAD_POOL, 3)
	const { started, gate, upload } = door()
	const events = []
	const batch = batch_upload(
		named("a", "b", "c", "d", "e"),
		upload,
		(e) => events.push(e),
		undefined,
		"pool_flight",
	)
	assert.deepEqual(
		started,
		["a", "b", "c"],
		"three left the gate, and only three",
	)
	assert.equal(events.length, 1, "no event per start: landings and progress")
	assert.deepEqual(
		{ done: events[0].done, left: events[0].left, total: events[0].total },
		{ done: 0, left: 5, total: 5 },
		"the whole is 5, and all five are still left",
	)
	gate("b").resolve()
	await tick()
	// b's landing: the *crossing* files count in `left`, so nothing looks
	// finished early — d waits its turn, a and c are still on the wire.
	assert.deepEqual(
		{
			done: events.at(-1).done,
			left: events.at(-1).left,
			failed: events.at(-1).failed,
		},
		{ done: 1, left: 4, failed: 0 },
	)
	assert.deepEqual(
		started,
		["a", "b", "c", "d"],
		"the freed worker took the next off the queue",
	)
	gate("a").resolve()
	await tick()
	assert.deepEqual(
		started,
		["a", "b", "c", "d", "e"],
		"e's turn came only as a worker freed",
	)
	gate("c").resolve()
	await tick()
	gate("d").resolve()
	await tick()
	gate("e").resolve()
	assert.deepEqual(
		(await batch).map((r) => r.id),
		["b", "a", "c", "d", "e"],
		"completion order: a result is appended as it lands",
	)
})

test("a slow file does not hold the batch behind it", async () => {
	const { started, gate, upload } = door()
	const events = []
	const batch = batch_upload(
		named("a", "b", "c"),
		upload,
		(e) => events.push(e),
		undefined,
		"pool_slow",
	)
	assert.deepEqual(
		started,
		["a", "b", "c"],
		"all three are on the wire, not a queue of one",
	)
	gate("b").resolve()
	await tick()
	gate("c").resolve()
	await tick()
	assert.deepEqual(
		{
			done: events.at(-1).done,
			left: events.at(-1).left,
			total: events.at(-1).total,
		},
		{ done: 2, left: 1, total: 3 },
		"b and c landed while a is still crossing",
	)
	gate("a").resolve()
	assert.deepEqual(
		(await batch).map((r) => r.id),
		["b", "c", "a"],
		"a slow file delays nothing but itself",
	)
})

test("one file's failure stops nothing and is counted", async () => {
	const { started, gate, upload } = door()
	const events = []
	let closed
	const batch = batch_upload(
		named("a", "b", "c", "d"),
		upload,
		(e) => events.push(e),
		(results, failed) => {
			closed = { results, failed }
		},
		"pool_fail",
	)
	gate("b").reject(new Error("413 body too large"))
	await tick()
	gate("d").reject(new Error("Network error"))
	await tick()
	assert.deepEqual(started, ["a", "b", "c", "d"], "d started after b refused")
	gate("a").resolve()
	await tick()
	gate("c").resolve()
	const results = await batch
	assert.deepEqual(results.map((r) => r.id), ["a", "c"], "only what landed")
	assert.deepEqual(closed.failed, [
		"Error: 413 body too large",
		"Error: Network error",
	])
	assert.deepEqual(
		{
			done: events.at(-1).done,
			left: events.at(-1).left,
			failed: events.at(-1).failed,
			total: events.at(-1).total,
		},
		{ done: 2, left: 0, failed: 2, total: 4 },
	)
	assert.equal(
		uploaded_line(results, closed.failed),
		"Uploaded 2 item(s), 2 failed.",
	)
})

test("a second drop joins the running pump, in the same batch", async () => {
	const { started, gate, upload } = door()
	const events = []
	const batch = batch_upload(
		named("a", "b"),
		upload,
		(e) => events.push(e),
		undefined,
		"pool_join",
	)
	assert.deepEqual(started, ["a", "b"], "the pool holds two of its three slots")
	const second = await batch_upload(
		named("c", "d"),
		upload,
		(e) => events.push(e),
		undefined,
		"pool_join",
	)
	assert.equal(second, undefined, "the second call only piles its files on")
	assert.deepEqual(
		started,
		["a", "b"],
		"no new worker: the running pool takes them",
	)
	gate("b").resolve()
	await tick()
	assert.deepEqual(
		started,
		["a", "b", "c"],
		"the first worker to land picked one up",
	)
	gate("a").resolve()
	await tick()
	gate("c").resolve()
	await tick()
	gate("d").resolve()
	assert.deepEqual(
		(await batch).map((r) => r.id),
		["b", "a", "c", "d"],
		"one batch, all four",
	)
	assert.equal(events.at(-1).done, 4, "every file of both drops landed")
	assert.equal(events.at(-1).failed, 0)
	assert.equal(
		events.at(-1).total,
		2,
		"the plan the queue opened with: a late arrival joins it",
	)
})

test("three in flight: the count waits, the bytes are the pool's", async () => {
	const MB = 2 ** 20
	const files = named("a", "b", "c", "d").map((f) => ({
		...f,
		file: { size: 1 * MB },
	}))
	const plan = batch_bytes(files)
	// `media.ts`'s own accumulator, mirrored: a size as the file crosses.
	let landed = 0
	const gates = new Map()
	const upload = (file, on_progress) =>
		new Promise((resolve) => {
			gates.set(file.name, {
				report: (loaded, total) => on_progress(loaded, total),
				resolve: () => {
					landed += file_bytes(file)
					resolve({ id: file.name })
				},
			})
		})
	const events = []
	const rows = []
	const batch = batch_upload(
		files,
		upload,
		(e) => {
			events.push(e)
			rows.push(upload_row(e, { bytes: plan, landed }))
		},
		undefined,
		"pool_lanes",
	)
	assert.deepEqual(rows.at(-1), {
		files: 0,
		plan_files: 4,
		bytes: 0,
		plan_bytes: 4 * MB,
	})
	assert.equal(upload_bar(rows.at(-1), bytes_to_pretty).files.label, "0 / 4")
	// Each crossing file reports its own bytes; the lane hears the *pool's*
	// sum, never the one file whose event it is.
	gates.get("a").report(0.5 * MB, 1 * MB)
	gates.get("b").report(0.25 * MB, 1 * MB)
	gates.get("c").report(0.25 * MB, 1 * MB)
	assert.equal(
		rows.at(-1).bytes,
		1 * MB,
		"0.5 + 0.25 + 0.25 MiB on the wire, not c's 0.25 alone",
	)
	assert.equal(
		upload_bar(rows.at(-1), bytes_to_pretty).bytes.label,
		"1.0 MB / 4.0 MB",
	)
	assert.equal(rows.at(-1).files, 0, "three on the wire is none landed")
	// A whole file lands and its share leaves the wire — the lane must not
	// jump backwards while its neighbours keep crossing.
	gates.get("a").resolve()
	await tick()
	assert.equal(
		rows.at(-1).bytes,
		1 * MB + 0.5 * MB,
		"a landed, plus b's and c's half-crossed bytes",
	)
	assert.equal(upload_bar(rows.at(-1), bytes_to_pretty).files.label, "1 / 4")
	gates.get("b").report(0.5 * MB, 1 * MB)
	gates.get("b").resolve()
	await tick()
	gates.get("c").resolve()
	await tick()
	gates.get("d").report(0.5 * MB, 1 * MB)
	gates.get("d").resolve()
	assert.deepEqual((await batch).map((r) => r.id), ["a", "b", "c", "d"])
	const bytes = rows.map((r) => r.bytes)
	assert.deepEqual(
		bytes,
		[...bytes].sort((x, y) => x - y),
		"the byte lane only grows as files land",
	)
	assert.equal(bytes.at(-1), plan, "and it ends on the batch's own bytes")
	for (const e of events)
		assert.equal(
			e.done + e.left + e.failed,
			e.total,
			"the batch's count, whole at every event",
		)
})

// ── the per-file report ─────────────────────────────────────────────

// `batch_upload` (and so `post_many`) answers with the landed records in
// **completion** order, and a failed file leaves no result at all — so a
// caller holding a row per file (tavla's tray) cannot patch its rows by
// position: a failure shifts every answer after it. `on_file` is the additive
// seam that names the file this queue dequeued, landing or failing, so the row
// is paired by identity. The results and `failed` are exactly what they were.

test("a per-file report names the file it came from, landing or failing", async () => {
	const { gate, upload } = door()
	const seen = []
	const batch = batch_upload(
		named("a", "b", "c"),
		upload,
		() => {},
		undefined,
		"per_file_report",
		(file, result, error) =>
			seen.push([file.name, result?.id ?? null, error ? String(error) : null])
	)
	// Out of order on purpose: b lands, then a, then c is refused. The report
	// follows completion, never the queue, so only identity could pair these —
	// position would hand b's record to a's row and drop c's failure entirely.
	await tick()
	gate("b").resolve({ id: "b" })
	await tick()
	gate("a").resolve({ id: "a" })
	await tick()
	gate("c").reject("500 nope")
	assert.deepEqual(await batch, [{ id: "b" }, { id: "a" }], "the results are unchanged")
	assert.deepEqual(seen, [
		["b", "b", null],
		["a", "a", null],
		["c", null, "500 nope"],
	])
})
