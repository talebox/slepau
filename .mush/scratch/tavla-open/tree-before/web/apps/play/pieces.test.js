/**
 * The room's fixtures, held under plain `node --test` — the faces are real
 * rows, so they can be checked like rows (`ingest.test.js`'s own approach),
 * without a DOM: the card only ever reads what `run_row` canonicalised and
 * what `bar_of`/`state_line`/`quiet_line` shape out of it.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { bar_of, quiet_line, receipt_name, run_row, state_line } from "../kurji/ingest.js"
import { BOX_NOW, faces, RUN } from "./pieces.js"

/** The room hands the card the real `bytes_to_pretty`; a stand-in is enough
 * here — these tests are about which words a row asks for, not their size. */
const pretty = (n) => `${Math.round(Number(n) || 0)} B`
const MB = 2 ** 20
const GB = 2 ** 30

const by_key = Object.fromEntries(faces().map((f) => [f.key, f]))

test("every face is a row the runs door could really have sent", () => {
	for (const f of faces()) {
		assert.equal(f.row.run, RUN, `${f.key} is the room's one run`)
		assert.deepEqual(run_row(f.row), f.row, `${f.key} is canonical`)
	}
})

test("the faces are the card's whole conversation", () => {
	assert.deepEqual(
		faces().map((f) => f.key),
		["live", "quiet", "sent", "stopped", "done", "done_plain", "many", "one"],
	)
	assert.deepEqual(
		[...new Set(faces().map((f) => f.row.verdict))].sort(),
		["done", "live", "sent", "stopped"],
		"the four verdicts are all on the stage",
	)
	assert.equal(faces().filter((f) => f.row.receipt).length, 1, "one receipt, one face")
})

test("each verdict wears its own sentence, and a live run says nothing", () => {
	assert.equal(state_line(by_key.sent.row, pretty), "All sent — no receipt filed.")
	assert.equal(state_line(by_key.done.row, pretty), "Done — everything's on your node.")
	assert.match(state_line(by_key.stopped.row, pretty), /^Stopped — 1,240 of 5,000 files \(.*\)\.$/)
	assert.equal(state_line(by_key.live.row, pretty), null)
	assert.equal(state_line(by_key.many.row, pretty), null)
})

test("the quiet line is the box's own subtraction", () => {
	assert.equal(quiet_line(by_key.quiet.row, BOX_NOW), "quiet for 4m")
	assert.equal(quiet_line(by_key.live.row, BOX_NOW), null)
	assert.equal(quiet_line(by_key.done.row, BOX_NOW), null, "a verdict has its own sentence")
})

test("the receipt face is the one whose line can open bytes", () => {
	assert.equal(receipt_name(by_key.done.row.receipt.path), "1a2b3c.txt")
	assert.equal(by_key.done.row.receipt.hash, "ab".repeat(32))
	assert.equal(by_key.done_plain.row.receipt, null)
})

test("the two race faces pull opposite ways, and the live face is neither full", () => {
	const bar = (f) => bar_of(f.row, pretty)
	const many = bar(by_key.many)
	const one = bar(by_key.one)
	assert.equal(many.files.frac, 1240 / 5000)
	assert.equal(many.bytes.frac, (184 * MB) / (2.1 * GB))
	assert.ok(many.files.frac > many.bytes.frac, "many small files: the file lane leads")
	assert.equal(one.files.frac, 0)
	assert.equal(one.bytes.frac, (1.6 * GB) / (2.1 * GB))
	assert.ok(one.bytes.frac > one.files.frac, "one big video: the byte lane leads")
	for (const lane of [bar(by_key.live).files, bar(by_key.live).bytes])
		assert.ok(lane.frac > 0 && lane.frac < 1, "live: both lanes part-filled, neither finished")
})
