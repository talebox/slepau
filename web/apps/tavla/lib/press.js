/**
 * **The press rules** — what a hand on a message opens, and what a tap in
 * selection mode picks. One Svelte action over the message's own `<article>`,
 * so both `UserMessage.svelte` and `AssistantMessage.svelte` attach the same
 * behaviour and neither keeps a copy of it.
 *
 * Three rules, and the ruling that shapes them ("lets do ii"):
 *
 * - **A right-click over selected words is the browser's own** — the one
 *   place a person means *its* menu (Copy of the passage, Search the web for
 *   it, Look up), and the one the app was taking. Nothing is prevented and
 *   the app's menu stands down; the message-wide `Copy` act is a whole-message
 *   copy, so the two Copy verbs never compete for the same gesture.
 *   **Shift+right-click is the browser's too**, everywhere on the message:
 *   undiscoverable insurance, for the day a body of text ends up outside
 *   `PROSE` and this file no longer knows it is prose.
 * - **A plain right-click opens the menu** anywhere else on the message —
 *   prose included: a deliberately opened surface is allowed its words.
 * - **A finger's long-press opens it only where the press is *not* prose** —
 *   a media tile, the bubble's padding, the name row. **The hold is this
 *   file's own clock** (`LONG_PRESS_MS`, the one `long_press` below reads),
 *   never the platform's `contextmenu`, and **the press is classified once,
 *   when the hand goes down**: Android's WebView starts a text selection on a
 *   long press and fires `contextmenu` over selectable text only sometimes, so
 *   a hold that waited for that event was a coin toss — the event sometimes
 *   arrived and took the hold for the app's menu, over the very words the
 *   person was trying to select. Asked at the hand, the answer is the same
 *   every time: over prose the hold is the platform's own and **nothing of
 *   ours runs for the press at all** — no timer, no swallowed event, no
 *   prevented click — so the selection and its copy/speak menu arrive exactly
 *   as they always did; off prose the app's menu opens at the hand, every
 *   time. A finger that *moves* is scrolling or dragging a selection, never
 *   resting, so it stands down the way a tap does, and the drag that selects
 *   words on a phone still selects them. Nothing here takes the selection
 *   away.
 * - **While selection mode is on, a tap picks** — and a *drag* still selects
 *   text: a click that follows a fresh text selection is the drag's own,
 *   never a pick. The next tap (nothing selected at press time) clears the
 *   stale selection and picks.
 *
 * The menu's own state lives in `App.svelte`, keyed by the message's place in
 * the log — this file only says *when* a hand asked.
 *
 * **A long press on a button that has a second verb** is the other hand this
 * file reads (`long_press`, the composer's attach clip): tapped it opens the
 * clip's ordinary door, held it opens the emoji surface on a screen too
 * narrow for a mark of its own (`lib/emoji.js`). Same idiom as `press` — one
 * `use:` action over the surface — and the same instinct: the action decides,
 * so a hold's click cannot also fire the tap's verb.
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

/**
 * **Does this press open the app's menu at all?** — the whole rule, pure, so
 * `press.test.js` holds it without a browser.
 *
 * `selected` is the browser's selection at the moment of the press (the
 * caller reads it off `window`), `pointer` is the press's own kind
 * (`e.pointerType || "mouse"`, so anything but a mouse is a finger here),
 * `prose` is whether the hand went down on words ([`over_prose`]), and `shift`
 * is the modifier's one use here: **a right-click over selected words, or with
 * Shift held, is the browser's menu**, and everything else on the message is
 * the app's. In selection mode (`picking`) the right button is swallowed
 * entirely — the mode owns the message and there is no menu to open.
 *
 * **The one line a finger's hold over prose is decided by** is marked below:
 * there it is the platform's own long-press — selection, and its copy/speak
 * menu — and that is the owner's ruling (2026-11-16) because a phone's text
 * selection is not ours to spend. It is deterministic anyway, not because of
 * this line but because of who asks it and when: `press` asks this rule once,
 * at `pointerdown`, and starts nothing at all when the answer is not the
 * app's (see its `down`). A field is prose here for the same reason a
 * paragraph is: a hold in the message's edit box is the caret's.
 */
export function opens_menu({ picking = false, pointer = "mouse", prose = false, selected = false, shift = false } = {}) {
	if (picking) return "none"
	if (selected || shift) return "native"
	if (pointer !== "mouse" && prose) return "native" // ← a finger's hold over prose: the platform's own
	return "app"
}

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

/** `params`: `{ picking, on_menu({x, y}), on_pick(), delay }` — `delay` is the
 *  hold's clock (default [`LONG_PRESS_MS`]), the same knob `long_press`
 *  carries. */
