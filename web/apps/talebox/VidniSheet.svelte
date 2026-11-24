<script>
	/**
	 * **The way out's sheet** (`docs/vidni.md` §7.10) — one small sheet on the
	 * ground a press-and-hold found, wearing the room's own ink and hairline. Not
	 * a browser `dialog`: the app's font, the app's rounding, the app's one strong
	 * action. It is the only piece of chrome a screen ever draws, and only after a
	 * deliberate hold.
	 *
	 * **What this file owns**: the sheet's drawing and its two words ("Switch to
	 * hand", "Close"), and focusing the dialog itself. **What it does not own**:
	 * whether it is up, the ten-second clock that puts it away, what *Switch to
	 * hand* writes (`@stores/pose`), or the hold that opened it — those are
	 * `Vidni.svelte`'s, and both presses leave here as events.
	 */
	import { createEventDispatcher } from "svelte";
	import { fade } from "svelte/transition";

	/** the sheet's own fade — not the stage's 2 s; a sheet is chrome, and it
	 *  arrives quickly. `prefers-reduced-motion` makes it zero (§7.10). */
	const QUICK = 180;
	/** `prefers-reduced-motion: reduce` — the fade is a cut. */
	export let still = false;

	const dispatch = createEventDispatcher();

	let sheet_el;

	/** Focus the dialog itself, never its action: a reminder *of* the hold may
	 *  still be under the finger/key, and that is not the second press. */
	export function focus() {
		sheet_el?.focus?.();
	}
</script>

<!-- A tap elsewhere puts it away (on `pointerdown`, so the press that opened it
     — whose pointer is still down — cannot dismiss it on the way out). -->
<!-- svelte-ignore a11y-no-static-element-interactions -->
<div
	class="veil"
	transition:fade={{ duration: still ? 0 : QUICK }}
	on:pointerdown|stopPropagation={() => dispatch("dismiss")}
></div>
<div
	class="sheet"
	role="dialog"
	aria-modal="true"
	aria-label="This device is a screen"
	tabindex="-1"
	bind:this={sheet_el}
	data-vidni-sheet
	transition:fade={{ duration: still ? 0 : QUICK }}
>
	<p class="said" data-vidni-said>This device is a screen</p>
	<div class="row">
		<button class="switch" data-vidni-switch on:click={() => dispatch("switch")}>
			Switch to hand
		</button>
		<button class="close" aria-label="Close" on:click={() => dispatch("dismiss")}>Close</button>
	</div>
</div>

<style>
	.veil {
		position: absolute;
		inset: 0;
		z-index: 2;
		background: rgba(0, 0, 0, 0.58);
	}

	.sheet {
		position: absolute;
		z-index: 3;
		left: 50%;
		bottom: clamp(2rem, 9vmin, 7rem);
		transform: translateX(-50%);
		display: flex;
		flex-direction: column;
		gap: clamp(0.9rem, 2.4vmin, 1.4rem);
		align-items: stretch;
		width: min(26rem, 82vw);
		padding: clamp(1.2rem, 3.2vmin, 2rem) clamp(1.4rem, 4vmin, 2.6rem);
		border-radius: 1rem;
		border: 1px solid rgba(247, 247, 247, 0.22);
		background: #141414;
		color: #f7f7f7;
		box-shadow: 0 18px 60px rgba(0, 0, 0, 0.62);
		outline: none;
	}

	.sheet .said {
		margin: 0;
		font-size: clamp(1.2rem, 2.6vmin, 1.9rem);
		line-height: 1.3;
		opacity: 0.86;
	}

	.sheet .row {
		display: flex;
		align-items: center;
		gap: 0.8rem;
	}

	.sheet .switch,
	.sheet .close {
		font: inherit;
		cursor: pointer;
		border-radius: 999px;
		padding: 0.65em 1.3em;
		color: #fff;
		white-space: nowrap;
	}

	.sheet .switch {
		flex: 1;
		border: 2px solid rgba(255, 255, 255, 0.72);
		background: rgba(255, 255, 255, 0.14);
		font-size: clamp(1rem, 2.1vmin, 1.35rem);
		font-weight: 600;
	}

	.sheet .switch:hover,
	.sheet .switch:focus-visible {
		background: rgba(255, 255, 255, 0.26);
	}

	.sheet .close {
		border: 1px solid rgba(255, 255, 255, 0.3);
		background: transparent;
		font-size: clamp(0.85rem, 1.7vmin, 1.05rem);
		opacity: 0.8;
	}
</style>
