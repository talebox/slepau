/**
 * Svelte action: the log's own scrolling — **arriving** at a chat, and
 * **following** one. They are two acts, and the difference is the whole file
 * (the owner's report, 2026-10-03: *why do chats scroll all the way to the bottom
 * instead of just loading at the bottom automatically when opened*).
 *
 *   - **Arriving** — a chat is opened, or the chat on screen is exchanged for
 *     another — means **the tail, placed**: `scrollTop` is *set* there, in the
 *     frame the content lands, and set again on every growth until the chat has
 *     settled, because a chat's content keeps arriving after its id does (the
 *     transcript, then every image and chart in it) and each arrival pushes its
 *     tail further down. No ease: an ease from wherever the log happened to be is
 *     a chat that visibly scrolls itself on open, and it *starts* at the previous
 *     chat's position, so a chat whose tail is far below can be left nowhere near
 *     it — the second half of the owner's report (*even the ease doesn't work
 *     when going from milo's conversation to The Quatro groupchat*).
 *   - **Following** — a turn is answering — means an **ease**: instead of snapping
 *     `scrollTop` to the bottom on every streamed chunk (which jerks the whole
 *     page), a rAF loop eases toward the bottom by a fraction of the remaining
 *     distance each frame. Every programmatic write is recorded in `auto_top` so
 *     the scroll handler can tell our own scrolls from the reader's — that is what
 *     lets stickiness survive the animation's intermediate positions (the reason
 *     CSS `scroll-behavior: smooth` couldn't be used).
 *
 * DOM growth is observed directly — a MutationObserver for streaming re-renders
 * and chart inlining, plus capture-phase load events for images (charts,
 * gen_image) that finish loading after the DOM update that inserted them — so the
 * component needs no afterUpdate/on:load plumbing.
 *
 * Following is re-asserted on content growth (`kick`) when the viewport is near
 * the bottom, so image loads and chart inlining that jump scrollHeight don't lose
 * the tail. A new turn (busy false→true) always re-sticks. **A hand on the log
 * ends the arriving** (`taken`): whatever the opening wanted, the reader's own
 * scroll wins, and from then on the log is followed like any other.
 *
 * Usage: use:autoscroll={{ busy, id }} — `busy` follows a turn, `id` arrives in a
 * chat.
 */

/** How long the arriving keeps placing the tail after the chat's last growth
 *  (the owner's own kind of number, like `lib/sticky.js::STICKY_MS`): long enough
 *  for the images of a page to land, short enough that a chat is not still
 *  arranging itself under a reader who has started to read it. */
export const SETTLE_MS = 600

export function autoscroll(node, state) {
	let { busy, id } = state
	/** Following: is the tail ours to keep? */
	let stick = true
	/** Arriving: the chat on screen is new to us, so place its tail on every
	 *  growth until it settles, a hand takes it, or a turn starts. */
	let arriving = true
	let settle_timer = null
	/** The last write of ours, so the scroll handler can tell it from a hand's. */
	let auto_top = -1
	let raf = null

	/** The tail, **placed** — no frames, no easing: where a chat is when it opens. */
	const to_tail = () => {
		node.scrollTop = Math.max(node.scrollHeight - node.clientHeight, 0)
		auto_top = node.scrollTop
	}

	const follow = () => {
		raf = null
		if (!stick) return
		const target = node.scrollHeight - node.clientHeight
		const dist = target - node.scrollTop
		if (dist <= 0) return
		// 25%/frame exponential ease-out; min step so it always lands
		auto_top = Math.min(node.scrollTop + Math.max(dist * 0.25, 2), target)
		node.scrollTop = auto_top
		if (auto_top < target) raf = requestAnimationFrame(follow)
	}

	/** The reader has taken the log: the arriving is over, the following obeys. */
	const taken = () => {
		arriving = false
		if (settle_timer) {
			clearTimeout(settle_timer)
			settle_timer = null
		}
	}

	/** The chat has stopped growing: from here the log is just a log, and the tail
	 *  is kept by the ease's own rules (`kick`'s near-the-bottom test). */
	const settle = () => {
		if (settle_timer) clearTimeout(settle_timer)
		settle_timer = setTimeout(() => {
			settle_timer = null
			arriving = false
		}, SETTLE_MS)
	}

	const kick = () => {
		// **Arriving**: this chat's tail is where it should be read, so place it —
		// and place it again each time the content moves, until it settles. An
		// answer that is **already streaming** is the one thing not placed: its tail
		// moves by itself, and a jump per token is the jerk this file exists to
		// avoid, so the ease follows it from the first token on.
		if (arriving) {
			to_tail()
			if (busy) taken()
			else settle()
			return
		}
		// Content grew (streaming, image load, chart inline, new message).
		// Re-assert stickiness if we're near the bottom — the reader didn't
		// scroll away, the viewport just fell behind because content
		// jumped (e.g. an image loaded and pushed everything up).
		if (node.scrollHeight - node.scrollTop - node.clientHeight < 60)
			stick = true
		if (!raf) raf = requestAnimationFrame(follow)
	}

	const on_scroll = () => {
		// Our own writes land exactly on `auto_top`; a hand's do not. While the chat
		// is still arriving there is nothing to read into a scroll event at all: the
		// content's own movement (a clamp, a re-layout, an image landing) moves it
		// too, and that is not a reader.
		if (arriving) return
		if (Math.abs(node.scrollTop - auto_top) < 1) return
		stick = busy && node.scrollHeight - node.scrollTop - node.clientHeight < 20
		if (stick) kick()
	}

	node.addEventListener("scroll", on_scroll)
	node.addEventListener("load", kick, true)
	// A hand on the log — a wheel, a finger, a scrollbar — takes it from the
	// arriving, whatever the opening was still arranging.
	node.addEventListener("wheel", taken, { passive: true })
	node.addEventListener("touchstart", taken, { passive: true })
	node.addEventListener("pointerdown", taken)
	const observer = new MutationObserver(kick)
	observer.observe(node, { childList: true, subtree: true, characterData: true })

	// Viewport resize (mobile keyboard show/hide, orientation change) —
	// if the reader was at the bottom, keep them there.
	const resize_observer = new ResizeObserver(kick)
	resize_observer.observe(node)

	// The log is on screen with whatever it has, and it opens at its tail: the
	// mount itself is an arriving (a chat opened cold has its transcript still to
	// come, and the observer places the tail again for every page of it).
	to_tail()

	return {
		update(next) {
			const starting = next.busy && !busy
			const switched = next.id !== id
			busy = next.busy
			id = next.id
			// **Another chat**: the log on screen is not the log that was there, so
			// this is an arriving again — placed now, and again for everything of the
			// new chat's that is still coming.
			if (switched) {
				arriving = true
				stick = true
				to_tail()
			}
			// A new turn in the same chat — always follow, even if stick was lost
			// after the previous turn ended. The ease, never the placement: a stream
			// is what the ease is for.
			if (starting) {
				taken()
				stick = true
			}
			kick()
		},
		destroy() {
			if (raf) cancelAnimationFrame(raf)
			if (settle_timer) clearTimeout(settle_timer)
			observer.disconnect()
			resize_observer.disconnect()
			node.removeEventListener("scroll", on_scroll)
			node.removeEventListener("load", kick, true)
			node.removeEventListener("wheel", taken)
			node.removeEventListener("touchstart", taken)
			node.removeEventListener("pointerdown", taken)
		},
	}
}
