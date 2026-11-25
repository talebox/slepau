<script>
	/**
	 * **The Playlists tab** — a list of rows, one per family list
	 * (`docs/ui/rilti.md` §3.5, §7 C11). The tab draws **no tracks**: a list is
	 * a place now, and its records live on its own page (`ListPage.svelte`).
	 * The twenty-seven controls F10 counted for nine tracks — the arrows, the
	 * per-row ✕, the head's unconfirmed delete — are gone from here; what is
	 * left is one row per list with the four things a row is for:
	 *
	 * - the **sleeve** opens the list's page (the first record's picture, or the
	 *   blank `DISC` when the album has none — `playlists.js::cover_of`);
	 * - the **name and ▶ play the list**, as they always did (`begin(album_of
	 *   (list, rows))`, `playlists.js::album_of` — the queue's road unchanged);
	 * - **`whose · N tracks · length`** under it (`playlists.js::facts_of`,
	 *   §4.4's *who made it, how long*);
	 * - a **`⋯`** with *Rename…* and *Delete list…* (§3.5). The delete is the
	 *   confirm's (`Index.svelte`, `docs/ui/rilti.md` §5.1) — a family list is
	 *   not thrown away by one thumb-width press beside the play press.
	 *
	 * **An empty list is not a play press** (audit row 2): `begin(album_of([]))`
	 * sets a queue with no tracks that `start` halts, so the head that plays is
	 * drawn only where there is something to play; the empty row keeps its name
	 * and its facts as a sentence, and the sleeve still opens the page whose own
	 * words say how a track gets there.
	 *
	 * The lane's `list_of` reads `.lists > li` with `.head .name`, its
	 * clean-slate delete opens `.head .more`, and its play press is `.head
	 * .open` — the same objects, one level less (`web/e2e/pixels/rilti.mjs`,
	 * §9's patch). `screens.test.js` pins that the tab draws no tracks ("the
	 * Playlists tab draws no tracks: a list is a place").
	 */
	import { tick } from "svelte";
	import { bar$ as bar, lit_key_of } from "@stores/bar";
	import { begin, queue$ } from "@stores/queue";
	import { CROSS, MORE, PLAY } from "@comps/marks.js";
	import { album_of, cover_of, facts_of } from "./playlists.js";
	import { LISTS_NOTE } from "./drill.js";
	import Cover from "./Cover.svelte";
	import Menu from "./Menu.svelte";

	/** the page's playlist store (`lists.js`): `{lists, said}` and its acts */
	export let store;
	/** the shelf's album rows — what a list's stored ids are resolved against
	 *  for its sleeve, and how long it runs */
	export let albums = [];
	/** …and the audio listing behind them (`playlists.js::run_of`) */
	export let rows = [];
	/** a list's page — the sleeve's press and the page's own road (`Index.svelte`) */
	export let on_open = () => {};
	/** *Delete list…* — the page's confirm and its undo line (§5.1) */
	export let on_delete = () => {};

	/** **The ring is the bar's container, never this hand's queue** (`@stores/bar::
	 *  lit_key_of`, the fold every container shares): the list the *screen* is on
	 *  while a cast stands, this hand's own otherwise — `$queue$` is stale for the
	 *  whole of a cast (`@stores/queue::begin_at` writes the screen's row and
	 *  deliberately touches nothing here).
	 */
	$: on_key = lit_key_of($bar, $queue$);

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
		/* **the row the hand was on**, held before the field goes: the keyed `li`
		 *  outlives its children, so the press can be found again after the tick. */
		const row = rename_field?.closest("li");
		const saved = await store.rename(list, rename_name);
		if (!saved) return;
		renaming = null;
		rename_name = "";
		/* **the focus goes back to the row, not to `<body>`** (audit row 14): the
		 *  field is destroyed on submit, and the name press is where the hand was
		 *  (a list that cannot play keeps its `⋯`). */
		await tick();
		row?.querySelector(".open, .more")?.focus();
	}

	/** Escape closes the field, and only the field (§3.6's rule, one level in). */
	function rename_esc(e) {
		if (e.key !== "Escape") return;
		e.stopPropagation();
		renaming = null;
		rename_name = "";
	}

	/** **The row's `⋯`** (§3.5, §4.4): the same surface the rail and the album
	 *  open, with this row's two acts — *Rename…* in place, and *Delete list…*
	 *  through the page's confirm. */
	let menu = null;
	const row_acts = (list) => [
		{ id: "rename", word: "Rename…", run: () => start_rename(list) },
		{
			id: "delete",
			word: "Delete list…",
			drop: true,
			path: CROSS,
			run: () => on_delete(list),
		},
	];
