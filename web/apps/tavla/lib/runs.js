/**
 * **Runs of one voice** — who spoke a message, and where a name is owed.
 *
 * A room's name belongs to what a person said, and one name per run is where
 * it reads: a name over every bubble is the redundant line it was meant to
 * replace (`docs/tavla.md` §0). The role stays *in* the word, so an assistant
 * called anna does not fold into anna's run — two voices, one column.
 *
 * Pure, so `runs.test.js` holds it without a browser (the log hands the list
 * in, `AssistantMessage.svelte`/`UserMessage.svelte` draw the answer).
 */

/** Who spoke a message, as the view shapes it: a person's line carries the
 *  author, the box's own carries a name and no author. The role stays in the
 *  word so a box *called* anna does not fold into anna's run. */
export const speaker_of = (m) =>
	`${m?.role}:${m?.role === "assistant" ? (m.name ?? "") : (m.author ?? m.name ?? "")}`

/** Is this message the head of its speaker's run? The first message of a log
 *  is always a head; after it, a speaker change opens the next run. */
export const is_run_head = (list, i) => i === 0 || speaker_of(list[i - 1]) !== speaker_of(list[i])
