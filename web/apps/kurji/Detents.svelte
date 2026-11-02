<script>
	/**
	 * How sure the box has to be, for one chosen chip (item 8).
	 *
	 * Three rules:
	 * - **Named by outcome, never by number.** 0.62 means one thing for a
	 *   name a person typed and another for a placard's guess, so a single
	 *   float across all of them lies. Three words — certain · likely ·
	 *   maybe — and the counts do the talking, in the same `+N` grammar
	 *   the pills speak.
	 * - **Always rendered, always the same height.** A control that
	 *   appeared the moment you chose something would shove every strip
	 *   under it down the rail, which is the one thing this room may not
	 *   do. With nothing tuned it holds a line instead.
	 * - **A count nobody could get is a `?`, never a `0` — and one still
	 *   settling is `…`.** A chosen word whose set hasn't landed excludes
	 *   nothing yet, and its numbers say "still asking" rather than a
	 *   partial truth dressed as a whole one.
	 */
	import { DETENT_WHY, filter_min } from "./views";

	/** `strips_from`'s `tuning`:
	 * `{key, word, filter, live, settling, detents: [{name, n, plus}]}` */
	export let tuning = undefined;
	/** The line to hold when nothing is tuned. */
	export let idle = "";
	/** A slab being hovered, read out in this row instead: `{label, n}`. At
	 * a rail's width a slab is ~35px, so most names don't fit on one — and
	 * this row is already here, already a fixed height, and already where
	 * the eye is. */
	export let hover = undefined;
	export let on_tune = () => {};

	$: settling = !!tuning?.settling;
	const n_of = (d, still) =>
		still ? "…" : d.n == null ? "?" : `${d.plus ? "+" : ""}${d.n.toLocaleString()}`;
</script>

<div class="sure" class:idle={!tuning && !hover}>
	{#if hover}
		<span class="sw">{hover.label}</span>
		<em>{(hover.n ?? 0).toLocaleString()} of the rest</em>
	{:else if tuning}
		<span class="sw" title={tuning.word}>{tuning.word}</span>
		{#each tuning.detents as d (d.name)}
			<button
				class="det"
				class:on={(filter_min(tuning.filter) ?? "likely") === d.name}
				class:none={!settling && !d.n}
				title={DETENT_WHY[d.name]}
				on:click={() => on_tune(tuning.filter, d.name)}>{d.name}<b>{n_of(d, settling)}</b></button
			>
		{/each}
	{:else}
		<em>{idle}</em>
	{/if}
</div>

<style>
	.sure {
		display: flex;
		align-items: center;
		gap: 2px;
		height: 1.9em;
		margin-top: 0.4em;
		font-size: 0.72em;
	}
	.sure.idle {
		opacity: 0.7;
	}
	.sure em {
		font-style: normal;
		color: var(--text-muted);
		/* the idle line is prose, not a label: it wraps rather than being
		   cut mid-word at the rail's floor (`…and they gr…`). The row's
		   1.9em slot does not move — the second line, and the glyphs' own
		   overshoot, paint into the strip's padding (`docs/room.md` §4),
		   so nothing here clips ink either. */
		white-space: normal;
		line-height: 1.25;
	}
	.sw {
		flex: 0 1 auto;
		max-width: 34%;
		padding-right: 0.3em;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		font-weight: 600;
		color: var(--text-bright);
	}
	.det {
		flex: 1 1 0;
		min-width: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.25em;
		height: 100%;
		margin: 0;
		padding: 0 0.2em;
		border: 1px solid transparent;
		border-radius: 3px;
		background: color-mix(in srgb, var(--sc, var(--links)) 8%, transparent);
		color: var(--text-muted);
		font: inherit;
		font-size: 1em;
		white-space: nowrap;
		overflow: hidden;
		cursor: pointer;
	}
	.det b {
		font-weight: 600;
		color: var(--text-main);
		font-variant-numeric: tabular-nums;
	}
	.det.on {
		border-color: color-mix(in srgb, var(--sc, var(--links)) 65%, transparent);
		background: color-mix(in srgb, var(--sc, var(--links)) 20%, transparent);
		color: var(--text-bright);
	}
	.det.none {
		opacity: 0.45;
	}
</style>