</script>

<ul class="lists" title={LISTS_NOTE}>
	{#each $store.lists as list (list.id)}
		<!-- **What a press would play** — the records the library still names
		     (`playlists.js::album_of`'s own set). A list whose ids are all gone is
		     not a play press even though it has `tracks` (audit row 2's rule, one
		     turn further in): the empty head's words are its word. -->
		{@const playable = album_of(list, rows).tracks.length > 0}
		<li class:on={on_key === `playlist:${list.id}`}>
			<div class="head">
				<!-- **The sleeve opens the page** (§3.5): a list is a place, and its
				     records are one press in. The picture is the first record's own
				     album art, never one invented for the row. -->
				<button
					class="sleeve"
					on:click={() => on_open(list)}
					aria-label={`Open “${list.name}”`}
					title={`Open “${list.name}”`}
				>
					<Cover
						src={cover_of(list, albums, rows)}
						lit={on_key === `playlist:${list.id}`}
					/>
				</button>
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
				{:else if playable}
					<button
						class="open"
						on:click={() => begin(album_of(list, rows))}
						title={`Play “${list.name}”`}
					>
						<span class="go" aria-hidden="true">
							<svg viewBox="0 0 16 16" fill="currentColor"><path d={PLAY} /></svg>
						</span>
						<span class="name">{list.name}</span>
						<span class="by">{facts_of(list, rows)}</span>
					</button>
				{:else}
					<!-- **An empty list's head is not a play press** (audit row 2): there is
					     nothing to begin, so the name and its facts are a sentence and the
					     page's own words say how a track gets here. -->
					<div class="still">
						<span class="name">{list.name}</span>
						<span class="by">{facts_of(list, rows)}</span>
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
				{/if}
			</div>
		</li>
	{/each}
</ul>

<!-- **The list row's `⋯`** (§3.5, §4.4): the same surface the rail's and the
     album's rows open — one menu, two poses — drawn from this component because
     this is where the row's rename field lives. -->
{#if menu}
	<Menu
		subject={{ kind: "list", title: menu.list.name, detail: facts_of(menu.list, rows) }}
		anchor={menu.anchor}
		{store}
		{rows}
		acts={row_acts(menu.list)}
		on_close={() => (menu = null)}
	/>
{/if}

<style>
	/* ── the lists: one row per list, and no tracks ──────────────────────── */

	.lists {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* **The family's one grid** (`docs/ui/rilti.md` §12.17): at the house's desk
	   line (40rem, §11.6 T5) a block in the page's own column is two columns of
	   cards — row-major, so the reading order is the DOM's order and the tab
	   keeps reading down then across. A block in a side column (Play's *Lately*
	   and *Your lists*) stays one column at every width; the `column-count: 2`
	   this replaces laid the rows out column-major. */
	@media (min-width: 40rem) {
		.lists {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 0.6em 1.1em;
		}
	}
	.lists > li {
		padding: 0.55em 0.65em;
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
		gap: 0.6em;
	}
	/* **The row's sleeve** (§3.5's `2.9em`): one press, the way into the page.
	   The `Cover` is the family's one sleeve shape, so the list's picture is
	   the same object every other picture is. */
	.head .sleeve {
		display: block;
		flex: none;
		width: 2.9em;
		padding: 0;
		border: 0;
		border-radius: 8px;
		background: none;
		cursor: pointer;
	}
	/* **the sleeve's innards at a card's size** (§12.17): `Cover.svelte`'s blank
	   disc (2.6em) and heard-meter (1.9em) are em-sized for a tile; at 2.9em the
	   box takes a smaller font, so the disc sits in the sleeve and the meter
	   reads as a corner badge rather than a second picture. */
	.head .sleeve :global(.cover) {
		border-radius: 7px;
		font-size: 0.55em;
	}
	.head .sleeve:hover :global(.cover) {
		transform: translateY(-1px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 10px 18px -12px oklch(0 0 0 / 0.5);
	}
	.head .sleeve:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	/* **The head's three spellings**: a list that plays (the whole middle is the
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
	/* The list is a queue like an album is, so it wears the same mark in the same
	   place a sleeve puts it: the press is the whole head, and this is what says
	   so. An empty list keeps the column empty, so its name lines up with every
	   other row's and the missing press reads as absent, not broken. */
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
	.still {
		grid-template-columns: minmax(0, 1fr);
		grid-template-areas:
			"name"
			"by";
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
		font-size: 0.82em;
		text-overflow: ellipsis;
		white-space: nowrap;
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
</style>
