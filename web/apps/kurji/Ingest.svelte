<script>
	/**
	 * The ingest card (`docs/ingest_status.md` §4b) — the one surface a run's
	 * view has: one bar, two lanes (`@comps/Lanes.svelte`), files over bytes,
	 * each filling left→right against its own total. The point is the
	 * *divergence*: four thousand small files race the file lane while the
	 * byte lane crawls, and one big video does the reverse. No percentage in
	 * words, no rate, no graph.
	 *
	 * It owns no state. The notification stack holds it
	 * (`common/stores/notifications.ts`), keyed by the run's own id and
	 * updated **in place** by every event; the card finds its own entry by
	 * that id rather than taking the row as a prop — the store mutates one
	 * object, so a prop the keyed `{#each}` never saw change would never
	 * re-render. The bar's arithmetic and words are the pure module's
	 * (`ingest.js`), and the byte formatter is handed in because `utils.js`
	 * reaches for the browser at import time (`facts.js`'s own hand-off).
	 */
	import { notifications } from "@stores/notifications";
	import { bytes_to_pretty } from "@utils/utils";
	import Lanes from "@comps/Lanes.svelte";
	import { bar_of, title_of } from "./ingest";

	/** The run's own id — the card's key in the stack, and how it finds the
	 * row it draws. */
	export let id;

	$: n = $notifications[id];
	$: row = n?.value;
	$: bar = bar_of(row, bytes_to_pretty);
</script>

{#if row}
	<div class="ingest">
		<b class="name">{title_of(row)}</b>
		<Lanes files={bar.files} bytes={bar.bytes} />
	</div>
{/if}

<style>
	.ingest {
		/* wider than the stack's 10rem toast strip: the two ends need their
		   room, or the bar between them is a sliver */
		width: 20rem;
	}

	.name {
		display: block;
		margin: 0 0 0.3em;
		font-weight: 600;
	}
</style>
