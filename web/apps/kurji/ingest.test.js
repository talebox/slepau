import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { get } from "svelte/store"
import notifications from "../../common/stores/notifications.ts"
import {
	bar_of,
	beat_wanted,
	duration_word,
	fold_runs,
	finished,
	is_own_drop,
	pretty_bytes,
	quiet_line,
	QUIET_AFTER_SECS,
	receipt_name,
	run_notice,
	run_row,
	runs_index,
	runs_news,
	RUN_NEWS_SECS,
	RUN_TIMEOUT_MS,
	SHOWN_PATH,
	shown_call,
	state_line,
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

/** One run row off the runs door (`GET /kurji/ingest/runs`) —
 * `docs/ingest_status.md` §5's shape, the doc's own example. */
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
 * tested over the canonical shape the door really lands. */
const page = (...rows) => fold_runs({}, { runs: rows }).runs
const seen = (...rows) => runs_index(page(...rows))

// ── the fold ───────────────────────────────────────────────────────────────

test("the door's run view folds onto the snap, canonical and whole", () => {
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
			// an old box says none of these: live until it says otherwise
			verdict: "live",
			seen: null,
			receipt: null,
			shown: false,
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
			verdict: "live",
			seen: null,
			receipt: null,
			shown: false,
		},
	])
	assert.equal(before.runs, undefined, "the caller's snap is untouched")
	assert.notEqual(snap, before, "an answer is a new snap — reactivity keys off identity")
})

test("a body without a run view leaves the snap alone, runs or no runs", () => {
	const bare = {}
	assert.equal(fold_runs(bare, { rows: [], more: false }), bare, "no field, no new snap")
	assert.equal(fold_runs(bare, null), bare)
	const one = fold_runs(bare, { runs: [ROW()] })
	assert.equal(fold_runs(one, {}), one, "a body without the field never un-lands it")
	assert.deepEqual(fold_runs(one, {}).runs, one.runs)
})

