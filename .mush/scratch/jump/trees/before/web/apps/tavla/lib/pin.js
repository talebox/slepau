/**
 * Svelte action: **the drawer's list opens at its floor on a touch device** (the
 * owner's ask, 2026-10-05: *make the most recent chats start at the bottom … I
 * just don't want my finger to hurt every time I want to open my most recent
 * chat*). On a phone the list is drawn oldest first (`lib/rooms.js::thumb_rows`),
 * so the newest chat stands at the content's end; a scroller that opened on the
 * oldest instead would be the very reach the owner is complaining about, made
 * worse. The drawer hands its `nav` here and this places the floor.
 *
 * Three things make it more than one write of `scrollTop`:
 *
 *   - **The rows arrive late.** The drawer mounts on state that can be empty or
 *     stale (`$conversations` is `[]` until the box answers), so the content
 *     grows after the mount: a `MutationObserver` re-places the floor for every
 *     growth until the list has drawn, the way `lib/autoscroll.js` places a
 *     chat's tail for every page of the transcript.
 *   - **A pin that fights a hand is a bug.** The moment the reader scrolls
 *     themselves the pin lets go, and it stays let go for that list: our own
 *     writes are recorded in `auto_top`, so the scroll they raise is not read as
 *     a hand (the same trick `lib/autoscroll.js` uses), and any other scroll
 *     takes the list.
 *   - **A list is a list.** The two tabs draw different standing lists, each
 *     newest at its own floor: `key` names the list on screen, and a new key
 *     opens that list at *its* floor, a hand on the last one forgotten — a tab
 *     switch is a different list opening, not a scroll. But the search's
 *     answers and the group picker are not chats: while they stand (`on` is
 *     false) the pin is off and the nav reads from its top, so a finding reads
 *     from its own first row — the cursor's own top hit (`lib/search.js::step`).
 *
 * Usage: `use:pin={{ on, key }}` — `on` is whether a standing list is drawn on a
 * touch device, `key` whatever tells one standing list from the next.
 */
export function pin(node, state = {}) {
	let { on = false, key = null } = state
	/** The reader has taken this list: the pin is over until a new one opens. */
	let taken = false
	/** The last `scrollTop` we wrote, so the scroll it raises is not a hand. */
	let auto_top = -1

	/** The floor, placed: the content's end, clamped by the browser when short. */
	const to_floor = () => {
		node.scrollTop = Math.max(node.scrollHeight - node.clientHeight, 0)
		auto_top = node.scrollTop
	}

	const hold = () => {
		if (on && !taken) to_floor()
	}

	const on_scroll = () => {
		if (!on || taken) return
		// Our own write lands exactly on `auto_top`; a hand's does not.
		if (Math.abs(node.scrollTop - auto_top) < 1) return
		taken = true
	}

	node.addEventListener("scroll", on_scroll)
	const growth = new MutationObserver(hold)
	growth.observe(node, { childList: true, subtree: true, characterData: true })
	hold()

	return {
		update(next = {}) {
			const was_on = on
			const was_key = key
			on = next.on ?? false
			key = next.key ?? null
			// Another standing list is on screen: it opens at its own floor, and a
			// hand on the one before it does not come along.
			if (key !== was_key) taken = false
			// The standing list stepped aside for something that is not a list of
			// chats: the pin is over, and the nav returns to the top.
			if (!on && was_on) {
				taken = false
				node.scrollTop = 0
			}
			hold()
		},
		destroy() {
			growth.disconnect()
			node.removeEventListener("scroll", on_scroll)
		},
	}
}
