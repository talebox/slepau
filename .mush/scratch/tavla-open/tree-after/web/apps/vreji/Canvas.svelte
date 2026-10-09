<script>
	/**
	 * The canvas: the activity paint and the ledger in one column, the three
	 * lists beside them.
	 *
	 * The ledger arrives as the slot and stands under the paint — they are
	 * the same question (what's happening) at two zooms, and a ledger laid
	 * full-width under everything was a 40em column of text alone in an 80em
	 * band. The lists keep the other column: who and what, beside when.
	 *
	 * **Panels adjust to their data** (docs/ui/vreji.md, second pass). A panel
	 * earns its frame by adding rows the head didn't already say — a one-person
	 * box gets no people panel, because the story sentence already named them.
	 * That judgement is made once, in the store; here it just reflows.
	 *
	 * The activity paint is `Bars` from the house kit over the same `/query`
	 * buckets everything else draws. It updates in place — the columns are the
	 * same nodes across a repoll, so heights move rather than the chart being
	 * rebuilt.
	 */
	import Bars from "@comps/paint/Bars.svelte";
	import { series_color_for } from "@comps/paint/tones";
	import Chip from "./Chip.svelte";
	import Rows from "./Rows.svelte";
	import { room$ } from "./store";

	$: d = $room$.data;
	// Colour by *name*, not index: filtering a chip away must not reshuffle
	// everyone else's colours, and a series named after a slepau paints with
	// that slepau's own hue (`series_color_for`).
	$: activity_datasets = (d.activity?.datasets ?? []).map((ds, i) => ({
		...ds,
		color: series_color_for(ds.name, i),
	}));
	// The plan's "and the grid reflows" (docs/ui/vreji.md, panels adjust to
	// their data): when no list earned its frame the two-column split would
	// hold a dead zone, so the canvas goes solo and the paint-and-ledger
	// column takes the whole width.
	$: has_lists = d.people.show || d.visitors.show || d.services.show;
</script>

<div class="canvas" class:solo={!has_lists}>
	{#if d.activity}
			<div class="panel activity">
				<!-- The legend is vreji's, not the kit's: these names are chips, and
				     a paint that knew about chips would be a paint that knew about
				     vreji. Same name, same colour. -->
				<div class="legend">
					{#each activity_datasets as ds, i (ds.name)}
						<span class="key">
							<i class="swatch" style="background:{ds.color}" />
							{#if ds.name === "other"}
								<span class="muted">other</span>
							{:else}
								<Chip kind="key" value="{ds.name}_%">{ds.name}</Chip>
							{/if}
						</span>
					{/each}
				</div>
				<Bars
					datasets={activity_datasets}
					labels={d.activity.labels}
					height={240}
					unit="visits"
				/>
			</div>
		{/if}

		{#if has_lists}
			<div class="lists">
				<Rows title="people" kind="user" panel={d.people} />
				<Rows title="visitors" kind="ip" panel={d.visitors} />
				<Rows title="services" kind="key" panel={d.services} when={false} />
			</div>
		{/if}

		<slot />
	</div>
