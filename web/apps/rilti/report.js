/**
 * **The play, said once** — a track start on a device's element becomes one
 * `rilti` fact (`docs/rilti.md` §1, slice 2).
 *
 * Pure like `@stores/queue`: no socket, no `<audio>`, no store. The caller hands
 * this the track it started and the device's sound when it leaves it; this file
 * says *what* the fact is and *when* one is owed, and the caller says where it
 * goes.
 *
 * **Two callers, one rule** (since 2026-11-29): the hand's queue
 * (`@stores/queue`) reports the records the palm plays, and the screen's device
 * half (`@stores/screen`) reports what a cast list plays on the room's element.
 * Each keeps one reporter, and each reporter only settles the starts it made — a
 * listen is the element-and-half that performed it, never a page's guess.
 *
 * **One shape, no second one.** A track heard out is `ended: "done"`, a track
 * the hand left is `ended: "skip"` with `heard_ms` saying where on the bar,
 * and an album left by its own stop is `ended: "stop"`. The `at` is when the
 * listener *started* it — the clock a ranker reads against its own `now` — and
 * the box never guesses it.
 *
 * **Sent when the track is left, not when it starts.** `ended` is the one
 * thing only the departure knows, and a fact is immutable, so the start is
 * remembered ([`plays`]) and the fact is sent once the queue moves on: one
 * fact per track start, never two for one listen.
 */

/** The shell's clock (seconds) as the fact's `heard_ms` — integer
 *  milliseconds, never a fraction and never negative. */
export const ms_of = (seconds) =>
	Math.max(0, Math.round((Number(seconds) || 0) * 1000));

/** The body `POST /rilti/played` takes: §1's one shape, about one record. */
export const fact_of = (track, at, heard_ms, ended) => ({
	id: track.id,
	at,
	heard_ms,
	ended,
});

/**
 * **One reporter per queue.**
 *
 * `started(track)` is called when a track begins; `left(sound, ended)` when
 * the queue leaves it. A track start is one fact — the same track handed over
 * twice (a re-render, not a second listen) reports once — and a departure with
 * no start behind it reports nothing rather than inventing a play.
 *
 * `send` is handed the fact; `now` is the device's clock, injectable so a test
 * need not guess the second.
 */
export function plays(send, now = () => Math.floor(Date.now() / 1000)) {
	let start = null;
	return {
		started(track) {
			if (!track?.id) return;
			if (start?.id === track.id) return; // the same listen, not a new one
			start = { id: track.id, at: now() };
		},

		left(sound, ended) {
			if (!start) return null;
			const fact = fact_of(start, start.at, ms_of(sound?.position), ended);
			start = null;
			send(fact);
			return fact;
		},
	};
}
