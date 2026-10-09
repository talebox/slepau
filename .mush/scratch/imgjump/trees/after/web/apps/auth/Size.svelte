<script>
	// Disk is a choice between a handful of sane answers too — Duration's
	// sibling, in bytes. The presets are the control; the box only appears
	// where an odd value is genuinely useful, and takes what a person would
	// say (`12gb`). What is stored is the plain byte count.
	import { parse_bytes, bytes_to_pretty } from "@utils/utils";

	/** Bytes. */
	export let value = 0;
	/** `[bytes, label]` — the answers worth a tap. */
	export let presets = [];
	/** Offer a box for a value the presets don't cover. */
	export let custom = false;

	/** `bytes_to_pretty` has nothing to say about zero, and zero is an answer. */
	const show = (bytes) => (bytes ? bytes_to_pretty(bytes) : "0");

	/**
	 * Empty where a rung owns the value — `Duration`'s rule, for the same
	 * reason and kept the same on purpose. A `0` in the box beside a lit
	 * `no limit` is the sentinel spelled as a number, which is what it must
	 * never look like.
	 */
	let text = "";
	$: text = presets.some(([b]) => b === value) ? "" : show(value);

	function pick(bytes) {
		value = bytes;
	}
	function on_blur() {
		value = parse_bytes(text, value);
	}
</script>

<div class="sizes">
	{#each presets as [bytes, label] (bytes)}
		<button
			type="button"
			class="preset"
			class:on={value === bytes}
			on:click={() => pick(bytes)}>{label}</button
		>
	{/each}
	{#if custom}
		<input
			class="border custom"
			bind:value={text}
			on:blur={on_blur}
			placeholder="12gb"
			title="Bytes, or a shorthand like 12gb"
		/>
	{/if}
</div>

<style>
	.sizes {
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
