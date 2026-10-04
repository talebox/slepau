/**
 * **Runs of one voice** — who spoke a message, where a name is owed, and which
 * message states a time.
 *
 * A room's name belongs to what a person said, and one name per run is where
 * it reads: a name over every bubble is the redundant line it was meant to
 * replace (`docs/tavla.md` §0). The role stays *in* the word, so an assistant
 * called anna does not fold into anna's run — two voices, one column.
 *
 * Pure, so `runs.test.js` holds it without a browser (the log hands the list
 * in, `AssistantMessage.svelte`/`UserMessage.svelte` draw the answer).
 */
import { day_of, time_of } from "./time.js"

/** Who spoke a message, as the view shapes it: a person's line carries the
 *  author, the box's own carries a name and no author. The role stays in the
 *  word so a box *called* anna does not fold into anna's run. */
export const speaker_of = (m) =>
	`${m?.role}:${m?.role === "assistant" ? (m.name ?? "") : (m.author ?? m.name ?? "")}`

/** Is this message the head of its speaker's run? The first message of a log
 *  is always a head; after it, a speaker change opens the next run. */
export const is_run_head = (list, i) => i === 0 || speaker_of(list[i - 1]) !== speaker_of(list[i])

/**
 * **Which messages state a time** (the owner's ruling, 2026-09-28): a message's
 * clock is worth saying once, not nine times — so **one clock describes a
 * burst**, a stretch of one voice where every message lands **under a minute**
 * after the one before it. The burst's **first** message states the time (its
 * own), and the rest of it are silent: a quick back-and-forth reads as one
 * number where nine clocks read as a jumble (`docs/ui/plan.md` §The chat's own
 * silence). A burst starts at the first message, and after it wherever **the
 * voice changes**, **a minute or more has passed**, **the calendar day turns**
 * (a clock never describes two days), or the message is one the device still
 * owes — which reads as *now*, the way `day_labels` already reads it.
 *
 * The same shape as `lib/time.js::day_labels`: the indices that state
 * something, with the words to state. The hover's own instant and relative
 * phrase (`MsgSlot.svelte`) are untouched — a message never loses its time, it
 * only stops saying it.
 */
export function time_marks(list = [], now = new Date()) {
	const out = []
	let prev = null
	let at = 0
	;(Array.isArray(list) ? list : []).forEach((msg, i) => {
		const secs = Number(msg?.at) || Math.floor(now.getTime() / 1000)
		const head =
			!prev ||
			speaker_of(prev) !== speaker_of(msg) ||
			secs - at >= 60 ||
			day_of(secs) !== day_of(at)
		if (head) out.push({ i, secs, text: time_of(secs) })
		prev = msg
		at = secs
	})
	return out
}
