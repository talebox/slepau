/**
 * Freshness — the card's own edge, as a number.
 *
 * The well sorts `Newest first` by `modified` (`slepau/chunk/src/db/view.rs`,
 * `SortVec`), and a card says that same value with its form: a hairline of
 * the accent that fades as the write ages (`docs/ui/interiors.md` — the
 * picture, the shape, the colour; words only for what a person must read).
 * This module is the decay behind that edge — one number, 0..1 — split out
 * so the shape is testable without a DOM (`attic.js`'s idiom).
 *
 * The shape, pinned by `freshness.test.js`:
 *
 * - a write within the last hour is `1`: the newest rung is flat, because
 *   seconds and minutes do not change what the edge says;
 * - past the hour it decays *linearly* to `0` at `FRESH_DAYS` (30) and
 *   stays there — the territory the corner badge's `4 d` / `2.4 M` covered;
 * - a missing, zero or unparseable `modified` is `0`: an age nobody knows is
 *   an edge that claims nothing (`passed_since_pretty` returns no words for
 *   it either).
 *
 * `modified` is seconds since the epoch (`u64` on the wire), the same value
 * `passed_since_pretty` takes. `now_ms` is the clock in milliseconds,
 * injected so the tests can be pure.
 */

/** The fade's reach: at 30 days the edge is gone, and stays gone. */
export const FRESH_DAYS = 30

/** The flat rung: anything this recent is simply fresh. */
export const FRESH_HOUR_S = 60 * 60

/** The whole span of the decay, in seconds. */
export const FRESH_SPAN_S = FRESH_DAYS * 24 * 60 * 60

/**
 * How fresh a write is: `1` within the last hour, sloping to `0` at
 * `FRESH_DAYS`, `0` beyond — and `0` for a `modified` that is missing,
 * zero or not a number.
 *
 * @param {number|string|undefined|null} modified seconds since the epoch
 * @param {number} now_ms the clock, in milliseconds since the epoch
 * @returns {number} 0..1
 */
export function freshness(modified, now_ms = Date.now()) {
	const secs = Number(modified)
	const now = Number(now_ms)
	if (!Number.isFinite(secs) || secs <= 0 || !Number.isFinite(now)) return 0
	const age_s = now / 1000 - secs
	// A write from the future (a clock that disagrees) is fresh, never more
	if (age_s <= FRESH_HOUR_S) return 1
	if (age_s >= FRESH_SPAN_S) return 0
	return 1 - (age_s - FRESH_HOUR_S) / (FRESH_SPAN_S - FRESH_HOUR_S)
}
