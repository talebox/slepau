<script>
	/**
	 * **Spark** — the kit's line paint (`docs/ui/vreji.md`, "One paint
	 * language"). A bucket vector as one small polyline: how a number moved,
	 * beside the sentence that says what it is.
	 *
	 * `null` buckets are gaps and break the line — a gap must never paint as a
	 * zero, because a zero reads as a fact ("disk empty", "nobody came").
	 *
	 * **It updates in place.** The `<path>` element is the same node across
	 * every repoll and every chip-tap; only its `d` changes. That is the whole
	 * reason this kit exists — nothing rebuilds, so nothing blanks.
	 *
	 * Data-shaped props, no options bag: `buckets`, `tone`, and the box. Colour
	 * comes from the CSS vars (`--links`, the status tones); there is no colour
	 * prop, and a bar is not a mode of this — `Bars.svelte` exists.
	 */

	/** The vector. Numbers paint, `null`/`undefined` are gaps. */
	export let buckets = [];
	/** The box, in px. The line fills it; the viewBox is unitless. */
	export let width = 96;
	export let height = 22;
	/** `""` | `"ok"` | `"warn"` | `"bad"` — which var the stroke takes. */
	export let tone = "";
	/** Stretch to the container instead of holding `width`. */
	export let wide = false;
	/** Fill the area under the line down to the baseline, so the line reads
	    as a shape with a ground instead of a wire floating in the box. */
	export let area = false;

	$: nums = buckets.filter((v) => v != null);
	$: max = Math.max(...nums);
	$: min = Math.min(...nums);
	$: span = max - min;
	$: step = buckets.length > 1 ? width / (buckets.length - 1) : width;
	$: y_of = (v) =>
		span ? height - 2 - ((v - min) / span) * (height - 4) : height / 2;
	// One run per stretch of known buckets; a null breaks it (a gap must
	// never paint as a zero). Each run becomes a stroke path, and when
	// `area` is set, a filled area path closed down to the baseline.
	$: runs = (() => {
		const out = [];
		let pts = [];
		buckets.forEach((v, i) => {
			if (v == null) {
				if (pts.length) out.push(pts);
				pts = [];
				return;
			}
			pts.push({ x: (i * step).toFixed(1), y: y_of(v).toFixed(1) });
		});
		if (pts.length) out.push(pts);
		return out;
	})();
	$: paths = runs.map((pts) =>
		pts.map((p, i) => `${i ? "L" : "M"}${p.x} ${p.y}`).join(" "),
	);
	$: areas = runs.map((pts) => {
		if (!pts.length) return "";
		const first = pts[0];
		const last = pts[pts.length - 1];
		const line = pts.map((p) => `L${p.x} ${p.y}`).join(" ");
		return `M${first.x} ${height} ${line} L${last.x} ${height} Z`;
	});
</script>

{#if nums.length}
	<svg
		class="spark {tone}"
		class:wide
		viewBox="0 0 {width} {height}"
		preserveAspectRatio="none"
		style="width:{wide ? '100%' : width + 'px'};height:{height}px"
		aria-hidden="true"
	>
		<!-- Keyed by index: the same node holds across a repaint, so the line
		     moves rather than being rebuilt. The area, when set, paints before
		     the stroke so the line sits on top of its own ground. -->
		{#if area}
			{#each areas as d, i (i)}
				<path class="area" {d} />
			{/each}
		{/if}
		{#each paths as d, i (i)}
			<path {d} />
		{/each}
	</svg>
{/if}

<style>
	.spark {
		display: inline-block;
		vertical-align: middle;
		flex-shrink: 1;
	}
	.spark.wide {
		display: block;
	}
	.spark path {
		fill: none;
		stroke: var(--links);
		stroke-width: 1.5;
		/* The geometry can't tween, but the ink can: a repaint arrives rather
		   than cutting. */
		transition: opacity 0.3s ease;
	}
	.spark.ok path {
		stroke: var(--tone-ok);
	}
	.spark.warn path {
		stroke: var(--tone-warn);
	}
	.spark.bad path {
		stroke: var(--tone-bad);
	}
	.spark path.area {
		fill: var(--links);
		opacity: 0.15;
		stroke: none;
	}
	.spark.ok path.area {
		fill: var(--tone-ok);
	}
	.spark.warn path.area {
		fill: var(--tone-warn);
	}
	.spark.bad path.area {
		fill: var(--tone-bad);
	}
</style>
