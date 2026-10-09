<script>
	/**
	 * **The drawer's head** — `People | Lyra`, the two destinations
	 * (`lib/rooms.js`, `PEOPLE` / `LYRA`) that switch which half of the one
	 * list the drawer draws (`Sidebar.svelte`, `people_rows` / `lyra_rows`).
	 * The owner's ruling (2026-09-27): the drawer's list is one switcher over
	 * two partitions **by who you are talking to**, and the partitions are
	 * absolute — a thread of hers never stands among people and a person's or
	 * a group's row never stands among her threads.
	 *
	 * **Placement is the pointer's** (`index.scss`): at the **top of the list
	 * column** on a desk — a fine pointer, at every width, the drawer beside
	 * the chat and the pane to the right — and at the **bottom, under the
	 * list**, on a phone (`(pointer: coarse)`; width is nothing). One
	 * component, placed by touch.
	 *
	 * **The strip wears its marks at both placements** (the owner's ask,
	 * 2026-09-28: *can we also have these icons on the desktop — why isn't that
	 * the same component?* It is this one; what kept the marks off a desk was a
	 * single `display: none` for a fine pointer, never a second component). The
	 * people mark (`PeopleMark.svelte`, the house's own stroke vocabulary) and
	 * `LyraMark` stand beside their words **wherever the strip stands**: a
	 * destination is recognised before it is read, and the drawer's head is the
	 * same head on every device — only its *placement* is the pointer's
	 * (`index.scss`: the list column's first row on a desk, the phone's bottom
	 * bar on a coarse one).
	 *
	 * The two destinations stand **in one bar**: a
	 * single rule across the drawer's head, each destination a segment of it
	 * with its mark and its word centred in its own half, and the destination in
	 * force bright and wearing the house's own 2px `--selection` mark *on that
	 * rule* (the tab grammar, `kurji/Tabs.svelte`, `docs/room.md` §1). A switch is
	 * one control with two ends; two plates that happen to stand together are
	 * two buttons, which is what this head used to read as. There is no rail and
	 * no mark-only strip: a mark alone named only in a `title` is the drawer's
	 * head whispering its own destination.
	 */
	import { LYRA, PEOPLE } from "./lib/rooms.js"
	import LyraMark from "./LyraMark.svelte"
	import PeopleMark from "./PeopleMark.svelte"

	/** The destination in force (`store.js`'s `drawer_tab`). */
	export let tab = PEOPLE
	/** The name the box answers to; the destination needs one even when she
	 *  has none, and `docs/tavla.md` §0 names her. */
	export let assistant = ""
	export let on_pick = () => {}

	$: box = String(assistant ?? "").trim() || "Lyra"
</script>

<div class="swap" role="group" aria-label="Who you are talking to">
	<button
		class="swap-btn people"
		class:on={tab === PEOPLE}
		aria-pressed={tab === PEOPLE}
		title="People"
		aria-label="People"
		on:click={() => on_pick(PEOPLE)}
	>
		<!-- The people mark: the household (`PeopleMark.svelte`, the house's own
		     stroke vocabulary) — one figure and the second behind it, which is
		     what a roster is. The same mark, with its `+`, is the drawer's group
		     door. -->
		<PeopleMark size={20} />
		<span class="swap-word">People</span>
	</button>
	<button
		class="swap-btn lyra"
		class:on={tab === LYRA}
		aria-pressed={tab === LYRA}
		title={box}
		aria-label={box}
		on:click={() => on_pick(LYRA)}
	>
		<LyraMark size={20} />
		<span class="swap-word">{box}</span>
	</button>
</div>

