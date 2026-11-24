<script>
	/**
	 * **The Playlists tab** — a list of rows: a list's name, then its tracks,
	 * each moveable in place (`docs/rilti.md` §1, slice 4). The tab draws the
	 * fold the box answers (`lists.js`), resolves the list's stored ids against
	 * the rows kurji still lists (`playlists.js::resolved`), and plays one
	 * through the Play tab's queue.
	 *
	 * Reorder is a pair of arrows, deliberately not drag and drop, and every
	 * change is a fact at the box (`lists.js`) — this component owns no list
	 * state of its own.
	 */
	import { begin, queue$ } from "@stores/queue";
	import { CROSS, DOWN, PLAY, UP } from "@comps/marks.js";
	import { album_of, resolved } from "./playlists.js";
	import { count_said, LISTS_NOTE } from "./drill.js";

	/** the page's playlist store (`lists.js`): `{lists, said}` and its acts */
	export let store;
	/** the shelf's rows — what a list's stored ids are resolved against */
	export let rows = [];
</script>

<ul class="lists" title={LISTS_NOTE}>
	{#each $store.lists as list (list.id)}
		<li class:on={$queue$?.key === `playlist:${list.id}`}>
			<div class="head">
				<button
					class="open"
					on:click={() => begin(album_of(list, rows))}
					title={`Play “${list.name}”`}
				>
					<span class="go" aria-hidden="true">
						<svg viewBox="0 0 16 16" fill="currentColor"><path d={PLAY} /></svg>
					</span>
					<span class="name">{list.name}</span>
					<span class="by">
						{list.author || "Unknown"} · {count_said(list.tracks.length)}
					</span>
				</button>
				<button
					class="drop"
					on:click={() => store.forget(list)}
					aria-label="Delete {list.name}"
					title="Delete this list"
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={CROSS} /></svg
					>
				</button>
			</div>
			<ol class="tracks">
				{#each resolved(list, rows) as track, i (`${track.id}:${i}`)}
					<li class:missing={track.missing}>
						<span class="no">{i + 1}</span>
						<span class="what">
							<span class="title">{track.title}</span>
							<span class="album">
								{track.missing ? "no longer in the library" : track.album}
							</span>
						</span>
						<span class="moves">
							<button
								on:click={() => store.move(list, i, -1)}
								disabled={i === 0}
								aria-label="Move up"
								title="Move up"
							>
								<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
									><path d={UP} /></svg
								>
							</button>
							<button
								on:click={() => store.move(list, i, 1)}
								disabled={i === list.tracks.length - 1}
								aria-label="Move down"
								title="Move down"
							>
								<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
									><path d={DOWN} /></svg
								>
							</button>
							<button
								on:click={() => store.drop(list, i)}
								aria-label="Remove from the list"
								title="Remove from the list"
							>
								<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
									><path d={CROSS} /></svg
								>
							</button>
						</span>
					</li>
				{/each}
			</ol>
			{#if !list.tracks.length}
				<!-- **A list with no tracks yet** (`docs/ui/rilti.md` §7 C4, the
				     owner's first named gap): the page that will hold this sentence is
				     C11's; until then the row says it, and it says how a track gets here
				     with the two doors that exist — an album's `＋ Add to a list` and a
				     track's `⋯` (§3.8). The design's *＋ Add tracks* is the library
				     sheet, C19, and a sentence may not name a control that is not
				     drawn; its `＋`/`⋯` glyphs are not typed in prose either (a glyph
				     belongs to the reader's font). -->
				<p class="nothing">
					Nothing here yet. Add a whole album from its page, or one track from its row's menu.
				</p>
			{/if}
		</li>
	{/each}
</ul>

<style>
	/* ── the lists: a name, then its tracks, each moveable in place ──────── */

	.lists {
		display: flex;
		flex-direction: column;
		gap: 1em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* On a desk a list is a column of its own, so the rows stay a reading
	   measure instead of a sentence with its controls a screen away. */
	@media (min-width: 64rem) {
		.lists {
			display: block;
			column-count: 2;
			column-gap: 1.1em;
		}
		.lists > li {
			break-inside: avoid;
			margin-bottom: 1.1em;
		}
	}
	.lists > li {
		padding: 0.75em 0.85em 0.25em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.lists > li.on {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	.head {
		display: flex;
		align-items: center;
		gap: 0.5em;
	}
	.head .open {
		display: grid;
		grid-template-columns: 1.8em minmax(0, 1fr);
		grid-template-areas:
			"go name"
			"go by";
		align-items: center;
		gap: 0.05em 0.55em;
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	/* The list is a queue like an album is, so it wears the same mark in the same
	   place a sleeve puts it: the press is the whole head, and this is what says
	   so. */
	.head .go {
		grid-area: go;
		display: grid;
		place-items: center;
		width: 1.8em;
		height: 1.8em;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
		color: var(--text-bright);
		transition: background 0.12s ease;
	}
	.head .go svg {
		width: 0.8em;
		height: 0.8em;
	}
	.head .open:hover .go {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
	}
	.head .open:active {
		transform: none;
	}
	.name {
		grid-area: name;
		overflow: hidden;
		color: var(--text-bright);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.head .name {
		font-size: 1.02em;
	}
	.by {
		grid-area: by;
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.86em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.drop {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.1em;
		height: 2.1em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.drop svg {
		width: 0.85em;
		height: 0.85em;
	}
	.drop:hover {
		color: var(--tone-bad, var(--text-bright));
		background: color-mix(in srgb, var(--tone-bad, var(--text-muted)) 12%, transparent);
	}
	.tracks {
		margin: 0.5em 0 0;
		padding: 0;
		list-style: none;
	}
	.tracks li {
		display: grid;
		grid-template-columns: 1.7em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.55em;
		padding: 0.25em 0;
		border-top: 1px solid color-mix(in srgb, var(--border) 75%, transparent);
	}
	.tracks li:first-child {
		border-top: 0;
	}
	.no {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
		text-align: right;
	}
	.tracks .what {
		display: grid;
		min-width: 0;
	}
	.tracks .title,
	.tracks .album {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.tracks .album {
		color: var(--text-muted);
		font-size: 0.78em;
	}
	.tracks .missing .title {
		color: var(--text-muted);
		font-style: italic;
	}
	/* The empty list's own line — the one place the app says how a track gets
	   onto one (§3.6, §5.2). Quiet, and inside the card it belongs to. */
	.nothing {
		margin: 0.5em 0 0.3em;
		color: var(--text-muted);
		font-size: 0.86em;
		line-height: 1.35;
	}
	.moves {
		display: flex;
		flex: none;
		gap: 1px;
	}
	.moves button {
		display: grid;
		place-items: center;
		width: 2em;
		height: 2em;
		padding: 0;
		border: 0;
		border-radius: 6px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.moves button svg {
		width: 0.95em;
		height: 0.95em;
	}
	.moves button:hover:not(:disabled),
	.moves button:active:not(:disabled) {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.moves button:disabled {
		opacity: 0.3;
		cursor: default;
	}
</style>
