<script>
	/**
	 * **The corner door** — one pill per screen the picker lists, pinned above
	 * the bar (the owner: *"what if a screen is sharing when rilti doesn't have
	 * its player out? shouldn't rilti have a corner icon … to tell u that u can
	 * attach to any screen to play? active or passive"*, and then *"bottom right
	 * corner on that button and a bit more prominent plz. And the button should
	 * name the screen"*).
	 *
	 * Any screen the picker lists is attachable — a passive one is where your
	 * next press will play — so this reads the whole list, not the audible half
	 * (`cue.js::attach_row` is the one-line row home draws); a **screen that is
	 * playing** is drawn full and breathing, a passive one dimmed and still a
	 * door (`cue.js::active_of`).
	 *
	 * **The press is the shared hold's** (`@stores/screen_door`): claim, then
	 * attach, and the claim given back by the same page — one press, and nothing
	 * is cast (§7.2: attaching joins, casting asks).
	 *
	 * **A screen's name is remembered** (the owner: *"the last detach/attach …
	 * downgrades it from the actual screen name to just the id"*): the name a
	 * row gave is kept per device, so the pill of a screen whose row has left
	 * the picker — the one this hand is on, [`marks_of`]'s own addition — still
	 * says the name a hand gave it rather than falling back to the machine's id.
	 */
	import { attached$ } from "@stores/queue";
	import { screens$ } from "@stores/screens";
	import { marks_of } from "@stores/screen_door";
	import { SCREEN } from "@comps/marks.js";
	import { active_of } from "../../apps/talebox/cue.js";

	/** the bar's own height, in px — the corner sits above it */
	export let bar_h = 0;
	/** the page's hold on a screen (`@stores/screen_door`) — the same one the
	 *  bar's own attach press takes, so there is never a second claim */
	export let hold;

	/** The list the corner draws: the picker's, plus the screen this hand is on. */
	$: marks = marks_of($screens$ ?? [], $attached$ ?? "");
	/** The last name each screen's row gave, per device. */
	let names = {};
	$: for (const row of marks) if (row?.name) names[row.device] = row.name;
	/** A row's name, the remembered one, or its id. */
	const name_of = (row) => String(row?.name || names[row?.device] || row?.device || "");

	/** **One mark's press**: the one you are on lets go, any other is the
	 *  attach — one press, and nothing is cast (§7.2). */
	function mark_press(row) {
		if (!row?.device) return;
		if (String($attached$ ?? "") === String(row.device)) hold.press("detach");
		else hold.press("attach", row.device);
	}
</script>

{#if marks.length}
	<!-- **fixed to the page's corner, above the bar** (the owner: *"bottom
	     right corner on that button"*): not sticky inside the column — a sticky
	     element lives inside its content's box, and the corner a thumb reaches
	     for is the viewport's, whatever the list is doing. The inline `bottom`
	     is the bar's own measured height, so the corner clears it at 390 and on
	     a TV alike. -->
	<div class="screen-marks" style="bottom: calc(0.8rem + {bar_h}px)">
		{#each marks as row (row.device)}
			{@const live = active_of(row)}
			{@const here = String($attached$ ?? "") === String(row.device)}
			<button
				class="screen-mark"
				class:active={live}
				class:breathing={live && row.bed?.playing !== false}
				class:here
				title={here ? `Detach from ${name_of(row)}` : `Attach to ${name_of(row)}`}
				aria-label={here ? `Detach from ${name_of(row)}` : `Attach to ${name_of(row)}`}
				on:click={() => mark_press(row)}
			>
				<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
					><path d={SCREEN} /></svg
				>
				<span class="name">{name_of(row)}</span>
			</button>
		{/each}
	</div>
{/if}

<style>
	/* **the corner door**: one pill per screen. A pill, not a glyph: it names
	   the screen, and a name is what a person recognises across a room. */
	.screen-marks {
		position: fixed;
		right: clamp(0.8rem, 2.5vw, 1.8rem);
		display: flex;
		flex-wrap: wrap-reverse;
		justify-content: flex-end;
		gap: 0.35rem;
		z-index: 20;
		/* **the corner takes its own near-misses** (the owner: *"look at how buggy
		   the taps here feel"*): the wrapper used to be a hole (`none`), so a thumb
		   3px off a pill's edge — or in the 0.35rem between two — fell through to
		   the scroll column behind it and pressed a list row or an album card.
		   The box is the door's now (the gaps are the wrapper's), and the
		   transparent padding is its near-miss skin: pills keep their own boxes
		   and the 44px floor, and no new surface is painted. The negative margin
		   gives the padding back to the layout, so the pills do not move. */
		pointer-events: auto;
		padding: 0.5rem;
		margin: -0.5rem;
	}
	.screen-mark {
		pointer-events: auto;
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		max-width: 14rem;
		padding: 0.35rem 0.7rem 0.35rem 0.5rem;
		border: 1px solid color-mix(in srgb, var(--text-main) 14%, transparent);
		border-radius: 999px;
		background: color-mix(in srgb, var(--background) 88%, transparent);
		backdrop-filter: blur(6px);
		color: var(--text-main);
		font: inherit;
		font-size: 0.82rem;
		line-height: 1.1;
		box-shadow: 0 2px 10px rgb(0 0 0 / 18%);
		cursor: pointer;
		/* **a passive screen is a door, not a fact** (the owner, 2026-11-27): the
		   list is always touchable, and only what is making a sound is drawn at full
		   strength — a glance says which of these is playing right now */
		opacity: 0.55;
		transition:
			opacity 0.25s ease,
			border-color 0.25s ease,
			transform 0.12s ease;
	}
	.screen-mark .name {
		overflow: hidden;
		/* the name is the pill's loud half: the card's own `.name` rules, which
		   this component no longer inherits (a scoped rule in `Index.svelte` used
		   to style it from across the tree) */
		color: var(--text-bright);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.screen-mark.active {
		opacity: 1;
	}
	/* the screen this hand is on: the pill wears the scene's own hue */
	.screen-mark.here {
		border-color: color-mix(in srgb, var(--sc, var(--text-main)) 60%, transparent);
		opacity: 1;
	}
	.screen-mark:hover,
	.screen-mark:focus-visible {
		border-color: color-mix(in srgb, var(--text-main) 40%, transparent);
		opacity: 1;
	}
	/* **a press is a press** (the bar's own gesture, `Bar.svelte`'s
	   `.acts button:active:not(:disabled)`): the pill answered no press at all
	   before this, so the one door a thumb reaches for was the only control in
	   the room that did not move under it. The ink is the bar's — the same 22%
	   muted wash, the same scale — never a second spelling of *pressed*. */
	.screen-mark:active {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
		transform: scale(0.92);
	}
	/* **breathing, one breath a bar** (the owner: *"active ones maybe pulsing
	   based on … current play state"*): a playing screen moves, a paused one is
	   still, so the pill answers "is it playing" without a word. Peaks are the
	   room's own and live in another store; the corner's job is the state, and a
	   breath says it. */
	.screen-mark.breathing svg {
		animation: breathe 2.4s ease-in-out infinite;
	}
	@keyframes breathe {
		0%,
		100% {
			opacity: 1;
			transform: scale(1);
		}
		50% {
			opacity: 0.5;
			transform: scale(0.86);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.screen-mark.breathing svg {
			animation: none;
		}
	}
	.screen-mark svg {
		width: 1rem;
		height: 1rem;
		flex: none;
	}
</style>
