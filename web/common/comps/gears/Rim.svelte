<script>
	/**
	 * The frame's word, riding the frame.
	 *
	 * One component for both poses because it is one idea and one set of tones:
	 * a word *in* the metal, moving with the surface it is cut into. What
	 * changes between them is only what "with the surface" means —
	 *
	 *   - **ring**  — it turns, one full revolution per loop, which is the only
	 *     period at which letters come back around seamlessly. That is the
	 *     ring's own `--turn`, on the *unbounded* fraction: a machine cycle is a
	 *     whole number of teeth, so a gear may wrap there, but a word wrapped
	 *     per cycle would snap home mid-spin.
	 *   - **train** — it travels, down each rack's own gutter, each rack its own
	 *     way, at the teeth's speed (see Conveyor).
	 *
	 * The etch is the same cut in both: the wall above, the floor, the wall
	 * below — three copies of the word a whisker either side of each other,
	 * legible from its edges rather than from its colour. See `cut` in
	 * Gears.svelte for why the offset is geometry and not CSS.
	 */
	import Conveyor from "./Conveyor.svelte";
	import { TEXT_DY } from "@utils/gears";

	/** "ring" or "train" — the curve has no rim word */
	export let pose = "ring";
	/** the word the frame carries — "Talebox", or the family's spoken name */
	export let word = "Talebox";
	/** the solver's answer for that pose */
	export let sol;
	/** `{D, y0, slides}`, the loop the train's words ride. Null on the ring. */
	export let conveyor = null;
	export let etch = false;
	/** the cut's relief, as a fraction of the word's cap height */
	export let cut = 0.1;
</script>

