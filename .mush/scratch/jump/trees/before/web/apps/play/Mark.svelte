<script>
	/**
	 * One disc, any mark, any hue — the grid piece of the marks room.
	 *
	 * `UserImg` only ever draws the cell a *name* hashes to; this playground
	 * copy takes `mark` and `hue` directly so the room can lay out the whole
	 * space. The shapes and paint are mirrored from
	 * `@comps/UserImg.svelte` — if a mark changes there, change it here too.
	 */
	export let mark = 0;
	export let hue = 150;
	export let size = 48;
</script>

<svg class="disc-svg" width={size} height={size} viewBox="0 0 48 48" style={`--mark-h:${hue};`}>
	<circle class="disc" cx="24" cy="24" r="24" />
	{#if mark === 0}
		<!-- atoms -->
		<circle class="ink" cx="18.5" cy="21" r="6.5" />
		<circle class="ink" cx="31" cy="16.5" r="3.5" />
		<circle class="ink" cx="27.5" cy="31.5" r="4.5" />
	{:else if mark === 1}
		<!-- orbit -->
		<circle class="line" cx="24" cy="24" r="10" stroke-width="2.5" />
		<circle class="ink" cx="29.7" cy="15.8" r="3.5" />
	{:else if mark === 2}
		<!-- gear: a serrated ring around a hub -->
		<circle
			class="line"
			cx="24"
			cy="24"
			r="9.5"
			stroke-width="5"
			stroke-dasharray="3.73"
		/>
		<circle class="ink" cx="24" cy="24" r="3.75" />
	{:else}
		<!-- wave -->
		<path
			class="line"
			d="M 9 26 q 5 -11 10 0 t 10 0 t 10 0"
			stroke-width="3"
			stroke-linecap="round"
		/>
	{/if}
</svg>

<style>
	.disc-svg {
		flex: 0 0 auto;
		border-radius: 999px;
	}
	.disc {
		fill: oklch(var(--paint-l, 0.55) 0.16 var(--mark-h, 150));
	}
	.ink {
		fill: var(--background, #fff);
	}
	.line {
		fill: none;
		stroke: var(--background, #fff);
	}
</style>
