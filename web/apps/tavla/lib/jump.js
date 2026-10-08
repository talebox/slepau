/**
 * **The jump** — the one seam between a reply's reference and the message it
 * names.
 *
 * **A node key is a first-class address.** The log renders every message keyed
 * by its `node` (`Log.svelte`'s `{#each}`) and the element it renders for a
 * message carries that key as `data-node` (`UserMessage.svelte` /
 * `AssistantMessage.svelte`), so the target *is* in the DOM while the message
 * is drawn: this finds it by **the key, never `data-at` or the loop's place** —
 * a key survives a re-slice of the list and an index does not — brings it into
 * view and lights it for a beat with **its own light** (`index.scss`,
 * `.msg.jumped` — the class [`LIT`] names, never a copy of the rule): the picked
 * wash means *selected* (a mode, kept until an act lands) and lands on a
 * message's `.band` or `.plate`, which a wordless answer has not and a
 * picture-only message has not either — so a jump's light lands on the **row**,
 * the one landmark every message has (the message's own `<article>`, its clock
 * and name row inside it).
 *
 * **When the log is windowed, this is the one caller that must be able to
 * open a window around the key it is told to land on** — the log is windowed
 * now, and this is where that promise is kept: a key that is not drawn is
 * *asked for* (`open` below, the store's `open_around`), waited for across a
 * frame or a few, and then scrolled to and lit exactly as a drawn one. Every
 * jumper comes through here (the reply bar, `MsgSlot.svelte`, and a message
 * link's landing, `App.svelte`'s `lib/landing.js`), so the window is a change
 * in *this* function and never in the bar — and the bar keeps its own words
 * whatever happens.
 *
 * **It scrolls the element itself into view**, and touches no other scroll: the
 * autoscroll's state (parked at a node, at the tail) is not this seam's to read
 * or move — the target is brought to the eye, and what the log makes of a scroll
 * is the log's own business (one marker, below).
 *
 * **A jump's landing is a scroll no hand made, and the log says so.** The log's
 * sticky day label raises itself on a scroll *back* (`Log.svelte::on_scroll`,
 * `top < last_top`), so a jump up — and the window opening, which can clamp
 * `scrollTop` before the target is even drawn — would raise the label over a
 * reader who touched nothing; the autoscroll would read the same scroll as a
 * hand. So a jump **marks the log it is about to scroll** (`mark_jump`) for the
 * span its own landing takes, *before* the window is asked for: `jumping` is
 * what both readers ask instead of guessing. The marker is deliberately never
 * cleared — it is an instant, not a flag, so a stale value is in the past and
 * reads as nothing (`jumping` answers false).
 *
 * **A key no message stands under does nothing and says nothing.** The target
 * may be absent on purpose — a `gone` bar is not a tap target, and a transcript
 * may not hold the node at all — and this answers `null` without scrolling or
 * lighting anything: it never lands the eye on a *wrong* message to look
 * responsive. What says the target is gone is the bar's own name
 * (`lib/reply.js::REPLY_GONE`), or the store's own sentence where the box
 * refused the page (`store/errors.js`), not a jump to somewhere else.
 *
 * It is browser-only — the DOM it is; the rule it obeys is pinned without one
 * (`reply.test.js`) by handing it a stub root, a stub opener and a stub frame.
 */

/** How long the light stands: a beat — long enough for the eye to land with
 *  the scroll. */
export const LIT_MS = 1200

/** **The class a landing wears** (`index.scss` owns its rule): one name, on the
 *  message's own row, for the span [`LIT_MS`] — a pointer, which is not the
 *  picked wash's *selected* (`lib/selection.js`). A keyed row keeps the class
 *  while the log re-draws it (Svelte's `{#each}` reuses the element of a key it
 *  already has), so a page arriving under the eye does not take the light with
 *  it. */
export const LIT = "jumped"

/** How many frames a window is given to draw before this gives up on it: the
 *  page is merged before `open` answers, so what is waited for is Svelte's own
 *  flush and layout — a frame or two, never a second. */
export const DRAW_FRAMES = 8

/**
 * **Is this log inside a jump's own beat** — a scroll no hand made?
 *
 * `mark_jump` writes the instant the beat ends on the element's `dataset`, so the
 * question is one comparison against the clock and nothing has to be unset: a
 * value in the past is not a jump. Total — a node with no `dataset` (a stub from
 * a cell, a detached element) is not jumping.
 */
export const jumping = (node, now = Date.now()) => Number(node?.dataset?.jump || 0) > now

