/**
 * **The press rules** — what a hand on a message opens, and what a tap in
 * selection mode picks. One Svelte action over the message's own `<article>`,
 * so both `UserMessage.svelte` and `AssistantMessage.svelte` attach the same
 * behaviour and neither keeps a copy of it.
 *
 * Three rules, and the ruling that shapes them ("lets do ii"):
 *
 * - **A right-click opens the menu** anywhere on the message — prose
 *   included: a deliberately opened surface is allowed its words.
 * - **A finger's long-press opens it only where the press is *not* prose** —
 *   a media tile, the bubble's padding, the name row. Over prose the event is
 *   left alone, so the platform's own selection and its copy/speak menu stay
 *   exactly what they were. Nothing here takes the selection away.
 * - **While selection mode is on, a tap picks** — and a *drag* still selects
 *   text: a click that follows a fresh text selection is the drag's own,
 *   never a pick. The next tap (nothing selected at press time) clears the
 *   stale selection and picks.
 *
 * The menu's own state lives in `App.svelte`, keyed by the message's place in
 * the log — this file only says *when* a hand asked.
 */

/** Where a press is prose: the text carriers of a bubble and a markdown
 *  answer, and the fields where a platform long-press belongs. A button is
 *  deliberately absent — a media tile is not prose, and a long-press on it
 *  opens the menu. */
const PROSE = "p, li, blockquote, pre, code, h1, h2, h3, h4, h5, h6, .words, textarea, input, a"

/** Is this press on prose? Pure enough to test with a stub `closest`. */
export function over_prose(target) {
	return !!target?.closest?.(PROSE)
}

const selection_text = () =>
	typeof window === "undefined" ? "" : String(window.getSelection?.() ?? "")

/** Where a menu stands when a button opened it: under the button, at its own
 *  left edge. `App.svelte` clamps it into the window (`clamp_menu`). */
export function anchor_below(el) {
	const r = el?.getBoundingClientRect?.()
	return r ? { x: r.left, y: r.bottom + 4 } : { x: 8, y: 8 }
}

/**
 * …and the clamp, as pure arithmetic: the hand's own point, kept so the box
 * stays in the window — a message at the right edge opens its menu inward
 * rather than off the screen. `rows` is how many items the menu carries, the
 * viewport is handed in, and the margin is the same 8px `anchor_below`
 * answers with when there is nothing to measure.
 *
 * The box's own size is `MsgMenu.svelte`'s (a `min-width: 10rem`, a row
 * ≈2.9rem); the two numbers here (220px, 2.6rem a row) are the ones this rule
 * grew up with in `App.svelte`, moved whole — the geometry is a pass of its
 * own, and nothing on screen changes for the move.
 */
export function clamp_menu(at, rows, vw, vh) {
	return {
		x: Math.max(8, Math.min(at?.x ?? 8, vw - 220)),
		y: Math.max(8, Math.min(at?.y ?? 8, vh - (rows * 2.6 * 16 + 48))),
	}
}

/** `params`: `{ picking, on_menu({x, y}), on_pick() }`. */
export function press(node, params) {
	let pointer = "mouse"
	/** Where the hand went down — a click that moved is a drag, not a tap. */
	let down_at = null
	/** Was there a selection when the hand went down? If there was not and
	 *  there is one after, the hand dragged — a text selection, not a pick. */
	let had_selection = false

	const down = (e) => {
		pointer = e.pointerType || "mouse"
		down_at = { x: e.clientX, y: e.clientY }
		had_selection = !!selection_text()
	}

	const menu = (e) => {
		if (params.picking) {
			e.preventDefault()
			return
		}
		// A finger's long-press over prose is the platform's own.
		if (pointer === "touch" && over_prose(e.target)) return
		e.preventDefault()
		params.on_menu({ x: e.clientX, y: e.clientY })
	}

	const click = (e) => {
		if (!params.picking) return
		// **A hand that moved is a hand selecting words** (or scrolling), never a
		// tap: the browser's own selection is committed on the platform's clock,
		// so a click can land before `getSelection` knows — the movement is the
		// fact that is always there. A leftover selection a plain tap landed on
		// is the second reading of the same rule.
		const moved = down_at && Math.hypot(e.clientX - down_at.x, e.clientY - down_at.y) > 6
		if (moved || (selection_text() && !had_selection)) return
		e.preventDefault()
		e.stopPropagation()
		// A selection left over from an earlier drag: this press was a plain
		// tap, so it drops it rather than picking under words the person
		// highlighted.
		if (selection_text()) window.getSelection()?.removeAllRanges()
		params.on_pick()
	}

	// Capture, so a tap in selection mode picks the message *instead of*
	// whatever stands inside it — a picture's lightbox, a card's link — and
	// not as well as it.
	node.addEventListener("click", click, true)
	node.addEventListener("contextmenu", menu)
	node.addEventListener("pointerdown", down)
	return {
		update(next) {
			params = next
		},
		destroy() {
			node.removeEventListener("click", click, true)
			node.removeEventListener("contextmenu", menu)
			node.removeEventListener("pointerdown", down)
		},
	}
}
