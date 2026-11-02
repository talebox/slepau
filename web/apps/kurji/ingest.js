/**
 * The ingest card's own half (`docs/ingest_status.md` §4b): the run view's
 * fold, the diff that decides which runs are **news**, and the bar's pure
 * shaper. No DOM, no socket, no store — `node --test` holds all of it
 * (`views.js`'s precedent), and `Index.svelte`/`Ingest.svelte` are the thin
 * shells that render what this decides.
 *
 * The unit is the run (§1): every `dacru` verb stamps one id on every call it
 * makes — `arrival.batch` — and the box ships one row per run from the run
 * view's own one-ask door, `GET /kurji/ingest/runs` (§5's row shape, §6's
 * door). The card holds the run's own id, so an update **replaces** the same
 * notification node, and it is hidden 60 s after the last event; every event
 * re-arms that clock (owner, 2026-09-23). Nothing here counts anything: the
 * view is the box's own count, recomputed per request, so a missed ping
 * self-heals on the next ask.
 *
 * **An end announces once, and the box keeps the word.** The island's own
 * memory (`runs_index`) dies with the mount, so "new" cannot live there: a
 * finished run the person has already been shown would card again on every
 * visit, and on their other device too. So the row carries `shown` — the
 * box's own stamp, per member, set by the card's acknowledgement
 * (`shown_call`, `POST /kurji/ingest/shown`) and never cleared — and a row
 * that says so is not news. A run that is still **live** is the wait itself
 * and is never marked: its end is still owed its one card.
 *
 * **The box's clock, never the browser's.** A new box sends a `verdict` it
 * has already decided (`live`/`sent`/`done`/`stopped`), the box clock at the
 * run's last door call (`seen`) and the receipt when one landed; the runs
 * door also carries the box's own `now` beside the rows (`snapshot.js`'s
 * `fold_now`). Every age the card draws — the news window, the quiet line —
 * is a subtraction of two box stamps; an old box sends none of it and the
 * card reads its rows exactly as it did before (`verdict: "live"`,
 * `seen: null`, no receipt).
 */
import { count_word } from "./views.js"

/** How long a run's card stays after its last event — handed to the
 * notification stack as the notice's `timeout`, which re-arms it on every
 * replace (`common/stores/notifications.ts`). Owner's ruling, 2026-09-23
 * (`docs/ingest_status.md` §4b): 60 s of silence and the card leaves. */
export const RUN_TIMEOUT_MS = 60_000

/** How old a run's newest record may be when the card first sees it for the
 * run still to count as news — the "news window" of §4: a socket that missed
 * everything shows a dot, not a bubble. A run the box has heard from inside
 * the window (`seen`, or its newest record when the box cannot say) is live
 * whatever the verdict, and this is for the run whose last event landed
 * before the page even opened, so a room opened onto yesterday's finished run
 * does not pull a card out of nothing. Two minutes — **in unix seconds**,
 * the unit of the row's own `seen`/`last` and of `now`, which is now the
 * **box's** clock, not the browser's (the runs door's `now`, `runs_news`'s
 * third argument; the row's stamps are all in the box's unit and the
 * browser's clock has no business in the subtraction): wider than the pull's
 * own 2 s coalescing window, narrow enough that a finished run is not news.
 * (A milliseconds value here was 33 h — wider than the box's whole 24 h run
 * view, so every listed run carded on every reload.) */
export const RUN_NEWS_SECS = 120

// ── the run view ───────────────────────────────────────────────────────────

/** A whole number off the wire, `0` for anything unreadable — a missing
 * count is not a crash, it is nothing landed yet. */
const count = (v) => (Number.isFinite(Number(v)) ? Number(v) : 0)

/** A unix second off the wire, or `null` — the row's own `first`/`last` and
 * the box's `seen` (`docs/ingest_status.md` §5). Zero is not a stamp. */
const stamp = (v) => (Number.isFinite(Number(v)) && Number(v) > 0 ? Number(v) : null)

/** The plan's own number, or `null` when the caller could not say. An
 * absent field is `null` (§5), and so is zero: `0 of 0` is not a
 * denominator, it is a made-up shape — and §4b rules out a zero total. */
const planned = (v) => (Number.isFinite(Number(v)) && Number(v) > 0 ? Number(v) : null)

