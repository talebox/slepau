<script>
	/**
	 * **One bar, two lanes** (`docs/ingest_status.md` §4b) — split out of
	 * `apps/kurji/Ingest.svelte` so every card that draws a run's wait
	 * draws the same bar: **the two lanes share the whole box** — the byte
	 * lane's ground under the file lane's dashes, both filling the full
	 * height, each left→right against its own total, with the numbers
	 * inside at the two ends. They are told apart by *weight*, never by a
	 * split or a second colour. The point is the *divergence*: four
	 * thousand small files race the file lane while the byte lane crawls,
	 * and one big video does the reverse.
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
	<i class="lane bytes" style={`--fill: ${bytes.frac * 100}%`} />
	<i class="lane files" style={`--fill: ${files.frac * 100}%`} />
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

	/* The fills stay low-alpha and leave the numbers readable where they run
	   under them (§4b) — the file lane a 4px dash every 12px, the byte lane a
	   solid ground — and they never wear a colour of their own: the strip's
	   hue, the rail's own (`Correlation.svelte`'s `--sc`), falls back to links
	   outside the rail. **Both lanes are the whole box** (the owner's own
	   words: two bars in the same space, not one above the other), so the
	   ground is drawn first and the dashes ride over it. The dash is 4px on a
	   12px period because 4 CSS px is a whole device pixel at every
	   quarter-step zoom a screen asks for (device px: 1x 4 on / 8 off, 1.25x
	   5/10, 1.5x 6/12, 2x 8/16, 3x 12/24): the shipped 2px/3px comb — 64
	   stripes at a 40% duty across the bar — snapped at 125% into an uneven
	   2–3px on / 3–4px off and read as a barcode rather than a lane. */
	.lane {
		position: absolute;
		inset: 0;
		width: var(--fill, 0%);
	}
	.lane.bytes {
		background: color-mix(in srgb, var(--sc, var(--links)) 30%, transparent);
	}
	.lane.files {
		background: repeating-linear-gradient(
			90deg,
			color-mix(in srgb, var(--sc, var(--links)) 70%, transparent) 0 4px,
			transparent 4px 12px
		);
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
		height: 100%;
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
