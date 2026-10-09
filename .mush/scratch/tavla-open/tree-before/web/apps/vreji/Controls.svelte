<script>
	/**
	 * The chips and the window — the whole control surface, at room level.
	 *
	 * Chips are the URL query (`?user=bob&key=chunk_%&w=7d`); every name in
	 * every panel adds one, an active chip removes itself, and the window
	 * swaps the bucket size with it. Buttons, never an `<a>`: the island must
	 * not remount. History gets one entry per filter session — the first
	 * change from the clean room pushes, every further tap replaces (see
	 * `set_view`) — so back returns to the unfiltered room in one press and
	 * leaves the island in two, instead of replaying every chip ever tapped.
	 */
	import { view$, set_window, drop_chip, WINDOWS } from "./store";
</script>

<div class="controls">
	<div class="chips">
		{#each Object.entries($view$.chips) as [kind, value] (kind)}
			<button
				class="chip"
				title="Remove this filter"
				on:click={() => drop_chip(kind)}
			>
				{kind}={value} <span class="x" aria-hidden="true">×</span>
			</button>
		{/each}
	</div>
	<div class="windows">
		{#each Object.keys(WINDOWS) as w (w)}
			<button
				class="win"
				class:active={$view$.window === w}
				on:click={() => set_window(w)}>{w}</button
			>
		{/each}
	</div>
</div>
