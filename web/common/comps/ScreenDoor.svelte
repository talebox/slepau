<script>
	/**
	 * **The cast door — one round button, and the list behind it.**
	 *
	 * The owner, 2026-12-03: *make that screen icon button … circular with just
	 * the screen icon and the same behaviour … if there's >1 screen ask which to
	 * attach to through the cast component*, and before that: *the casting button
	 * always be there if there's any screen (active or inactive)*, *a different
	 * (highlighted) colour when attached*. So this is one mark, not one pill per
	 * screen: a screen is where the next press will play, whether or not it is
	 * making a sound today (`cue.js::active_of` only decides whether the glyph
	 * breathes).
	 *
	 * **The press** is the shared hold's (`@stores/screen_door`): attached → it
	 * lets go; one screen → it attaches; **more than one → the list**, and each
	 * row in that list is its own press. `ask()` opens that list from another
	 * surface — rilti's bar hands its own button's question here, so the two
	 * doors are one question in one place. **One word for one act** (§7.13): a
	 * named screen is `Cast to <name>`, the question is `Cast to a screen`, and
	 * letting go is `Let go` — the mark's `title` still says *on <name>* while
	 * its accessible name is the act.
	 *
	 * **Where it stands**: pinned above the bar (`bar_h` is the bar's measured
	 * height), and stood down while the bar is up (`quiet`) because the bar
	 * carries the same door — but `ask()` still opens the list then, and the
	 * mark comes back with it.
	 *
	 * **A screen's name is remembered**: the name a row gave is kept per device,
	 * so a screen whose row has left the picker still says the name a hand gave
	 * it rather than the machine's id.
	 */
	import { attached$ } from "@stores/queue";
	import { screens$ } from "@stores/screens";
	import { marks_of } from "@stores/screen_door";
	import { SCREEN } from "@comps/marks.js";
	import { active_of } from "../../apps/talebox/cue.js";

	/** the bar's own height, in px — the corner sits above it */
	export let bar_h = 0;
	/** the page's hold on a screen (`@stores/screen_door`) — the same one the
	 *  bar's own screen button takes, so there is never a second claim */
	export let hold;
	/** **The bar is up**: the mark stands down (one press, one home — the bar's
	 *  button is the door there), and only a question brings it back. */
	export let quiet = false;

	/** The list this door draws: the picker's, plus the screen this hand is on. */
	$: marks = marks_of($screens$ ?? [], $attached$ ?? "");
	/** the screen this hand is on (`""` when it is nobody's) */
	$: on = String($attached$ ?? "");
	/** is any of them making a sound — the mark breathes for it */
	$: live = marks.some((row) => active_of(row));
	/** is the question open */
	let asking = false;
	$: if (!marks.length) asking = false;
	/** Is the mark drawn at all — the corner's own while the bar is down, and
	 *  the question's trigger while it is up. */
	$: drawn = marks.length > 0 && (!quiet || asking);

	/** The last name each screen's row gave, per device. */
	let names = {};
	$: for (const row of marks) if (row?.name) names[row.device] = row.name;
	/** A row's name, the remembered one, or its id. */
	const name_of = (row) => String(row?.name || names[row?.device] || row?.device || "");

	/** **The question, asked from elsewhere** — rilti's bar, whose own screen
	 *  button has no room for a list. Binds are the page's, so the bar's press
	 *  and this button's press end in one list. */
	export const ask = () => {
		if (marks.length > 1) asking = true;
	};

	/** **The mark's one press**: let go, attach, or ask which. */
	function door_press() {
		if (on) return hold.press("detach");
		if (marks.length === 1) return hold.press("attach", marks[0].device);
		asking = !asking;
	}

	/** **One row's press**: the one you are on lets go, any other is the attach
	 *  — one press, and nothing is cast (§7.2). */
	function mark_press(row) {
		if (!row?.device) return;
		asking = false;
		if (on === String(row.device)) hold.press("detach");
		else hold.press("attach", row.device);
	}
</script>

