<script>
	/**
	 * The empty-shelf card, in chunk's `.tip fc` shape (docs/ui/interiors.md):
	 * a dashed drop-zone box, a headline + emoji, and — only where they make
	 * sense — a desktop drop hint and an "Add one" button wired to the file
	 * input.
	 *
	 * The drop hint is a pointer affordance: touch has no OS→webview file
	 * drag, so it stays hidden there (the `.drag-hint` gate, same `(hover:
	 * hover) and (pointer: fine)` query the chrome uses elsewhere) and the
	 * button carries the action alone. The button works everywhere — it
	 * clicks the hidden `<input type=file>` (`on_add` in All.svelte).
	 */
	export let title;
	export let emoji;
	export let on_add = null;
	export let drag = false;
</script>

<div class="tip fc">
	<span>{title} <br />{emoji}</span>
	{#if drag}<span class="drag-hint">Drag &amp; drop files anywhere</span>{/if}
	{#if on_add}
		<button on:click={on_add} class="f fac"
			>Add one
			<svg
				fill="currentColor"
				viewBox="0 0 16 16"
				style="width: 1.5em;height:1.5em; margin-left: .4em"
			>
				<path
					fill-rule="evenodd"
					d="M8 2a.5.5 0 0 1 .5.5v5h5a.5.5 0 0 1 0 1h-5v5a.5.5 0 0 1-1 0v-5h-5a.5.5 0 0 1 0-1h5v-5A.5.5 0 0 1 8 2Z"
				/>
			</svg>
		</button>
	{/if}
</div>

<style>
	.drag-hint {
		display: none;
	}
	@media (hover: hover) and (pointer: fine) {
		.drag-hint {
			display: block;
		}
	}
</style>
