/**
 * The log's sticky day label (`lib/sticky.js`): which message the log's top
 * edge cuts, and what instant it stands for.
 *
 * The rule the owner's ruling asks for is "the same day, said once" — the
 * sticky is that rule read for the message at the top edge, so it must never
 * lie about which message that is: a scroll that stops mid-day shows that
 * day, and a scroll that crosses a midnight switches to the next day the
 * moment the day's first message reaches the edge.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { dated, edge_at, edge_index, STICKY_MS } from "./lib/sticky.js"

/** Three messages, 100px each, in a log whose visible top edge is `top`. */
const boxes = [
	{ top: -180, bottom: -80, at: 1000 },
	{ top: -80, bottom: 20, at: 2000 },
	{ top: 20, bottom: 120, at: 3000 },
]

test("the edge names the first message whose bottom is below it", () => {
	assert.equal(edge_index(boxes, 0), 1, "the message straddling the edge")
	assert.equal(edge_index(boxes, -100), 0, "the edge inside the first message")
	assert.equal(edge_index(boxes, 20), 2, "the edge exactly at a message's top is that message")
	assert.equal(edge_index(boxes, -200), 0, "the edge above them all is still the first")
	assert.equal(edge_index([], 0), -1, "an empty log names nothing")
})

test("the instant at the edge is that message's own at", () => {
	assert.equal(edge_at(boxes, 0), 2000)
	assert.equal(edge_at(boxes, 20), 3000)
	assert.equal(edge_at([], 0), 0, "no message, no day")
})

test("a message with no at yet reads as now — a ghost is a message said now", () => {
	const owed = [{ top: -10, bottom: 90, at: 0 }, { top: 90, bottom: 190, at: 42 }]
	assert.equal(edge_at(owed, 0, 777), 777, "the owed message has no at of its own")
	assert.equal(edge_at(owed, 100, 777), 42, "the next one's at is read unchanged")
})

test("the rows the log offers the edge are its dated ones", () => {
	// **A row with no day of its own is not a boundary** (`dated`, told the log's
	// own rows): the error line is `.msg` and no message, and a message the device
	// still owes is one *said now* — neither is the edge of the day the reader is
	// looking at, and `edge_at`'s own fallback would read the error as today.
	const rows = [{ top: 0, bottom: 10, at: 0 }, ...boxes]
	assert.deepEqual(dated(rows).map((b) => b.at), [1000, 2000, 3000])
	assert.equal(edge_at(dated(rows), 0, 777), 2000, "the dated message the edge really cuts")
	assert.equal(edge_at(dated(rows), 0), 2000, "and never `now` for a row that said nothing")
	assert.deepEqual(dated([]), [], "an empty log has none")
	assert.deepEqual(dated(undefined), [], "and neither has one that never arrived")
})

test("the retire is the owner's five seconds", () => {
	assert.equal(STICKY_MS, 5000)
})
