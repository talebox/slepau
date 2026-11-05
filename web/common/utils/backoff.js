/**
 * **How long a read that was told "there is no box" waits before it asks
 * again** (`docs/offline.md`).
 *
 * Offline is a standing state, not a reason to re-ask at the online cadence:
 * a pull that meets the core's own `503 Offline` used to run again on the
 * ping's 2 s beat for ever, four requests and one snapshot error per round.
 * The wait after each consecutive "nothing answered" grows, then stops
 * growing — 2 s → 5 s → 15 s → 30 s, and the fourth wait is every one after
 * it — because the box coming back is the event, not the poll.
 *
 * **The clock is the only thing here.** Which asks ride it, and what puts it
 * back on the fast cadence, is the island's — kurji's room (`store.js`'s
 * `no_box`) and a chat's picture kinds (`apps/tavla/lib/kinds.js`): a
 * *person's* ask never waits, and the first thing that answers — a landed
 * pull, a view read, a resumed page, the wire coming back, a socket opening —
 * forgets every refusal.
 *
 * Pure and network-free, so `node --test` can hold the growth and the reset
 * without a wire (`backoff.test.js`).
 */

/** The waits after each consecutive "nothing answered", in ms. The last one
 * is the cap: however long the box is away, the poll asks once a minute —
 * never not at all, because the wire coming back is not guaranteed to reach
 * this page (`@stores/bridge`'s `on_wire_back` covers the shell's own). */
export const NO_BOX_WAITS = [2000, 5000, 15000, 30000]

/** The wait owed after `refusals` consecutive "nothing answered" answers: the
 * first is 2 s, the cap holds from the fourth on. `0` reads as the first —
 * a caller with no refusals is still asking from the fast cadence. */
export const no_box_wait = (refusals = 1, waits = NO_BOX_WAITS) =>
	waits[Math.min(Math.max(Math.trunc(refusals) || 1, 1), waits.length) - 1]

/**
 * The clock itself: how many refusals are standing, and when the next
 * automatic ask may leave. `now` is injectable so a test can hold time still
 * (`lanli.js`'s `Bucket` precedent); nothing here knows what an ask is.
 */
export const make_no_box = (now = Date.now, waits = NO_BOX_WAITS) => {
	/** Consecutive answers of "there is no box", zero while one is there. */
	let refusals = 0
	/** When an automatic ask may leave, on this clock; 0 = now. */
	let at = 0
	return {
		/** Nothing answered: step the wait. Answers the wait now owed. */
		refused() {
			refusals += 1
			const wait = no_box_wait(refusals, waits)
			at = now() + wait
			return wait
		},
		/** Something answered: the fast cadence, at once. */
		answered() {
			refusals = 0
			at = 0
		},
		/** May an automatic ask leave now? `true` until the first refusal. */
		allowed() {
			return now() >= at
		},
		/** How long until one may, 0 when now. */
		left() {
			return Math.max(0, at - now())
		},
		/** How many "nothing answered" answers are standing. */
		refusals() {
			return refusals
		},
	}
}