/** The box's verdict on a run, quietly canonical: one of the four words, or
 * `live` for anything else — an absent field, a word no writer produces, an
 * old box that has no verdict to send. Silently wrong is not live: an
 * unrecognised verdict is not a licence to claim the run ended, and the
 * card's words for the four are `state_line`'s. */
const VERDICTS = new Set(["live", "sent", "done", "stopped"])
const verdict_of = (v) => (VERDICTS.has(v) ? v : "live")

/** The receipt that landed for a run, or `null` — **the stored path is its
 * identity**: no path and there is no receipt to link, whatever else the
 * row carries. `host`/`hash` are strings (the empty word when the box could
 * not say), `size` a number (`0` when unreadable). */
const receipt_of = (v) =>
	typeof v?.path === "string" && v.path
		? {
				host: typeof v.host === "string" ? v.host : "",
				path: v.path,
				hash: typeof v.hash === "string" ? v.hash : "",
				size: Number.isFinite(Number(v.size)) ? Number(v.size) : 0,
			}
		: null

/** One row of the box's run view (§5), canonical: the card reads only these
 * fields, so "the same run" is a plain comparison even though every pull
 * builds new objects. `fold_runs` keeps only rows that carry a run id — a row
 * with none is not a run. The box's end state rides the row now: `verdict`
 * (the box's own decision, never the browser's inference), `seen` (the box
 * clock at the run's last door call), the `receipt` once one landed, and
 * `shown` once this member's own screen has shown the run. An old box sends
 * none of them and behaves exactly as it did. */
export const run_row = (r) => ({
	run: String(r?.run),
	files: count(r?.files),
	crossing: count(r?.crossing),
	bytes: count(r?.bytes),
	first: stamp(r?.first),
	last: stamp(r?.last),
	plan_files: planned(r?.plan_files),
	plan_bytes: planned(r?.plan_bytes),
	verdict: verdict_of(r?.verdict),
	seen: stamp(r?.seen),
	receipt: receipt_of(r?.receipt),
	shown: !!r?.shown,
})

const runs_of = (rows) => (rows ?? []).filter((r) => r?.run).map(run_row)

/** The runs door's answer in (`GET /kurji/ingest/runs`,
 * `docs/ingest_status.md` §6): the whole run view onto the snap. One body,
 * folded whole — the door recomputes the view per ask, so a repeated field
 * replaces it. A body without one — a shape the door never sends, and an
 * old box that never has the door — leaves the snap as it stands, same
 * object and all, which is what keeps a line from flickering. `runs: []` is
 * a door that *did* answer: the box, on its own request, currently sees no
 * run. */
export const fold_runs = (snap, page) =>
	page?.runs == null ? snap : { ...snap, runs: runs_of(page.runs) }

// ── which runs are news ────────────────────────────────────────────────────

/** The page's rows as a lookup by the run's own id — the one state a look
 * leaves for the next. `Index.svelte` holds it, so this module stays pure. */
export const runs_index = (rows) => new Map((rows ?? []).map((r) => [r.run, r]))

/** The card-visible fields of a run — what "moved" means. A field the card
 * never draws moving is not news. `verdict` is here because the turn from
 * `live` to `sent`/`done`/`stopped` **is** the event the card exists for;
 * `seen` is here because the box hearing from a run again re-arms its 60 s
 * clock (a live card must not outlive the run it narrates), and a row whose
 * `seen` moved is the box saying so. `shown` is **deliberately absent**: the
 * card's own acknowledgement moves it, and an ack read back as an event
 * would re-card the run it just quieted, forever. */
const MOVED = [
	"files",
	"crossing",
	"bytes",
	"first",
	"last",
	"plan_files",
	"plan_bytes",
	"verdict",
	"seen",
]
const same_run = (a, b) => MOVED.every((k) => a?.[k] === b?.[k])

/** Whether the box heard from a run inside the news window — measured on
 * the box's own clock, the only clock the row's stamps are in. `seen` is
 * the box's own word about the run's last door call; a row without it (an
 * old box) falls back to its newest record. There is no browser clock
 * anywhere in this rule: `now == null` (a page that carried none) is not a
 * guess, it is nothing is fresh. **A crossing count alone is not
 * liveness.** A killed ingest leaves its records nameless forever, so
 * `crossing > 0` resurrected those runs' cards on every reload — an "empty
 * ingestion" with no plan to fill either lane (owner, 2026-09-23). Crossing
 * still keeps a card alive once the run has moved: an update is news by its
 * own numbers, never by this first-sight test.
 *
 * **A run whose end was shown is not news, ever again** — the window is a
 * guess at "the person has not seen this yet", and the box no longer has to
 * guess: `shown` is the member's own acknowledgement, and it outlives the
 * mount, the reload and the device. */
