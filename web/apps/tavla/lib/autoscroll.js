/**
 * Svelte action: the log's own scrolling — **arriving** at a chat, **following**
 * one, and **standing parked** on a window's address. They are three acts, and
 * the difference is the whole file (the owner's report, 2026-10-03: *why do
 * chats scroll all the way to the bottom instead of just loading at the bottom
 * automatically when opened*).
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
 *   - **Parked** — the reader is standing on a **window's address**: the store's
 *     `store/views.js::anchor` is a node key, not null, so the drawn list is a
 *     bounded page around that key in old history rather than the tail
 *     (`store/views.js::drawn`). Then this action does **nothing**: no placement,
 *     no ease, no frame on a growth — a turn starting does not drag the reader to
 *     a tail that is not even drawn — and no scroll of the log is read as a hand,
 *     because while parked **every** scroll of the log is a programmatic one (a
 *     jump's landing, a page swap, an anchor restore, the prepend compensation
 *     below). Entering a window ends the arriving and drops the tail; leaving it
 *     (`store/views.js::close_window`) is the reader asking for the newest, so the
 *     log lands at its tail and is an arriving again — the newest page is on
 *     screen and everything of it is still to come.
 *
 * **A prepend is the one scroll parked cannot do without help**: the log's own
 * `overflow-anchor: none` is deliberate (`index.scss` — the streaming `{@html}`
 * re-renders destroy the browser's anchor node), so a page of old history landing
 * *above* the eye would leave the eye on a row it never chose. `hold_place` reads
 * where the first drawn row stands before the page above is asked for, and
 * `resume_place` writes the log's own scroll back to it once the new slice has
 * drawn — the row is where the reader left it, and the log never moved. Growing
 * the page *downward* is the same arithmetic the other way (`park_shift` is
 * signed): the rows the page drops from above the eye leave, the scroll follows
 * them, and the row held is still where it stood.
 *
 * DOM growth is observed directly — a MutationObserver for streaming re-renders
 * and chart inlining, plus capture-phase load events for images (charts,
 * gen_image) that finish loading after the DOM update that inserted them — so the
 * component needs no afterUpdate/on:load plumbing.
 *
 * Following is re-asserted on content growth (`kick`) when the viewport is near
 * the bottom, so image loads and chart inlining that jump scrollHeight don't lose
 * the tail. A new turn (busy false→true) re-sticks a log that is not parked. **A
 * hand on the log ends the arriving** (`taken`): whatever the opening wanted, the
 * reader's own scroll wins, and from then on the log is followed like any other.
 *
 * One programmatic scroll is neither the window's nor a hand's: **a jump's own
 * beat** (`lib/jump.js::jumping`), marked on the log for the span its landing
 * takes. A jump scrolls its target into view *before* the window around it has
 * arrived, so it can clamp `scrollTop` on a log that is still the tail's, and a
 * scroll back with no hand in it is the one thing the tail's own rules would read
 * wrong. Inside that beat this action is as still as it is while parked.
 *
 * **The soft keyboard is the same shape, and it is layout, not a hand.** A field
 * taking focus pads the activity by the IME inset (`MainActivity.kt`,
 * `adjustResize`), so the pane and the log shrink and the browser raises the log
 * to bring the field into view — a scroll event with no reader in it. The log
 * records whether the reader was pinned before the change and, on
 * `visualViewport.resize` (and the composer's own focus/blur, `Composer.svelte`),
 * re-pins them (`keep_tail`); while the keyboard's window is open (`mark_keyboard`,
 * [`KEYBOARD_MS`]) a scroll of the log is as little a hand as a jump's landing.
 * The old near-the-bottom net alone (`kick`'s 60px) is the wrong question here:
 * after a ~300px keyboard the distance *is* the keyboard's height.
 *
 * Usage: use:autoscroll={{ busy, id, parked }} — `busy` follows a turn, `id`
 * arrives in a chat, `parked` stands still on a window's address. `parked` is
 * false unless the log windows its read, so a log that does not is today's log.
 */
