<script>
	/**
	 * **A note on the wall** (`docs/vidni.md` §7.12) — the house renderer's
	 * output, at a room's reading size, fitted or crawling.
	 *
	 * The owner, 2026-11-26: *"when presenting a chunk we shoudln't be presenting
	 * raw markdown but the rendered one (and it should update in real time) like
	 * the preview used to do… additionally what if a chunk overflows the container
	 * of what's visible in the screen what then?"* — *"slow scroll sure"*.
	 *
	 * - **Rendered**: `@utils/formatting::bodyToHtml` — the same house Marked
	 *   instance and the same media substitutions chunk's own preview draws, and
	 *   the same policy (`{@html}` on a note trusted as written; the preview takes
	 *   no second sanitiser either). A body that is literally `## a heading`
	 *   arrives as an `<h2>`, never as those four characters.
	 * - **Live**: the store re-reads the note when `chunks/{id}` pings, and a new
	 *   body is a new `body` prop here — the rendered words change on the wall
	 *   without a recast or a reload.
	 * - **Fitted or crawled** (`./note.js`): the title is pinned and the body
	 *   scrolls itself at `READING_PX_S` when it is taller than the room, then
	 *   holds at its last line, jumps to the top, holds there and goes
	 *   again (`HOLD_MS`). Short notes sit centred. Under
	 *   `prefers-reduced-motion` nothing moves: the note is drawn from its top and
	 *   cut where the room ends (a crawl is an animation, and the cut is this
	 *   house's one answer to one).
	 * - **A hand on the note owns the scroll** (the owner, 2026-11-28: *"turn off
	 *   auto scroll on notes when on a touchscreen enabled device and the user is
	 *   actively controlling the scroll"*): where a finger can be
	 *   (`any-pointer: coarse`) the body is a real scroll box and a finger on it
	 *   stops the crawl at once; the note stays where the person put it, and the
	 *   crawl only comes back after `HOLD_MS` of stillness, **from that line**
	 *   (`crawling`, `take`) — a mouse press never stops it, because a wall with a
	 *   pointer in it is not a touchscreen.
	 */
	import { afterUpdate, onDestroy, onMount } from "svelte"
	import { bodyToHtml } from "@utils/formatting"
	import { crawl_at, crawling, scroll_of, HOLD_MS, READING_PX_S } from "./note.js"

	/** The note's title field (`props.title`) and its body field (`body`). */
	export let title = ""
	export let body = ""
	/** `prefers-reduced-motion: reduce` — the crawl becomes a cut. */
	export let still = false

	/** The scrolling viewport (the room's box) and the body inside it. */
	let box = null
	let prose = null
	let plan = { scroll: false, distance: 0, ms: 0 }
	let shift = 0
	let raf = 0
	let html = ""
	/** **A hand is on the note** — the crawl yields to it (see `take`). */
	let held = false
	/** …and the timer that gives it back (`HOLD_MS` of stillness). */
	let resume = 0
	/** **Is there a finger to be had?** — `any-pointer: coarse`, the same question
	 *  the CSS asks before it lets the body scroll. A wall with a pointer in it is
	 *  not a touchscreen, and a press there must not stop the crawl. */
	let finger = false

	// the house renderer, once per body — the preview's own policy, not a second
	$: html = bodyToHtml(body) ?? ""

	function stop() {
		if (raf) cancelAnimationFrame(raf)
		raf = 0
	}

	/** **A crawl from where the note stands to its new end, and then round
	 *  again.** `shift` is kept across a live edit, so a note that grows continues
	 *  from the line the room was on rather than jumping back to its top. The
	 *  loop is [`crawl_at`]'s: down, hold at the last line (`HOLD_MS`), a cut to
	 *  the top, hold there (`HOLD_MS`), and down again — the owner, 2026-11-26. */
	function crawl() {
		stop()
		if (!crawling(plan, { still, held })) {
			// a body that fits starts at its top, and a cut starts at its top too —
			// but a hand on a scrolling note is left exactly where it is
			if (!held) {
				box.scrollTop = 0
				shift = 0
			}
			return
		}
		// continue from where the wall stands, inside the loop's own clock
		const at = Math.min(shift, plan.distance)
		const offset =
			at >= plan.distance ? plan.ms : Math.round((plan.ms * at) / plan.distance)
		const began = performance.now() - offset
		/** **A frame that throws is a bad frame, not the end of the wall** —
		 *  `Machine.svelte:433`'s shape: the work in a `try`, the next frame owed by
		 *  the `finally`, the burn said with its stack and then throttled. The crawl
		 *  is the note's only motion; a dead one leaves a wall frozen mid-line. */
		let burnt = 0
		const BURN_QUIET_MS = 5000
		let said = -Infinity
		const step = (now) => {
			try {
				const y = crawl_at(plan, now - began)
				shift = y
				box.scrollTop = y
				burnt = 0
			} catch (e) {
				if (now - said >= BURN_QUIET_MS) {
					said = now
					console.error(`the note's crawl threw (${++burnt} in a row); still moving`, e)
				} else burnt++
			} finally {
				// **the loop never stops**: one frame per rAF, like the gear's own clock
				raf = requestAnimationFrame(step)
			}
		}
		raf = requestAnimationFrame(step)
	}

	/** Measure the body against the room, and (re)start only when the answer
	 *  moved — an edit that changes nothing about the fit does not restart it.
	 *
	 *  The measurement is the **box's own scroll extent** (`scrollHeight` against
	 *  `clientHeight`), not the prose's: the element the crawl moves is the box,
	 *  so the distance it must travel is the distance the box can travel — and
	 *  the lane's "it reached its last line" reads the same two numbers. */
	function measure() {
		if (!box || !prose) return
		const next = scroll_of({ content: box.scrollHeight, room: box.clientHeight })
		const same = next.scroll === plan.scroll && next.distance === plan.distance
		// a shorter body than where the crawl stands is a new end: re-plan even
		// when the fit did not change
		if (same && next.distance >= shift) return
		plan = next
		crawl()
	}

	onMount(measure)
	// **is there a finger to be had?** (`any-pointer: coarse` — the CSS's own
	// question, asked here once so a press and the scroll box agree)
	onMount(() => {
		finger = globalThis.matchMedia?.("(any-pointer: coarse)")?.matches ?? false
	})
	// the live half: a body that grows or shrinks is measured again after the
	// `{@html}` has landed
	afterUpdate(measure)

	// **a resize is a new room for the same note.** `ResizeObserver` is the
	// honest door: it fires on the box's drawn size, and the box's drawn size is
	// exactly what `measure` reads (`scrollHeight` against `clientHeight`) — so a
	// phone turned, a fold opened or a strip that took some of the room is
	// re-planned from where the note stands. A window that never fires one keeps
	// the first measurement.
	let room
	onMount(() => {
		if (typeof ResizeObserver === "undefined") return
		room = new ResizeObserver(measure)
		if (box) room.observe(box)
	})
	onDestroy(() => {
		room?.disconnect()
		if (resume) clearTimeout(resume)
		resume = 0
		stop()
	})

	/** **The hand takes the scroll** — the owner, 2026-11-28: *"turn off auto
	 *  scroll on notes when on a touchscreen enabled device and the user is
	 *  actively controlling the scroll"*. A finger (or a pen) on the note stops the
	 *  crawl at once and the note stays where the person put it; the crawl comes
	 *  back only after [`HOLD_MS`] of stillness — the room's own hold, so "the hand
	 *  is reading" and "the note is resting at its line" are one length — and then
	 *  it continues **from the line the person left**, never from where the clock
	 *  would have had it. A mouse press is not a hand on a scroll, and a wall
	 *  that crawls under a finger is a wall that cannot be read. */
	function take(e) {
		if (!finger || !box || !crawling(plan, { still })) return
		if (e?.pointerType && e.pointerType !== "touch" && e.pointerType !== "pen") return
		stop()
		held = true
		if (resume) clearTimeout(resume)
		resume = setTimeout(() => {
			resume = 0
			// where the finger left it, clamped to the plan's own end
			shift = Math.min(plan.distance, Math.max(0, box.scrollTop))
			held = false
			crawl()
		}, HOLD_MS)
	}

	$: if (box) {
		box.dataset.note = plan.scroll ? "scroll" : "fit"
		box.dataset.notePlain = still ? "cut" : "crawl"
		// the room's own answer, so a shot can tell a short note from a crawl that
		// stopped early (`data-note-distance` = the plan's `distance`)
		box.dataset.noteDistance = String(plan.distance)
		// **who is moving the note**: the room's own clock, or the hand on it
		box.dataset.noteHand = held ? "1" : ""
	}