test("a repeated run view replaces it — the door recomputes every ask", () => {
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

test("a repeated row is not an event; a moved number is", () => {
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

test("the box's own seen re-arms a live run's window; a stale one is no news", () => {
	const now = 1_790_120_360
	// records stopped crossing hours ago, but the box heard from the run 20 s
	// before the answer was folded: the verdict is live, so it is news
	const heard = ROW({ run: "ingest_heard_x9y8z7", last: now - 9000, verdict: "live", seen: now - 20 })
	assert.deepEqual(
		runs_news(seen(), page(heard), now).map((r) => r.run),
		[heard.run],
		"a fresh seen is the box's own word that the run is still going",
	)
	// seen stale: the box has not heard from it inside the window
	const stale_seen = ROW({ run: "ingest_seen_x9y8z7", last: now - 9000, verdict: "live", seen: now - RUN_NEWS_SECS - 1 })
	// seen absent: the newest record is all the box can say, and it is old
	const stale_last = ROW({ run: "ingest_last_x9y8z7", last: now - 9000 })
	assert.deepEqual(runs_news(seen(), page(stale_seen, stale_last), now), [])
	assert.deepEqual(runs_news(seen(), page(heard), null), [], "no box clock, nothing is fresh")
	// an old box's row (no seen) is still judged by its newest record
	const old_box = ROW({ run: "ingest_oldbox_x9y8z7", last: now - 30 })
	assert.deepEqual(runs_news(seen(), page(old_box), now).map((r) => r.run), [old_box.run])
})

test("a verdict that turned and a seen that moved are events; the same row is not", () => {
	const now = 1_790_120_360
	const live = page(ROW({ verdict: "live", seen: now - 30 }))[0]
	const before = seen(live)
	assert.deepEqual(runs_news(before, page(live), now), [], "the box repeated its page")
	assert.deepEqual(
		runs_news(before, page({ ...live, verdict: "done" }), now).map((r) => r.verdict),
		["done"],
		"live → done is the event the card exists for",
	)
	assert.deepEqual(
		runs_news(before, page({ ...live, seen: now - 29 }), now).map((r) => r.seen),
		[now - 29],
		"the box heard from the run again",
	)
})

// ── shown once: the box keeps the member's own word ───────────────────────

test("a run whose card was shown is not news again — across a reload and a device", () => {
	const now = 1_790_120_360
	// The box heard from the run 30 s ago and its receipt landed: fresh by
	// every stamp it wears, and quiet — because this member's screen has
	// already shown it. `seen()` is a mount that never saw the run at all,
	// which is exactly the reload (and the second device).
	const shown = ROW({
		run: "ingest_shown_x9y8z7",
		last: now - 30,
		verdict: "done",
		seen: now - 30,
		shown: true,
	})
	assert.deepEqual(runs_news(seen(), page(shown), now), [], "shown once, never again")
	assert.deepEqual(
		runs_news(seen(), page({ ...shown, shown: false }), now).map((r) => r.run),
		[shown.run],
		"an end nobody has shown announces — that is the receipt's point",
	)
	// A live run is never marked (the card that narrates the wait is the
	// page's own business), so it stays news while the box hears from it and
	// its end still gets its one card
	const live = ROW({ run: "ingest_live_x9y8z7", last: now - 30, verdict: "live", seen: now - 20 })
	assert.deepEqual(
		runs_news(seen(), page(live), now).map((r) => r.run),
		[live.run],
		"a run that is not finished still announces",
	)
})

test("the card's own ack is never an event: a row whose shown moved is quiet", () => {
	const now = 1_790_120_360
	const done = ROW({ verdict: "done", seen: now - 30, last: now - 30 })
	// The first look carded it and said so; the box answers with the mark.
	// `shown` is absent from `MOVED` for this reason alone: read back as an
	// event it would re-card the run it just quieted, on every ask, forever.
	const before = seen(done)
	assert.deepEqual(
		runs_news(before, page({ ...done, shown: true }), now),
		[],
		"the ack is not the run moving",
	)
	// …while a real move is still an event, mark or no mark: within the
	// session the card narrates (the naming leg landing after the receipt)
	assert.deepEqual(
		runs_news(before, page({ ...done, shown: true, crossing: 0 }), now).map((r) => r.run),
		[done.run],
	)
})

test("one event, one notice: the run's own id, replacing, 60 s after the last", () => {
	const row = page(ROW())[0]
	assert.equal(RUN_TIMEOUT_MS, 60_000, "the owner's clock, 2026-09-23")
	assert.deepEqual(run_notice(row), { id: row.run, value: row, timeout: RUN_TIMEOUT_MS })
})

test("the end is said back to the box at its own door, and only an end is", () => {
	const row = (over) => page(ROW(over))[0]
	assert.equal(finished(row({ verdict: "live" })), false, "a live run is the wait, not an end")
	for (const verdict of ["sent", "done", "stopped"]) {
		assert.equal(finished(row({ verdict })), true, `${verdict} is over`)
	}
	assert.equal(finished(undefined), false, "no row, nothing shown")
	// The call is `end_call`'s shape (`utils/uploads.js`): the run's own id in
	// `X-Batch`, keepalive so a page that navigates still delivers it, quiet
	// so a bookkeeping line never ticks the gear
	assert.equal(SHOWN_PATH, "/kurji/ingest/shown")
	assert.deepEqual(shown_call("ingest_1a2b3c_x9y8z7"), [
		SHOWN_PATH,
		{
			method: "POST",
			headers: { "X-Batch": "ingest_1a2b3c_x9y8z7" },
			keepalive: true,
			quiet: true,
		},
	])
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

// ── the row the box's verdict rides ───────────────────────────────────────

test("an old box's row canonicalises to live, and its silence stays silent", () => {
	const r = run_row(ROW())
	assert.equal(r.verdict, "live", "no verdict is an old box: live until the box says otherwise")
	assert.equal(r.seen, null)
	assert.equal(r.receipt, null)
	assert.equal(r.shown, false, "nobody has said the card was shown")
	assert.equal(run_row(ROW({ verdict: "nonsense", seen: "junk" })).verdict, "live")
	assert.equal(run_row(ROW({ seen: 0 })).seen, null, "zero is not a stamp")
	assert.equal(run_row(ROW({ shown: true })).shown, true, "the member's own word")
	assert.equal(
		run_row(ROW({ receipt: { host: "anna" } })).receipt,
		null,
		"no path, no receipt — the path is its identity",
	)
})

test("a new box's row canonicalises whole: verdict, seen and the receipt's fields", () => {
	const hash = "ab".repeat(32)
	const r = run_row(
		ROW({
			verdict: "done",
			seen: 1758095998,
			receipt: { host: "anna-laptop", path: "hosts/anna-laptop/.receipts/1a2b3c.txt", hash, size: 111 },
		}),
	)
	assert.deepEqual([r.verdict, r.seen], ["done", 1758095998])
	assert.deepEqual(r.receipt, {
		host: "anna-laptop",
		path: "hosts/anna-laptop/.receipts/1a2b3c.txt",
		hash,
		size: 111,
	})
	// host/hash unreadable are the empty word, an unreadable size is zero
	const bare = run_row(ROW({ verdict: "sent", receipt: { path: "hosts/x/.receipts/a.txt" } }))
	assert.deepEqual(bare.receipt, { host: "", path: "hosts/x/.receipts/a.txt", hash: "", size: 0 })
})

test("the verdict, seen and the receipt ride the fold onto the snap", () => {
	const [r] = fold_runs(
		{},
		{
			runs: [
				ROW({
					verdict: "done",
					seen: 1758095998,
					receipt: { host: "anna-laptop", path: "hosts/anna-laptop/.receipts/1a2b3c.txt", hash: "ab".repeat(32), size: 111 },
				}),
			],
		},
	).runs
	assert.deepEqual([r.verdict, r.seen, r.receipt.size], ["done", 1758095998, 111])
})

// ── the card's line ───────────────────────────────────────────────────────

test("the verdict picks the sentence: sent, done, stopped in each language", () => {
	const row = (over) => page(ROW(over))[0]
	assert.equal(state_line(row({ verdict: "sent" }), bytes_to_pretty), "All sent — no receipt filed.")
	assert.equal(
		state_line(row({ verdict: "done" }), bytes_to_pretty),
		"Done — everything's on your node.",
	)
	// the stop's four shapes: both plans, files alone, bytes alone, neither
	assert.equal(
		state_line(
			row({ verdict: "stopped", files: 1240, bytes: 184 * MB, plan_files: 5000, plan_bytes: 2.1 * GB }),
			bytes_to_pretty,
		),
		"Stopped — 1,240 of 5,000 files (184 MB of 2.1 GB).",
	)
	assert.equal(
		state_line(row({ verdict: "stopped", files: 1240, bytes: 184 * MB, plan_files: 5000 }), bytes_to_pretty),
		"Stopped — 1,240 of 5,000 files (184 MB).",
	)
	assert.equal(
		state_line(row({ verdict: "stopped", files: 126, bytes: 1 * GB, plan_bytes: 2.1 * GB }), bytes_to_pretty),
		"Stopped — 126 files (1.0 GB of 2.1 GB).",
	)
	assert.equal(
		state_line(row({ verdict: "stopped", files: 126, bytes: 1 * GB }), bytes_to_pretty),
		"Stopped — 126 files (1.0 GB).",
	)
	assert.equal(state_line(row({ verdict: "live" }), bytes_to_pretty), null, "a live run says nothing: the bar is the ask")
	assert.equal(state_line({ verdict: "weird" }, bytes_to_pretty), null, "no verdict in the room's four, no words")
})

test("a done run is done whatever crossed — the receipt and crossing never gate it", () => {
	// the study's run A: 1,078 files, 702 still nameless, a 111 B receipt
	const row = page(
		ROW({
			run: "ingest_runA_x9y8z7",
			files: 1078,
			crossing: 702,
			verdict: "done",
			seen: 1758095998,
			receipt: {
				host: "anna-laptop",
				path: "hosts/anna-laptop/.receipts/1a2b3c.txt",
				hash: "ab".repeat(32),
				size: 111,
			},
		}),
	)[0]
	assert.equal(row.crossing, 702)
	assert.equal(row.receipt.size, 111)
	assert.equal(state_line(row, bytes_to_pretty), "Done — everything's on your node.")
})

test("a live card gone quiet says how long, on the box's clock", () => {
	const now = 1_790_120_360
	const live = (seen) => page(ROW({ verdict: "live", seen }))[0]
	assert.equal(QUIET_AFTER_SECS, 60)
	assert.equal(quiet_line(live(now - 240), now), "quiet for 4m")
	assert.equal(quiet_line(live(now - 60), now), "quiet for 1m", "the boundary speaks")
	assert.equal(quiet_line(live(now - 59), now), null, "inside the window the moving bar is the whole ask")
	assert.equal(quiet_line(live(null), now), null, "no seen, no age")
	assert.equal(quiet_line(live(now - 240), null), null, "no box clock, no truth")
	for (const verdict of ["sent", "done", "stopped"])
		assert.equal(
			quiet_line(page(ROW({ verdict, seen: now - 240 }))[0], now),
			null,
			`${verdict} already has its own sentence`,
		)
})

test("duration_word: seconds, minutes, hours — no padding, no empty minutes", () => {
	assert.equal(duration_word(45), "45s")
	assert.equal(duration_word(59), "59s")
	assert.equal(duration_word(60), "1m")
	assert.equal(duration_word(240), "4m")
	assert.equal(duration_word(3599), "59m")
	assert.equal(duration_word(3600), "1h")
	assert.equal(duration_word(3720), "1h 2m")
	assert.equal(duration_word(7200), "2h")
})

test("the slow beat is wanted while a run is live, and only then", () => {
	assert.equal(beat_wanted(page(ROW({ verdict: "live" }))), true)
	assert.equal(beat_wanted(page(ROW({ verdict: "live" }), ROW({ run: "r2", verdict: "done" }))), true)
	assert.equal(beat_wanted(page(ROW({ verdict: "sent" }), ROW({ run: "r2", verdict: "stopped" }))), false)
	assert.equal(beat_wanted([]), false)
	assert.equal(beat_wanted(undefined), false)
})

/** The island's own source: the beat's call site is a surface a headless
 * run cannot mount (`snapshot.test.js`'s store-source idiom). */
const index_src = readFileSync(new URL("./Index.svelte", import.meta.url), "utf8")

test("the slow beat asks the runs door, never a whole re-pull", () => {
	assert.match(
		index_src,
		/beat_wanted\(rows\) \? setTimeout\(\(\) => db\.maybe_refresh_runs\(\), RUN_BEAT_MS\)/,
		"the beat asks the run view's own one-ask door — one walk, no places, no pages",
	)
	assert.doesNotMatch(index_src, /maybe_refresh_snapshot/, "and never the places walk's wholesale re-pull")
})

test("the receipt's own name is the last segment of its path", () => {
	assert.equal(receipt_name("hosts/x/.receipts/a b.txt"), "a b.txt")
	assert.equal(receipt_name("plain.txt"), "plain.txt")
	assert.equal(receipt_name(""), "")
})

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
