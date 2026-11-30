<script>
	/**
	 * **The folded strip's drawing** — one bar of slabs, drawn once for the
	 * two surfaces that fold the same question: the playground's stage
	 * (`apps/play/Strips.svelte:1418`, tuning it) and kurji's rail
	 * (`apps/kurji/Rail.svelte:663`, shipping it). The two carried a copy of
	 * this markup, this CSS and the `fits` heuristic until an audit found
	 * them — which made the playground a copy in the one way nobody checks:
	 * a tuning that looked right there did not transplant. The stage stays;
	 * what it mounts is this.
	 *
	 * A slab is **opaque here** — `{label, n}` and whatever its caller keys
	 * or colours it by. The playground's slabs carry their own `css`; kurji's
	 * ask a `colour` of their word. The caller that needs the word itself
	 * passes hooks that unwrap it (`apps/play/Bar.svelte`), so neither
	 * island's prop shape had to move for the other.
	 *
	 * Why a bar and not a grid of pills — the drawing's reasons, not an
	 * island's:
	 * - **A strip is a readout before it's a picker.** Folded, it says
	 *   *what you're holding* — this drive is mostly camera, Mum is the
	 *   face you have most of — which is also the answer to "what do I
	 *   even have" on an empty question.
	 * - **Widths may move, hues may not.** A share is a quantity and moves
	 *   with the question; the colour is the term's own, so the same word is
	 *   the same colour in every view and a legend printed once stays true.
	 * - **A name is shown whole or not at all.** Measured in real pixels off
	 *   the bar's own width — a clipped `rece…` is litter.
	 * - **Same object, two states.** Hovering a slab reads it out; tapping
	 *   commits and opens the strip, where the very same words are waiting
	 *   as pills.
	 */

	/** `{ slabs: [{label, n, …}], rest, total, words }` — `total` is what the
	 *  slab widths are shares of. A slab's key is its `key`, or its `word`. */
	export let bar;
	/** `(slab) => string` — the slab's own colour. */
	export let colour = () => "var(--text-muted)";
	/** `(slab) => boolean` */
	export let chosen = () => false;
	export let on_hover = () => {};
	export let on_out = () => {};
	export let on_take = () => {};

	let bw = 0;
	// 6.1px a character is the measured average for this face at 11px, plus
	// the padding and the count either side. A slab that can't show its name
	// whole shows none of it — a clipped `rece…` is litter.
	const fits = (s) => bw * (s.n / (bar.total || 1)) >= 14 + s.label.length * 6.1;
</script>

<div class="bar" bind:clientWidth={bw} on:mouseleave={on_out} role="group">
	{#each bar.slabs as s (s.key ?? s.word)}
		<button
			class="slab"
			class:on={chosen(s)}
			style="--w:{s.n}; --c:{colour(s)}"
			title={`${s.word ?? s.label} — ${s.n.toLocaleString()}`}
			on:mouseenter={() => on_hover(s)}
			on:focus={() => on_hover(s)}
			on:click={() => on_take(s)}
		>
			{#if fits(s)}
				<span>{s.label}</span>
			{/if}
		</button>
	{/each}
	{#if bar.rest > 0}
		<span
			class="slab rest"
			style="--w:{bar.rest}"
			title={`${bar.words - bar.slabs.length} more — ${bar.rest.toLocaleString()}`}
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
		margin: 0;
		padding: 0;
		border: 0;
		border-radius: 2px;
		font: inherit;
		font-size: 11px;
		color: var(--background-body);
		cursor: pointer;
		background: color-mix(in srgb, var(--c) 62%, var(--background));
		transition:
			background 200ms ease,
			box-shadow 120ms ease;
	}
	.slab:hover {
		background: var(--c);
	}
	.slab.on {
		background: var(--c);
		box-shadow: inset 0 0 0 2px var(--text-bright);
	}
	.slab span {
		overflow: hidden;
		white-space: nowrap;
		font-weight: 600;
		padding: 0 4px;
	}
	/* the tail: how much the slabs aren't saying */
	.slab.rest,
	.slab.empty {
		background: var(--background);
		cursor: default;
		min-width: 4px;
	}
	/* nothing here yet — the slot holds its height (stillness) and wears
	   a faint hatch, so an empty bar reads as "waiting", not "broken" */
	.slab.empty {
		flex: 1;
		box-sizing: border-box;
		border: 1px dashed color-mix(in srgb, var(--text-muted) 25%, transparent);
		border-radius: 3px;
		background: repeating-linear-gradient(
			-45deg,
			color-mix(in srgb, var(--text-muted) 8%, transparent) 0 3px,
			transparent 3px 8px
		);
	}
</style>
