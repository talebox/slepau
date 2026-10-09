<script>
	/**
	 * **Bars** — the kit's stacked-bar paint (`docs/ui/vreji.md`, "One paint
	 * language"). One column per bucket, one segment per dataset, straight off
	 * the same `/query` bucket vectors `Spark` draws.
	 *
	 * **It updates in place**, which is the point: the columns are keyed by
	 * index, so a repoll or a chip-tap moves heights that CSS transitions —
	 * there is no rebuild, so there is no blank-and-reset. That was frappe's
	 * one unfixable habit, and it's gone by construction here rather than by
	 * patching a lifecycle.
	 *
	 * Data-shaped props, no options bag: `datasets`, `labels`, `height`. No
	 * colour prop on the paint — a dataset may carry its own `color` (an ink
	 * from `paint/tones.js`, e.g. `series_color_for(name)` so a named series
	 * keeps its colour across filters); without one, series take the room's
	 * hue stepped by index, so the same call gives a legend elsewhere the
	 * matching swatch.
	 *
	 * Deliberately no axis. An axis is a different paint with a different
	 * shape, and it joins this kit when it has a real second consumer (samn's
	 * `Limb`) to prove it — not as a flag on this one.
	 */
	import { series_color } from "./tones";

	/** `[{name, values: [n, …], color?}]` — bottom of the stack first. */
	export let datasets = [];
	/** One label per bucket. Thinned to what fits; `[]` draws none. */
	export let labels = [];
	/** The plot's height, in px. */
	export let height = 220;
	/** How the tooltip says a column's total. */
	export let unit = "";

	$: n = Math.max(0, ...datasets.map((d) => d.values?.length ?? 0));
	$: totals = Array.from({ length: n }, (_, i) =>
		datasets.reduce((a, d) => a + (d.values?.[i] ?? 0), 0),
	);
	// A flat zero row still paints as a floor, never as a divide by nothing.
	$: max = Math.max(1, ...totals);
	// Ticks the eye can read: at most eight, evenly spaced.
	$: every = Math.max(1, Math.ceil(n / 8));
	$: title_of = (i) =>
		[labels[i], `${totals[i]}${unit ? " " + unit : ""}`]
			.filter(Boolean)
			.join(" — ");
</script>

{#if n}
	<div class="bars">
		<div class="plot" style="height:{height}px">
			{#each totals as total, i (i)}
				<div class="col" title={title_of(i)}>
					{#each datasets as d, j (d.name ?? j)}
						<div
							class="seg"
							style="height:{((d.values?.[i] ?? 0) / max) *
								100}%;background:{d.color ?? series_color(j)}"
						/>
					{/each}
				</div>
			{/each}
		</div>
		{#if labels.length}
			<div class="axis">
				{#each totals as _, i (i)}
					<span class="tick">{i % every === 0 ? (labels[i] ?? "") : ""}</span>
				{/each}
			</div>
		{/if}
	</div>
{/if}

<style>
	.bars {
		width: 100%;
	}
	.plot {
		display: flex;
		align-items: flex-end;
		gap: 1px;
	}
	.col {
		flex: 1;
		min-width: 1px;
		height: 100%;
		display: flex;
		flex-direction: column-reverse;
		justify-content: flex-start;
		border-radius: 2px 2px 0 0;
		overflow: hidden;
	}
	.col:hover {
		background: var(--background-alt);
	}
	.seg {
		width: 100%;
		/* The repaint: heights move, they don't jump-cut. */
		transition: height 0.35s cubic-bezier(0, 0.9, 0.9, 1);
	}
	.axis {
		display: flex;
		gap: 1px;
		margin-top: 0.25em;
	}
	.tick {
		flex: 1;
		min-width: 0;
		font-size: 0.7em;
		opacity: 0.6;
		white-space: nowrap;
		overflow: visible;
	}
</style>
