<script>
	/**
	 * "This surface owns the screen — chrome, stand down."
	 *
	 * Mount it inside the block that renders a takeover (docs/ui/chrome.md,
	 * "Overlap: the notch discipline"):
	 *
	 *     {#if editing}
	 *       <Takeover />
	 *       <div class="editor"> … </div>
	 *     {/if}
	 *
	 * It draws nothing. All it does is hold the count in `@stores/chrome` up
	 * for exactly as long as it is mounted, which the shell turns into a layer
	 * flip: the machine goes behind the island instead of over it.
	 *
	 * A component rather than a function because the lifetime we want is a
	 * *block's*, and in Svelte that is a component's. `{#if}` creates and
	 * destroys this on the same edges as the surface beside it, so there is no
	 * flag to remember to clear and no way for the two to disagree — the bug
	 * `identity$` next door has to ask callers to avoid by hand.
	 *
	 * Init rather than `onMount`: the count has to be up before the browser
	 * paints the surface, or the gear shows through for a frame.
	 */
	import { onDestroy } from "svelte";
	import { takeovers$ } from "@stores/chrome";

	takeovers$.update((n) => n + 1);
	onDestroy(() => takeovers$.update((n) => Math.max(0, n - 1)));
</script>
