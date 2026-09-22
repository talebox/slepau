import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { get } from "svelte/store"
import notifications from "../../common/stores/notifications.ts"
import {
	bar_of,
	fold_runs,
	is_own_drop,
	pretty_bytes,
	run_notice,
	runs_index,
	runs_news,
	RUN_NEWS_SECS,
	RUN_TIMEOUT_MS,
	title_of,
} from "./ingest.js"
import { count_word } from "./views.js"

// The real `bytes_to_pretty` — the labels' 1024-based half — comes off
// `utils.js` with its own imports stripped: `utils.test.js`'s trick, because
// the module reaches for the browser at the top and plain `node --test`
// cannot import it. The labels are held against the very function the card
// passes in, not a stub of it.
const utils_src = readFileSync(new URL("../../common/utils/utils.js", import.meta.url), "utf8")
	.replace(/^import .*$/gm, "")
	.replace(/^export \* from .*$/gm, "")
	.replace(/^export \{[^}]*\} from .*$/gm, "")
const { bytes_to_pretty } = await import(
	"data:text/javascript;base64," + Buffer.from(utils_src).toString("base64")
)

/** One `facts/mine` run row (`docs/ingest_status.md` §5), the doc's own
 * example. */
const ROW = (over = {}) => ({
	run: "ingest_1a2b3c_x9y8z7",
	files: 3412,
	crossing: 1204,
	bytes: 138412032000,
	first: 1758092401,
	last: 1758095998,
	...over,
})
const GB = 2 ** 30
const MB = 2 ** 20

/** Rows as the island holds them: through the fold, so the lifecycle is
 * tested over the canonical shape the page really lands. */
const page = (...rows) => fold_runs({}, { runs: rows }).runs
const seen = (...rows) => runs_index(page(...rows))

// ── the fold ───────────────────────────────────────────────────────────────

test("a first page's run view folds onto the snap, canonical and whole", () => {
	const before = {}
	const snap = fold_runs(before, { runs: [ROW(), { run: "takeout_a_b", files: 2 }] })
	assert.deepEqual(snap.runs, [
		{
			run: "ingest_1a2b3c_x9y8z7",
			files: 3412,
			crossing: 1204,
			bytes: 138412032000,
			first: 1758092401,
			last: 1758095998,
			plan_files: null,
			plan_bytes: null,
		},
		{
			run: "takeout_a_b",
			files: 2,
			crossing: 0,
			bytes: 0,
			first: null,
			last: null,
			plan_files: null,
			plan_bytes: null,
		},
	])
	assert.equal(before.runs, undefined, "the caller's snap is untouched")
	assert.notEqual(snap, before, "a page is a new snap — reactivity keys off identity")
})

test("a page without a run view leaves the snap alone, runs or no runs", () => {
	const bare = {}
	assert.equal(fold_runs(bare, { rows: [], more: false }), bare, "no field, no new snap")
	assert.equal(fold_runs(bare, null), bare)
	const one = fold_runs(bare, { runs: [ROW()] })
	assert.equal(fold_runs(one, { rows: [], more: false }), one, "page two never un-lands page one")
	assert.deepEqual(fold_runs(one, { rows: [] }).runs, one.runs)
})

test("a page that repeats the field replaces it — the box recomputes every ask", () => {
	const one = fold_runs({}, { runs: [ROW()] })
	const two = fold_runs(one, { runs: [ROW({ files: 3413 })] })
	assert.equal(two.runs[0].files, 3413)
	assert.deepEqual(fold_runs(two, { runs: [] }).runs, [], "an answered page with no run, honestly")
	assert.deepEqual(
		fold_runs({}, { runs: [{ files: 3 }, ROW()] }).runs.map((r) => r.run),
		["ingest_1a2b3c_x9y8z7"],
		"a row with no run id is not a run",
	)
	// The plan's own two fields ride the row, and only when the caller could
	// say (`docs/ingest_status.md` §5).
	const planned = fold_runs({}, { runs: [ROW({ plan_files: 5000, plan_bytes: 200 * GB })] })
	assert.deepEqual([planned.runs[0].plan_files, planned.runs[0].plan_bytes], [5000, 200 * GB])
})

// ── which runs are news ────────────────────────────────────────────────────

