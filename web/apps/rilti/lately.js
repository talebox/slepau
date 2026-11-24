/**
 * **Lately — the last albums played** (`docs/ui/rilti.md` §3.1, §7 C9).
 *
 * The door is the box's and already exists: `GET /rilti/history`
 * (`slepau/rilti/src/ends.rs::history`) answers one member's own plays,
 * `{plays: [{id, at, heard_ms, ended}]}`, in the order they heard them — a
 * fold of the log, not a stored view (`play.rs::History`). A play's `id` is
 * kurji's record id, the same id the shelf's tracks carry
 * (`slepau/rilti/src/shelf.rs::Track::id`), so the strip needs no new door and
 * no box change: **the shelf the page already holds** says which album a
 * played record was from.
 *
 * **The pair, not the key.** A row's album is found by the `(artist, album)`
 * tags its own probe carries — the tags the shelf grouped the album under
 * (`shelf.rs`'s key is exactly that pair) — never by parsing the key's JSON
 * back apart: the key is the box's spelling, and a screen that took it apart
 * would be a second fold.
 *
 * **The when is the ranker's** (`slepau/rilti/src/rank.rs::when_of`): the
 * reasons already say *last night*, *3 days ago*, *in March*, and a strip
 * that invented a second vocabulary would say *2d* beside the box's *last
 * night*. [`when_of`] is that rule's one home on this side; the buckets are
 * the box's, listed in `lately.test.js`.
 *
 * Dependency-free on purpose, like `suggest.js` and `playlists.js`: `node
 * --test` holds the fold without a DOM, and the page owns the read and the
 * clock.
 */

const HOUR = 3_600;
const DAY = 24 * HOUR;
const WEEK = 7 * DAY;
const MONTH = 30 * DAY;

/** How many albums *Lately* draws — the design's `8 at most` (§3.1). */
export const LATELY = 8;

/** The month names [`when_of`] prints — the box's own English
 *  (`rank.rs`'s `MONTHS`), because the sentences on this screen are the
 *  box's. */
const MONTHS = [
	"January",
	"February",
	"March",
	"April",
	"May",
	"June",
	"July",
	"August",
	"September",
	"October",
	"November",
	"December",
];

/** The second in the person's own day: `tz_offset` is the device's own, in
 *  minutes and with `Date.getTimezoneOffset()`'s sign (`rank.rs::local`). */
const local = (at, tz_offset) => at - tz_offset * 60;

/** The person's day a second falls in (`rank.rs::day_of`). */
const day_of = (at, tz_offset) => Math.floor(local(at, tz_offset) / DAY);

/** The person's hour of the day, `0…23` (`rank.rs::hour_of`). */
const hour_of = (at, tz_offset) => {
	const secs = local(at, tz_offset) % (HOUR * 24);
	return Math.floor((secs + HOUR * 24) % (HOUR * 24) / HOUR);
};

/** Howard Hinnant's `civil_from_days`, `rank.rs`'s own arithmetic: the month
 *  and year of a day number, integer throughout — a date dependency is not
 *  worth fifteen lines here either. */
function civil(day) {
	const z = day + 719_468;
	const era = Math.floor((z >= 0 ? z : z - 146_096) / 146_097);
	const doe = z - era * 146_097;
	const yoe = Math.floor((doe - Math.floor(doe / 1_460) + Math.floor(doe / 36_524) - Math.floor(doe / 146_096)) / 365);
	const doy = doe - (365 * yoe + Math.floor(yoe / 4) - Math.floor(yoe / 100));
	const mp = Math.floor((5 * doy + 2) / 153);
	const month = mp < 10 ? mp + 3 : mp - 9;
	const year = yoe + era * 400 + (month <= 2 ? 1 : 0);
	return [year, month];
}

/**
 * **When a play happened, in the person's own words** — the one place a *when*
 * is decided on this side, the mirror of `slepau/rilti/src/rank.rs::when_of`
 * so the rail's reasons and the *Lately* strip cannot say the same fact two
 * ways (`docs/ui/rilti.md` §3.1, §7 C8/C9).
 *
 * The day and the hour are the person's, not UTC's: `tz_offset` is the
 * device's own minutes, so a play at 01:00 local reads *last night* and never
 * *this morning* because the box happens to sit east of it.
 */
export function when_of(at, now, tz_offset = 0) {
	const age = Math.max(0, now - at);
	if (day_of(at, tz_offset) === day_of(now, tz_offset)) {
		const hour = hour_of(at, tz_offset);
		return hour < 5 ? "last night" : hour < 12 ? "this morning" : hour < 18 ? "this afternoon" : "tonight";
	}
	if (age < 2 * DAY) return "yesterday";
	if (age < WEEK) return `${Math.floor(age / DAY)} days ago`;
	if (age < MONTH) {
		const weeks = Math.max(1, Math.floor(age / WEEK));
		return weeks === 1 ? "a week ago" : `${weeks} weeks ago`;
	}
	// the month, from the day number alone
	const [year, month] = civil(day_of(at, tz_offset));
	const name = MONTHS[month - 1];
	const [now_year] = civil(day_of(now, tz_offset));
	return year === now_year ? `in ${name}` : `in ${name} ${year}`;
}

/**
 * **The last albums played, newest first** — the fold `GET /rilti/history`'s
 * answer and the shelf make together (`docs/ui/rilti.md` §7 C9).
 *
 * `rows` is the audio listing the page read (`shelf.js::rows_of`): each play's
 * record id finds its row, the row's probe names the `(artist, album)` pair,
 * and the album the shelf already holds is the one that pair names. A record
 * no longer in the library is skipped — a strip row that cannot play is a
 * control that cannot act (§8) — and an album played twice is drawn once, at
 * its newest play's when (two sleeves for one record is not a memory, it is a
 * log).
 *
 * `""`/torn answers are no rows, never a crash: an empty log draws nothing at
 * all (the brief's rule), because the tab's cold lede already says why the
 * rail is shaped the way it is.
 */
export function lately_of(plays, albums, rows, now, tz_offset = 0, limit = LATELY) {
	const by_id = new Map((rows ?? []).map((row) => [row.id, row]));
	const seen = new Set();
	const out = [];
	const run = Array.isArray(plays) ? plays : [];
	// the fold's order is the order they heard them — newest is the tail
	for (let i = run.length - 1; i >= 0 && out.length < limit; i--) {
		const play = run[i];
		// a fact with no clock is no when: *January 1970* is not a listening
		if (!(play?.at > 0)) continue;
		const row = by_id.get(play.id);
		if (!row) continue;
		const probe = row.meta?.probe ?? {};
		const artist = probe.artist ?? "";
		const title = probe.album ?? "";
		const album = (albums ?? []).find((one) => (one.artist ?? "") === artist && one.title === title);
		if (!album || seen.has(album.key)) continue;
		seen.add(album.key);
		out.push({ key: album.key, album, at: play.at, when: when_of(play.at, now, tz_offset) });
	}
	return out;
}
