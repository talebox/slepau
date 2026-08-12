<script>
	// A lifetime is a choice between a handful of sane answers, not a
	// number to be typed — so the presets are the control, and the box
	// only appears where an odd value is genuinely useful.
	import { parse_seconds } from "@utils/utils";

	/** Seconds. */
	export let value = 86400;
	/** `[seconds, label]` — the answers worth a tap. */
	export let presets = [];
	/** Offer a box for a value the presets don't cover. */
	export let custom = false;

	let text = String(value);

	function pick(seconds) {
		value = seconds;
		text = String(seconds);
	}
	function on_blur() {
		value = parse_seconds(text, value);
		text = String(value);
	}
</script>

<div class="durations">
	{#each presets as [seconds, label] (seconds)}
		<button
			type="button"
			class="preset"
			class:on={value === seconds}
			on:click={() => pick(seconds)}>{label}</button
		>
	{/each}
	{#if custom}
		<input
			class="border custom"
			bind:value={text}
			on:blur={on_blur}
			placeholder="30d"
			title="Seconds, or a shorthand like 30d"
		/>
	{/if}
</div>

<style>
	.durations {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4em;
		align-items: center;
	}
	button.preset {
		margin: 0;
		padding: 0.3em 0.9em;
		font-size: 0.95em;
		background: transparent;
		outline: 1px solid var(--border);
	}
	button.preset.on {
		background: var(--button-hover);
		outline: 2px solid var(--links);
		font-weight: bold;
	}
	input.custom {
		width: 7em;
		margin: 0;
		padding: 0.3em 0.6em;
		font-size: 0.95em;
	}
</style>