test("a run the card never saw is news only while it is still live", () => {
	const now = 1_000_000
	// a killed ingest's records stay nameless forever: crossing alone said
	// "live" and the card came back empty on every reload (owner, 2026-09-23)
	const crossing = ROW({ crossing: 3, last: 0 })
	const fresh = ROW({ run: "ingest_fresh_x9y8z7", crossing: 0, last: now - 30 })
	const stale = ROW({ run: "ingest_stale_x9y8z7", crossing: 0, last: now - RUN_NEWS_SECS - 1 })
	assert.deepEqual(
		runs_news(seen(), page(crossing, fresh, stale), now).map((r) => r.run),
		[fresh.run],
		"a record inside the window is news; crossing without a clock is not",
	)
	assert.deepEqual(
		runs_news(seen(), page(stale), now),
		[],
		"a room opened onto a finished run shows nothing — a dot, not a bubble",
	)
	assert.deepEqual(runs_news(seen(), page(fresh), null), [], "no clock, nothing is fresh")
	// …and a run the card *has* seen still moves: crossing is read there
	const before = seen(ROW({ crossing: 1200 }))
	assert.deepEqual(
		runs_news(before, page(ROW({ crossing: 1199 })), 2_000).map((r) => r.crossing),
		[1199],
		"an update is news by its own numbers, however old the run",
	)
})

test("the window is seconds, not milliseconds: real epoch stamps decide", () => {
	// The magnitudes `Index.svelte` really passes: `now_secs()` and the row's
	// own `first`/`last` are unix seconds (`docs/ingest_status.md` §5), never
	// milliseconds. Read as milliseconds the window was 33 h — wider than the
	// box's 24 h run view — and every listed run carded on every reload (the
	// owner's report). The owner's box showed ages 3037 s, 8135 s and 9781 s.
	const now = 1_790_120_360
	assert.equal(RUN_NEWS_SECS, 120, "two minutes, in the unit the wire uses")
	const old = ROW({ run: "ingest_old_x9y8z7", crossing: 0, last: 1_790_117_323 })
	const fresh = ROW({ run: "ingest_fresh_x9y8z7", crossing: 0, last: now - 30 })
	assert.equal(now - old.last, 3037, "50 minutes: the age the owner's box showed")
	assert.deepEqual(
		runs_news(seen(), page(old, fresh), now).map((r) => r.run),
		[fresh.run],
		"50 minutes old is not news; 30 seconds is",
	)
	// …and a run whose numbers moved is news by its own numbers, whatever age:
	// the window is the first-sight test only
	const before = seen(old)
	assert.deepEqual(
		runs_news(before, page(ROW({ ...old, files: old.files + 1 })), now).map((r) => r.run),
		[old.run],
		"an update is news however old the run",
	)
})

test("a page that repeats a row is not an event; a moved number is", () => {
	const before = seen(ROW(), ROW({ run: "takeout_a_b", files: 2 }))
	assert.deepEqual(runs_news(before, page(ROW(), ROW({ run: "takeout_a_b", files: 2 })), 2_000), [])
	assert.deepEqual(
		runs_news(before, page(ROW({ files: 3413 }), ROW({ run: "takeout_a_b", files: 2 })), 2_000).map(
			(r) => r.files,
		),
		[3413],
		"the file lane moved",
	)
	assert.deepEqual(
		runs_news(before, page(ROW({ crossing: 1200 }), ROW({ run: "takeout_a_b", files: 2 })), 2_000).map(
			(r) => r.crossing,
		),
		[1200],
		"a name landed",
	)
	assert.deepEqual(
		runs_news(before, page(ROW(), ROW({ run: "takeout_a_b", files: 3 })), 2_000).map((r) => r.run),
		["takeout_a_b"],
		"a run the card already holds may still move",
	)
})

test("one event, one notice: the run's own id, replacing, 60 s after the last", () => {
	const row = page(ROW())[0]
	assert.equal(RUN_TIMEOUT_MS, 60_000, "the owner's clock, 2026-09-23")
	assert.deepEqual(run_notice(row), { id: row.run, value: row, timeout: RUN_TIMEOUT_MS })
})

test("the stack replaces by id, and hides the card 60 s after its last event", (t) => {
	t.mock.timers.enable({ apis: ["setTimeout"] })
	const live = () => Object.keys(get(notifications))
	notifications.add(run_notice(page(ROW())[0]))
	assert.deepEqual(live(), ["ingest_1a2b3c_x9y8z7"], "the run's id is the node's key")
	t.mock.timers.tick(RUN_TIMEOUT_MS - 1)
	notifications.add(run_notice(page(ROW({ files: 3413 }))[0]))
	assert.deepEqual(live(), ["ingest_1a2b3c_x9y8z7"], "a second event replaces the same card")
	assert.equal(get(notifications)["ingest_1a2b3c_x9y8z7"].value.files, 3413)
	t.mock.timers.tick(RUN_TIMEOUT_MS - 1)
	assert.deepEqual(live(), ["ingest_1a2b3c_x9y8z7"], "the event re-armed the 60 s clock")
	t.mock.timers.tick(1)
	assert.deepEqual(live(), [], "60 s of silence and the card leaves")
})

