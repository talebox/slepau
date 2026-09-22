<script>
	/**
	 * The ingest card (`docs/ingest_status.md` §4b) — the one surface a run's
	 * view has: one bar, two lanes, files over bytes, each filling
	 * left→right against its own total, with the counts inside at the two
	 * ends. The point is the *divergence*: four thousand small files race the
	 * file lane while the byte lane crawls, and one big video does the
	 * reverse. No percentage in words, no rate, no graph.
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
		<div class="bar">
			<i class="lane files" style={`--fill: ${bar.files.frac * 100}%`} />
			<i class="lane bytes" style={`--fill: ${bar.bytes.frac * 100}%`} />
			<span class="end files">{bar.files.label}</span>
			<span class="end bytes">{bar.bytes.label}</span>
		</div>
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

	/* One bar, the rail's own axis height, two lanes overlaid in it (§4b):
	   the file lane top, the byte lane below, both filling left→right
	   against their own total. The lanes differ by weight, not colour —
	   the file lane as the rail's dashes (thin, brighter), the byte lane as
	   the solid ground; two same-hue halves would otherwise read as one
	   dirty bar. */
	.bar {
		position: relative;
		height: 2.6em;
		/* the rail's own row type (`Correlation.svelte`'s `.corr`), so the
		   room keeps one bar language */
		font-size: 0.72em;
		font-variant-numeric: tabular-nums;
		border: 1px solid var(--border);
		border-radius: 3px;
		background: var(--background);
		overflow: hidden;
		/* a fixed `ch` width per end, sized for the worst case: the digits
		   grow inward from a fixed anchor, so neither end of the bar moves
		   when a count gains a digit. Past the width the words spill toward
		   the middle rather than clip — a number is never cut. */
		--files-end: 13ch;
		--bytes-end: 12ch;
	}

	/* the hairline the two lanes share: without it, two low-alpha fills in
	   one box read as one bar, not a top and a bottom */
	.bar::before {
		content: "";
		position: absolute;
		z-index: 1;
		left: 0;
		right: 0;
		top: 50%;
		border-top: 1px solid var(--border);
		opacity: 0.7;
		pointer-events: none;
	}

	/* The fills stay low-alpha and leave the numbers readable where they run
	   under them (§4b) — 1px dashes every 3px for the file lane, a solid
	   ground for the byte lane — and they never wear a colour of their own:
	   the strip's hue, the rail's own (`Correlation.svelte`'s `--sc`), falls
	   back to links outside the rail. */
	.lane {
		position: absolute;
		left: 0;
		width: var(--fill, 0%);
	}
	.lane.files {
		top: 0;
		height: 50%;
		background: repeating-linear-gradient(
			90deg,
			color-mix(in srgb, var(--sc, var(--links)) 70%, transparent) 0 1px,
			transparent 1px 3px
		);
	}
	.lane.bytes {
		bottom: 0;
		height: 50%;
		background: color-mix(in srgb, var(--sc, var(--links)) 30%, transparent);
	}

	/* The numbers sit inside the bar at its two ends: files left, bytes
	   right. Each end is one fixed-width box, anchored to its own edge and
	   aligned away from the middle, so nothing jumps as digits grow. No plan
	   leaves a count with no denominator — and a lane with nothing to fill
	   against stays empty, never a made-up width. */
	.end {
		position: absolute;
		z-index: 2;
		display: flex;
		align-items: center;
		height: 50%;
		white-space: nowrap;
		color: var(--text-bright);
	}
	.end.files {
		top: 0;
		left: 0.4em;
		width: var(--files-end);
		justify-content: flex-start;
	}
	.end.bytes {
		bottom: 0;
		right: 0.4em;
		width: var(--bytes-end);
		justify-content: flex-end;
	}
</style>