import { jumping } from "./jump.js"

/** How long the arriving keeps placing the tail after the chat's last growth
 *  (the owner's own kind of number, like `lib/sticky.js::STICKY_MS`): long enough
 *  for the images of a page to land, short enough that a chat is not still
 *  arranging itself under a reader who has started to read it. */
export const SETTLE_MS = 600

/** The window event the composer announces the keyboard on (`Composer.svelte`):
 *  the draft's field took focus or let it go. It is a *layout* change — the
 *  keyboard is opening or closing — and the log listens, then keeps the tail of
 *  a reader who was pinned (`keep_tail`). */
export const KEYBOARD = "tavla:keyboard"

/** How long a keyboard change's own window lasts: long enough for the inset to
 *  animate and the browser to bring the field into view, short enough that the
 *  reader's next deliberate scroll is a hand again. */
export const KEYBOARD_MS = 700

/** How near the tail a viewport change still counts as "at" it, for a reader who
 *  was *not* already pinned. The same 60px `kick`'s near-the-bottom test uses. */
export const NEAR = 60

/** Mark the log inside the keyboard's own beat, `jumping`'s shape (`lib/jump.js`):
 *  from now until `ms` later a scroll of it is the browser's own layout, never a
 *  hand. Total — a node with no `dataset` (a stub from a cell) is not one. */
export function mark_keyboard(node, ms = KEYBOARD_MS, now = Date.now()) {
	if (!node?.dataset) return
	node.dataset.keyboard = String(now + ms)
}

/** Is this log inside the keyboard's beat? A value in the past is not one, so
 *  the marker is an instant, not a flag, and never has to be cleared. Total. */
export const in_keyboard = (node, now = Date.now()) => Number(node?.dataset?.keyboard || 0) > now

/**
 * **Keep the tail across a layout change** — the keyboard opening or closing, the
 * field taking or losing focus, the viewport resizing. `stick` is whether the
 * reader was pinned at the tail *before* the change; `distance` is how far the
 * tail is *after* it; `after` is whether the log was already inside the
 * keyboard's own window (`in_keyboard`) when the change arrived. A reader who was
 * pinned is kept **however far the layout moved them** — the keyboard's inset *is*
 * the distance, which is exactly why the near-the-bottom test alone (`kick`'s 60)
 * reads them as having scrolled away. A reader who was not pinned is kept only
 * when the change landed inside the window and barely moved the tail: the browser
 * bringing the field into view is *their* viewport moving, not the tail.
 */
export function keep_tail({ stick = false, distance = Infinity, after = false } = {}) {
	if (stick) return true
	return !!after && distance < NEAR
}

/**
 * **The prepend's own arithmetic**, and pure: the `scrollTop` that keeps a row
 * where the eye left it when the content *above* it changed height. `before` is
 * where the row stood, `after` where it stands now — both the row's top edge in
 * scroll pixels, the number `hold_place` hands over — so the content above grew
 * by `after - before` and the log's own scroll grows by the same. Clamped at 0:
 * there is no scroll above the top of a log.
 *
 * Nothing here guesses that the browser would have done it: `overflow-anchor:
 * none` (`index.scss`) is deliberate, so this *is* the log holding its place.
 */
export function park_shift(scroll_top, before, after) {
	return Math.max(0, scroll_top + after - before)
}

/**
 * Where a row stands in the log's **content**: its top edge in scroll pixels —
 * the row's viewport top less the log's own, plus the log's `scrollTop` — so the
 * number is the same wherever the log happens to be scrolled. `null` when the row
 * is not drawn: the window does not hold its key (the `.msg[data-node="<key>"]`
 * spelling `lib/jump.js::to_node` queries by). Private: the two calls the
 * component makes are `hold_place` and `resume_place`.
 */
