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
	const at = boxes.findIndex((b) => b.bottom > top)
	return at
}

/**
 * The instant the sticky stands for: the top-edge message's own `at`, or `now`
 * where it has none — a message the device still owes has no `at` yet, and it
 * is a message said now. `0` when the log is empty (the caller draws nothing).
 */
export function edge_at(boxes, top, now = Math.floor(Date.now() / 1000)) {
	const i = edge_index(boxes, top)
	if (i < 0) return 0
	return boxes[i].at > 0 ? boxes[i].at : now
}