{#if marks.length}
	<!-- **fixed to the page's corner, above the bar** (the owner: *"bottom
	     right corner on that button"*): not sticky inside the column — the corner
	     a thumb reaches for is the viewport's, whatever the list is doing. The
	     inline `bottom` is the bar's own measured height. -->
	<div class="screen-marks" style="bottom: calc(0.8rem + {bar_h}px)">
		{#if asking && marks.length > 1}
			<ul class="choose" aria-label="Screens">
				{#each marks as row (row.device)}
					{@const row_live = active_of(row)}
					{@const here = on === String(row.device)}
					<li>
						<!-- **one word for one act** (`docs/vidni.md` §7.13): the
						     destination is `Cast to <name>` when a screen is named, and
						     letting go is `Let go`. `Attach to`/`Detach from` said two
						     things about one relationship; the row names the screen, the
						     word is the act's. -->
						<button
							class="choice"
							class:live={row_live}
							class:here
							title={here ? "Let go" : `Cast to ${name_of(row)}`}
							aria-label={here ? "Let go" : `Cast to ${name_of(row)}`}
							on:click={() => mark_press(row)}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={SCREEN} /></svg
							>
							<span class="name">{name_of(row)}</span>
							{#if row_live}
								<span class="hearing" aria-hidden="true"></span>
							{/if}
						</button>
					</li>
				{/each}
			</ul>
		{/if}
		{#if drawn}
			<!-- **the mark**: the screen's own glyph and nothing else — a circle,
			     so it reads as one control in the corner rather than a badge with a
			     label (`@comps/marks.js`'s `SCREEN`). It wears the accent when this
			     hand is on a screen, and breathes while one of them is playing. -->
			<!-- **the mark's word**: its `title` may state where the hand is, but
			     its **accessible name is the act** (§7.13) — `Let go` while this
			     hand is on a screen, `Cast to a screen` when it is a question. -->
			<button
				class="screen-mark"
				class:active={live}
				class:breathing={live && !on}
				class:here={!!on}
				title={on ? `On ${name_of(marks.find((row) => String(row.device) === on) ?? { device: on })}` : "Cast to a screen"}
				aria-label={on ? "Let go" : "Cast to a screen"}
				aria-expanded={marks.length > 1 ? asking : undefined}
				on:click={door_press}
			>
				<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
					><path d={SCREEN} /></svg
				>
			</button>
		{/if}
	</div>
{/if}

<style>
	/* **the corner door**: one round mark, and the list above it when a question
	   is asked. */
	.screen-marks {
		position: fixed;
		right: clamp(0.8rem, 2.5vw, 1.8rem);
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.4rem;
		z-index: 20;
		/* **the corner takes its own near-misses**: the wrapper is the door's, and
		   the transparent padding is its skin, so a thumb 3px off the mark presses
		   the door and not the row behind it. The negative margin gives the
		   padding back to the layout. */
		pointer-events: auto;
		padding: 0.5rem;
		margin: -0.5rem;
	}
	/* **the mark**: 2.9rem of circle, the glyph at 1.15rem, the house's glass. */
	.screen-mark {
		pointer-events: auto;
		display: grid;
		place-items: center;
		box-sizing: border-box;
		width: 2.9rem;
		height: 2.9rem;
		padding: 0;
		border: 1px solid color-mix(in srgb, var(--text-main) 14%, transparent);
		border-radius: 999px;
		background: color-mix(in srgb, var(--background) 88%, transparent);
		backdrop-filter: blur(6px);
		color: var(--text-main);
		box-shadow: 0 2px 10px rgb(0 0 0 / 18%);
		cursor: pointer;
		transition:
			color 0.25s ease,
			border-color 0.25s ease,
			background 0.25s ease,
			transform 0.12s ease;
	}
	.screen-mark svg {
		width: 1.15rem;
		height: 1.15rem;
	}
	/* **a screen is playing** — the glyph is the room's own ink */
	.screen-mark.active {
		color: var(--text-bright);
	}
	/* **this hand is on a screen**: the accent, the ring, the ground — one look
	   for *the room is yours* (`--serration` is the house's own ambient accent,
	   the same one the lit sleeve wears) */
	.screen-mark.here {
		border-color: color-mix(in srgb, var(--serration) 70%, transparent);
		background: color-mix(in srgb, var(--serration) 18%, var(--background));
		color: var(--serration);
	}
	.screen-mark:hover,
	.screen-mark:focus-visible {
		border-color: color-mix(in srgb, var(--text-main) 40%, transparent);
		color: var(--text-bright);
	}
	.screen-mark.here:hover,
	.screen-mark.here:focus-visible {
		border-color: var(--serration);
		color: var(--serration);
	}
	/* **a press is a press** (the bar's own gesture): the mark moves under the
	   thumb, in the bar's 22% wash and its scale. */
	.screen-mark:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
		transform: scale(0.92);
	}
	/* **breathing, one breath a bar**: a screen making a sound moves, a quiet one
	   is still, so the mark answers "is the room playing" without a word. */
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

	/* **the question**: the screens this hand could be on, in the bar's card
	   grammar — a plate per row, the glyph and the name, a dot for the one that
	   is playing and the accent for the one you are on. */
	.choose {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		max-width: 16rem;
		margin: 0;
		padding: 0.35rem;
		list-style: none;
		border: 1px solid var(--border);
		border-radius: 12px;
		background: color-mix(in srgb, var(--background) 92%, transparent);
		backdrop-filter: blur(8px);
		box-shadow: 0 10px 24px -14px oklch(0 0 0 / 0.6);
	}
	.choose li {
		min-width: 0;
	}
	.choice {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		box-sizing: border-box;
		width: 100%;
		min-height: 2.6rem;
		padding: 0.35rem 0.7rem;
		border: 0;
		border-radius: 8px;
		background: none;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.82rem;
		line-height: 1.1;
		text-align: left;
		cursor: pointer;
	}
	.choice svg {
		width: 1rem;
		height: 1rem;
		flex: none;
	}
	.choice .name {
		flex: 1;
		overflow: hidden;
		color: var(--text-main);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* the screen that is playing, and the one this hand is on */
	.choice.live {
		color: var(--text-bright);
	}
	.choice.here {
		background: color-mix(in srgb, var(--serration) 16%, transparent);
		color: var(--serration);
	}
	.choice.here .name {
		color: var(--serration);
	}
	.choice:hover,
	.choice:focus-visible {
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
		color: var(--text-bright);
	}
	.choice:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
		transform: scale(0.98);
	}
	/* a playing screen's own dot, the meter's colour */
	.hearing {
		flex: none;
		width: 0.45rem;
		height: 0.45rem;
		border-radius: 999px;
		background: var(--serration);
	}
</style>
