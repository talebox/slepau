/**
 * The library's doors, from this side: what a refusal says, and the one
 * bucket every ask of them shares.
 *
 * **The reads are kurji's since `docs/lanli_plan.md` §5.2** — `/about`,
 * `/members`, `/colours`, `/kurji/search`, `/kurji/vocabulary`, the marks —
 * and the model doors (`/kurji/when`, `/kurji/correct`, `/kurji/librarian`)
 * are kurji's too since §5.3. kurji carries no per-IP governor of its own,
 * so the bucket below is this side's own politeness; its numbers are
 * lanli's, kept from the listener stage 3 deleted: lanli answered one view
 * per 5 s with a burst of 30 (`slepau/lanli/src/serve.rs`,
 * the relaxed tier; `RATE_LIMIT_FACTOR` scaled both) — and **every** view of
 * that service drew on the one per-IP bucket: `/about` from a walk,
 * `/members` from a typed word, `/colours` from the rail's tones, `/librarian`
 * behind the busy line, `/told`, the vocabulary. A client that keeps
 * asking into an empty bucket is how a few presses of → became 240 asks
 * with 122 refusals (nginx log, 2026-09-21), and how the poll behind the
 * busy line alone could empty the bucket a walk needed. The typed asks
 * were the last hole (log, 2026-09-22): nine `/kurji/members` asks in
 * four seconds while typing, the ninth refused, then the lightbox's
 * `/kurji/about` refused eight seconds later.
 *
 * tower_governor's 429 carries the door's own number, in seconds
 * (`retry-after` and `x-ratelimit-after`), so that is the wait this side
 * honors — never a cadence someone guessed. `paced` refuses on the spot
 * while the bucket is closed instead of asking, and `viewer.js`'s `Walker`
 * skips its prefetch for the same window.
 *
 * **The poll yields to every other ask** (2026-09-23, FEEL-9). The filing
 * poll is the one asker here that is a *courtesy*: the room paints without
 * it, and its answer is a line, not a picture. The door stage 3 deleted
 * refilled one view every five seconds (`slepau/lanli/src/serve.rs:168` —
 * `governor(5, 30)`, the relaxed tier), so a poll that asks inside that
 * window spends the token a typed word — or a walk's `/about` — is about
 * to need: the owner's log holds
 * 231 refusals on `/kurji/librarian` alone, and the audit's incident is a
 * walk's ask refused 8 s after a typed one. `Bucket.spend` is the beat,
 * `may_poll` reads it (`POLL_YIELD_MS`).
 *
 * Pure, and one module on purpose: `Details.svelte`'s walks,
 * `Index.svelte`'s poll, `snapshot.js`'s typed words and `anchors.js`'s
 * rail tones share the singleton, because the old service's bucket was
 * shared too.
 */

/** A 429 with no hint still means "not now": the least this side waits. */
export const REFUSED_FLOOR_MS = 1000

/** How long after any ask the filing poll keeps still, in ms. The door
 * stage 3 deleted refilled one view every five seconds
 * (`slepau/lanli/src/serve.rs:168`, `governor(5, 30)`), so a poll that asks
 * inside that window is what spends the token the person's hand is about
 * to need. It is the poll's floor and the poll's yield in one number: after
 * any ask — its own included — it waits this long, which is also what keeps
 * its own retries after a refusal from becoming the refusal (`lanli.test.js`). */
export const POLL_YIELD_MS = 5000

/** The door's own hint, in ms — `retry-after`, else `x-ratelimit-after` */
const hint_ms = (err) => {
	const s = err?.headers?.get?.("retry-after") ?? err?.headers?.get?.("x-ratelimit-after")
	const n = Number.parseFloat(s)
	return Number.isFinite(n) && n > 0 ? Math.ceil(n * 1000) : undefined
}

/**
 * Is this the door's own "not now"? A `429`, or any answer that names a
 * wait. A door that never answered (offline, a bridge that threw) is not a
 * refusal — that is silence, and the app renders it as one (`Index.svelte`:
 * lanli is optional, so a *missing* one must not grow a line about itself).
 */
export const is_refusal = (err) => err?.status === 429 || hint_ms(err) !== undefined

