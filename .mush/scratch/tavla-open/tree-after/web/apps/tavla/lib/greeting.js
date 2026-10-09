/**
 * A new chat's greeting, as a rule — the one place in tavla where a word of
 * chrome may stand.
 *
 * `docs/ui/plan.md` §The chat's own silence is the house at its strictest: in
 * tavla the only words on screen are the conversation itself. The owner has
 * amended it in exactly one place — an empty chat in the box's own thread
 * opens on her mark, a greeting, and the composer with nothing above it — and
 * this file is that greeting, and only that: pure, no clock read inside, no
 * `Math.random`, no browser.
 *
 * **Chosen, not fixed.** The person's name and the hour's bucket fold into one
 * small stable hash, and the hash picks the line. The same person at the same
 * hour always reads the same greeting — a re-render, a reload, another visit
 * tonight — and a different person, or a different hour of the day, reads
 * another. `now` is handed in as a `Date`, the way `lib/time.js::stamp(secs,
 * now)` hands its clock in for `time.test.js`.
 *
 * **The buckets are people's hours, not even thirds.**
 * - `late` 23:00–04:59 — the night that began yesterday, when "still up" is
 *   the fact of the hour;
 * - `early` 05:00–08:59 — waking, before the day's work has started;
 * - `morning` 09:00–11:59 — the day is on, and "back at it" is what one says;
 * - `afternoon` 12:00–17:59 — the long stretch, midday to the end of work;
 * - `evening` 18:00–22:59 — off the clock, winding down.
 *
 * The cuts stand where a day's *kind* turns — first light at 05, the day begun
 * at 09, midday at 12, work ended at 18, the day given up at 23 — not where a
 * clock face divides: 03:00 and 23:00 are the same night, and 07:00 is not
 * the morning 10:00 is.
 *
 * **A room is not you and me.** With anyone else in it, this returns `null`.
 * An empty room already carries the room's own sentence about its people
 * (`Say something to anna and john`), and a greeting picked by one person's
 * name would address a room of three by one of them. This rule speaks only
 * when the chat is the person and the box — `$room.others.length === 0`.
 *
 * **The register.** Spare, warm, lowercase-calm: a greeting from someone who
 * was already there. Never an advertisement, never a question the box cannot
 * answer ("What shall we do?", "How can I help you today?") — a greeting is
 * data about this person and this hour, and nothing it would then have to live
 * up to. `{me}` and `{box}` are slots: a line carrying a slot this person
 * cannot fill is filtered out before the choice, never pasted over, so a
 * person with no name still reads a whole greeting. `greeting.test.js` pins
 * all of this.
 */

/** The buckets, in the order a day passes through them. */
export const BUCKETS = ["late", "early", "morning", "afternoon", "evening"]

/** Which bucket an hour (0–23, local) belongs to. The cuts are the header's. */
export function bucket_of(hour) {
	if (hour >= 23 || hour < 5) return "late"
	if (hour < 9) return "early"
	if (hour < 12) return "morning"
	if (hour < 18) return "afternoon"
	return "evening"
}

/**
 * The pool, one line per way to say it. `{me}` is the person's own name,
 * `{box}` the box's own — a line carrying a slot this person cannot fill is
 * filtered out before the choice, so the words always read whole. The box
 * names itself in one line only, and it is the voice there, not a second
 * person being greeted.
 */
export const POOL = {
	late: [
		"Still up, {me}",
		"{me}, it's the small hours",
		"Still up",
		"The small hours",
		"The night, quietly",
		"Just {box} and the quiet",
	],
	early: [
		"Early start, {me}",
		"First light, {me}",
		"{me}, the kettle hour",
		"Early start",
		"First light",
		"Before the day gets loud",
	],
	morning: [
		"Morning, {me}",
		"{me}, the day's underway",
		"Back at it, {me}",
		"Morning",
		"Clear hours ahead",
		"The day's underway",
	],
	afternoon: [
		"Afternoon, {me}",
		"{me}, the long stretch",
		"Still going, {me}",
		"Afternoon",
		"The long stretch",
		"The day's middle",
	],
	evening: [
		"Evening, {me}",
		"{me}, off the clock",
		"{me}, the day's winding down",
		"Evening",
		"Off the clock",
		"Winding down",
	],
}

/**
 * A small, stable hash of the two facts the choice turns on — FNV-1a, 32-bit,
 * over the name and the bucket. The same text is the same number here and
 * tomorrow, which is the whole point: nothing about the greeting may reshuffle
 * between two renders.
 */
function seed(text) {
	let h = 2166136261
	for (const ch of text) h = Math.imul(h ^ ch.codePointAt(0), 16777619)
	return h >>> 0
}

/** The one spelling the *choice* cares about — `Dario`, `dario` and ` Dario `
 *  are one person — while the words keep the person's own spelling. */
const fold = (name) => String(name ?? "").trim().toLowerCase()

/**
 * The greeting for this person, this hour, this chat — or `null` when the chat
 * is not the box's own. All four facts are arguments, so a cell needs neither
 * a clock nor a browser:
 *
 * - `me` — the person's own name (`$me$`; may be empty, a person may have
 *   none);
 * - `box` — the box's own name (`$assistant_name`; may be empty);
 * - `others` — how many other people are in the room (`$room.others.length`;
 *   `0` is the box's own thread);
 * - `now` — the hour, handed in as a `Date`.
 *
 * The choice depends on `me` and on the bucket of `now`'s hour alone.
 */
export function greeting({ me = "", box = "", others = 0, now = new Date() } = {}) {
	if (others > 0) return null
	const who = String(me ?? "").trim()
	const called = String(box ?? "").trim()
	const bucket = bucket_of(now.getHours())
	const pool = POOL[bucket].filter(
		(line) => (!line.includes("{me}") || !!who) && (!line.includes("{box}") || !!called)
	)
	const line = pool[seed(`${fold(who)}\u0000${bucket}`) % pool.length]
	return line.replaceAll("{me}", who).replaceAll("{box}", called)
}
