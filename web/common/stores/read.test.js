/**
 * **The one read machine, and the two apps that configure it.** Chunk's note
 * read and tavla's conversation read were copies of this machine; the copies
 * are wrappers now (`apps/chunk/read.js`, `apps/tavla/lib/read.js`), and this
 * suite holds the machine itself and pins both wrappers to one table of
 * events. A row whose two columns agree is the machine's rule — a change to it
 * has to be a change in `read.js`, not in one app — and a row where they differ
 * is one of the two **verdicts** the apps pass in (chunk's `modified` only
 * advances; tavla's node is an identity, and a re-drawn older node is still
 * what was rendered). The in-front rule is held by both apps' own suites, each
 * through its re-export.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { MARK_DELAY } from "./read.js"
import { box, clock, settle } from "./read_harness.mjs"

import { create_marks as chunk_marks, MARK_DELAY as CHUNK_DELAY } from "../../apps/chunk/read.js"
import { create_marks as tavla_marks, MARK_DELAY as TAVLA_DELAY } from "../../apps/tavla/lib/read.js"

test("the beat both apps mark is one", () => {
	assert.equal(MARK_DELAY, 1000)
	assert.equal(CHUNK_DELAY, MARK_DELAY)
	assert.equal(TAVLA_DELAY, MARK_DELAY)
})

// ── The pin: one table, run through both apps' configurations ──────────
/**
 * Each app's configuration, as the table sees it: the wrapper's `create`, its
 * own call-site words in `mark`, and the fake box's record read back into the
 * table's `[key, value]` pair. A value is an ordinal here; chunk spells it as a
 * `modified` second, tavla as an opaque node key (`n1`, `n2`, …), because those
 * are the nouns each app's call site actually has.
 */
const APPS = {
	chunk: {
		create: (post, timers) => chunk_marks({ post, ...timers }),
		mark: (marks, key, at) => marks.mark({ chunk: key, modified: at }),
		said: (written) => written.map((read) => [read.chunk, read.modified]),
		owed: (marks) => [...marks.pending()],
	},
	tavla: {
		create: (post, timers) => tavla_marks({ post, ...timers }),
		mark: (marks, key, at) => marks.mark(key, at == null ? at : `n${at}`),
		said: (written) => written.map(([key, node]) => [key, Number(node.slice(1))]),
		owed: (marks) => [...marks.pending()].map(([key, node]) => [key, Number(node.slice(1))]),
	},
}

/**
 * The events, in phases: mark what `marks` names, `says` what must be true at
 * that instant, then wind the beat, take the way out (`flush`, all or named),
 * `stop`, and let the post settle. `fails` is the fake box's refusal count.
 */
const ROWS = [
	{
		event: "a mark waits for the beat, and the newest value is one write",
		phases: [
			{
				marks: [["a", 1], ["a", 2], ["a", 3]],
				says: (s) => {
					assert.equal(s.waiting, 1, "one timer, however many renders")
					assert.deepEqual(s.written, [], "nothing before the beat")
				},
			},
			{ wind: true, settle: true },
		],
		written: [["a", 3]],
	},
	{
		event: "each key keeps its own mark",
		phases: [{ marks: [["a", 1], ["b", 2]], wind: true, settle: true }],
		written: [["a", 1], ["b", 2]],
	},
	{
		event: "a value the box took is not said again",
		phases: [
			{ marks: [["a", 1]], wind: true, settle: true },
			{ marks: [["a", 1]], says: (s) => assert.equal(s.waiting, 0, "not even a timer") },
			{ flush: true, settle: true },
		],
		written: [["a", 1]],
	},
	{
		event: "the way out writes what is owed, and a flush with nothing owed says nothing",
		phases: [
			{ marks: [["a", 1]], flush: true, settle: true },
			{ flush: true, settle: true },
		],
		written: [["a", 1]],
	},
	{
		event: "a flush named for a record with nothing owed writes nothing",
		phases: [
			{ marks: [["a", 1]], flush: "b" },
			{ flush: true, settle: true },
		],
		written: [["a", 1]],
	},
	{
		event: "a lower value after a higher one: chunk never pulls back, tavla's node is a new read",
		phases: [
			{ marks: [["a", 2]], wind: true, settle: true },
			{ marks: [["a", 1]], wind: true, settle: true },
		],
		written: { chunk: [["a", 2]], tavla: [["a", 2], ["a", 1]] },
	},
	{
		event: "a refused write keeps its mark, and the way out tries again",
		fails: 1,
		phases: [
			{ marks: [["a", 1]], wind: true, settle: true },
			{ says: (s) => assert.deepEqual(s.pending, [["a", 1]], "a mark that stays is honest") },
			{ flush: true, settle: true },
		],
		written: [["a", 1]],
	},
	{
		event: "a refused write is retried by the next mark",
		fails: 1,
		phases: [
			{ marks: [["a", 1]], wind: true, settle: true },
			{ marks: [["a", 2]], wind: true, settle: true },
		],
		written: [["a", 2]],
	},
	{
		event: "nothing to mark starts no timer",
		phases: [
			{
				marks: [["", 1], [null, 1], ["a", undefined]],
				says: (s) => assert.equal(s.waiting, 0),
			},
		],
		written: [],
	},
	{
		event: "stop writes what is owed, then leaves no timer and no mark behind",
		phases: [
			{ marks: [["a", 1]], stop: true, settle: true },
			{ marks: [["a", 2]], says: (s) => assert.equal(s.waiting, 0, "a mark after stop is nothing") },
		],
		written: [["a", 1]],
	},
	{
		event: "a post refused after stop is not kept for a retry nobody can make",
		fails: 1,
		phases: [{ marks: [["a", 1]], stop: true, settle: true }],
		written: [],
	},
]

/** Run one row through one app's configuration and say what it looks like. */
async function drive(app, row) {
	const c = clock()
	const b = box({ fails: row.fails })
	const marks = app.create(b.post, { set: c.set, clear: c.clear })
	const see = () => ({
		waiting: c.waiting(),
		written: app.said(b.written),
		pending: app.owed(marks),
	})
	for (const phase of row.phases) {
		for (const [key, at] of phase.marks ?? []) app.mark(marks, key, at)
		if (phase.says) phase.says(see())
		if (phase.wind) c.wind()
		if (phase.flush) marks.flush(phase.flush === true ? undefined : phase.flush)
		if (phase.stop) marks.stop()
		if (phase.settle) await settle()
	}
	await settle()
	return see()
}

for (const [app, config] of Object.entries(APPS))
	for (const row of ROWS)
		test(`${app}: ${row.event}`, async () => {
			const seen = await drive(config, row)
			const want = Array.isArray(row.written) ? row.written : row.written[app]
			assert.deepEqual(seen.written, want, "what the box was told")
			assert.deepEqual(seen.pending, row.pending ?? [], "what is still owed")
			assert.equal(seen.waiting, row.waiting ?? 0, "timers left standing")
		})
