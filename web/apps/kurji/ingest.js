/**
 * The ingest card's own half (`docs/ingest_status.md` §4b): the run view's
 * fold, the diff that decides which runs are **news**, and the bar's pure
 * shaper. No DOM, no socket, no store — `node --test` holds all of it
 * (`views.js`'s precedent), and `Index.svelte`/`Ingest.svelte` are the thin
 * shells that render what this decides.
 *
 * The unit is the run (§1): every `dacru` verb stamps one id on every call it
 * makes — `arrival.batch` — and the box ships one row per run on
 * `GET /kurji/facts/mine`'s **first page** (§5). The card holds the run's own
 * id, so an update **replaces** the same notification node, and it is hidden
 * 60 s after the last event; every event re-arms that clock (owner,
 * 2026-09-23). Nothing here counts anything: the view is the box's own count,
 * recomputed per request, so a missed ping self-heals on the next pull.
 */
import { count_word } from "./views.js"

/** How long a run's card stays after its last event — handed to the
 * notification stack as the notice's `timeout`, which re-arms it on every
 * replace (`common/stores/notifications.ts`). Owner's ruling, 2026-09-23
 * (`docs/ingest_status.md` §4b): 60 s of silence and the card leaves. */
export const RUN_TIMEOUT_MS = 60_000

/** How old a run's newest record may be when the card first sees it for the
 * run still to count as news — the "news window" of §4: a socket that missed
 * everything shows a dot, not a bubble. A run with records still crossing is
 * live whatever the clock; this is for the run whose last record landed
 * before the page even opened, so a room opened onto yesterday's finished run
 * does not pull a card out of nothing. Two minutes — **in unix seconds**,
 * the unit of `r.last` and `now` (`Index.svelte`'s `now_secs`, the row's own
 * stamps, the Rust fold's `RUN_WINDOW_SECS`): wider than the pull's own 2 s
 * coalescing window, narrow enough that a finished run is not news. (A
 * milliseconds value here was 33 h — wider than the box's whole 24 h run
 * view, so every listed run carded on every reload.) */
export const RUN_NEWS_SECS = 120

// ── the run view ───────────────────────────────────────────────────────────

/** A whole number off the wire, `0` for anything unreadable — a missing
 * count is not a crash, it is nothing landed yet. */
const count = (v) => (Number.isFinite(Number(v)) ? Number(v) : 0)

/** A unix second off the wire, or `null` — the row's own `first`/`last`
 * (`docs/ingest_status.md` §5). Zero is not a record's stamp. */
const stamp = (v) => (Number.isFinite(Number(v)) && Number(v) > 0 ? Number(v) : null)

/** The plan's own number, or `null` when the caller could not say. An
 * absent field is `null` (§5), and so is zero: `0 of 0` is not a
 * denominator, it is a made-up shape — and §4b rules out a zero total. */
const planned = (v) => (Number.isFinite(Number(v)) && Number(v) > 0 ? Number(v) : null)

/** One row of the box's run view (§5), canonical: the card reads only these
 * fields, so "the same run" is a plain comparison even though every pull
 * builds new objects. `fold_runs` keeps only rows that carry a run id — a row
 * with none is not a run. */
export const run_row = (r) => ({
	run: String(r?.run),
	files: count(r?.files),
	crossing: count(r?.crossing),
	bytes: count(r?.bytes),
	first: stamp(r?.first),
	last: stamp(r?.last),
	plan_files: planned(r?.plan_files),
	plan_bytes: planned(r?.plan_bytes),
})

const runs_of = (rows) => (rows ?? []).filter((r) => r?.run).map(run_row)

/** A `facts/mine` page in: the run view onto the snap. **The first page
 * only**, `fold_arriving`'s idiom (`snapshot.js`): every later page omits the
 * field, and so does every page of a box too old to have runs — both leave
 * the snap as it stands, same object and all, which is what keeps a line from
 * flickering. `runs: []` is a page that *did* answer: the box, on its own
 * request, currently sees no run. */
export const fold_runs = (snap, page) =>
	page?.runs == null ? snap : { ...snap, runs: runs_of(page.runs) }

// ── which runs are news ────────────────────────────────────────────────────

/** The page's rows as a lookup by the run's own id — the one state a look
 * leaves for the next. `Index.svelte` holds it, so this module stays pure. */
export const runs_index = (rows) => new Map((rows ?? []).map((r) => [r.run, r]))

/** The card-visible fields of a run — what "moved" means. A field the card
 * never draws moving is not news. */
const MOVED = ["files", "crossing", "bytes", "first", "last", "plan_files", "plan_bytes"]
const same_run = (a, b) => MOVED.every((k) => a?.[k] === b?.[k])

/** Whether a run the card has not seen before is still live enough to be
 * news: its newest record landed inside `RUN_NEWS_SECS` seconds — the same
 * unit as `r.last` and `now`, so the age is a subtraction, no conversion.
 * **A crossing count
 * alone is not liveness.** A killed ingest leaves its records nameless
 * forever, so `crossing > 0` resurrected those runs' cards on every reload —
 * an "empty ingestion" with no plan to fill either lane (owner,
 * 2026-09-23). Crossing still keeps a card alive once the run has moved:
 * an update is news by its own numbers, never by this first-sight test. */
const still_live = (r, now) => r.last != null && now != null && now - r.last <= RUN_NEWS_SECS

/** Which rows on this page are **news**: a run the last look never saw (and
 * still live), or a run whose own numbers moved since. `seen` is the last
 * look's `runs_index`; `now` is seconds since the epoch, the box's own unit.
 * A page that repeats a row is not an event, so a snapshot pull that changed
 * nothing does not restart the card's 60 s clock. Pure, so the lifecycle is
 * held by a test rather than by the store. */
export const runs_news = (seen, rows, now) =>
	(rows ?? []).filter((r) => {
		const before = seen?.get(r.run)
		if (!before) return still_live(r, now)
		return !same_run(before, r)
	})

/** What one event adds to the notification stack: the run's own id is the
 * notification's id, so a second event **replaces** the same node and
 * re-arms its timeout (`notifications.ts`); `value` is the row, read back by
 * id — the stack mutates its entry in place, so the card must not depend on a
 * prop the keyed `{#each}` never saw change. */
export const run_notice = (row) => ({ id: row.run, value: row, timeout: RUN_TIMEOUT_MS })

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
