/**
 * **A span of seconds, in the words the surface that says it uses** — the one
 * formatter behind every "seconds in words" door the tree used to spell for
 * itself: the player's clock (`media.js::duration_pretty`, `played_pretty`,
 * `time_readout`), the label beside a named quantity
 * (`utils.js::second_to_pretty`), kurji's card (`ingest.js::duration_word`),
 * rilti's shelf (`browse.js::time_said`), tavla's turn (`lib/work.js::spent_text`)
 * and the librarian's row (`librarian.js::ago`).
 *
 * **Why one body.** The copies disagreed under a minute — `0:00`, `0 s`,
 * `0s`, `<1 min`, `""` — and the `0 min` bug was fixed in one copy only
 * (rilti's shelf, `apps/rilti/browse.js:160` at audit time — audit row 10): the
 * seeded lane's own two-second tracks read *0 min* on the album header while
 * the same length read `<1 min` on the rail. A fix to one spelling must land on
 * all of them, so the shapes are parameters of one function, never a second
 * function.
 *
 * **The shapes are genuinely different** — they are not flattened:
 *
 * - `"clock"` — `1:05`, `1:02:03`. A player's own face (`m:ss`), for a record's
 *   length or a playhead. `rounding` is the caller's rule, and both are real:
 *   `"round"` where no head stands beside the number (a gallery tile, a card, a
 *   row's own length — `duration_pretty`), `"floor"` where the playhead and the
 *   total beside it must agree to the second (`played_pretty`). Nothing, a `0`,
 *   or a length nobody knows is `undefined`: `0:00` reads as "nothing to play".
 * - `"words"` — `45s`, `4m`, `1h 2m`. A span in its largest one or two units,
 *   never zero-padded. `rounding` again belongs to the caller: `"floor"` for an
 *   ingest estimate that must not promise more than the box has
 *   (`duration_word`), `"round"` for a turn that took its time (`spent_text`).
 *   `least` is the smallest unit said after the largest: `"s"` keeps a turn's
 *   seconds (`1m 20s`), `"m"` drops an estimate's (`1m`, never `1m 20s`).
 *   `zero` is what nothing says: `"0s"` for the card, `""` for a strip that
 *   draws no number at all.
 * - `"minutes"` — `<1 min`, `34 min`, `1 h 12`. A shelf's words (`time_said`),
 *   minutes never seconds because an album's length is a count of records, not
 *   a place in one. Under a minute is `<1 min`, never `0 min` (audit row 10);
 *   `zero` is what nothing measured says (`""`).
 * - `"units"` — `30 s`, `1 h`, `2 d`. The largest single unit, spaced, for a
 *   label beside a named quantity (an invite's `expires in 2 d`, a node's
 *   `uptime 3 h`: `second_to_pretty`). `precision` is the caller's fractional
 *   digits, and a span nobody can read is `undefined` — the label a caller
 *   wraps in its own word (`auth/Desk.svelte`'s "moments").
 * - `"ago"` — `just now`, `3 minutes ago`, `2 hours ago`. A row's relative
 *   reading (`ago`): the only shape that says *when*, not *how long*, and the
 *   only one whose zero is a word.
 */

const SECOND = 1
const MINUTE = 60
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR
const WEEK = 7 * DAY
const MONTH = 30.4 * DAY
const YEAR = (new Date(2070, 0) - new Date(1970, 0)) / 1000 / 100 /** As of AD 2000 */

/** Years, months, weeks, days, hours, minutes, seconds — the units the
 *  `"units"` shape reads, and the table `parse_seconds` writes back through
 *  (`utils.js`). */
export const SECONDS = { s: SECOND, m: MINUTE, h: HOUR, d: DAY, w: WEEK, M: MONTH, Y: YEAR }

/**
 * One span, one word. `shape` is the surface's own spelling and the options are
 * the differences that are real (see the file's note); a caller that wants one
 * shape everywhere calls the named door below, never a second body.
 */
export function seconds_said(
	seconds,
	shape = "words",
	{ rounding = "floor", precision = 0, least = "s", zero = "" } = {},
) {
	const known = Number(seconds)

	if (shape === "clock") {
		if (!(known > 0) || !Number.isFinite(known)) return undefined
		const total = rounding === "round" ? Math.round(known) : Math.floor(known)
		// **A played second is one that has passed**: a length floored to
		// nothing is no clock (the `0:00` a face says instead is that face's
		// word), while a standalone measurement under a second is still `0:00`
		// — it is the length, honestly.
		if (rounding === "floor" && !total) return undefined
		const s = total % 60
		const m = Math.floor(total / 60) % 60
		const h = Math.floor(total / 3600)
		const pad = (v) => String(v).padStart(2, "0")
		return h ? `${h}:${pad(m)}:${pad(s)}` : `${m}:${pad(s)}`
	}

	if (shape === "units") {
		for (const [unit, value] of Object.entries(SECONDS).reverse()) {
			if (Math.abs(known) >= value) {
				const v = known / value
				const exponent = precision || (["M", "Y"].includes(unit) && v < 10 ? 1 : 0)
				return v.toFixed(exponent) + " " + unit
			}
		}
		return undefined
	}

	if (shape === "minutes") {
		if (!(known > 0)) return zero
		const mins = Math.round(known / MINUTE)
		if (mins < 1) return "<1 min"
		if (mins < 60) return `${mins} min`
		return `${Math.floor(mins / 60)} h ${String(mins % 60).padStart(2, "0")}`
	}

	if (shape === "ago") {
		const s = Math.max(0, Math.round(Number(seconds) || 0))
		if (s < MINUTE) return "just now"
		if (s < HOUR) {
			const m = Math.round(s / MINUTE)
			return m === 1 ? "1 minute ago" : `${m} minutes ago`
		}
		if (s < DAY) {
			const h = Math.round(s / HOUR)
			return h === 1 ? "1 hour ago" : `${h} hours ago`
		}
		const d = Math.round(s / DAY)
		return d === 1 ? "1 day ago" : `${d} days ago`
	}

	// "words" — the default, and the shape the two near-twins used to spell apart.
	const raw = Number(seconds) || 0
	const total = Math.max(0, rounding === "round" ? Math.round(raw) : Math.floor(raw))
	if (!total) return zero
	if (total < MINUTE) return `${total}s`
	if (total < HOUR) {
		const m = Math.floor(total / MINUTE)
		return least === "s" && total % MINUTE ? `${m}m ${total % MINUTE}s` : `${m}m`
	}
	const h = Math.floor(total / HOUR)
	const m = Math.floor((total % HOUR) / MINUTE)
	return m ? `${h}h ${m}m` : `${h}h`
}

