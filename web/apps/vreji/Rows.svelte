<script>
	/**
	 * One compact list panel — people, visitors, or services. One column
	 * grid shared by every row: name | count | spark | last seen — the same
	 * template in all three panels, so the lists read as one table split
	 * into three frames.
	 *
	 * Every name is a chip-adder: tap one and every panel repaints filtered by
	 * it. The tail the server rolled into "other" is a plain row, not a chip —
	 * "other" is not a filter, and the ledger reaches everything it holds with
	 * the same chips.
	 *
	 * Renders nothing at all when the store says the panel isn't earning its
	 * frame. One line beats an empty box; no line at all beats a line the head
	 * already said.
	 */
	import PassedSince from "@comps/PassedSince.svelte";
	import Spark from "@comps/paint/Spark.svelte";
	import Chip from "./Chip.svelte";

	/** The panel's word, lowercase — it's a label, not a heading. */
	export let title;
	/** "user" | "ip" | "key" — what a name in this list filters by. */
	export let kind;
	/** `{rows, other, show}` from the store. */
	export let panel;
	/** Whether a row carries its "last seen". Services don't. */
	export let when = true;

	// A service list holds prefixes; the chip has to be the wildcard.
	$: value_of = (name) => (kind === "key" ? `${name}_%` : name);
</script>

{#if panel.show}
	<div class="panel">
		<h3>{title}</h3>
		<div class="rows">
			{#each panel.rows as [name, g] (name)}
				<div class="rowline">
					<span class="name"
						><Chip {kind} value={value_of(name)}>{name}</Chip></span
					>
					<span class="count">{g.count}</span>
					<!-- The cell, not the svg, is the grid item: an empty bucket
					     vector renders no spark, and a missing cell would slide
					     the row's neighbours into the wrong columns. -->
					<span class="spark-cell"><Spark buckets={g.buckets ?? []} wide /></span>
					{#if when}
						<span class="muted when"
							><PassedSince epoch_seconds={g.last_time} /></span
						>
					{/if}
				</div>
			{/each}
			{#if panel.other}
				<div class="rowline">
					<span class="name muted">everyone else</span>
					<span class="count">{panel.other.count}</span>
				</div>
			{/if}
		</div>
	</div>
{/if}
