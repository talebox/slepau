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
export const READING_PX_S = 40

/**
 * **How long a long note rests at each end**, ms (the owner, 2026-11-26: *after
 * it finishes 10s at the bottom should start at the top and after 10s begin
 * scrolling towards the bottom again*). The crawl is a loop now: down, hold at
 * the last line, jump to the top, hold there, down again — a wall that turns
 * itself over rather than a page that stops dead.
 */
export const HOLD_MS = 10_000

/**
 * **Does this note fit the room, and how long is its crawl?** `content` is the
 * body's own height, `room` the box it is drawn in, both in CSS px. A body that
 * fits — or exactly fills — does not scroll; a taller one moves `distance` px at
 * `rate`, which is `distance / rate` seconds; it holds at its last line, jumps
 * to the top, holds there, and goes again (`HOLD_MS`, the owner's 2026-11-26
 * loop).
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
 * **How far down the note should be, `elapsed` ms into its loop** — one cycle is
 * the crawl (`ms`), the hold at the last line (`HOLD_MS`), then the hold at the
 * top (`HOLD_MS`); the jump between them is a cut, not a reverse scroll. Pure,
 * so the loop is a cell (`note.test.js`) and `Note.svelte` only writes the
 * answer onto the element.
 *
 * A plan that does not scroll is at the top whatever the clock says. The arm
 * during the crawl still clamps at `distance`, so a late frame never runs past
 * the last line.
 */
export function crawl_at(plan, elapsed = 0) {
	if (!plan?.scroll) return 0
	const ms = Math.max(1, Number(plan.ms) || 0)
	const cycle = ms + 2 * HOLD_MS
	const t = Math.max(0, Number(elapsed) || 0) % cycle
	if (t < ms) return Math.min(plan.distance, (plan.distance * t) / ms)
	if (t < ms + HOLD_MS) return plan.distance
	return 0
}

/**
 * **Does the crawl run at all?** — the three ways it must not, in one place so
 * the surface and the cells ask the same question: a body that fits has nothing
 * to move; `prefers-reduced-motion` cuts instead of moving; and **a hand on the
 * note owns the scroll** — the owner, 2026-11-28: *"turn off auto scroll on
 * notes when on a touchscreen enabled device and the user is actively
 * controlling the scroll"*. A wall that crawls out from under a finger is a
 * wall that cannot be read.
 */
export function crawling(plan, { still = false, held = false } = {}) {
	return !!plan?.scroll && !still && !held
}
