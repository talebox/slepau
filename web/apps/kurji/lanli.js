/**
 * The librarian's door, from this side: what its refusal says, and the one
 * bucket every ask of it shares.
 *
 * lanli answers one view per 5 s with a burst of 30 (`slepau/lanli/src/serve.rs`,
 * the relaxed tier; `RATE_LIMIT_FACTOR` scales both) — and **every** view of
 * the service draws on that one per-IP bucket: `/about` from a walk,
 * `/members` from a typed word, `/colours` from the rail's tones, `/stats`
 * behind the busy line, `/told`, the vocabulary. A client that keeps
 * asking into an empty bucket is how a few presses of → became 240 asks
 * with 122 refusals (nginx log, 2026-09-21), and how the poll behind the
 * busy line alone could empty the bucket a walk needed. The typed asks
 * were the last hole (log, 2026-09-22): nine `/lanli/members` asks in
 * four seconds while typing, the ninth refused, then the lightbox's
 * `/lanli/about` refused eight seconds later.
 *
 * tower_governor's 429 carries the door's own number, in seconds
 * (`retry-after` and `x-ratelimit-after`), so that is the wait this side
 * honors — never a cadence someone guessed. `paced` refuses on the spot
 * while the bucket is closed instead of asking, and `viewer.js`'s `Walker`
 * skips its prefetch for the same window.
 *
 * Pure, and one module on purpose: `Details.svelte`'s walks,
 * `Index.svelte`'s poll, `snapshot.js`'s typed words and `anchors.js`'s
 * rail tones share the singleton, because the service's bucket is shared
 * too.
 */

/** A 429 with no hint still means "not now": the least this side waits. */
export const REFUSED_FLOOR_MS = 1000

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
	}
	/** How long until an ask may go (0 = now) */
	wait_ms() {
		return Math.max(0, this.until - this.now())
	}
	/** May the door be asked? */
	open() {
		return this.wait_ms() === 0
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
 * decision, said once, where a test can hold it).
 */
export const may_poll = (bucket, lightbox_open) => !lightbox_open && bucket.open()

/**
 * A lanli door, paced: while the bucket is closed it refuses on the spot
 * (the door's own shape) instead of asking; a refusal that comes back
 * closes the bucket for the wait the server named. Wrap every lanli ask in
 * this — the atlas still reads each door's `fetchE` at its call site.
 *
 * No ask here is more urgent than another: they all draw the one bucket,
 * so priority would only pick who eats the 429. What the shared bucket
 * gives instead is that any refusal closes the door for everyone at once
 * — the typed word cannot ask into a bucket a walk just emptied, nor the
 * reverse, and `may_poll` stands the busy line down for both.
 */
export const paced =
	(bucket, ask) =>
	(...args) => {
		const wait = bucket.wait_ms()
		if (wait) return Promise.reject(held(wait))
		return Promise.resolve()
			.then(() => ask(...args))
			.catch((e) => {
				if (is_refusal(e)) bucket.hold(e)
				throw e
			})
	}
