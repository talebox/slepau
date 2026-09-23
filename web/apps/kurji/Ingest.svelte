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
	 *
	 * **The line under the bar is the box's own end state**, decided by the
	 * box and read off the row (`ingest.js`'s `state_line`/`quiet_line`) —
	 * never derived here. The clock it is measured against is the box's too
	 * (`$snap$.now`, the page's `fold_now`): a browser clock skew must not
	 * invent or erase a run's age. A done run whose receipt landed links its
	 * bytes through the owner-gated blob door (`/kurji/blob/<hash>`), the
	 * same door the Attic walks; everything else is a plain sentence.
	 */
	import { notifications } from "@stores/notifications";
	import { bytes_to_pretty } from "@utils/utils";
	import Lanes from "@comps/Lanes.svelte";
	import { snap$ } from "./store";
	import { bar_of, quiet_line, receipt_name, state_line, title_of } from "./ingest";

	/** The run's own id — the card's key in the stack, and how it finds the
	 * row it draws. */
	export let id;

	$: n = $notifications[id];
	$: row = n?.value;
	$: bar = bar_of(row, bytes_to_pretty);
	/** The box's own clock — never `Date.now()`: every stamp the row wears
	 * is the box's, and the news window/quiet line are subtractions. */
	$: now = $snap$?.now ?? null;
	/** The box's verdict first; only a live run may add the quiet line, and
	 * only once it has gone `QUIET_AFTER_SECS` without a door call. */
	$: line = state_line(row, bytes_to_pretty) ?? quiet_line(row, now);
	/** A done run with a receipt: the line opens its bytes. The hash's
	 * absence (a receipt that has not landed) leaves it a plain span. */
	$: receipt_href =
		row?.verdict === "done" && row?.receipt?.hash
			? `/kurji/blob/${row.receipt.hash}?name=${encodeURIComponent(receipt_name(row.receipt.path))}`
			: null;
</script>

{#if row}
	<div class="ingest">
		<b class="name">{title_of(row)}</b>
		<Lanes files={bar.files} bytes={bar.bytes} />
		{#if line}
			{#if receipt_href}
				<a class="line" href={receipt_href} target="_blank" rel="noopener">{line}</a>
			{:else}
				<span class="line">{line}</span>
			{/if}
		{/if}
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

	.line {
		display: block;
		margin: 0.35em 0 0;
		font-size: 0.85em;
		color: var(--text-muted);
	}
</style>
