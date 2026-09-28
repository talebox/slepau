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
	 * **Placement is the size's** (`index.scss`): at the **top of the list
	 * column** wherever the drawer is a column — the wide layout and the
	 * low-width desktop, the drawer beside the chat and the pane to the right
	 * — and at the **bottom, under the list**, on a takeover (≤ 40rem, and
	 * unquestionably on a coarse pointer). One component, placed by size.
	 *
	 * The desk strip is **the two words**, as in the owner's sketch — the two
	 * destinations are read, not inferred — and they stand **in one bar**: a
	 * single rule across the drawer's head, each destination a segment of it
	 * with its word centred in its own half, and the destination in force
	 * bright and wearing the house's own 2px `--selection` mark *on that rule*
	 * (the tab grammar, `kurji/Tabs.svelte`, `docs/room.md` §1). A switch is
	 * one control with two ends; two plates that happen to stand together are
	 * two buttons, which is what this head used to read as. The takeover's bottom bar keeps a
	 * small mark beside each word (a thumb finds a shape before it reads one):
	 * the people mark is drawn in the house's stroke vocabulary beside
	 * `LyraMark` (which exists). There is no rail and no mark-only strip: a
	 * mark alone named only in a `title` is the drawer's head whispering its
	 * own destination.
	 */
	import { LYRA, PEOPLE } from "./lib/rooms.js"
	import LyraMark from "./LyraMark.svelte"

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
		<!-- The people mark: the household, drawn in the house's own stroke
		     vocabulary (`ActIcon.svelte`'s 24-box, round caps) — one figure and
		     the second behind it, which is what a roster is. -->
		<svg
			class="people-mark"
			width="20"
			height="20"
			viewBox="0 0 24 24"
			aria-hidden="true"
			fill="none"
			stroke="currentColor"
			stroke-width="1.7"
			stroke-linecap="round"
			stroke-linejoin="round"
		>
			<circle cx="9.2" cy="8" r="3.3" />
			<path d="M3.5 19.3c0-3.1 2.6-5.7 5.7-5.7s5.7 2.6 5.7 5.7" />
			<path d="M15.8 5.1a3.3 3.3 0 0 1 0 5.8" />
			<path d="M17.3 14.3c1.9.6 3.2 2.4 3.2 4.3" />
		</svg>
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
	   placements `index.scss` gives it: the list column's first row, and the
	   takeover's bottom bar (≤ 40rem, or a coarse pointer's own phone). The
	   *placement* is the drawer's; this file owns what the strip is once it
	   is there.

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

	/* **The destination in force is marked**: bright and bold, and its half of
	   the head's own rule lit (`--selection` is the theme's, so the mark is
	   the island's hue like every other lit thing). */
	.swap-btn.on {
		color: var(--text-bright, #e6edf3);
		font-weight: 600;
		box-shadow: inset 0 -2px 0 var(--selection, #d0a34c);
	}

	.swap-word {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	/* **The desk strip is the two words** (the owner's sketch): the marks
	   stand on the takeover's bottom bar alone, where a thumb lands. */
	.swap .people-mark,
	.swap :global(.lyra-mark) {
		display: none;
	}

	@media (pointer: coarse), (max-width: 40rem) {
		.swap .people-mark,
		.swap :global(.lyra-mark) {
			display: block;
		}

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
			padding-top: 0.6rem;
			padding-bottom: 0.6rem;
		}

		.swap-btn.on {
			box-shadow: inset 0 2px 0 var(--selection, #d0a34c);
		}

		.swap :global(.lyra-mark) {
			margin-left: 0.1rem;
		}
	}
</style>