{#if pose === "ring"}
	<g class="rim-spin" style="--turn:{sol.turn}deg">
		<path id="rim-top" d={sol.top} class="pin" />
		<path id="rim-bottom" d={sol.bottom} class="pin" />
		<!-- The ring's cut is drawn but not fitted. The offsets have to be three
		     arcs and not a `y`, because a `<text>` carrying a `<textPath>` has its
		     own x/y ignored — the path *is* the position — and `solve_ring`
		     returns those arcs (top_lo/hi, bottom_lo/hi). What never settled at
		     this type size is the tone tradeoff, not the geometry; kept here
		     rather than deleted, because the day the rim carries bigger type it
		     is simply correct. Never an SVG filter: this band lives inside a
		     per-frame transformed, will-change promoted layer, and a filter in
		     there re-evaluates every single frame. -->
		{#if etch}
			<!-- <path id="rim-top-lo" d={sol.top_lo} class="pin" />
			<path id="rim-bottom-lo" d={sol.bottom_lo} class="pin" />
			<path id="rim-top-hi" d={sol.top_hi} class="pin" />
			<path id="rim-bottom-hi" d={sol.bottom_hi} class="pin" />
			<text font-size={sol.font} class="rim-name wall etched">
				<textPath href="#rim-top-lo" startOffset="50%">Talebox</textPath>
			</text>
			<text font-size={sol.font} class="rim-sub wall etched">
				<textPath href="#rim-bottom-lo" startOffset="50%">your story</textPath>
			</text>
			<text font-size={sol.font} class="rim-name bevel etched">
				<textPath href="#rim-top-hi" startOffset="50%">Talebox</textPath>
			</text>
			<text font-size={sol.font} class="rim-sub bevel etched">
				<textPath href="#rim-bottom-hi" startOffset="50%">your story</textPath>
			</text> -->
		{/if}
		<!-- centring rides a tspan inside the textPath (see TEXT_DY) -->
		<text font-size={sol.font} class="rim-name" class:etched={etch}>
			<textPath href="#rim-top" startOffset="50%"
				><tspan dy={TEXT_DY}>{word}</tspan></textPath
			>
		</text>
		<text font-size={sol.font} class="rim-sub" class:etched={etch}>
			<textPath href="#rim-bottom" startOffset="50%"
				><tspan dy={TEXT_DY}>your story</tspan></textPath
			>
		</text>
	</g>
{:else}
	<!-- the two racks carry a word each, and they are the same word twice over:
	     one copy travelling the rack's whole length, wrapping around the end.
	     Here a plain `y` does carry the cut — these are not on a path, and the
	     rotation is shared, so the offset lands in the letters' own down. -->
	{#each [0, 1] as k}
		<Conveyor slide={conveyor.slides[k]} D={conveyor.D} let:dy>
			{#each etch ? [-1, 1, 0] : [0] as b}
				<text
					class:rim-name={!k}
					class:rim-sub={!!k}
					class:etched={etch}
					class:bevel={b > 0}
					class:wall={b < 0}
					font-size={sol.rim.font}
					dy={TEXT_DY}
					transform="rotate({k ? 90 : -90} {sol.rim.x[k]} {conveyor.y0 + dy})"
					x={sol.rim.x[k]}
					y={conveyor.y0 + dy + b * sol.rim.font * cut - (k ? 0.2 : 0)}
					>{k ? "your story" : word}</text
				>
			{/each}
		</Conveyor>
	{/each}
{/if}

<style>
	/* same as a gear's, and for the same reasons: the path is centred on its own
	   origin so the turn is about 0 0 (CSS's default origin is the box's
	   middle), and the layer promotion keeps the clock's per-frame write off the
	   main thread. `--spin` is the entrance's and is zero for the frame, which
	   never flies. */
	.rim-spin {
		transform-origin: 0 0;
		transform: rotate(calc(var(--phiu) * var(--turn) + var(--spin)));
		will-change: transform;
	}
	/* drawn for its geometry only — a text guide */
	.pin {
		fill: none;
		stroke: none;
	}
	.rim-name {
		font-weight: bold;
	}
	.rim-sub {
		fill: var(--text-muted);
	}
	.rim-name,
	.rim-sub {
		letter-spacing: 0.02em; /* em, not unitless — unitless is invalid CSS */
		word-spacing: 0.2em;
	}
	/* The cut, in three tones around the rim's own: the floor of the groove, the
	   wall the light misses, and the wall it catches. All three are the *metal*,
	   shaded — see --rim-l in water.css for why the metal had to leave
	   --background to make any of this possible.

	   The one rule everything else follows from: **the body of the letter is the
	   metal.** A groove is not a different material, it is the same rim a little
	   lower down, so the floor keeps the rim's own tone and colour and is only
	   shaded a step by sitting in its own shadow. Give the body a tone of its
	   own and the eye has no choice but to read paint — and then the light wall
	   under it stops being a lit edge and becomes a white drop shadow, which is
	   exactly what it looked like.

	   So the reading comes from the two walls, and the *offset* is what has to
	   stay small: about a pixel. Wide offsets are what turn three copies of a
	   word into a ghost of one. Tight offset, quiet floor, walls that carry the
	   contrast — all three at once, or it is ink, or it is a blur.

	   Every tone here is one number off --rim-l, so the relationship survives any
	   retune of the metal, and /web/hue turns all of them.

	   Both lines take the one fill and the one weight. "your story" as muted,
	   unbolded text was a second-class citizen at ink contrast and simply gone at
	   etch contrast. */
	.rim-name.etched,
	.rim-sub.etched {
		fill: oklch(var(--etch-floor-l) var(--etch-c) var(--rim-h));
		font-weight: bold;
	}
	/* the walls are the same word, so they match the rule above exactly — they
	   win on order, which is why they must stay below it */
	.wall.etched {
		fill: oklch(calc(var(--etch-floor-l) - var(--etch-d)) var(--etch-c) var(--rim-h));
	}
	.bevel.etched {
		fill: oklch(calc(var(--etch-floor-l) + var(--etch-d)) var(--etch-c) var(--rim-h));
	}
	@media (prefers-reduced-motion: reduce) {
		.rim-spin {
			will-change: auto;
		}
	}
</style>