function place_of(node, key) {
	const el = node.querySelector?.(`.msg[data-node="${key}"]`)
	if (!el) return null
	return el.getBoundingClientRect().top - node.getBoundingClientRect().top + node.scrollTop
}

/**
 * Remember where `key` stands, so a re-slice can put it back: `{key, top}` — or
 * `null` when the row is not drawn, which is a hold with nothing to hold.
 *
 * `Log.svelte` calls this on the first key of the drawn list *before* it asks the
 * box for the page above (`store/views.js`), and hands the answer to
 * `resume_place` once the new slice has drawn.
 */
export function hold_place(node, key) {
	const top = place_of(node, key)
	if (top === null) return null
	return { key, top }
}

/**
 * Put the held row back where it stood: writes `node.scrollTop =
 * park_shift(node.scrollTop, held.top, <where it stands now>)` and answers true.
 *
 * Answers **false, and writes nothing**, when the row is not drawn yet — the new
 * slice has not been rendered, so there is no place to read and no honest scroll
 * to write; the caller retries across a frame or two until it answers true. A
 * `null` hold (`hold_place` found nothing to hold) is the same false.
 */
export function resume_place(node, held) {
	if (!held) return false
	const at = place_of(node, held.key)
	if (at === null) return false
	node.scrollTop = park_shift(node.scrollTop, held.top, at)
	return true
}

