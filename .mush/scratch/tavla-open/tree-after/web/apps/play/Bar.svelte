<script>
	/**
	 * A folded strip: one bar of slabs, sized by share of what the
	 * question left standing and coloured by the fixed anchor basis.
	 *
	 * Why a bar and not a grid of pills:
	 * - **A strip is a readout before it's a picker.** Folded, it says
	 *   *what you're holding* — this drive is mostly camera, Mum is the
	 *   face you have most of — which is also the answer to "what do I
	 *   even have" on an empty question.
	 * - **Widths may move, hues may not.** A share is a quantity and
	 *   moves with the question; the colour is the term's own anchor,
	 *   frozen offline, so the same word is the same colour in every
	 *   view and a legend printed once stays true.
	 * - **A name is shown whole or not at all.** Measured in real
	 *   pixels off the bar's own width, exactly like a folder's tag in
	 *   the tree — a clipped `rece…` is litter.
	 * - **It scales.** Ten slabs and a tail, at any corpus size.
	 * - **Same object, two states.** Hovering a slab paints the grid
	 *   exactly as its pill would; tapping commits and opens the strip,
	 *   where the very same words are waiting as pills.
	 */
	/** `{ slabs: [{word, label, n, css}], rest, total, words }` */
	export let bar;
	/** `(word) => boolean` */
	export let chosen = () => false;
	export let on_hover = () => {};
	export let on_out = () => {};
	export let on_take = () => {};

	let bw = 0;
	// 6.1px a character is the measured average for this face at 11px,
	// plus the count and the padding either side.
	const fits = (s, w) => w * (s.n / (bar.total || 1)) >= 14 + s.label.length * 6.1;
</script>

<div class="bar" bind:clientWidth={bw} on:mouseleave={on_out} role="group">
	{#each bar.slabs as s (s.word)}
		<button
			class="slab"
			class:on={chosen(s.word)}
			style="--w:{s.n}; --c:{s.css}"
			title={`${s.word} — ${s.n.toLocaleString()}`}
			on:mouseenter={() => on_hover(s.word)}
			on:click={() => on_take(s.word)}
		>
			{#if fits(s, bw)}
				<span>{s.label}</span>
			{/if}
		</button>
	{/each}
	{#if bar.rest > 0}
		<span
			class="slab rest"
			style="--w:{bar.rest}"
			title={`${bar.words - bar.slabs.length} more words — ${bar.rest.toLocaleString()}`}
		/>
	{/if}
	{#if !bar.slabs.length}
		<span class="slab empty" />
	{/if}
</div>

<style>
	.bar {
		display: flex;
		gap: 1px;
		height: 1.9em;
		border-radius: 3px;
		overflow: hidden;
	}
	.slab {
		flex: var(--w, 1) 1 0;
		/* narrower than this and a finger can't land on it */
		min-width: 9px;
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 0;
		border: 0;
		border-radius: 2px;
		font: inherit;
		font-size: 11px;
		color: #08110f;
		cursor: pointer;
		background: color-mix(in srgb, var(--c, #567) 62%, #1b2a27);
		transition:
			background var(--speed) ease,
			box-shadow 120ms ease;
	}
	.slab:hover {
		background: var(--c, #567);
	}
	.slab.on {
		background: var(--c, #567);
		box-shadow: inset 0 0 0 2px #eafaf6;
	}
	.slab span {
		overflow: hidden;
		white-space: nowrap;
		font-weight: 600;
		padding: 0 4px;
	}
	/* the tail: how much the ten slabs aren't saying */
	.slab.rest,
	.slab.empty {
		background: #2b3b38;
		cursor: default;
		min-width: 4px;
	}
	.slab.empty {
		flex: 1;
	}
</style>