<style>
	/* The strip's own look, and the marks' visibility, by the same two
	   placements `index.scss` gives it: the list column's first row on a desk,
	   the phone's bottom bar on a coarse pointer. The *placement* is the
	   drawer's; this file owns what the strip is once it is there.

	   **A bar, not two boxes** (the house's tab grammar — `kurji/Tabs.svelte`):
	   one rule across the head, each destination a segment of it and its own
	   half of the width, no plate, no box, no radius. Which one is in force
	   is read from the rule itself. The bar is the drawer's **full width**:
	   tavla's gear stands at the top-right (`corner`, `@stores/registry`), so
	   the edge this head sits on is nobody else's. */
	.swap {
		display: flex;
		align-items: stretch;
		border-bottom: 1px solid var(--border, #526980);
	}

	/* **On a desk the lit half reaches up into the serration** (owner, 2026-10-07:
	   *when on top/no phone can we have the background go UP into the serration*):
	   where the drawer's top pays the chrome's intrusion — `.serration-pad` on the
	   aside (`Sidebar.svelte`, `common/optics/styles/index.css`) — the strip is
	   pulled back up over exactly that much, so the ground of the destination in
	   force starts at the screen's own edge. The teeth are drawn above the island
	   (`common/comps/Chrome.svelte`, a fixed overlay), so the tint passes behind
	   them, and the word and its mark keep the row they had: the climb is paid
	   back as padding, so the strip's own foot — and the rule across it — does not
	   move. A thumb's bar is the list's floor, in an aside that wears no
	   `.serration-pad`, so nothing there changes. */
	:global(.serration-pad) .swap {
		/* the intrusion, as one number: the aside's own arithmetic, read from the
		   same two variables (`--serration-gap` is the drawer's `0.4rem`) */
		--swap-up: calc(var(--serration-h, 0px) + var(--serration-gap, 4px));
		margin-top: calc(-1 * var(--swap-up));
	}

	:global(.serration-pad) .swap-btn {
		padding-top: calc(0.5rem + var(--swap-up));
	}

	.swap-btn {
		display: flex;
		flex: 1 1 0;
		min-width: 0;
		align-items: center;
		justify-content: center;
		gap: 0.4rem;
		margin: 0;
		padding: 0.5rem 0.4rem;
		font: inherit;
		font-size: 0.85rem;
		line-height: 1;
		color: var(--text-muted, #7f8b99);
		background: none;
		border: none;
		border-radius: 0;
		cursor: pointer;
	}

	.swap-btn:hover,
	.swap-btn:focus-visible {
		color: var(--text-bright, #e6edf3);
	}

	/* **The destination in force is marked**: bright and bold, its half of the
	   head's own rule lit (`--selection` is the theme's, so the mark is the
	   island's hue like every other lit thing), and a ground under it (owner,
	   2026-10-07: *a slightly more pronounced background when selected*) —
	   `--selection` at 16%, quiet enough to stay a tint of the drawer rather
	   than a plate, and the same on a desk and on a phone. */
	.swap-btn.on {
		color: var(--text-bright, #e6edf3);
		font-weight: 600;
		background: color-mix(in srgb, var(--selection, #d0a34c) 16%, transparent);
		box-shadow: inset 0 -2px 0 var(--selection, #d0a34c);
	}

	.swap-word {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* **The mark stands beside its word wherever the strip stands**
	   (`PeopleMark.svelte`, `LyraMark.svelte`): a desk is not a lesser reading of
	   the head, and a destination is recognised the same way on every device. The
	   glyphs carry their own `display` (both are blocks), so nothing
	   here hides or shows them — what the pointer decides is **where the strip
	   stands** (`index.scss`), never what it says. */

	@media (pointer: coarse) {
		/* The thumb line pays the phone's own edge, and the strip is the
		   list's floor now, not its ceiling — so the rule it rides is the
		   bar's *top* edge, and the mark rides that one. The halves are the
		   width's, which is what a thumb wants: a mark and a word each. */
		.swap {
			border-bottom: none;
			border-top: 1px solid var(--border, #526980);
			padding-bottom: env(safe-area-inset-bottom, 0px);
		}

		.swap-btn {
			/* **The bar breathes on a phone** (owner, 2026-10-06: *for phone only
			   lets have this People | Lyra row breathe a bit more (more vertical
			   space)*). At `0.6rem` the strip read as a line under the list rather
			   than as the thumb line it is; `0.95rem` puts each segment on the
			   house's own touch floor — the 0.85rem word and 2 × 0.95rem ≈ 44px,
			   the same floor the machine's hitbox asks
			   (`common/comps/Machine.svelte`'s `max(44px, var(--gear-notch-*))`). A
			   desk keeps `0.5rem`: there the strip is the head of a column of rows,
			   not the one thing a thumb lands on. */
			padding-top: 0.95rem;
			padding-bottom: 0.95rem;
			/* **And the word is bigger than a desk's** (owner, 2026-10-07: *make
			   People | Lyra on the bottom, when phone/touch, have a bigger font*):
			   the bar is the one thing a thumb lands on, where the same words on a
			   desk are the head of a column of rows and keep their `0.85rem`. */
			font-size: 1rem;
		}

		.swap-btn.on {
			box-shadow: inset 0 2px 0 var(--selection, #d0a34c);
		}

		.swap :global(.lyra-mark) {
			margin-left: 0.1rem;
		}
	}
</style>
