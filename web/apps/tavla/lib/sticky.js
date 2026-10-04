/**
 * **The log's sticky day label, as a rule** (`Log.svelte` draws it).
 *
 * The label a scrolling log wears at its top is the same rule the day labels
 * stand by (`lib/time.js::day_label`) read for **the message at the top edge**
 * (the owner's ruling, 2026-09-28): the label is said once per day, and while a
 * hand scrolls back the day it is looking at sticks to the log's top instead of
 * scrolling away. One rule, two standees — this module owns only *which
 * message* the edge names; the words are `day_label`'s and the drawing is the
 * view's.
 *
 * `STICKY_MS` is the owner's own number: the label stands while the log
 * scrolls and is retired five seconds after the last scroll (`Log.svelte`'s
 * `setTimeout`, its one reader).
 */

/** Seconds the sticky stands after the last scroll (the owner's number). */
export const STICKY_MS = 5000

/**
 * The index of the message the log's top edge cuts: the first box whose bottom
 * edge is below `top` — the message the eye lands on at the log's visible top.
 * `-1` for an empty log.
 *
 * `boxes` is the log's own order (`[{top, bottom}]`, viewport coordinates) and
 * `top` the log's top edge, so the caller reads the layout once; nothing here
 * touches the DOM.
 */
export function edge_index(boxes, top) {
	const at = (Array.isArray(boxes) ? boxes : []).findIndex((b) => b.bottom > top)
	return at
}

/**
 * **The rows the edge may name** — the ones the log draws with a day of their
 * own (`data-at`, a node's `at`). A row without an instant is not a boundary of
 * anything: the error line is not a message at all, and a message the device
 * still owes is one *said now*, where `edge_at`'s own `now` fallback would read
 * it as today for a conversation that is not (R35's last sentence,
 * `.mush/scratch/tavla_recon.md`). What is left is the last **dated** message the
 * top edge cuts.
 */
export const dated = (boxes = []) =>
	(Array.isArray(boxes) ? boxes : []).filter((b) => b?.at > 0)

/**
 * The instant the sticky stands for: the top-edge message's own `at`, or `now`
 * where it has none — a message the device still owes has no `at` yet, and it
 * is a message said now. `0` when the log is empty (the caller draws nothing).
 *
 * **A caller names the rows it means** (`dated`): the log hands in its own dated
 * messages, so the day named is one the reader can see, and this fallback is
 * what a caller that deliberately includes an owed row gets.
 */
export function edge_at(boxes, top, now = Math.floor(Date.now() / 1000)) {
	const i = edge_index(boxes, top)
	if (i < 0) return 0
	return boxes[i].at > 0 ? boxes[i].at : now
}