export function autoscroll(node, state) {
	let { busy, id, parked = false } = state
	/** Following: is the tail ours to keep? A log that mounts parked — an anchor
	 *  restored on a reload — is not: its place is the window's, not the tail's. */
	let stick = !parked
	/** Arriving: the chat on screen is new to us, so place its tail on every
	 *  growth until it settles, a hand takes it, or a turn starts. Never while
	 *  parked: a window's page is not a chat opening. */
	let arriving = !parked
	let settle_timer = null
	/** The last write of ours, so the scroll handler can tell it from a hand's. */
	let auto_top = -1
	let raf = null
	/** the ease's burn (`Machine.svelte:433`): one quiet interval between lines */
	let burnt = 0
	let said = -Infinity
	const BURN_QUIET_MS = 5000

	/** The tail, **placed** — no frames, no easing: where a chat is when it opens. */
	const to_tail = () => {
		node.scrollTop = Math.max(node.scrollHeight - node.clientHeight, 0)
		auto_top = node.scrollTop
	}

	const follow = () => {
		raf = null
		let more = false
		try {
			if (!stick) {
				burnt = 0
				return
			}
			const target = node.scrollHeight - node.clientHeight
			const dist = target - node.scrollTop
			if (dist > 0) {
				// 25%/frame exponential ease-out; min step so it always lands
				auto_top = Math.min(node.scrollTop + Math.max(dist * 0.25, 2), target)
				node.scrollTop = auto_top
				more = auto_top < target
			}
			burnt = 0
		} catch (e) {
			// **a thrown frame is a bad frame, not the end of the ease** —
			// `Machine.svelte:433`'s shape: the tail is still owed, so ask again next
			// frame; the burn is said with its stack and then throttled.
			more = stick
			const now = performance.now()
			if (now - said >= BURN_QUIET_MS) {
				said = now
				console.error(`the log's scroll threw (${++burnt} in a row); still following`, e)
			} else burnt++
		} finally {
			if (more) raf = requestAnimationFrame(follow)
		}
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
		// **Parked, or inside a jump's beat** (`lib/jump.js::jumping`): nothing moves
		// the log. While parked the growth is the window's own page landing under the
		// reader's eye — and the tail is not drawn at all, so placing it would be a
		// reader dragged out of the history by a token in a chat they are not
		// reading.
		if (parked || jumping(node)) return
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

	/** A layout change — the keyboard opening or closing, the viewport shrinking,
	 *  the field taking focus. Never a hand: the browser's own scroll while it
	 *  brings the field into view is marked (below), and a reader who was pinned
	 *  keeps the tail, whatever the keyboard's inset did to the distance. */
	const relayout = () => {
		// Read the window *before* this change extends it: `after` says the change
		// arrived inside the keyboard's own span (a resize following a focus), not
		// that this call will open one.
		const after = in_keyboard(node)
		mark_keyboard(node)
		const distance = node.scrollHeight - node.scrollTop - node.clientHeight
		if (!keep_tail({ stick, distance, after })) return
		stick = true
		kick()
	}

	const on_scroll = () => {
		// **Parked, inside a jump's beat, or inside the keyboard's own window**: the
		// scroll is not a hand. The first two are programmatic by construction; the
		// third is the browser's bring-the-field-into-view as the IME pads the
		// activity (`MainActivity.kt`), which would otherwise drop `stick` while the
		// tail is exactly where the reader left it.
		if (parked || jumping(node) || in_keyboard(node)) return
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

	// The composer's field: focus and blur are the keyboard opening and closing,
	// and the log answers them like any other layout change.
	const on_keyboard_event = () => relayout()
	globalThis.addEventListener?.(KEYBOARD, on_keyboard_event)
	// And the viewport itself — the IME inset, an orientation change — which is
	// the same layout change however the browser chose to report it.
	const viewport = globalThis.visualViewport
	viewport?.addEventListener("resize", relayout)
	// The log's own box changing *is* a layout change: route it through the same
	// rule, so a shrink the keyboard caused keeps a pinned reader at the tail.
	const resize_observer = new ResizeObserver(relayout)
	resize_observer.observe(node)

	// The log is on screen with whatever it has, and it opens at its tail: the
	// mount itself is an arriving (a chat opened cold has its transcript still to
	// come, and the observer places the tail again for every page of it). **A log
	// that mounts parked is the one exception**: the address it is standing on is
	// the window's, and the restore — not this — is what puts it there.
	if (!parked) to_tail()

	return {
		update(next) {
			const starting = next.busy && !busy
			const switched = next.id !== id
			// A `parked` that is not passed is not a change: a caller that does not
			// window the log says nothing about windows, and stays at its tail.
			const park = next.parked ?? parked
			busy = next.busy
			id = next.id
			// **Another chat**: the log on screen is not the log that was there, so
			// this is an arriving again — placed now, and again for everything of the
			// new chat's that is still coming. It wins over parked: the store drops the
			// window when the chat changes (`store/views.js::anchor`), so a chat being
			// entered lands at its tail.
			if (switched) {
				parked = false
				arriving = true
				stick = true
				to_tail()
			} else if (park && !parked) {
				// **A window opened**: the arriving is over — the page around the
				// address is what is on screen, and it is not a chat opening — and the
				// tail is not ours. Whatever scrolled the log here (the anchor restore,
				// the jump) is not a hand, and nothing below moves it again.
				parked = true
				arriving = false
				stick = false
				if (settle_timer) {
					clearTimeout(settle_timer)
					settle_timer = null
				}
			} else if (!park && parked) {
				// **The window closed** (`store/views.js::close_window`): the reader asked
				// for the newest, so the log lands at its tail — the same arriving an
				// opened chat is, growth by growth, until the newest page has settled.
				parked = false
				arriving = true
				stick = true
				to_tail()
			}
			// A new turn in the same chat — always follow, even if stick was lost
			// after the previous turn ended. The ease, never the placement: a stream
			// is what the ease is for. Not while parked: a turn in the chat a reader is
			// reading history in is not theirs to be dragged out of.
			if (starting && !parked) {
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
			globalThis.removeEventListener?.(KEYBOARD, on_keyboard_event)
			viewport?.removeEventListener("resize", relayout)
			node.removeEventListener("scroll", on_scroll)
			node.removeEventListener("load", kick, true)
			node.removeEventListener("wheel", taken)
			node.removeEventListener("touchstart", taken)
			node.removeEventListener("pointerdown", taken)
		},
	}
}