// ── the named doors, one per surface's shape ─────────────────────────────

/** **A standalone length** — `1:05`, `1:02:03`, the player's shape with no
 *  playhead beside it (a gallery tile, a card, a row's own length). It
 *  **rounds**, because "how long is this" is a measurement. A number a player
 *  reads is never this one: `played_pretty`, below. */
export const duration_pretty = (seconds) => seconds_said(seconds, "clock", { rounding: "round" })

/** **The played second is the one that has passed** — `m:ss`, **floored**: the
 *  playhead and the total beside it both floor, so the two can never say a
 *  different second for one sound (`Player.svelte`'s strip, `@comps/SoundPill`,
 *  rilti's bar, `cue.js::clock` on the room's rows — `docs/vidni.md` §7.7's
 *  echo). `duration_pretty` rounds, which is right only where no head stands
 *  beside the number; beside one it lies by up to a second. A second that has
 *  not elapsed is a lie, and so is a total rounded past the head's own reading:
 *  not a number, less than nothing, or a length nobody knows is `undefined`. */
export const played_pretty = (seconds) =>
	seconds_said(Number(seconds) || 0, "clock", { rounding: "floor" })

/** **The player's own clock**: what has played, and how long the whole thing is
 *  — `0:07 / 0:44` (`Player.svelte`), both halves through `played_pretty`, so
 *  the pair floors together. A length nobody knows yet is the clock alone
 *  (`0:07`), never a `0:00` that reads as "nothing". Pure, so `media.test.js`
 *  holds it. */
export function time_readout(at, duration) {
	const now = played_pretty(at) ?? "0:00"
	const all = played_pretty(duration)
	return all ? `${now} / ${all}` : now
}

/** **The largest unit, spaced** — `30 s`, `1 h`, `2 d` — for a label beside a
 *  named quantity (an invite's `expires in 2 d`, a node's `uptime 3 h`:
 *  `auth/*.svelte`, `samn/NodeDetails.svelte`, `chunk/pages/Alarms.svelte`).
 *  `precision` is the caller's fractional digits; the M/Y under-ten rule is the
 *  house's own (`utils.js::fraction_digits_chunk`, `fraction_digits_samn` read
 *  the same table). Zero and nothing are `undefined` — a caller that needs a
 *  word wraps it (`Desk.svelte`'s "moments"). */
export const second_to_pretty = (seconds, precision = 0) =>
	seconds_said(seconds, "units", { precision })

/** **A shelf's words** — `<1 min`, `34 min`, `1 h 12`; `""` for nothing
 *  measured, so a card prints no clock at all rather than `0 min`. Minutes,
 *  never seconds: a track's clock is `duration_pretty`'s (`4:21`), and an
 *  album's length is a count of records, not a place in one. Under a minute is
 *  `<1 min` (audit row 10). */
export const time_said = (secs) => seconds_said(secs, "minutes")

/** **An ingest estimate** — `45s`, `4m`, `1h 2m`; `0s` for nothing at all. It
 *  **floors** (an estimate must not promise more than the box has) and drops
 *  the seconds once a minute is said (`1m`, never `1m 20s`). */
export const duration_word = (secs) =>
	seconds_said(secs, "words", { rounding: "floor", least: "m", zero: "0s" })

/** **A turn's length, as the strip says it** — `12s`, `1m 20s`, `1h 4m`; `""`
 *  for nothing, because a turn with no length to tell says no number rather
 *  than a false one. It **rounds** (a turn that took 59.9 s took a minute) and
 *  keeps the seconds under a minute (`1m 20s`). */
export const spent_text = (seconds) =>
	seconds_said(seconds, "words", { rounding: "round", least: "s", zero: "" })

/** **A row's relative reading** — `just now`, `3 minutes ago`, `2 hours ago`,
 *  `4 days ago` (`librarian.js::progress_line`). The only shape that says
 *  *when*, not *how long*: its zero is a word, not a number. */
export const ago = (secs) => seconds_said(secs, "ago")
