/**
 * The effort ladder's own rules, small and pure (`effort.test.js` holds them
 * without a browser): the three rungs the header offers, what each is called
 * when it has to be read aloud, and how much of the ladder each one climbs.
 *
 * **The level is a shape before it is a word** (`docs/ui/plan.md`
 * §The vocabulary; rule 5). The control was a `<select>` whose every option
 * said `Thinking: …` — the same two words three times over, and the one thing
 * a person is choosing (how much thinking the box spends on the turn) said in
 * prose. Then it was a row of three boxes standing open in the header: the
 * right picture, drawn at the size of something a person watches all day,
 * which this is not. It is now one small mark — three rungs, the rungs the
 * level in force climbs filled — and the ladder's three words behind it, in
 * the header's own menu, where a rarely-touched setting belongs.
 *
 * The ladder is the box's, not ours (`slepau/tavla/src/settings.rs` accepts
 * `off`, `high`, `max` — and `low`, `medium`, `x1`, which this header has
 * never offered; a rung it does not draw is still *said*, by the name the box
 * gave it).
 */

/** The rungs, low to high — the order the mark's bars step up in. */
export const EFFORT_LEVELS = ["off", "high", "max"]

/** What each rung is called when it has to be read. */
export const EFFORT_WORD = { off: "Off", high: "High", max: "Max" }

/** The rung's full name for whoever listens instead of looks — the mark says
 *  the level in shape, this says it in words. A rung this header does not
 *  draw is still named, with the word the box sent. */
export const effort_said = (level) => `Thinking: ${EFFORT_WORD[level] ?? level}`

/**
 * How many of the mark's three bars a level climbs, counted from the bottom:
 * `off` is the floor and climbs none, `high` climbs two, `max` the whole
 * ladder. A level this header does not draw (the box also knows `low`,
 * `medium`, `x1`) climbs nothing — an empty mark is the honest picture of a
 * rung that is not on this ladder — and it is still named by `effort_said`.
 */
export function effort_bars(level) {
	const rung = EFFORT_LEVELS.indexOf(level)
	return rung > 0 ? rung + 1 : 0
}
