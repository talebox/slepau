/**
 * The effort ladder's own rules, small and pure (`effort.test.js` holds them
 * without a browser): the three rungs the header's one control offers, what
 * each is called when it has to be read aloud, and the shape each is drawn
 * as.
 *
 * **The level is a shape before it is a word** (`docs/ui/interiors.md`
 * §The vocabulary; `docs/ui/plan.md` rule 5). The control used to be a
 * `<select>` whose every option said `Thinking: …` — the same two words
 * three times over, and the one thing a person is choosing (how much
 * thinking the box spends on the turn) said in prose. So the header carries
 * one meter and three segments, each segment a rung: clicking one fills the
 * meter to it. `off` lights none — an empty meter is the honest picture of no
 * effort — `high` two, `max` all three. The words survive where somebody
 * listens for them: the segment's own radio label, with the rung named.
 *
 * The ladder is the box's, not ours (`slepau/tavla/src/settings.rs` accepts
 * `off`, `high`, `max` — and `low`, `medium`, `x1`, which this header has
 * never offered; a rung it does not draw lights nothing, and the radios are
 * still reachable by keyboard).
 */

/** The rungs, low to high — the order the meter fills in. */
export const EFFORT_LEVELS = ["off", "high", "max"]

/** What each rung is called when it has to be read. */
export const EFFORT_WORD = { off: "Off", high: "High", max: "Max" }

/** The rung as shape: how many of the meter's three segments it lights. */
export const EFFORT_BARS = { off: 0, high: 2, max: 3 }

/** The number of segments lit for `level`; a rung this header does not draw
 *  lights none. */
export const effort_bars = (level) => EFFORT_BARS[level] ?? 0

/** The rung's full name for whoever listens instead of looks — the meter says
 *  the level in shape, this says it in words. */
export const effort_said = (level) => `Thinking: ${EFFORT_WORD[level] ?? level}`