/**
 * Mark the log this jump is about to scroll: the beat is `ms` — by default
 * `LIT_MS`, the light the jump already stands for, i.e. exactly the span the
 * landing takes, so the log is still and the label still while the eye moves and
 * both are their own selves again when the light goes.
 *
 * Total — no `dataset`, no write (a stub log, or a root whose `.log` is not one).
 * Called by `to_node` below, before `open` is asked.
 */
export function mark_jump(log, ms = LIT_MS, now = Date.now()) {
	if (!log?.dataset) return
	log.dataset.jump = String(now + ms)
}

/** One animation frame, or a timer's beat where there is no frame to wait on
 *  (the node lane's own stand-in). */
const frame = () =>
	new Promise((go) => {
		if (typeof globalThis.requestAnimationFrame === "function")
			globalThis.requestAnimationFrame(() => go())
		else setTimeout(go, 16)
	})

/**
 * Land on the message a node key names: scroll it into view and light it.
 * Answers a promise of the element it found, or `null` when no such message
 * stands — and then nothing is scrolled or lit (a gone target is not tapped, so
 * the bar never asks for one; a stale key the transcript does not hold is
 * answered with silence, never a jump to the wrong message).
 *
 * `open(key)` is how a window is asked for — the store's `open_around`, which
 * answers whether the key is now drawn (`store/views.js::open_window`); the
 * page it asks for is merged before it answers, so what remains is to wait for
 * the drawing. No `open` is the log as it renders today: what is not in the DOM
 * is nowhere to land.
 *
 * `expand(key)` is how the target's own body **takes one step** — the fold lifted
 * by the same tap a reader's first hand makes (`lib/long.js::step_up`, the App's
 * `App.svelte::expand_node`) — and it is asked **before anything is measured or
 * scrolled** (`Clamp.svelte`'s fold, the App's step map): the words a reply quoted
 * may be behind a fold, and landing on a clamped stub is not landing on the words
 * at all. **One step, and never more**: the landing is a screenful of the words
 * rather than the 24rem teaser, and the reader can keep doubling from there — a
 * leap to the whole body would be a step no tap makes, and a reader who wanted all
 * of it can keep tapping. A frame is given to that drawing before the element is
 * measured or scrolled into view — the landing centres on the element, and an
 * element that grows under the hand would be centred on a height it no longer has.
 * No `expand` is a log with nothing to open, and the jump is the jump it always
 * was.
 *
 * **The log is marked for this jump's own beat before the window is asked for**
 * (`mark_jump`): the window opening can itself clamp the log's `scrollTop`, which
 * is the same fake hand as the landing, and it happens first. The log is found by
 * the `.log` class (the log's own element, `Log.svelte`), and a root whose `.log`
 * is a stub without a `dataset` is nothing to mark — never a throw.
 */
export async function to_node(
	key,
	{
		root = globalThis.document,
		lit_ms = LIT_MS,
		open = null,
		expand = null,
		frames = DRAW_FRAMES,
		wait = frame,
	} = {},
) {
	if (!key || !root?.querySelector) return null
	// The log first, before anything else is asked of the root: the beat is what the
	// queries below are *not* a hand in.
	const log_el = root.querySelector?.(".log")
	const find = () => root.querySelector(`.msg[data-node="${key}"]`)
	let el = find()
	// Either road moves the log with no hand in it — the window's own clamp, or the
	// landing — so the beat is marked for both, before either can happen.
	if (el || open) mark_jump(log_el)
	// **The target's own body first** (the App's step map, handed in by the reply
	// bar's row): one step up, so a fold that opens here grows the element the eye is
	// about to be sent to by a screenful rather than the whole body — and the
	// drawing is given a frame, with the growth inside the beat marked above, which
	// is what keeps the log's autoscroll and its sticky out of a layout no hand made.
	if (expand) {
		expand(key)
		await wait()
	}
	if (!el && open && (await open(key))) {
		for (let i = 0; i <= frames && !el; i++) {
			el = find()
			if (!el) await wait()
		}
	}
	if (!el) return null
	// The element's own scroll, never the log's autoscroll state: the seam is
	// independent of what parked the log where it was.
	el.scrollIntoView?.({ block: "center", behavior: "smooth" })
	// **The light is the jump's own** ([`LIT`]): the class, never a copy of its
	// rule, so the island has one light per meaning — a jump means *here*, the
	// picked wash means *selected*, and a message already picked keeps its pick
	// (the two are two facts and can stand together).
	el.classList?.add(LIT)
	setTimeout(() => el.classList?.remove(LIT), lit_ms)
	return el
}
