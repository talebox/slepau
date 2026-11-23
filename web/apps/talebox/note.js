/**
 * **A note on the wall** (`docs/vidni.md` §7.12) — the two numbers a room's note
 * needs and no component may invent: how tall a body is against the room it
 * must fit, and how long a slow scroll of it takes.
 *
 * The owner, 2026-11-26: *"additionally what if a chunk overflows the container
 * of what's visible in the screen what then?"* — answer: *"slow scroll sure"*.
 * So a note taller than the room **scrolls itself at a reading rate and holds
 * at the end**, and a shorter one sits centred. `Note.svelte` owns the element
 * and the frames; these are the arithmetic and nothing else (`note.test.js`).
 */

/** **The reading rate a room's note scrolls at**, px/s. A room's body is set at
 *  a fixed reading size (`Note.svelte`: 1.6rem, a ~38px line), and a line of
 *  prose every second or so is a pace a person can follow from a sofa without
 *  being asked to read faster than they would sit down to. Slower and a long
 *  note is a still picture; faster and it is a teleprompter. */
export const READING_PX_S = 32

/**
 * **Does this note fit the room, and how long is its crawl?** `content` is the
 * body's own height, `room` the box it is drawn in, both in CSS px. A body that
 * fits — or exactly fills — does not scroll; a taller one moves `distance` px at
 * `rate`, which is `distance / rate` seconds and then stops at its last line.
 */
export function scroll_of({ content = 0, room = 0, rate = READING_PX_S } = {}) {
	const content_px = Math.max(0, Number(content) || 0)
	const room_px = Math.max(0, Number(room) || 0)
	const distance = Math.max(0, Math.round(content_px - room_px))
	if (!distance) return { scroll: false, distance: 0, ms: 0 }
	const speed = Number(rate) > 0 ? Number(rate) : READING_PX_S
	return { scroll: true, distance, ms: Math.round((distance / speed) * 1000) }
}

/**
 * **How far down the note should be, `elapsed` ms into its crawl** — clamped to
 * `distance`, so a timer that fires a frame late holds at the end rather than
 * running past it. Pure, so the "moves down over time and stops" half is a cell
 * too; `Note.svelte` only writes the answer onto the element.
 */
export function crawl_at(plan, elapsed = 0) {
	if (!plan?.scroll) return 0
	const ms = Math.max(1, Number(plan.ms) || 0)
	const t = Math.max(0, Number(elapsed) || 0)
	return Math.min(plan.distance, (plan.distance * t) / ms)
}
