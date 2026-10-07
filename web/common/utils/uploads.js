/**
 * The upload card's own half (`common/stores/media.ts`'s `post_many`): what
 * one `batch_upload` progress event means as the bar's inputs, what a
 * finished batch says, which of its records a saved view may fence, and the
 * one sentence a refused fence owes. No DOM, no store, no network —
 * `node --test` holds all of it (`uploads.test.js`), and
 * `media.ts`/`Upload.svelte` are the thin shells that use it.
 *
 * The bar is the room's own language (`apps/kurji/Ingest.svelte`,
 * `docs/ingest_status.md` §4b): files on top, bytes below, each lane filling
 * left→right against its own total — the count against the batch's announced
 * whole (`batch_upload`'s `total`, stamped when the queue opens and never
 * recomputed from the counters), the bytes against the batch's sum. The run
 * card draws a box's counts and this one draws the
 * browser's own upload — both through the same two-lane shape
 * (`{frac, label}` per lane, `bar_of`'s in `apps/kurji/ingest.js`),
 * because a drop and an ingest are one wait with two voices. It also holds
 * the drop's own goodbye (`end_call`) — the door a batch that finished
 * whole knocks on, so the box's run row can turn `sent` without waiting out
 * its quiet window.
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
 * `done` is what **landed**, against `total` — the batch's announced whole,
 * stamped when the queue opens so the denominator never shrinks under the
 * crossing files. That whole, not `done + left + failed`: the sum is derived
 * from the counters, and a second drop joining the running batch
 * (`utils.js`'s `UPLOADS[key]`) runs it past the plan the queue opened with.
 * A failed file never lands, so its lane honestly stops short of its end. An
 * absent or zero `total` is no denominator: the lane says the count alone,
 * never a sum dressed up as a whole. Bytes are `landed` (the completed
 * files' own sizes, accumulated by the caller as each upload resolves) plus
 * `progress.loaded` — what the pool has on the wire, every crossing file's
 * bytes so far; an event that only reports a file finished (no `progress`)
 * still moves the lane. `plan` is the batch's own byte total up front:
 * `{bytes, landed}`.
 */
export const upload_row = (event, plan = {}) => {
	const { done = 0, total, progress } = event ?? {}
	return {
		files: done,
		plan_files: Number(total) > 0 ? Number(total) : 0,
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

/** The tiny door a finished drop says goodbye at (`docs/ingest_status.md`):
 * the box's own run row turns to `sent` — or `done`, once the receipt has
 * landed — instead of the card waiting out the quiet window for a run the
 * page itself knows is over. Best-effort by construction: safe to lose (the
 * box's quiet window converges anyway) and safe to duplicate (the door is a
 * stamp on the run's own row). */
export const END_PATH = "/kurji/ingest/end"

/** The call that says it, as a `[path, init]` pair for `fetchE`: the run's
 * own id in `X-Batch`, `keepalive` so a page that navigates away still
 * delivers it, and `quiet: true` so it does not tick the chrome's save
 * gear for a bookkeeping line the upload card already narrated. */
export const end_call = (batch) => [
	END_PATH,
	{ method: "POST", headers: { "X-Batch": String(batch) }, keepalive: true, quiet: true },
]

/**
 * The one sentence a fence call owes when the door refused some of its ids
 * (`apps/kurji/views.js`'s `fence_refusals` hands over its words) — what the
 * call asked for against what it got, never losing the fact that the rest
 * landed.
 *
 * `asked` is how many ids the call named; `whys` are the door's per-id
 * reasons, one per refused id; `what` is the act in the room's own words,
 * reading after "couldn't" (`"be put in this view"`). Nothing refused →
 * `null`, and the caller says nothing. A partial refusal names itself against
 * the whole (`1 of 3 …`), so a landed majority is never buried under the
 * refusal; when the reasons differ only the **first** is quoted — the count
 * already says the rest are refusals too, and one reason repeated is the
 * common case this fold exists for. All refused, in the plural, is the drop
 * path's sentence ("on record" is true of a drop: the upload landed, the
 * view refused it), and a one-id call takes the singular. Pure, so the
 * wording is held by a test rather than by a toast.
 */
export const fence_line = (asked, whys, what = "be put in this view") => {
	const n = (whys ?? []).length
	if (!n) return null
	const first = whys[0] ?? ""
	const total = Math.max(Number(asked) || n, n)
	if (n < total) return `${n} of ${total} files couldn't ${what} — ${first}`
	return total === 1
		? `That one couldn't ${what} — ${first}`
		: `${total} files are on record, but this view won't hold them — ${first}`
}
