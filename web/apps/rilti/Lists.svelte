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
	 *
	 * **A list's own `⋯`** (`docs/ui/rilti.md` §3.5, §7 C2's third object) is
	 * the same `Menu.svelte` the rail and the album use, with this row's one
	 * act: *Rename…*. *Delete list…* is the list page's own (C11), beside the
	 * family confirm; the row's ✕ already deletes in one press, and a second
	 * delete road on the same row would be noise.
	 *
	 * **An empty list is not a play press** (audit row 2): `begin(album_of([]))`
	 * sets a queue with no tracks that `start` halts, so the head that plays a
	 * list is drawn only when there is something to play, and the empty row's
	 * own sentence is its word. A control that cannot act is broken, not quiet
	 * (`docs/ui/rilti.md` §8).
	 */
	import { tick } from "svelte";
	import { begin, queue$ } from "@stores/queue";
	import { CROSS, DOWN, MORE, PLAY, UP } from "@comps/marks.js";
	import { time_said } from "./browse.js";
	import { album_of, resolved, run_of, who_of } from "./playlists.js";
	import { count_said, LISTS_NOTE } from "./drill.js";
	import Menu from "./Menu.svelte";

	/** the page's playlist store (`lists.js`): `{lists, said}` and its acts */
	export let store;
	/** the shelf's rows — what a list's stored ids are resolved against */
	export let rows = [];

	/** **Who made it, how many, how long** (§4.4's facts; the length rides the
	 *  same resolved rows the tracks do, `playlists.js::run_of`). */
	const facts_of = (list) =>
		[who_of(list), count_said(list.tracks.length), time_said(run_of(list, rows))]
			.filter(Boolean)
			.join(" · ");

	/** **The row whose name is a field** (§4.4's *Rename…*): one state, because
	 *  one row is being renamed at a time, and the press that opened it is where
	 *  the caret goes. */
	let renaming = null;
	let rename_name = "";
	let rename_field = null;

	async function start_rename(list) {
		renaming = list.id;
		rename_name = list.name;
		await tick();
		rename_field?.focus();
		rename_field?.select?.();
	}

	/** `Enter` saves: one `Change` with the same id and tracks, and nothing is
	 *  shown as saved before the fold answers (`store.rename` re-reads it). */
	async function save_rename(list) {
		if (!rename_name.trim()) return;
		const saved = await store.rename(list, rename_name);
		if (!saved) return;
		renaming = null;
		rename_name = "";
	}

	/** Escape closes the field, and only the field (§3.6's rule, one level in). */
	function rename_esc(e) {
		if (e.key !== "Escape") return;
		e.stopPropagation();
		renaming = null;
		rename_name = "";
	}

	/** **The row's `⋯`** — one act today (the design's row menu is §4.4's
	 *  *Rename…* / *Delete list…*; the delete is the ✕ beside it). */
	let menu = null;
	const rename_acts = (list) => [
		{ id: "rename", word: "Rename…", run: () => start_rename(list) },
	];
</script>

<ul class="lists" title={LISTS_NOTE}>
	{#each $store.lists as list (list.id)}
		<li class:on={$queue$?.key === `playlist:${list.id}`}>
			<div class="head">
				{#if renaming === list.id}
					<form class="rename" on:submit|preventDefault={() => save_rename(list)}>
						<input
							bind:this={rename_field}
							bind:value={rename_name}
							on:keydown={rename_esc}
							type="text"
							aria-label={`Rename “${list.name}”`}
						/>
						<span class="hint">Enter to save it</span>
					</form>
				{:else if list.tracks.length}
					<button
						class="open"
						on:click={() => begin(album_of(list, rows))}
						title={`Play “${list.name}”`}
					>
						<span class="go" aria-hidden="true">
							<svg viewBox="0 0 16 16" fill="currentColor"><path d={PLAY} /></svg>
						</span>
						<span class="name">{list.name}</span>
						<span class="by">{facts_of(list)}</span>
					</button>
				{:else}
					<!-- **An empty list's head is not a play press** (audit row 2): there is
					     nothing to begin, so the name and its facts are a sentence, not a
					     button, and the empty row says how a track gets here. -->
					<div class="still">
						<span class="name">{list.name}</span>
						<span class="by">{facts_of(list)}</span>
					</div>
				{/if}
				{#if renaming !== list.id}
					<button
						class="more"
						on:click={(e) => (menu = { list, anchor: e.currentTarget })}
						aria-label={`More for “${list.name}”`}
						title={`More for “${list.name}”`}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={MORE} /></svg
						>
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
				{/if}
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
				     with the one press that exists — an album's *Add to a list* (§3.8).
				     The words name the press a hand finds, not a menu's mark (audit row
				     18's honourable mention). -->
				<p class="nothing">
					Nothing here yet. Open an album and press Add to a list — every track on it lands here.
				</p>
			{/if}
		</li>
	{/each}
</ul>

<!-- **The list row's `⋯`** (`docs/ui/rilti.md` §3.5, §4.4): the same surface
     the rail's and the album's rows open — one menu, two poses, and here one
     act, *Rename…* — drawn from this component because this is where the
     rename field lives. -->
{#if menu}
	<Menu
		subject={{ kind: "list", title: menu.list.name, detail: facts_of(menu.list) }}
		anchor={menu.anchor}
		{store}
		{rows}
		acts={rename_acts(menu.list)}
		on_close={() => (menu = null)}
	/>
{/if}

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
	/* **The head's three spellings**: a list that plays (the whole head is the
	   press), a list that cannot yet (the same grid, a sentence and not a
	   button), and a name being edited (a field where the name was, §4.4). */
	.head .open,
	.head .still {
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
	}
	.head .open {
		cursor: pointer;
	}
	/* An empty list's head keeps the mark's column empty, so its name lines up
	   with every other row's and the missing press reads as absent, not broken. */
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
	/* **The row's `⋯`** (§3.5, C2's third object): 44×44 outside the head's
	   play press, so a press at the head's centre plays and never opens the
	   menu. */
	.more {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.6rem;
		height: 2.6rem;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
		font: inherit;
	}
	.more svg {
		width: 1.05em;
		height: 1.05em;
	}
	.more:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.more:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
	}
	/* the name field the `⋯`'s *Rename…* grows: 44px, the caret in it, `Enter`
	   saves (§3.6's rule, one level in) */
	.rename {
		display: flex;
		align-items: center;
		gap: 0.5em;
		flex: 1;
		min-width: 0;
		box-sizing: border-box;
		min-height: 2.6rem;
		padding: 0.2em 0.5em;
		border-radius: 8px;
		background: var(--background);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.rename input {
		flex: 1;
		min-width: 0;
		padding: 0.3em 0.1em;
		border: 0;
		background: none;
		color: var(--text-bright);
		font: inherit;
	}
	.rename input:focus {
		outline: none;
	}
	.hint {
		flex: none;
		color: var(--text-muted);
		font-size: 0.72em;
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