/** How long the door asked us to wait, in ms: its hint, else the floor */
export const wait_ms_of = (err, floor = REFUSED_FLOOR_MS) =>
	err?.wait_ms > 0 ? err.wait_ms : (hint_ms(err) ?? floor)

/**
 * The refusal this side makes itself, when the bucket is already closed —
 * the shape of a real one (`status`, `wait_ms`, the `"<status> …"` sentence
 * every caller matches on), so a paced door hands it on without the caller
 * learning a second vocabulary.
 */
export const held = (ms) =>
	Object.assign(new String(`429 librarian holding off (${ms}ms)`), {
		status: 429,
		wait_ms: ms,
	})

/** One door's bucket, as the client last saw it: when the next ask may go */
export class Bucket {
	/** `now` is injectable so a test can hold time still (`lanli.test.js`) */
	constructor(now = Date.now) {
		this.now = now
		this.until = 0
		/** When an ask last left the client, on this clock. `-Infinity`
		 * before the first, so a poll never waits for an ask that never
		 * happened. */
		this.at = -Infinity
	}
	/** How long until an ask may go (0 = now) */
	wait_ms() {
		return Math.max(0, this.until - this.now())
	}
	/** May the door be asked? */
	open() {
		return this.wait_ms() === 0
	}
	/** How long since an ask left, in ms (`Infinity` before the first) */
	since_ask() {
		return this.now() - this.at
	}
	/**
	 * An ask went out: a token is committed to the door. `paced` calls this
	 * as the ask leaves, so the courtesy poll can read the door's own beat
	 * and stand down (`may_poll`). A call this side refuses locally never
	 * reaches here — no ask, no token.
	 */
	spend() {
		this.at = this.now()
	}
	/**
	 * A refusal landed (or this side chose to wait `ms`): hold every ask of
	 * this door until the wait is out. The longest hold wins — one door,
	 * many askers, and a shorter wait named later must not reopen it early.
	 */
	hold(refusal) {
		const ms = typeof refusal === "number" ? refusal : wait_ms_of(refusal)
		this.until = Math.max(this.until, this.now() + ms)
		return this.wait_ms()
	}
}

/** The one bucket every lanli view in the island shares */
export const lanli = new Bucket()

/**
 * May the busy line's poll ask the librarian? Not while the lightbox is up:
 * browsing has the bucket, and the line is a courtesy — a count frozen
 * mid-file beats a walk refused. Not while the door is refusing either,
 * whatever the line wants (`paced` would refuse anyway; this is the whole
 * decision, said once, where a test can hold it). **And not while the
 * door's own beat is fresh** (`POLL_YIELD_MS` since any ask, the poll's
 * own included): a typed word, a walk and the rail's tones are the hand,
 * and the courtesy can wait a beat — which is what FEEL-9's incident was,
 * a poll spending the token an ask was about to need.
 */
export const may_poll = (bucket, lightbox_open) =>
	!lightbox_open && bucket.open() && bucket.since_ask() >= POLL_YIELD_MS

/**
 * A lanli door, paced: while the bucket is closed it refuses on the spot
 * (the door's own shape) instead of asking; a refusal that comes back
 * closes the bucket for the wait the server named. Wrap every lanli ask in
 * this — the atlas still reads each door's `fetchE` at its call site.
 *
 * No ask here is more urgent than another *at the door*: they all draw the
 * one bucket, so priority would only pick who eats the 429. What the shared
 * bucket gives instead is that any refusal closes the door for everyone at
 * once — the typed word cannot ask into a bucket a walk just emptied, nor
 * the reverse — and `may_poll` stands the busy line down for both: the
 * poll's own beat is committed to the same clock (`Bucket.spend`), so the
 * courtesy never asks inside the window a hand's ask may need.
 */
export const paced =
	(bucket, ask) =>
	(...args) => {
		const wait = bucket.wait_ms()
		if (wait) return Promise.reject(held(wait))
		bucket.spend()
		return Promise.resolve()
			.then(() => ask(...args))
			.catch((e) => {
				if (is_refusal(e)) bucket.hold(e)
				throw e
			})
	}
