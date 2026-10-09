<script>
	/**
	 * The rim's finish: short notches scattered over the band.
	 *
	 * Concentric turning marks were the first try and were wrong — perfectly
	 * rotationally symmetric, so they held dead still while the ring turned and
	 * read as a drawn diagram rather than a worked surface. Scattered marks turn
	 * *with* the metal, which is the whole difference.
	 *
	 * One path for the lot of them, and it goes wherever the metal goes: inside
	 * the ring's own turning group, or on a rack's conveyor. That is the only
	 * difference between the two poses, and it is `D`.
	 */
	import Conveyor from "./Conveyor.svelte";

	/** the speckle, from the solver — empty for a plain rim */
	export let d = "";
	/** the loop it rides on a rack; 0 on the ring, which turns it itself */
	export let D = 0;
	export let slide = 0;
</script>

{#if d}
	{#if D}
		<Conveyor {slide} {D} let:dy>
			<path class="grain" {d} transform="translate(0 {dy})" />
		</Conveyor>
	{:else}
		<path class="grain" {d} />
	{/if}
{/if}

<style>
	/* fill:none matters twice over — the svg fills everything by default, and
	   the rim's own `fill: var(--rim)` would inherit here, so each notch would
	   come out a disc painted over the metal rather than a line scored into it */
	.grain {
		fill: none;
		stroke: oklch(
			calc(var(--rim-l) + var(--grain-d)) calc(var(--c-acc) * var(--rim-cm))
				var(--rim-h)
		);
		stroke-width: var(--grain-w);
		stroke-linecap: round;
	}
</style>
