<script>
	/**
	 * One rack: the rim, unrolled — a straight length of teeth, sliding.
	 *
	 * Three of them in the machine and they are all the same part: the train's
	 * left and right (which are the one rim, unrolled, so both are drivers), and
	 * the curve's single rail. The drawing is `gears.js`'s; what is here is the
	 * slide and the metal.
	 *
	 * It is drawn past both ends so the slide never shows a gap — no clip is
	 * needed, the <svg>'s own viewBox is that frame already, and stacking a
	 * second clip on the exact same edge is what left Firefox a wobbling seam:
	 * two independent float roundings of one boundary.
	 */
	/** the tooth strip, from the solver */
	export let d = "";
	/** how far it travels in one machine cycle, in module units */
	export let slide = 0;
</script>

<g class="rack" style="--slide:{slide}px">
	<path {d} />
</g>

<style>
	/* The machined part: the rim and its unrolled selves. `--phi` is the one
	   clock (see Gears.svelte's header) — nothing here has a timeline of its
	   own, which is what keeps a recreated rack meshed with gears that have
	   been turning since page load. will-change promotes it to its own
	   compositor layer, so the clock's per-frame write moves a matrix instead
	   of repainting the strip. */
	.rack {
		fill: var(--rim);
		stroke: var(--text-main);
		transform: translateY(calc(var(--phi) * var(--slide)));
		will-change: transform;
	}
	/* Safety is the *frame's* channel, and a rack is the frame. Never a gear —
	   those carry sync, and one element carrying two greens is one green too
	   many. The ancestor is Gears.svelte's <svg>, hence :global. */
	:global(.safe) .rack {
		stroke: var(--tone);
	}
	/* Link hygiene (docs/ui/chrome.md): the metal is painted through var(--rim)
	   and Chromium's visited-link pass drops custom properties, so a visited
	   rack would come out SVG's initial black. Literal first, then the var —
	   water.css's own pattern. */
	:global(.frame) .rack path {
		fill: #ccc;
		fill: var(--rim);
	}
	:global(.frame[href]:hover) .rack path {
		fill: #e0e0e0;
		fill: oklch(
			calc(var(--rim-l) + var(--grain-d)) calc(var(--c-acc) * var(--rim-cm))
				var(--rim-h)
		);
	}
	/* the clock is frozen for reduced motion, so the layer isn't earning its keep */
	@media (prefers-reduced-motion: reduce) {
		.rack {
			will-change: auto;
		}
	}
</style>
