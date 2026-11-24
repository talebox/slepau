/**
 * **What's next** — the Play screen's ask and its answer (`docs/rilti.md` §3,
 * slice 3).
 *
 * The rank is the box's (`slepau/rilti/src/rank.rs`); this file only says what
 * to ask and how to read the answer. Dependency-free on purpose, like
 * `@stores/queue` and `report.js`: the screen owns the socket, `node --test` holds
 * the shapes.
 *
 * **Why the first pick survives a reload: it is never stored.** `rank` is a
 * pure function of the member's history and the clock's hour, so the same
 * shelf asked again in the same hour folds to the same pick. Nothing about
 * "what's next" is a fact or a device record — ask, don't remember.
 *
 * The `now` is the device's clock, never the box's: "today" and "this hour"
 * are the day and hour the person is in — so the ask carries the device's
 * offset too (`tz_offset`), and the box buckets both by the member's clock.
 */

/** How many picks the Play screen shows: the one the rail opens on, and the
 *  few behind it. Five is a set — the ranker's own diversity rule
 *  (`slepau/rilti/src/rank.rs::spread`) needs three or four offers before it
 *  can show that it is a DJ's rail and not one artist's shelf. */
export const PICKS = 5;

/** The device's clock in unix seconds — the ask's `now`. */
export const now_s = (clock = Date.now) => Math.floor(clock() / 1000);

/** The device's offset in minutes, `Date.getTimezoneOffset()`'s sign (minutes
 *  to add to local time to get UTC) — the ask's `tz_offset`. The box reads the
 *  day and the hour where the member is, not where it happens to sit. */
export const tz_offset_of = (clock = () => new Date()) => clock().getTimezoneOffset();

/**
 * The body `POST /rilti/suggest` takes: the shelf the screen already holds
 * (the box grouped it), the clock and its offset, the seed — what this device
 * is playing and what just ended — and how many picks to answer.
 *
 * `tz_offset` is read from the clock when the ask is built, so the two halves
 * of "now" are the same moment; a caller may pass it for a fixed test.
 */
export const ask_of = (albums, now, seed = {}, limit = PICKS, tz_offset = tz_offset_of()) => ({
	now,
	tz_offset,
	seed,
	limit,
	albums,
});

/** The answer's picks, or none for a torn one — the rail never crashes a screen. */
export const picks_of = (answer) =>
	Array.isArray(answer?.picks) ? answer.picks : [];

/**
 * **Has this member played enough to be a history?** The box says so
 * (`suggest::Answer::cold` — thinness, not emptiness: a first play does not
 * flip it off), because the rail's own offers cannot: with a thin history the
 * ranker is mostly answering from the collection's shape, and the sentence
 * above the rail is the only place the screen can admit that instead of
 * dressing a guess up as a memory. A torn answer is warm enough — never claim
 * cold.
 */
export const cold_of = (answer) => answer?.cold === true;

/**
 * **Did anything stand out?** The box says so (`suggest::Answer::quiet`): the
 * rail is empty because every candidate was a brake or a shrug, not because
 * the box refused. The tab draws *nothing stands out* from this, where `picks`
 * alone could not tell it from a torn answer — and a torn answer is never
 * quiet.
 */
export const quiet_of = (answer) => answer?.quiet === true;
