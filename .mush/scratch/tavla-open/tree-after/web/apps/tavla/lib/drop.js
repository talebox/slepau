/**
 * **Files arriving by drag** — a counted drag, and the action that watches it.
 *
 * The drop target is the whole chat (`main.tavla`), and what it does with the
 * files is the tray's (`lib/attach.js`); this file is only *when* they arrive.
 * A drag is counted, not a bool: it ends with a drop, a leave **or** Escape,
 * and every enter has its leave — a bool told "still over" would stick the
 * veil on the screen after a hand that left the window.
 *
 * The veil itself is drawn by the app (it is app markup, not a rule); the
 * action tells the count, the app asks `> 0`.
 */

/** Is this drag carrying files? A drag can carry anything the page will drop —
 *  text, a URL — and only a file drag is the tray's business. */
export const holds_files = (dt) => [...(dt?.types || [])].includes("Files")

/**
 * `use:dropzone={{ on_files(files), on_drag(count) }}` — `on_files` gets what
 * was dropped (a `FileList`), `on_drag` the count after every change.
 */
export function dropzone(node, params = {}) {
	let api = params
	/** How many drags stand over the chat: entering a child adds, leaving one
	 *  takes one back, and a hand that left the window takes them all. */
	let dragging = 0

	const say = () => api?.on_drag?.(dragging)

	function enter(e) {
		if (!holds_files(e.dataTransfer)) return
		e.preventDefault()
		dragging++
		say()
	}

	function over(e) {
		if (!holds_files(e.dataTransfer)) return
		e.preventDefault()
		e.dataTransfer.dropEffect = "copy"
	}

	function leave(e) {
		// Out of the window with no element taking the drag: the counter can't
		// be trusted any more, so the veil goes rather than sticking.
		if (!e.relatedTarget) dragging = 0
		else if (dragging > 0) dragging--
		say()
	}

	function drop(e) {
		if (!holds_files(e.dataTransfer)) return
		e.preventDefault()
		dragging = 0
		say()
		api?.on_files?.(e.dataTransfer.files)
	}

	node.addEventListener("dragenter", enter)
	node.addEventListener("dragover", over)
	node.addEventListener("dragleave", leave)
	node.addEventListener("drop", drop)
	return {
		update(next) {
			api = next
		},
		destroy() {
			node.removeEventListener("dragenter", enter)
			node.removeEventListener("dragover", over)
			node.removeEventListener("dragleave", leave)
			node.removeEventListener("drop", drop)
		},
	}
}
