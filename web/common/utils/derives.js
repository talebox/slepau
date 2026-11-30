/**
 * **Asking a derive whether it is building, or missing.**
 *
 * Every version kurji serves the UI — a thumbnail, a poster, a still — is a
 * *derive*: built on demand, never stored. A cold ask is answered `202
 * Accepted` + `Retry-After` while the queue in front of it builds the
 * artifact (`slepau/kurji/src/ends.rs::building_response`), and answered with
 * the bytes once it is there. An `<img>` cannot read a status, so "building,
 * come back" and "there is no such derive" arrive at the element as the same
 * `error` — and a caller that bakes the first as the second freezes for the
 * life of the page (`docs/kurji_planner.md`).
 *
 * This is the ask that tells them apart, on the same href the `<img>` asked.
 * `202` is `building`: `on_state("building")` is told so — a visible wait is
 * the caller's to draw — and the ask comes back after the door's own
 * `Retry-After` ([`retry_wait_ms`]). Anything else is final: `ready` (with
 * the bytes, so the element can paint from an object URL and need not ask
 * again), `no-picture` (a real `204`/`404`: this derive does not exist — or a
 * build that outlasted the budget), or `failed` (the ask could not reach the
 * door). Bounded in asks *and* in clock ([`DERIVE_PROBES`],
 * [`DERIVE_BUDGET_MS`]), so a build that never lands cannot spin a caller.
 *
 * The answers are named for what they *mean*, not for the vocabulary of any
 * one door: the caller words the state it draws.
 *
 * Dependency- and DOM-free on purpose (see docs/testing.md), so it is
 * testable under plain `node --test`.
 */

/** **One ask policy for every derive**, whatever loader asks it — the poster's
 *  (`ask_derive`) and the attic's thumb grid (`attic.js::thumb_probe`) read
 *  these three names and nothing of their own, so the same box cannot be told
 *  to wait 7.5 s by one loader and up to 20 s by another.
 *
 *  How many "come back"s an ask honours before it settles on `no-picture`,
 *  and the clock it honours them on: the door's own `Retry-After` asked again
 *  ([`retry_wait_ms`]) — the queue in front of a build can be a minute or
 *  two, so the two bounds together are roughly that (at the door's 2 s beat,
 *  45 asks are ~90 s; a shorter eta runs into the ask cap first, a longer one
 *  into the clock). A real `204` stays terminal whatever they are. */
export const DERIVE_PROBES = 45
export const DERIVE_BUDGET_MS = 90_000

/** The wait the door asked for, in ms — its own `Retry-After`, honoured as
 *  said (no doubling, no blind backoff), floored at a second and capped at
 *  twenty so a nonsense header cannot spin or sleep a caller away. */
export const retry_wait_ms = (header) => {
	const secs = Number(header)
	const door = Number.isFinite(secs) && secs > 0 ? secs * 1000 : 2000
	return Math.min(20_000, Math.max(1000, door))
}

/**
 * Ask the derive's door for one look, and keep asking while it says to.
 *
 * `stop()` is asked before every probe — a caller that left the document has
 * nobody to paint for, and a stopped ask says so rather than guessing at the
 * derive. `fetch`, `sleep` and `now` inject for tests; the defaults are the
 * browser's own.
 */
export async function ask_derive(href, opts = {}) {
	const fetch_impl = opts.fetch ?? fetch
	const sleep = opts.sleep ?? ((ms) => new Promise((yes) => setTimeout(yes, ms)))
	const now = opts.now ?? (() => Date.now())
	const started = now()
	for (let probe = 1; ; probe++) {
		if (opts.stop?.()) return { said: "stopped" }
		let r
		try {
			r = await fetch_impl(href, opts.signal ? { signal: opts.signal } : undefined)
		} catch {
			return { said: "failed" }
		}
		if (r.status === 204 || r.status === 404) return { said: "no-picture" }
		if (r.status !== 202) {
			if (!r.ok) return { said: "failed" }
			try {
				return { said: "ready", blob: await r.blob() }
			} catch {
				return { said: "failed" }
			}
		}
		// Building. Say so, and come back when the door said to — bounded by
		// asks *and* by the clock, so a deep queue can never spin a caller.
		opts.on_state?.("building")
		const wait = retry_wait_ms(r.headers.get("retry-after"))
		if (probe >= DERIVE_PROBES || now() - started + wait > DERIVE_BUDGET_MS)
			return { said: "no-picture" }
		await sleep(wait)
	}
}
