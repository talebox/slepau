/**
 * **The one sentence for a box that isn't there** (docs/offline.md).
 *
 * A read that reaches the core with no box to answer it comes back as the
 * core's own `503 Offline` (`web/common/utils/network.ts`'s `is_offline`), and
 * that is not a service refusing — it is nobody to refuse. So it never reaches
 * a screen as a status code, and never as the log's/desk's/library's own
 * refusal wording: every page that meets it says this, once, and stops.
 *
 * The count is `pending$`'s — the journal's own, in the app — because the one
 * useful thing to say with no box is what is still here. A browser queues
 * nothing and can't reach this branch (there is no core to answer the 503).
 *
 * Pure, so `node --test` holds it (offline.test.js) beside the marker it is
 * the words for.
 */

/** The box isn't here, and this device is holding nothing. */
export const OFFLINE = "Offline — the box isn't here."

/**
 * The same fact with the journal's count, when there is one to give:
 * `Offline — 3 saved here`. Zero is not a count worth printing — "0 saved
 * here" reads as a failure — so it falls back to the plain sentence.
 */
export const saved_here = (count = 0) => {
	const n = Math.max(0, Math.trunc(Number(count) || 0))
	return n ? `Offline — ${n} saved here` : OFFLINE
}
