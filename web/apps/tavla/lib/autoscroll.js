/**
 * Svelte action: smooth stick-to-bottom autoscroll for the chat log.
 *
 * Instead of snapping scrollTop to the bottom on every streamed chunk (which
 * jerks the whole page), a rAF loop eases toward the bottom by a fraction of
 * the remaining distance each frame. Every programmatic write is recorded in
 * auto_top so the scroll handler can tell our own scrolls from user scrolls —
 * that's what lets stickiness survive the animation's intermediate positions
 * (the reason CSS scroll-behavior:smooth couldn't be used).
 *
 * DOM growth is observed directly — a MutationObserver for streaming
 * re-renders and chart inlining, plus capture-phase load events for images
 * (charts, gen_image) that finish loading after the DOM update that inserted
 * them — so the component needs no afterUpdate/on:load plumbing.
 *
 * Stickiness is re-asserted on content growth (kick) when the viewport is
 * near the bottom, so image loads and chart inlining that jump scrollHeight
 * don't lose the tail. A new turn (busy false→true) always re-sticks.
 *
 * Usage: use:autoscroll={{ busy, id }} — `busy` re-sticks on new turns,
 * `id` re-sticks on conversation switches.
 */
export function autoscroll(node, state) {
	let { busy, id } = state
	let stick = true
	let auto_top = -1
	let raf = null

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

	const kick = () => {
		// Content grew (streaming, image load, chart inline, new message).
		// Re-assert stickiness if we're near the bottom — the user didn't
		// scroll away, the viewport just fell behind because content
		// jumped (e.g. an image loaded and pushed everything up).
		if (node.scrollHeight - node.scrollTop - node.clientHeight < 60)
			stick = true
		if (!raf) raf = requestAnimationFrame(follow)
	}

	const on_scroll = () => {
		// Our own rAF writes land exactly on auto_top — ignore them; only user
		// scrolls (wheel, touch, scrollbar, keys) may change stickiness.
		if (Math.abs(node.scrollTop - auto_top) < 1) return
		stick = busy && node.scrollHeight - node.scrollTop - node.clientHeight < 20
		if (stick) kick()
	}

	node.addEventListener("scroll", on_scroll)
	node.addEventListener("load", kick, true)
	const observer = new MutationObserver(kick)
	observer.observe(node, { childList: true, subtree: true, characterData: true })

	// Viewport resize (mobile keyboard show/hide, orientation change) —
	// if the user was at the bottom, keep them there.
	const resize_observer = new ResizeObserver(kick)
	resize_observer.observe(node)

	return {
		update(next) {
			const starting = next.busy && !busy
			const switched = next.id !== id
			busy = next.busy
			id = next.id
			// A new turn or a conversation switch — always follow, even if
			// stick was lost after the previous turn ended.
			if (starting || switched) stick = true
			kick()
		},
		destroy() {
			if (raf) cancelAnimationFrame(raf)
			observer.disconnect()
			resize_observer.disconnect()
			node.removeEventListener("scroll", on_scroll)
			node.removeEventListener("load", kick, true)
		},
	}
}
