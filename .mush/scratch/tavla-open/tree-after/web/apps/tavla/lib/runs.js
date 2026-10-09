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
 * in, `AssistantMessage.svelte`/`UserMessage.svelte` draw the answer). A drawn
 * list is a **window** whose top is cut mid-history, so its first row states a
 * clock only where the burst really opens there — the message above it
 * (`above`, `lib/messages.js::predecessor`) is what that question is read
 * against.
 */
import { day_of, time_of } from "./time.js"

/** Who spoke a message, as the view shapes it: a person's line carries the
 *  author, the box's own carries a name and no author. The role stays in the
 *  word so a box *called* anna does not fold into anna's run. */
export const speaker_of = (m) =>
	`${m?.role}:${m?.role === "assistant" ? (m.name ?? "") : (m.author ?? m.name ?? "")}`

/** Is this message the head of its speaker's run? The first message of a log
 *  is always a head; after it, a speaker change opens the next run.
 *
 *  `before` is the message standing above the list being drawn when the list is
 *  a **window** (`lib/messages.js::predecessor`, handed down as
 *  `store/views.js::edges`): the first drawn row is a head only when the box's
 *  own neighbour is another voice, so a window's first row does not wear a name
 *  it did not earn. `null` is "nothing known above" — the log's own first
 *  message, or a window whose predecessor this device does not hold — and then
 *  the row states the name: **a name over a run that continues is redundant,
 *  the run that never says who spoke is the one that is missing a fact.** */
export const is_run_head = (list, i, before = null) =>
	i > 0
		? speaker_of(list[i - 1]) !== speaker_of(list[i])
		: !before || speaker_of(before) !== speaker_of(list[i])

/** **A predecessor nobody can see**: something stands above a window's first
 *  row, but its message (or its `at`) is not held — the box named a key this
 *  device does not have. No row is ever read against it, so the first row it
 *  stands before states no clock: a burst that began off-page is not one this
 *  device can see, and a clock over it would be a claim about a boundary that
 *  is not on screen. */
const UNREAD = Symbol("unread predecessor")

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
 *
 * **`above` is the message standing over the list** (`lib/messages.js::predecessor`,
 * handed down as `store/views.js::edges`: `{key, message}`, the message null
 * where the box named a key this device does not hold). The drawn list is a
 * **window** (`docs/tavla.md` §3) whose top is cut mid-history, so its first row
 * no longer starts the read: the loop is **seeded with what stands above it**
 * instead of with nothing, one reading for the three cases. `null` — nothing
 * stands above (the log's own first message, or a read with no window) — is
 * today's reading exactly: the first row opens a burst as it always has. A
 * predecessor this device holds: the first row states its clock **only where
 * today's own test says a burst opens there** — the voice changed, a minute or
 * more has passed since the predecessor's `at`, or the day turned — because a
 * clock over a burst that began off-page is a claim nobody can check. A
 * predecessor whose `message` or `at` is not known: the first row states
 * **nothing**, and the window's own turns after it open their bursts as usual.
 * (What name such a row wears is `is_run_head`'s own ruling, above — redundant
 * is not the same fault as missing.)
 */
export function time_marks(list = [], now = new Date(), above = null) {
	const out = []
	// The loop is **seeded with the predecessor** rather than with nothing, so a
	// window's first row is read against the message really above it: that
	// message's voice and its `at` are the burst the row may be continuing.
	let prev = null
	let at = 0
	if (above != null) {
		if (above.message?.at > 0) {
			prev = above.message
			at = Number(above.message.at)
		} else {
			// Something stands above that nobody can read: `UNREAD` gates the first
			// row alone (`prev !== UNREAD`), and the rows after it are read against the
			// window's own neighbour — the seed never leaks into a later comparison.
			prev = UNREAD
		}
	}
	;(Array.isArray(list) ? list : []).forEach((msg, i) => {
		const secs = Number(msg?.at) || Math.floor(now.getTime() / 1000)
		const head =
			prev !== UNREAD &&
			(!prev ||
				speaker_of(prev) !== speaker_of(msg) ||
				secs - at >= 60 ||
				day_of(secs) !== day_of(at))
		if (head) out.push({ i, secs, text: time_of(secs) })
		prev = msg
		at = secs
	})
	return out
}