</script>

<article class="note" class:scrolling={plan.scroll}>
	{#if title}<h1 data-note-title>{title}</h1>{/if}
	<div
		class="body"
		bind:this={box}
		data-note-body
		style={`--read:${READING_PX_S}px`}
		on:pointerdown={take}
		on:wheel={take}
	>
		<div class="prose" bind:this={prose}>
			{@html html}
		</div>
	</div>
</article>

<style>
	/* **The room's reading size, not the phone's**: a note on a wall is read from
	   a sofa, so its body is one fixed size on every screen — a phone narrows the
	   measure, it does not shrink the type. The gradient is the note's own scrim
	   over the cover (and not a `brightness()`, for the reason the stage's dim
	   says). */
	.note {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		justify-content: center;
		padding: clamp(2rem, 8vmin, 6rem);
		overflow: hidden;
		background: linear-gradient(
			100deg,
			rgba(0, 0, 0, 0.62) 0%,
			rgba(0, 0, 0, 0.34) 62%,
			rgba(0, 0, 0, 0.12) 100%
		);
	}

	/* a note that fits sits centred; one that does not keeps its title at the top
	   and gives the rest of the room to the crawl */
	.note.scrolling {
		justify-content: flex-start;
	}

	.note h1 {
		flex: 0 0 auto;
		margin: 0;
		font-size: 2.8rem;
		line-height: 1.15;
		font-weight: 600;
	}

	.body {
		flex: 0 1 auto;
		min-height: 0;
		overflow: hidden;
	}

	.note.scrolling .body {
		flex: 1 1 auto;
	}

	/* **the hand beats the crawl where a finger can be** (the owner, 2026-11-28):
	   a touchscreen's note is a real scroll box, dragged by the person, and its bar
	   is hidden because the movement is the note's own and not a chrome's
	   (`Note.svelte::take` is what stops the crawl). A room whose only pointer is a
	   mouse keeps `overflow: hidden`: nothing to drag, and the crawl is
	   unopposed. */
	@media (any-pointer: coarse) {
		.note.scrolling .body {
			overflow-y: auto;
			touch-action: pan-y;
			overscroll-behavior: contain;
			scrollbar-width: none;
		}
		.note.scrolling .body::-webkit-scrollbar {
			display: none;
		}
	}

	.prose {
		font-size: 1.6rem;
		line-height: 1.45;
		color: rgba(247, 247, 247, 0.86);
	}

	/* the rendered body, in the room's ink: the heading scale a note's markdown
	   can reach, lists, links and code — the same shapes chunk's preview draws */
	.prose :global(h1),
	.prose :global(h2),
	.prose :global(h3),
	.prose :global(h4) {
		margin: 0.8em 0 0.3em;
		line-height: 1.2;
		font-weight: 600;
		color: rgba(247, 247, 247, 0.95);
	}

	.prose :global(h1) {
		font-size: 2.1rem;
	}

	.prose :global(h2) {
		font-size: 1.8rem;
	}

	.prose :global(h3) {
		font-size: 1.55rem;
	}

	.prose :global(p) {
		margin: 0 0 0.7em;
	}

	.prose :global(ul),
	.prose :global(ol) {
		margin: 0 0 0.7em;
		padding-left: 1.4em;
	}

	.prose :global(li) {
		margin: 0.15em 0;
	}

	.prose :global(a) {
		color: inherit;
		text-decoration: underline;
		text-underline-offset: 0.15em;
	}

	.prose :global(strong) {
		font-weight: 700;
		color: rgba(247, 247, 247, 0.98);
	}

	.prose :global(code) {
		font-size: 0.92em;
		padding: 0.05em 0.25em;
		border-radius: 0.25em;
		background: rgba(255, 255, 255, 0.12);
	}

	.prose :global(pre) {
		overflow: hidden;
		padding: 0.6em 0.8em;
		border-radius: 0.4em;
		background: rgba(0, 0, 0, 0.4);
	}

	.prose :global(blockquote) {
		margin: 0 0 0.7em;
		padding-left: 0.8em;
		border-left: 2px solid rgba(247, 247, 247, 0.4);
	}

	.prose :global(img),
	.prose :global(video) {
		max-width: 100%;
		max-height: 40vh;
		border-radius: 0.35em;
	}
</style>
