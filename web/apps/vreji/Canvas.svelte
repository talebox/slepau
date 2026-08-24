<script>
	/**
	 * The canvas: the activity paint, and the three lists beside it.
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
	import { series_color } from "@comps/paint/tones";
	import Chip from "./Chip.svelte";
	import Rows from "./Rows.svelte";
	import { room$ } from "./store";

	$: d = $room$.data;
	// The plan's "and the grid reflows" (docs/ui/vreji.md, panels adjust to
	// their data): when no list earned its frame — or there's no paint — the
	// two-column split would hold a dead zone, so the canvas goes solo and
	// whichever side remains takes the whole width.
	$: has_lists = d.people.show || d.visitors.show || d.services.show;
</script>

{#if d.activity || has_lists}
	<div class="canvas" class:solo={!d.activity || !has_lists}>
		{#if d.activity}
			<div class="panel activity">
				<!-- The legend is vreji's, not the kit's: these names are chips, and
				     a paint that knew about chips would be a paint that knew about
				     vreji. Same index, same colour. -->
				<div class="legend">
					{#each d.activity.datasets as ds, i (ds.name)}
						<span class="key">
							<i class="swatch" style="background:{series_color(i)}" />
							{#if ds.name === "other"}
								<span class="muted">other</span>
							{:else}
								<Chip kind="key" value="{ds.name}_%">{ds.name}</Chip>
							{/if}
						</span>
					{/each}
				</div>
				<Bars
					datasets={d.activity.datasets}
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
	</div>
{/if}