const is_news = (r, now) => {
	if (r.shown) return false
	if (now == null) return false
	const heard = r.seen ?? r.last
	return heard != null && now - heard <= RUN_NEWS_SECS
}

/** Which rows in this run view are **news**: a run the last look never saw
 * (and the box heard from inside the window, and nobody has said it was
 * shown), or a run whose own numbers moved since. `seen` is the last look's
 * `runs_index`; `now` is the **box's** clock (`snap.now`, the runs door's
 * answer; `null` when the answer carried none) — the browser's clock is
 * never consulted, because the row's stamps are the box's and a skew must
 * not invent or erase an event. An ask that repeats a row is not an event,
 * so one that changed nothing does not restart the card's 60 s clock. Pure,
 * so the lifecycle is held by a test rather than by the store. */
export const runs_news = (seen, rows, now) =>
	(rows ?? []).filter((r) => {
		const before = seen?.get(r.run)
		if (!before) return is_news(r, now)
		return !same_run(before, r)
	})

/** What one event adds to the notification stack: the run's own id is the
 * notification's id, so a second event **replaces** the same node and
 * re-arms its timeout (`notifications.ts`); `value` is the row, read back by
 * id — the stack mutates its entry in place, so the card must not depend on a
 * prop the keyed `{#each}` never saw change. */
export const run_notice = (row) => ({ id: row.run, value: row, timeout: RUN_TIMEOUT_MS })

/** Whether the box says the run is over — one of its three ends, never
 * `live`. The end is what announces once (the receipt's own card); a live
 * run is the wait, and nothing about showing it is worth remembering. */
export const finished = (row) => !!row && row.verdict !== "live"

/** The door a shown card says so at (`docs/ingest_status.md` §4): the
 * member's own word, per run, kept by the box — the island's memory dies
 * with the mount, and the same member reads the same library from a phone. */
export const SHOWN_PATH = "/kurji/ingest/shown"

/** That word, as a `[path, init]` pair for `fetchE` (`uploads.js`'s
 * `end_call` shape): the run's own id in `X-Batch`, empty body, `keepalive`
 * so a page that navigates away still delivers it, and `quiet: true` — a
 * bookkeeping line the card has already narrated. Idempotent by
 * construction (the box keeps the first stamp), so a duplicate is free. */
export const shown_call = (run) => [
	SHOWN_PATH,
	{ method: "POST", headers: { "X-Batch": String(run) }, keepalive: true, quiet: true },
]

/** Whether a run is one this page itself started. The browser's own drop
 * already has a card (`media.ts`'s `post_many`), and the box keeps the same
 * string as the run's `arrival.batch` — so the ingest card suppresses it and
 * one arrival gets one voice (`docs/ingest_status.md` §4). `own` is the set
 * of batch ids the page minted (`media.ts`'s `drop_id`). */
export const is_own_drop = (run, own) => !!run && !!own?.has?.(run)

/** What the card calls the wait. The row carries no path and no host today,
 * and §4b rules out minting wire for a prettier name, so the honest title is
 * the noun alone — this is the one place that grows when a row can say where
 * the run came from. */
export const title_of = (row) => "Ingestion"

// ── the run's end, in the box's own words ─────────────────────────────────

/** How long a live run may go without the box hearing from it before the
 * card says so — `docs/ingest_status.md` §4b's "stalled line", read off the
 * row's own `seen` and the runs door's `now`, both the box's clock. Below it the
 * moving bar is the whole ask; at it the card says the wait out loud. */
export const QUIET_AFTER_SECS = 60

/** A span of seconds in the room's words: `45s` under a minute, `4m` under
 * an hour, `1h 2m` above — never zero-padded, and the minutes dropped
 * when there are none (`2h`, never `2h 0m`). The only denominator it divides into comes off the box's own clock (`quiet_line`). */
export const duration_word = (secs) => {
	const s = Math.max(0, Math.floor(Number(secs) || 0))
	if (s < 60) return `${s}s`
	if (s < 3600) return `${Math.floor(s / 60)}m`
	const m = Math.floor((s % 3600) / 60)
	return m ? `${Math.floor(s / 3600)}h ${m}m` : `${Math.floor(s / 3600)}h`
}

