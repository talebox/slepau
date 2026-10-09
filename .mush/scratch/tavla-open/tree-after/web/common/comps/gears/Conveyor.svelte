<script>
	/**
	 * A loop that carries something down a rack.
	 *
	 * The rack's own teeth wrap on the tooth pitch, which is far too short a
	 * period for anything written on it: a word wrapped per tooth would snap
	 * home mid-slide. So whatever rides the metal — the rim's word, the finish
	 * scattered over it — rides *this* instead: the same speed as the teeth, on
	 * the longer loop the gaps left for it belong to (`train.rim.D`, longer than
	 * the visible rack plus the word itself, so there is never more than one on
	 * screen).
	 *
	 * Three copies, at -D, 0 and +D, and a slide of exactly D per loop: the one
	 * behind takes over from the one leaving, seamlessly. The slot gets each
	 * copy's offset — how it uses it is the rider's business, since a `<text>`
	 * that has to rotate about its own point can't take a plain translate.
	 */
	/** ±D — which way this rack runs */
	export let slide = 0;
	/** the wrap period, in module units */
	export let D = 0;
</script>

<g class="conveyor" style="--slide:{slide}px">
	{#each [-1, 0, 1] as i}
		<slot dy={i * D} />
	{/each}
</g>

<style>
	/* --phi2 is the one clock read at the conveyor's own period — same clock,
	   different divisor, so this can never drift from the teeth it rides */
	.conveyor {
		transform: translateY(calc(var(--phi2) * var(--slide)));
		will-change: transform;
	}
	@media (prefers-reduced-motion: reduce) {
		.conveyor {
			will-change: auto;
		}
	}
</style>
