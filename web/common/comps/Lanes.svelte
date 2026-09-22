<script>
	/**
	 * **One bar, two lanes** (`docs/ingest_status.md` §4b) — split out of
	 * `apps/kurji/Ingest.svelte` so every card that draws a run's wait
	 * draws the same bar: the file lane on top as dashes, the byte lane
	 * below as ground, each filling left→right against its own total, with
	 * the numbers inside at the two ends. The point is the *divergence*:
	 * four thousand small files race the file lane while the byte lane
	 * crawls, and one big video does the reverse.
	 *
	 * A lane is a shape, not a number: `{frac, label}` — `frac` the
	 * `0…1` it fills, `label` the words at its end. `apps/kurji/ingest.js`'s
	 * `bar_of` (a box's run row) and `common/utils/uploads.js`'s
	 * `upload_bar` (the browser's own upload, a `batch_upload` event) are
	 * the shapers; this component never counts anything of its own. The
	 * caller brings the width — the card's own `20rem` — because the two
	 * ends need their room.
	 */
	export let files = { frac: 0, label: "" };
	export let bytes = { frac: 0, label: "" };
</script>

<div class="bar">
	<i class="lane files" style={`--fill: ${files.frac * 100}%`} />
	<i class="lane bytes" style={`--fill: ${bytes.frac * 100}%`} />
	<span class="end files">{files.label}</span>
	<span class="end bytes">{bytes.label}</span>
</div>

<style>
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
