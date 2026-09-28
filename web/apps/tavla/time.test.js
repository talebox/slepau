/**
 * The row's own date (`lib/time.js::stamp`, `docs/ui/plan.md` §The chat's own
 * silence).
 *
 * A chat list carries no day headings and no "5 s ago": today is its clock
 * time, yesterday is Wednesday's own word, the last week is the day it was,
 * and older is the day and month. The clock is handed in, so the whole rule is
 * held without a browser — and the absolute instant it never shows stays in
 * the `<time>`'s `title` (`absolute`) and `datetime` (`iso`).
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { absolute, iso, stamp, when } from "./lib/time.js"

/** A fixed now: Wednesday 2026-09-02, 15:04 local. */
const now = new Date(2026, 8, 2, 15, 4, 0)
const at = (y, m, d, h = 12, min = 0) => new Date(y, m, d, h, min, 0).getTime() / 1000

test("no instant, no triple: a message still sending has no time, and nothing throws", () => {
	// The fold of the three `<time>` sites into one rule (`when`) once called
	// `iso`/`absolute` eagerly, and `iso(undefined)` is an Invalid Date whose
	// `toISOString()` throws *inside Svelte's render*: the sender's own
	// just-sent message vanished from their chat while the box saved it and
	// every other device drew it (the pixels lane's `tavla-chat`, "the message
	// on the wire"). The rule is total, and a surface's own guard draws nothing.
	assert.equal(when(undefined), null)
	assert.equal(when(null), null)
	assert.equal(when(NaN), null)
	assert.equal(when(0), null, "a row's 0 is 'nothing said yet', not 1970")
	assert.equal(when(-1), null)

	const t = when(at(2026, 8, 2, 9, 59), { ago: "2 min" })
	assert.equal(t.datetime, iso(at(2026, 8, 2, 9, 59)), "the machine-readable instant")
	assert.equal(t.title, `2 min ago — ${absolute(at(2026, 8, 2, 9, 59))}`, "the hover, relative then absolute")
	// The visible reading is `stamp`'s own rule against the real clock (its cell
	// holds the calendar); here it only has to be exactly what that rule says.
	assert.equal(t.text, stamp(at(2026, 8, 2, 9, 59)))
	assert.equal(
		when(at(2026, 8, 2, 9, 59)).title,
		absolute(at(2026, 8, 2, 9, 59)),
		"no relative phrase where no hover handed one in"
	)
})

test("today is the clock's own time, zero-padded", () => {
	assert.equal(stamp(at(2026, 8, 2, 9, 59), now), "09:59")
	assert.equal(stamp(at(2026, 8, 2, 0, 5), now), "00:05")
	assert.equal(stamp(at(2026, 8, 2, 23, 59), now), "23:59")
	// A stamp ahead of the clock is skew, not a promise: it reads as today.
	assert.equal(stamp(at(2026, 8, 2, 16, 4), now), "16:04")
})

test("yesterday is its own word, whatever the hour", () => {
	assert.equal(stamp(at(2026, 8, 1, 0, 1), now), "Yesterday")
	assert.equal(stamp(at(2026, 8, 1, 23, 59), now), "Yesterday")
})

test("the last week is the day it was; older is the day and month", () => {
	// Aug 30 2026 is a Sunday, Aug 27 a Thursday.
	assert.equal(stamp(at(2026, 7, 30, 20), now), "Sun")
	assert.equal(stamp(at(2026, 7, 27, 8), now), "Thu")
	// Seven days back crosses into dates: Aug 26.
	assert.equal(stamp(at(2026, 7, 26, 23, 59), now), "26/08")
	assert.equal(stamp(at(2026, 0, 5, 12), now), "05/01")
	assert.equal(stamp(at(2025, 11, 31, 12), now), "31/12")
})

test("the `<time>` triple is one rule: the reading, the instant, and the hover's own", () => {
	// A fixed epoch: the test is about the composition, not the clock.
	const secs = 1789000000
	const row = when(secs)
	assert.equal(row.text, stamp(secs), "what stands on screen is the stamp rule")
	assert.equal(row.datetime, iso(secs), "and what a machine reads is the instant")
	assert.equal(row.title, absolute(secs), "a row's hover is the bare absolute instant")
})

test("a message's own line hands the relative phrase in — the hover says both", () => {
	const secs = 1789000000
	// `13 s ago — <absolute>` is exactly what MsgSlot composed by hand before
	// the fold: the title does not change, its spelling moves here.
	const said = when(secs, { ago: "13 s" })
	assert.equal(said.title, `13 s ago — ${absolute(secs)}`)
	assert.equal(said.text, stamp(secs), "the numeral on screen is the same rule either way")
	assert.equal(said.datetime, iso(secs))
	assert.equal(when(secs, { ago: null }).title, absolute(secs), "no phrase, no dash")
})
