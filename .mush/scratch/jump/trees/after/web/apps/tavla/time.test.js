/**
 * The clock's readings (`lib/time.js`, `docs/ui/plan.md` §The chat's own
 * silence).
 *
 * A chat list carries no "5 s ago": today is the device's own clock time (its
 * hour cycle, never ours), yesterday is Wednesday's own word, the last week is
 * the day it was, and older is the day and month. **A conversation tells the
 * day once** — a label above each day's first message (`day_label`,
 * `day_labels`, the owner's ruling) — and the messages under it keep their
 * clock time alone. The clock is handed in, so the whole rule is held without
 * a browser — and the absolute instant it never shows stays in the `<time>`'s
 * `title` (`absolute`) and `datetime` (`iso`).
 *
 * A drawn list is a **window** whose top is cut mid-history, so the day rule is
 * read against the message standing over it (`above`, `lib/messages.js::predecessor`)
 * — a day is owed only where it turns there — and that predecessor is handed in
 * too, so the boundary is held without a browser as well.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { absolute, day_label, day_labels, iso, stamp, time_of, when } from "./lib/time.js"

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

test("today is the clock's own time, in the device's hour cycle", () => {
	// **The cycle is the system's, never ours** (the owner's ruling,
	// 2026-09-28): the same instant reads `09:59` on a 24-hour device and
	// `9:59 AM` on a 12-hour one, and nothing here overrides the locale.
	assert.equal(time_of(at(2026, 8, 2, 9, 59), "en-GB", false), "09:59")
	assert.equal(time_of(at(2026, 8, 2, 9, 59), "en-US", true), "9:59 AM")
	assert.equal(time_of(at(2026, 8, 2, 0, 5), "en-GB", false), "00:05")
	assert.equal(time_of(at(2026, 8, 2, 15, 4), "en-GB", false), "15:04")
	assert.equal(time_of(at(2026, 8, 2, 15, 4), "en-US", true), "3:04 PM")
	// No cycle named: the device's own — and it is one of the two, never a third
	// reading of our own invention.
	const mine = time_of(at(2026, 8, 2, 9, 59))
	const twelve = time_of(at(2026, 8, 2, 9, 59), undefined, true)
	const twenty = time_of(at(2026, 8, 2, 9, 59), undefined, false)
	assert.ok(
		mine === twelve || mine === twenty,
		`the device's own hour cycle, not ours: ${mine}`,
	)
	// The row's stamp reads the same rule for today, so a list and the message
	// under it can never disagree about a time.
	assert.equal(stamp(at(2026, 8, 2, 9, 59), now), time_of(at(2026, 8, 2, 9, 59)))
	assert.equal(stamp(at(2026, 8, 2, 0, 5), now), time_of(at(2026, 8, 2, 0, 5)))
	// A stamp ahead of the clock is skew, not a promise: it reads as today.
	assert.equal(stamp(at(2026, 8, 2, 16, 4), now), time_of(at(2026, 8, 2, 16, 4)))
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

test("the day is said once, in the device's own words", () => {
	// Today and yesterday are the house's two words; anything older is the
	// **system's own short date** (`8/27/2026`, `27/08/2026` — whatever it
	// writes), never a fixed format of ours.
	assert.equal(day_label(at(2026, 8, 2, 9, 59), now), "Today")
	assert.equal(day_label(at(2026, 8, 1, 0, 1), now), "Yesterday")
	assert.equal(day_label(at(2026, 8, 1, 23, 59), now), "Yesterday")
	// An instant ahead of the clock is skew, not a promise: today, exactly as
	// `stamp` reads it.
	assert.equal(day_label(at(2026, 8, 3, 9), now), "Today")
	const older = at(2026, 7, 27, 8)
	assert.equal(day_label(older, now), new Date(older * 1000).toLocaleDateString())
	assert.ok(!/Today|Yesterday/.test(day_label(older, now)), "a date, not a word")
})

test("a label stands before each day's first message, one per day", () => {
	// The log's own order, oldest first: one message two days back, two
	// yesterday, three today — three days, three labels, at the right indices.
	const log = [
		at(2026, 7, 31, 22, 5),
		at(2026, 8, 1, 0, 1),
		at(2026, 8, 1, 23, 59),
		at(2026, 8, 2, 9, 59),
		at(2026, 8, 2, 10, 30),
		at(2026, 8, 2, 23, 59),
	]
	assert.deepEqual(
		day_labels(log, now).map((l) => [l.i, l.text]),
		[
			[0, day_label(log[0], now)],
			[1, "Yesterday"],
			[3, "Today"],
		],
	)
	// The label's words are the day rule's, read for the message it stands
	// before — one home for both, so a sticky label and a standing one agree.
	assert.deepEqual(
		day_labels(log, now).map((l) => l.text),
		[day_label(log[0], now), day_label(log[1], now), day_label(log[3], now)],
	)
	// The cut is the calendar's midnight, not 24 hours from the first message:
	// 23:59 and 00:01 are two days.
	assert.equal(day_labels([at(2026, 8, 1, 23, 59), at(2026, 8, 2, 0, 1)], now).length, 2)
	// One day (or one message) is one label; nothing said, nothing to label.
	assert.deepEqual(day_labels([at(2026, 8, 2, 9)], now).map((l) => l.i), [0])
	assert.deepEqual(day_labels([], now), [])
	assert.deepEqual(day_labels(undefined, now), [])
})

test("a window's first row wears no day the message above it already said", () => {
	// The list handed in is a **window** (`docs/tavla.md` §3): its top is cut
	// mid-history, so its first row no longer starts the log. What stands above
	// it is handed in as `above` (`lib/messages.js::predecessor`:
	// `{key, message}`, the message null where the box named a key this device
	// does not hold), and the day is said once — over the row above, or over the
	// first drawn row, never both.
	const win = [at(2026, 8, 1, 23, 59), at(2026, 8, 2, 0, 1)]
	const above = (secs) => ({ key: "k1", message: { role: "user", at: secs } })

	// The predecessor's own day: the first row is left to its clock, and the day
	// the window itself turns on is still labelled where it turns.
	assert.deepEqual(
		day_labels(win, now, undefined, above(at(2026, 8, 1, 10))).map((l) => [l.i, l.text]),
		[[1, "Today"]],
	)
	// Another day above: this row's own day is news, and it says so.
	assert.deepEqual(
		day_labels(win, now, undefined, above(at(2026, 7, 30, 8))).map((l) => [l.i, l.text]),
		[
			[0, day_label(win[0], now)],
			[1, "Today"],
		],
	)
	// Something stands above that nobody can read — a key this device does not
	// hold, or a message with no `at`: no day is claimed for a boundary nobody
	// can see, while the turns inside the window still are. (The name such a row
	// wears is `lib/runs.js::is_run_head`'s own separate ruling.)
	assert.deepEqual(day_labels(win, now, undefined, { key: "z", message: null }).map((l) => l.i), [1])
	assert.deepEqual(
		day_labels(win, now, undefined, { key: "z", message: { role: "user" } }).map((l) => l.i),
		[1],
	)
	// Nothing above is the log's own first message, and today's reading exactly:
	// the indices and words the cells above already pin.
	const log = [at(2026, 7, 31, 22, 5), at(2026, 8, 1, 0, 1), at(2026, 8, 2, 9, 59)]
	assert.deepEqual(day_labels(log, now, undefined, null), day_labels(log, now), "nothing above is unchanged")
})
