<script>
	/**
	 * A tiny inline sparkline for a bucket vector. `null` buckets are gaps
	 * and break the line — a gap must never paint as a zero (a zero reads as
	 * a fact, e.g. "disk empty").
	 */
	export let buckets = [];
	export let width = 96;
	export let height = 22;
	/** "" | "ok" | "warn" | "bad" — the stroke. */
	export let tone = "";

	$: nums = buckets.filter((v) => v != null);
	$: max = Math.max(...nums);
	$: min = Math.min(...nums);
	$: span = max - min;
	$: step = buckets.length > 1 ? width / (buckets.length - 1) : width;
	$: y_of = (v) =>
		span ? height - 2 - ((v - min) / span) * (height - 4) : height / 2;
	// One path per run of known buckets; a null starts a new path.
	$: paths = (() => {
		const segs = [];
		let d = "";
		buckets.forEach((v, i) => {
			if (v == null) {
				if (d) segs.push(d);
				d = "";
				return;
			}
			const x = (i * step).toFixed(1);
			const y = y_of(v).toFixed(1);
			d += d ? ` L${x} ${y}` : `M${x} ${y}`;
		});
		if (d) segs.push(d);
		return segs;
	})();
</script>

{#if nums.length}
	<svg
		class="spark {tone}"
		viewBox="0 0 {width} {height}"
		preserveAspectRatio="none"
		style="width:{width}px;height:{height}px"
		aria-hidden="true"
	>
		{#each paths as d}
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
	.spark path {
		fill: none;
		stroke: var(--links);
		stroke-width: 1.5;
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
</style>
