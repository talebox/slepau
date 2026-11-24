<script>
	/**
	 * **The album, opened** — its tracks in the shelf's order, numbered from
	 * one, each with the length kurji measured. A tap starts the album *there*,
	 * the whole album still the queue (`@stores/queue::begin_at`), so the bar
	 * says `3 of 9` and the rest follows; the row that is playing wears the
	 * meter where its number was.
	 */
	import { begin_at, queue$, track_of } from "@stores/queue";
	import { duration_pretty } from "@utils/media";
	import { HEARD } from "@comps/marks.js";
	import { tracks_of } from "./browse.js";
	import { TRACKS_NOTE } from "./drill.js";

	/** the album the drill opened */
	export let opened;

	$: current = $queue$ ? track_of($queue$) : undefined;
</script>

<ol class="songs" title={TRACKS_NOTE} data-album={opened.key}>
	{#each tracks_of(opened) as track (track.id)}
		<li class:on={current?.id === track.id} data-id={track.id}>
			<button
				class="song"
				on:click={() => begin_at(opened, track.no - 1)}
				title={`Play from “${track.title}”`}
			>
				<span class="no">
					{#if current?.id === track.id}
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={HEARD} /></svg
						>
					{:else}
						{track.no}
					{/if}
				</span>
				<span class="title">{track.title}</span>
				<span class="time">{duration_pretty(track.duration) ?? ""}</span>
			</button>
		</li>
	{/each}
</ol>

<style>
	/* ── the drill's track list: number, title, length ───────────────────── */

	/* A reading column of rows, one tap each: the number, the title, the length
	   — the album's own order down the page, and the same three facts the
	   filename could once only imply. */
	.songs {
		display: flex;
		flex-direction: column;
		max-width: 46em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.songs li {
		border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
	}
	.songs li:first-child {
		border-top: 0;
	}
	.songs .song {
		display: grid;
		grid-template-columns: 1.9em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.7em;
		width: 100%;
		padding: 0.5em 0.4em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition: background 0.12s ease;
	}
	.songs .song:hover {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.songs .song:active {
		background: color-mix(in srgb, var(--text-muted) 16%, transparent);
	}
	/* The number is the place in the album; the track that is on wears the
	   meter in the accent instead, which is the same mark a sleeve wears. */
	.songs .no {
		display: grid;
		place-items: center;
		color: var(--text-muted);
		font-size: 0.82em;
		font-variant-numeric: tabular-nums;
	}
	.songs .no svg {
		width: 0.95em;
		height: 0.95em;
	}
	.songs .title {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.songs .time {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
	}
	.songs li.on .no {
		color: var(--serration);
	}
	.songs li.on .title {
		color: var(--text-bright);
		font-weight: 600;
	}
	.songs li.on {
		background: color-mix(in srgb, var(--serration) 7%, transparent);
	}
</style>