export function press(node, params) {
	let pointer = "mouse"
	/** Where the hand went down — a click that moved is a drag, not a tap. */
	let down_at = null
	/** Was there a selection when the hand went down? If there was not and
	 *  there is one after, the hand dragged — a text selection, not a pick. */
	let had_selection = false
	/** A finger's hold, running (see the header: the hold is this file's own
	 *  clock, not the platform's `contextmenu`). */
	let hold = null
	/** **Has this finger's press asked for the menu already?** A hold and the
	 *  platform's own `contextmenu` can both land in one press, and `App`'s
	 *  `open_acts` *toggles* — a second ask would shut what the first opened. It
	 *  is also what the click the browser lands on release must not do (a click
	 *  outside the menu puts it away). Only a finger sets it: a mouse has no
	 *  hold beside its event, and keeps the road it always had. */
	let asked = false

	const stop = () => {
		if (hold) clearTimeout(hold)
		hold = null
	}

	const down = (e) => {
		pointer = e.pointerType || "mouse"
		down_at = { x: e.clientX, y: e.clientY }
		had_selection = !!selection_text()
		stop()
		asked = false
		// A mouse keeps the event it always had (`menu` below); **a finger's
		// hold is ours**, because the platform's own is not a fact a phone owes
		// us.
		if (pointer === "mouse") return
		// **The press is classified here, at the hand, and the verdict is the
		// press's for as long as it lasts.** A hold fires 450ms later, by which
		// time the finger may have slid, the target may have been rebuilt under
		// it and `getSelection` may not be committed — a second reading there
		// would be a second flake on top of the one this timer exists to end.
		// And when the rule gives the press to the platform, nothing starts: no
		// timer, so a hold on words cannot be taken from the selection.
		if (opens_menu({ picking: !!params.picking, pointer, prose: over_prose(e.target) }) !== "app") return
		hold = setTimeout(() => {
			hold = null
			// The platform fired its own event first: the press has asked.
			if (asked) return
			asked = true
			params.on_menu({ x: e.clientX, y: e.clientY })
		}, params.delay ?? LONG_PRESS_MS)
	}

	/** **A hand that slid is a hand scrolling or selecting words**, never one
	 *  resting on a message — the same 6px a click calls movement. */
	const move = (e) => {
		if (down_at && Math.hypot(e.clientX - down_at.x, e.clientY - down_at.y) > 6) stop()
	}

	const menu = (e) => {
		const finger = pointer !== "mouse"
		if (finger && asked) {
			// The hold already opened it, and the platform's own menu (where it
			// fires one anyway) is put away rather than toggling ours shut.
			e.preventDefault()
			return
		}
		// This event arrives with its target in hand, so it reads its own — the
		// hold above is the only reader that runs after the hand has gone.
		const asking = opens_menu({
			picking: !!params.picking,
			pointer,
			prose: over_prose(e.target),
			selected: !!selection_text(),
			shift: !!e.shiftKey,
		})
		if (asking === "native") return
		e.preventDefault()
		if (asking !== "app") return
		if (finger) asked = true
		params.on_menu({ x: e.clientX, y: e.clientY })
	}

	const click = (e) => {
		// The release that ends a hold is not a tap: it is a click outside the
		// menu the hold just opened, so it would shut it — and in the mode, it
		// would pick where the person asked for acts.
		if (asked) {
			asked = false
			e.preventDefault()
			e.stopPropagation()
			return
		}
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
	node.addEventListener("pointerup", stop)
	node.addEventListener("pointerleave", stop)
	node.addEventListener("pointercancel", stop)
	node.addEventListener("pointermove", move)
	return {
		update(next) {
			params = next
		},
		destroy() {
			stop()
			node.removeEventListener("click", click, true)
			node.removeEventListener("contextmenu", menu)
			node.removeEventListener("pointerdown", down)
			node.removeEventListener("pointerup", stop)
			node.removeEventListener("pointerleave", stop)
			node.removeEventListener("pointercancel", stop)
			node.removeEventListener("pointermove", move)
		},
	}
}

/** How long a hand may rest before a tap becomes a hold — long enough that a
 *  normal tap never reaches it, short enough that a finger does not wait. */
export const LONG_PRESS_MS = 450

/**
 * **A long press on a button that has a second verb.** The composer's attach
 * clip is its one home: tapped it opens the clip's ordinary door, held it
 * opens the emoji surface on a screen too narrow for a mark of its own
 * (`lib/emoji.js`).
 *
 * A tap and a hold must not both fire, so **this action owns the click**: it
 * calls `on_click` for a tap, `on_press` for a hold that outlasts `delay`
 * (default [`LONG_PRESS_MS`]), and a hold **swallows** the click the browser
 * lands on release — which is the whole reason it is not a second `on:click`
 * beside the first. A hand that lifts, slides off or is cancelled before the
 * delay is a tap that never became a hold: the timer is dropped and the
 * ordinary click is the clip's own.
 *
 * `params`: `{ on_press, on_click, delay }`.
 */
export function long_press(node, params = {}) {
	let timer = null
	let fired = false

	const stop = () => {
		if (timer) clearTimeout(timer)
		timer = null
	}
	const down = (e) => {
		// A right- or middle-click is a menu's, never a hold.
		if (e?.pointerType === "mouse" && e.button != null && e.button !== 0) return
		fired = false
		stop()
		timer = setTimeout(() => {
			timer = null
			fired = true
			params.on_press?.()
		}, params.delay ?? LONG_PRESS_MS)
	}
	const up = () => stop()
	// The platform's own long-press menu/callout is not the answer once the
	// hold was ours — an opened surface is.
	const menu = (e) => {
		if (fired) e.preventDefault?.()
	}
	const click = (e) => {
		if (fired) {
			fired = false
			e.preventDefault?.()
			e.stopPropagation?.()
			return
		}
		params.on_click?.(e)
	}

	node.addEventListener("pointerdown", down)
	node.addEventListener("pointerup", up)
	node.addEventListener("pointerleave", up)
	node.addEventListener("pointercancel", up)
	node.addEventListener("contextmenu", menu)
	node.addEventListener("click", click)
	return {
		update(next) {
			params = next ?? {}
		},
		destroy() {
			stop()
			node.removeEventListener("pointerdown", down)
			node.removeEventListener("pointerup", up)
			node.removeEventListener("pointerleave", up)
			node.removeEventListener("pointercancel", up)
			node.removeEventListener("contextmenu", menu)
			node.removeEventListener("click", click)
		},
	}
}
