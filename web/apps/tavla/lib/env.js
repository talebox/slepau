// The platform facts, one file: **what shape this device is**, and **what key
// sends**. Both are `matchMedia` questions asked once, beside each other, so
// the island never grows a second copy of either.
import { readable } from "svelte/store"

/**
 * **The one predicate the island's shape turns on** (the owner's ruling,
 * 2026-09-27): *touch decides everything; width decides nothing*. A **coarse
 * pointer is a phone** — the list is home, a tap enters the chat, a back mark
 * returns, and the switcher sits at the list's floor — and a **fine pointer is
 * a desk at every width**: the drawer is a column beside the chat with the
 * switcher at its top, at 1280px and at 600px alike. Nothing about the shape
 * is asked of the window.
 *
 * It is a **store**, not a constant, so a pointer that changes under a running
 * island (a mouse plugged into a touchscreen, a keyboard cover folded on)
 * re-shapes it without a reload — one subscription, read by `App.svelte`, the
 * drawer, the header and (as `@media (pointer: coarse)`, the same axis in CSS)
 * the sheet. `store/room.js` asks it before writing the phone's history entry.
 */
export const COARSE = "(pointer: coarse)"

export const phone = readable(false, (set) => {
	const mq = typeof window !== "undefined" ? window.matchMedia?.(COARSE) : null
	if (!mq) return () => {}
	set(mq.matches)
	const on = (e) => set(e.matches)
	mq.addEventListener?.("change", on)
	return () => mq.removeEventListener?.("change", on)
})

/**
 * The **keyboard's** own fact, and a different question: touch keyboards can't
 * Shift+Enter, so there Enter inserts a newline and sending happens via the
 * visible Send button (standard chat-app UX). Narrower than `phone` on
 * purpose — a touchscreen with a mouse attached can spell Shift+Enter — and
 * read at module load, the way a keyboard is. `env.test.js` holds it; the two
 * keyboards are two imports (a query makes a second module instance).
 */
export const touch = window.matchMedia("(hover: none) and (pointer: coarse)").matches

/** Does this key stroke send a message? Enter does, and Shift+Enter is the
 *  platform's own newline — which a touch keyboard cannot spell, so there
 *  Enter inserts a newline and the visible Send button is the send. One rule
 *  for the composer and for the message's own edit box (`Composer.svelte`,
 *  `UserMessage.svelte`). */
export const sends_on_enter = (e) => e.key === "Enter" && !e.shiftKey && !touch