// ── the page's own drop ────────────────────────────────────────────────────

test("the page's own drop is not narrated twice", () => {
	const own = new Set(["drop_mf3k_a1b2c3"])
	assert.equal(is_own_drop("drop_mf3k_a1b2c3", own), true)
	assert.equal(is_own_drop("ingest_1a2b3c_x9y8z7", own), false, "another machine's run cards")
	assert.equal(is_own_drop("drop_other_x", new Set()), false, "not this page's drop, not ours to mute")
	assert.equal(is_own_drop(undefined, own), false)
})

test("the title is the honest noun, no invented folder or machine", () => {
	assert.equal(title_of(page(ROW())[0]), "Ingestion")
})

// ── the bar ────────────────────────────────────────────────────────────────

test("both lanes fill against their own total, both ends in their own words", () => {
	const bar = bar_of(
		page(ROW({ files: 1240, bytes: 184 * MB, plan_files: 5000, plan_bytes: 2.1 * GB }))[0],
		bytes_to_pretty,
	)
	assert.equal(bar.files.plan, true)
	assert.equal(bar.files.frac, 1240 / 5000)
	assert.equal(bar.files.label, "1,240 / 5,000")
	assert.equal(bar.bytes.plan, true)
	assert.equal(bar.bytes.frac, (184 * MB) / (2.1 * GB))
	assert.equal(bar.bytes.label, "184 MB / 2.1 GB")
})

test("no plan is counts alone: no denominator, no fill, no zero total", () => {
	const bar = bar_of(page(ROW({ files: 1240, bytes: 184 * MB }))[0], bytes_to_pretty)
	assert.deepEqual([bar.files.plan, bar.files.frac, bar.files.label], [false, 0, "1,240"])
	assert.deepEqual([bar.bytes.plan, bar.bytes.frac, bar.bytes.label], [false, 0, "184 MB"])
	const zero = bar_of(
		page(ROW({ files: 3, bytes: 0, plan_files: 0, plan_bytes: 0 }))[0],
		bytes_to_pretty,
	)
	assert.equal(zero.files.label, "3", "0 of 0 is not a denominator")
	assert.equal(zero.bytes.label, "0 B")
	assert.equal(`${zero.files.label} ${zero.bytes.label}`.includes("/"), false)
	assert.equal(`${zero.files.label} ${zero.bytes.label}`.includes("%"), false)
})

test("bytes at zero read 0 B, never undefined", () => {
	const row = page(ROW({ files: 0, bytes: 0, plan_bytes: 2.1 * GB }))[0]
	const bar = bar_of(row, bytes_to_pretty)
	assert.equal(bar.bytes.label, "0 B / 2.1 GB")
	assert.equal(bar.bytes.label.includes("undefined"), false)
	assert.equal(pretty_bytes(0, bytes_to_pretty), "0 B")
	assert.equal(pretty_bytes(1126, bytes_to_pretty), "1.1 KB", "1024-based, as the door's own")
})

test("a huge run fills the lane and no further", () => {
	const row = page(
		ROW({ files: 4_000_000, bytes: 900 * GB, plan_files: 3_412, plan_bytes: 2.1 * GB }),
	)[0]
	const bar = bar_of(row, bytes_to_pretty)
	assert.equal(bar.files.frac, 1, "a plan the caller under-guessed is not a width past the bar")
	assert.equal(bar.bytes.frac, 1)
	assert.equal(bar.files.label, "4,000,000 / 3,412", "the words still say the truth")
	assert.equal(bar.bytes.label, "900 GB / 2.1 GB")
	for (const lane of [bar.files, bar.bytes])
		assert.ok(lane.frac >= 0 && lane.frac <= 1, "a fraction is the interval it says it is")
})

test("the two formats never collide on one card", () => {
	const row = page(ROW({ files: 1024, bytes: 1 * MB, plan_files: 2048, plan_bytes: 4 * MB }))[0]
	const bar = bar_of(row, bytes_to_pretty)
	assert.equal(bar.files.label, `${count_word(1024)} / ${count_word(2048)}`)
	assert.equal(bar.files.label, "1,024 / 2,048", "counts are the room's grouped digits")
	assert.equal(bar.bytes.label, "1.0 MB / 4.0 MB", "bytes are 1024-based and suffixed")
	assert.equal(bar.files.label.includes("MB"), false)
	assert.equal(bar.bytes.label.includes(","), false, "a byte size never wears a count's comma")
})