/** The sentence the card wears once the box has decided the run's end: the
 * verdict's own words, or `null` for a live run (the bar is the whole ask
 * there) and for a verdict outside the four (a hand-built row, never the
 * wire — `run_row` canonicalises). A `stopped` run names what landed
 * against the plan it was given, in the four shapes a plan can be: both
 * halves, files alone, bytes alone, or no plan at all — counts are
 * `count_word`'s, bytes the caller's `bytes_to_pretty` (the same hand-off
 * `bar_of` takes), with the module's own `pretty_bytes` for the zero trap.
 * Crossing is never a gate: a done run with records still nameless still
 * says done. */
export const state_line = (row, pretty) => {
	const verdict = row?.verdict
	if (verdict === "sent") return "All sent — no receipt filed."
	if (verdict === "done") return "Done — everything's on your node."
	if (verdict !== "stopped") return null
	const files = count_word(count(row?.files))
	const bytes = pretty_bytes(count(row?.bytes), pretty)
	const plan_files = planned(row?.plan_files)
	const plan_bytes = planned(row?.plan_bytes)
	if (plan_files != null && plan_bytes != null)
		return `Stopped — ${files} of ${count_word(plan_files)} files (${bytes} of ${pretty_bytes(plan_bytes, pretty)}).`
	if (plan_files != null) return `Stopped — ${files} of ${count_word(plan_files)} files (${bytes}).`
	if (plan_bytes != null) return `Stopped — ${files} files (${bytes} of ${pretty_bytes(plan_bytes, pretty)}).`
	return `Stopped — ${files} files (${bytes}).`
}

/** How long a live card has been quiet, or `null` — the second line a live
 * run wears when the box has not heard from it (`QUIET_AFTER_SECS`). Both
 * stamps are the box's own: `row.seen` is what the box last heard, `now`
 * the runs door's clock, so a browser clock skew can never invent a stall. */
export const quiet_line = (row, now) =>
	row?.verdict !== "live" || now == null || row.seen == null || now - row.seen < QUIET_AFTER_SECS
		? null
		: `quiet for ${duration_word(now - row.seen)}`

/** Whether the island should ask the box again on a slow beat: any run
 * still live may turn to `sent`/`done`/`stopped` between pings, and the
 * room must see the turn while it is open. */
export const beat_wanted = (rows) => (rows ?? []).some((r) => r?.verdict === "live")

/** The receipt's own name: its path's last segment, for the download the
 * card links (`?name=`). Empty in, empty out. */
export const receipt_name = (path) =>
	String(path ?? "")
		.split("/")
		.filter(Boolean)
		.pop() ?? ""

// ── the bar ────────────────────────────────────────────────────────────────

/** A byte count in the room's words. `bytes_to_pretty` answers `undefined`
 * for zero (`web/common/utils/utils.js`), and a bar at t0 must never read
 * "undefined / 2.1 GB" — so zero gets the unit's own name here. The
 * formatter is the caller's, `facts.js`'s own hand-off, because `utils.js`
 * reaches for the browser at import time and this module has to stay under
 * plain `node --test`. */
export const pretty_bytes = (n, pretty) => pretty(Number(n) || 0) ?? "0 B"

/** One lane of the bar: the fraction it fills (`0…1`) and the words at its
 * end. A plan the caller could not say leaves both the fill and the
 * denominator off — counts alone, never a made-up total; an over-run (a watch
 * cycle that re-walked, a plan that under-guessed) fills the lane and no
 * further, so a width is always the interval it says it is. */
const lane = (n, plan, word) =>
	plan == null
		? { frac: 0, label: word(n), plan: false }
		: { frac: Math.min(1, n / plan), label: `${word(n)} / ${word(plan)}`, plan: true }

/** The card's bar (`docs/ingest_status.md` §4b), from the row alone: two
 * lanes' fractions and two ends' labels. Files are `count_word`'s — grouped
 * digits, the room's counts — and bytes are the `bytes_to_pretty` the caller
 * hands in, 1024-based and unit-suffixed; the two formats never share a lane,
 * so they cannot be read as one scale. No percentage is ever computed: the
 * fill is the fraction and the words are the counts. */
export const bar_of = (row, pretty) => ({
	files: lane(count(row?.files), planned(row?.plan_files), count_word),
	bytes: lane(count(row?.bytes), planned(row?.plan_bytes), (n) => pretty_bytes(n, pretty)),
})
