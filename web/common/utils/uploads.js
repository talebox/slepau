/**
 * The upload card's own half (`common/stores/media.ts`'s `post_many`): what
 * one `batch_upload` progress event means as the bar's inputs, what a
 * finished batch says, and which of its records a saved view may fence. No
 * DOM, no store, no network — `node --test` holds all of it
 * (`uploads.test.js`), and `media.ts`/`Upload.svelte` are the thin shells
 * that use it.
 *
 * The bar is the room's own language (`apps/kurji/Ingest.svelte`,
 * `docs/ingest_status.md` §4b): files on top, bytes below, each lane filling
 * left→right against its own total. The run card draws a box's counts and
 * this one draws the browser's own upload — both through the same two-lane
 * shape (`{frac, label}` per lane, `bar_of`'s in `apps/kurji/ingest.js`),
 * because a drop and an ingest are one wait with two voices.
 */

/** One file's bytes, `0` when the caller couldn't say (a bare `File`
 * without `.size`, a test double) — a lane with no denominator is not a
 * crash, it is nothing landed. */
export const file_bytes = (v) => {
	const n = Number((v?.file ?? v)?.size)
	return Number.isFinite(n) && n > 0 ? n : 0
}

/** Every file of the batch in bytes — the byte lane's own denominator,
 * the thing one `progress.total` can never be. */
export const batch_bytes = (files) =>
	(Array.isArray(files) ? files : []).reduce((n, f) => n + file_bytes(f), 0)

/** What an XHR progress event has moved so far, or `0` for an event that
 * carries none (a file just finished, a bridge upload before its one
 * report). */
export const loaded_bytes = (progress) => {
	const n = Number(progress?.loaded)
	return Number.isFinite(n) && n > 0 ? n : 0
}

/** The count format the two ends share — the room's own `count_word`
 * (`apps/kurji/views.js`), kept here so no lane's words come from another
 * island. */
export const count_word = (n) => Number(n ?? 0).toLocaleString()

/** A byte count in the room's words. `bytes_to_pretty` answers `undefined`
 * for zero (`web/common/utils/utils.js`), and a bar at t0 must never read
 * "undefined / 8.0 MB" — so zero gets the unit's own name here. The
 * formatter is the caller's (`Upload.svelte`'s hand-off), because
 * `utils.js` reaches for the browser at import time and this module has to
 * stay under plain `node --test`. */
export const pretty_bytes = (n, pretty) => pretty(Number(n) || 0) ?? "0 B"

/** One lane of the bar: the fraction it fills (`0…1`) and the words at its
 * end. A batch with nothing to fill against stays empty and says the count
 * alone — never a made-up total; an over-run (a file whose size grew under
 * it, an impossible count) fills the lane and no further, so a width is
 * always the interval it says it is. */
const lane = (n, plan, word) =>
	plan > 0
		? { frac: Math.min(1, n / plan), label: `${word(n)} / ${word(plan)}`, plan: true }
		: { frac: 0, label: word(n), plan: false }

/**
 * One `batch_upload` status event (`utils.js`'s `status_callback` shape)
 * as the card's row: `{files, plan_files, bytes, plan_bytes}` — the same
 * fields the run row wears, so the two cards draw through one bar.
 *
 * `done` is what **landed**, against the whole batch the queue is
 * holding (`done + left + failed`) — a failed file never lands, so its
 * lane honestly stops short of its end. Bytes are `landed` (the completed
 * files' own sizes, accumulated by the caller as each upload resolves)
 * plus the file in flight's `loaded`; an event that only reports a file
 * finished (no `progress`) still moves the lane. `plan` is the batch's
 * own byte total up front: `{bytes, landed}`.
 */
export const upload_row = (event, plan = {}) => {
	const { done = 0, left = 0, failed = 0, progress } = event ?? {}
	return {
		files: done,
		plan_files: done + left + failed,
		bytes: (Number(plan.landed) > 0 ? Number(plan.landed) : 0) + loaded_bytes(progress),
		plan_bytes: Number(plan.bytes) > 0 ? Number(plan.bytes) : 0,
	}
}

/** The row as the two lanes `Upload.svelte` draws: fractions and labels,
 * counts grouped and bytes handed to the caller's formatter. */
export const upload_bar = (row, pretty) => ({
	files: lane(Number(row?.files ?? 0), Number(row?.plan_files ?? 0), count_word),
	bytes: lane(Number(row?.bytes ?? 0), Number(row?.plan_bytes ?? 0), (n) =>
		pretty_bytes(n, pretty),
	),
})

/**
 * The sentence a finished batch owes — the same words the plain toast
 * always said (`media.ts` before the card): how many landed, and the
 * failures when there were any. `failed` is the count `batch_upload`
 * tracked per rejected file, so a partial failure never reads as a
 * success. Pure, so the wording is held by a test.
 */
export const uploaded_line = (results = [], failed = []) =>
	failed.length
		? `Uploaded ${results.length} item(s), ${failed.length} failed.`
		: `Uploaded ${results.length} items successfully!`

/** What a finished batch left to fence: the records that landed, by id —
 * one list for one `fence_view(id, {in: […]})` call. A failed file leaves
 * no result, and a result without an id can't be named to the door, so it
 * is left out rather than guessed at. Pure, so the grouping is held by a
 * test rather than by the room's drop. */
export const uploaded_ids = (results) =>
	(results ?? []).map((r) => r?.id).filter((id) => id != null)
