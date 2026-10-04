/**
 * **Selection mode** — the finger's acts, as a rule.
 *
 * A desk has a hand: hover finds the gutter `⋯` and a right-click opens the
 * menu. A finger has neither, and the ruling's answer is not a long-press on
 * every message (prose keeps the platform's own long-press — that is the
 * whole of "ii") but a **mode**: `Select messages…` in the header's `⋯` menu
 * turns taps into picks, the header turns into the selection surface (a count
 * and the act marks), and Escape, `✕` or an act that lands leaves it.
 *
 * The rules are here, pure, so they can be tested without a browser: what a
 * tap does to the picked set, what a set can carry, and what leaving answers.
 * `App.svelte` holds the state; `lib/acts.js` owns what a *single* message
 * carries, and this file is the set's own reading of it.
 *
 * **A pick is a key, and the window is an address** (`docs/tavla.md` §3): the log
 * drawing a page around a jump is the same conversation seen elsewhere, so the
 * count is taken over the messages this device **holds**
 * (`lib/messages.js::held_of`), never over the drawn list — and the picks the
 * log is not drawing are said out loud ([`off_screen`], [`count_said`], and the
 * acts that need a row drawn off rather than landed on a message nobody can see).
 */
import { acts_of } from "./acts.js"

/** How the log renders a message (`App.svelte`'s `{#each}` key): the node it
 *  will be saved as, the id a ghost is owed under, or the one live ghost. */
export const key_of = (msg) => msg?.node ?? msg?.client_id ?? "ghost"

/** A tap: pick the message, or put a picked one back. A new list, never the
 *  one handed in — Svelte's reactivity is what draws the header's count. */
export function toggle(keys, key) {
	return keys.includes(key) ? keys.filter((k) => k !== key) : [...keys, key]
}

/** The messages the picked keys name, in the order the list they are read off
 *  holds them: the log's own order for what is drawn, and
 *  `lib/messages.js::held_of`'s for everything this device holds (`App.svelte`
 *  reads the picks off the held list, so a pick outlives a window). */
export function chosen(msgs, keys) {
	return msgs.filter((m) => keys.includes(key_of(m)))
}

/**
 * **The picks nobody can see** — the picked messages the log is not drawing.
 *
 * A pick is a node key, so it survives a page swap; the log drawing a window is
 * an address changing, not the selection shrinking (`App.svelte` counts over the
 * conversation's **held** messages — `lib/messages.js::held_of` — and not over
 * the drawn list, so a pick made before the window moved stays counted). What
 * this answers is the other half of that honesty: how many of the picks are
 * *not* on screen, which the bar says out loud (`count_said`, `Header.svelte`).
 *
 * A pick whose message this device no longer holds is in neither list: there is
 * nothing left to show and nothing to act on, so it is not a pick any more.
 */
export function off_screen(msgs, drawn) {
	const shown = new Set((drawn ?? []).map(key_of))
	return msgs.filter((m) => !shown.has(key_of(m)))
}

/** The words for a message nobody can see: what the bar spells beside the count
 *  and what a drawn-off act says as its `why`. One phrase, two readers — the
 *  same sentence [`count_said`] builds. */
export const OFF_SCREEN = "off-screen"

/**
 * **How the bar says what it holds** — the count, and the picks nobody can see,
 * as one sentence: the numeral's own name (`Header.svelte`'s `aria-label`) and
 * the words the bar spells beside it, in one spelling.
 */
export const count_said = (picked, off) =>
	off ? `${picked} selected, ${off} ${OFF_SCREEN}` : `${picked} selected`

/** **The acts that mean the one I am looking at** (or need it drawn to happen):
 *  Reply points at it, Retry and Send again answer it, Edit opens the editor *in
 *  its own row* (`UserMessage.svelte::editing`, told by `ask_edit`). For a pick
 *  nobody can see they are drawn `off` — `lib/acts.js`'s own rule: a refusal is
 *  drawn off, never dropped, so the bar keeps its shape — with the sentence
 *  below. Copy and Delete are not among them: they are operations on the
 *  message's own facts (its words in the copy, its node on the box) and want no
 *  row. */
const LOOKING = ["reply", "retry", "edit", "again"]

/** What a drawn-off act says instead of happening, where the reason is that the
 *  message is not on screen (a pick that outlived a window). */
export const OFF_SCREEN_WHY = "Not on screen — scroll to it first."

/** What Escape, `✕` and every act that lands answer: selection is off. */
export const leave = () => null

/**
 * The acts a selection carries.
 *
 * **One message is its own message**: the picks carry exactly what that
 * message carries — Copy, and Retry (the box's answer) or Edit (your own
 * words), and Delete where it is yours to drop.
 *
 * **A set carries what every one of its messages can**: Copy where all of
 * them have words, Delete where all of them are the device's to drop. The
 * forks are not a set's — retry and edit are one message's history rewrite,
 * and a set that offered them would have to guess which message. So a mixed
 * selection (somebody else's message among yours) drops Delete rather than
 * quietly deleting what it can: the shape says what will happen.
 *
 * `mine` is the caller's `lib/acts.js::mine_of`, so the rule needs no room
 * and no roster.
 *
 * **`drawn` is what `lib/acts.js` cannot know and this file must**: the log's own
 * list, where the caller has it. A single pick the log is not drawing is a
 * message nobody can see, so the acts that mean *the one I am looking at* are
 * carried `off` instead of carried out — the bar keeps its shape, as it does for
 * a refusal. A caller that cannot say what is drawn leaves it out, and nothing is
 * then claimed to be off-screen.
 */
export function selection_acts(
	msgs,
	{ in_room = false, mine = () => false, busy = false, drawn = null } = {},
) {
	if (!msgs.length) return []
	const each = msgs.map((m) => acts_of(m, { in_room, mine: mine(m), busy }))
	if (msgs.length === 1) {
		// **One message nobody can see carries only what wants no row**: Copy reads
		// its words from the copy and Delete names its node, while the forks are
		// drawn off with the reason.
		if (!drawn || drawn.some((m) => key_of(m) === key_of(msgs[0]))) return each[0]
		return each[0].map((act) =>
			LOOKING.includes(act.id) ? { ...act, off: true, why: act.why || OFF_SCREEN_WHY } : act
		)
	}
	const carries = (id) => each.every((list) => list.some((a) => a.id === id))
	const acts = []
	if (carries("copy"))
		acts.push({
			id: "copy",
			word: "Copy",
			said: "Copy the selected messages",
			off: false,
			why: "",
		})
	if (carries("delete"))
		acts.push({
			id: "delete",
			word: "Delete",
			said: "Delete the selected messages",
			off: false,
			why: "",
		})
	return acts
}
