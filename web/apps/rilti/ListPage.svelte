<script>
	/**
	 * **A list's own page** — the place a list became (`docs/ui/rilti.md` §3.6,
	 * §7 C11). The tab draws rows; this is what a row's sleeve opens: the name
	 * and its facts in the page's header (`Index.svelte`), then the records in
	 * the family's one track grammar, `▶ Play`, `＋ Add tracks`, and a `⋯` for
	 * *Rename…* / *Delete list…*.
	 *
	 * **The rows are the album page's rows** (`Tracks.svelte`'s `ol.songs`): the
	 * number, the title, the album it came from, and a `⋯` beside the play press
	 * — never a button in a button (§3.4, and the lane clicks at a button's own
	 * centre). A row's tap is **play the list from here** (`begin_at`), the whole
	 * list the queue exactly as an album is (`playlists.js::album_of`, unchanged
	 * — the bar says `playlist:<id>` as it always did). **No arrows in the rows**
	 * (F10): reorder lives in the row's `⋯` (*Move up* / *Move down*, disabled at
	 * the ends — §3.6), and *Take it off* is the same menu.
	 *
	 * **A missing record** — an id the library no longer names — keeps its row,
	 * italic *no longer in the library*, and its `⋯` says only *Take it off*: it
	 * has no bytes to play and no album to visit.
	 *
	 * **An empty list** says §5.2's own two lines, and nothing else: the rest of
	 * the page's verbs stay (the name, *Add tracks*, the `⋯`), because a list
	 * that is empty is still a list you named.
	 *
	 * The page's header (the back chip, the name — editable in place — and the
	 * facts) is `Index.svelte`'s, where every page's heading lives; the surfaces
	 * it opens are handed up: `on_rename` and `on_delete` are the page's, because
	 * the confirm and its undo line outlive this page (`§5.1`'s
	 * `Deleted “Night Ferry”. Undo` is drawn on the tab the page falls back to).
	 *
	 * `screens.test.js` pins the markup ("a list's page is the place its row
	 * opened", "the delete is a confirm…"), and `playlists.test.js` the
	 * arithmetic behind its rows (`rows_of`, `facts_of`).
	 *
	 * **The mark is the bar's record, not the queue's** (`@stores/bar::mark_of`):
	 * while this hand has cast the list to a screen, the room's reading is what is
	 * playing, and a row marked off this hand's queue pointed at a record the bar
	 * had already left (the owner's screenshot: row 1 marked, the bar naming 7, the
	 * screen playing 3). The album page (`Tracks.svelte`) asks the same fold.
	 */
	import { bar$ as bar, mark_of } from "@stores/bar";
	import { sound } from "@stores/sound";
	import { begin, begin_at, queue$ } from "@stores/queue";
	import { CROSS, DOWN, HEARD, MORE, PLAY, PLUS, UP } from "@comps/marks.js";
	import { album_by_track } from "./browse.js";
	import { album_of, facts_of, rows_of } from "./playlists.js";
	import { queued } from "./menu.js";
	import { LIST_NOTE } from "./drill.js";
	import Library from "./Library.svelte";
	import Menu from "./Menu.svelte";

	/** the list the page is open on (`lists.js`'s fold) */
	export let list;
	/** the shelf's albums — a stored id resolves to the album that names it */
	export let albums = [];
	/** the audio listing — titles and lengths, and which ids are missing */
	export let rows = [];
	/** the page's playlist store (`lists.js`) */
	export let store;
	/** *Rename…* — the header's field is the page's (`Index.svelte`) */
	export let on_rename = () => {};
	/** *Delete list…* — the page's confirm and undo line (§5.1) */
	export let on_delete = () => {};
	/** *Go to the album* — the drill's album page, one place away */
	export let on_album = () => {};

	$: page = rows_of(list, rows);
	/** **Is there anything to play?** — the records the library still names
	 *  (`album_of`'s own set, §8's rule): a list of gone ids has rows to draw and
	 *  nothing to start, so the play press is not drawn over it. */
	$: playable = album_of(list, rows).tracks.length > 0;
	/** **The record the bar is on** — the room's while a cast stands, this hand's
	 *  element's otherwise (`@stores/bar::mark_of`, the fold the bar and every
	 *  page share). A page marks a row when the bar names that id, and never off
	 *  the queue's index: the queue standing on a track is not that track playing.
	 *  A still on the screen names a picture no row can be, so the fold answers
	 *  `""` there. */
	$: on_id = mark_of($bar, $queue$, $sound);

	/** **The page's `⋯`** (§3.6): *Rename…* in the header, *Delete list…*
	 *  through the confirm. */
	let menu = null;
	const page_acts = () => [
		{ id: "rename", word: "Rename…", run: () => on_rename(list) },
		{ id: "delete", word: "Delete list…", drop: true, path: CROSS, run: () => on_delete(list) },
	];

	/** **A row's `⋯`** (§3.6, §4.4): the place's verbs, with the ends disabled
	 *  rather than hidden — a disabled row in a menu is not a control standing
	 *  in the flow. A missing record has only the way off. */
	let row_menu = null;
	/** **The desk's hover arrows** (§3.6, audit row 10): *at the desk the arrows
	 *  also appear on hover/focus at the row's right, because a mouse makes two
	 *  presses cheaper than a menu.* Drawn only under `(hover: hover)` and only
	 *  while the row is under the pointer or the focus — never a control in a
	 *  hand's flow (F10 keeps the phone's rows at one press and a `⋯`). */
	const NUDGES = [
		{ id: "up", path: UP },
		{ id: "down", path: DOWN },
	];
	const row_acts = (track) => {
		if (track.missing) return [{ id: "off", word: "Take it off", path: CROSS, run: () => store.drop(list, track.at) }];
		const album = album_by_track(albums, track.id);
		return [
			{
				id: "up",
				word: "Move up",
				path: UP,
				disabled: track.at === 0,
				title: track.at === 0 ? "Already first." : "Move up",
				run: () => store.move(list, track.at, -1),
			},
			{
				id: "down",
				word: "Move down",
				path: DOWN,
				disabled: track.at === page.length - 1,
				title: track.at === page.length - 1 ? "Already last." : "Move down",
				run: () => store.move(list, track.at, 1),
			},
			{ id: "off", word: "Take it off", path: CROSS, run: () => store.drop(list, track.at) },
			...(album ? [{ id: "go", word: "Go to the album", run: () => on_album(album) }] : []),
		];
	};

	/** **`＋ Add tracks`** — the library sheet (§3.8b). */
	let adding = false;
</script>

<div class="list-page">
	<div class="verbs">
		<!-- **The page's verbs** (§3.6). The play is drawn only where there is
		     something to play (audit row 2's rule, one level up): an empty list's
		     own sentence says how a record gets here, and a button that cannot act
		     is broken, not quiet (§8). -->
		{#if playable}
			<button
				class="play"
				on:click={() => begin(album_of(list, rows))}
				title={`Play “${list.name}”`}
			>
				<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={PLAY} /></svg>
				<span>Play</span>
			</button>
		{/if}
		<button class="add" on:click={() => (adding = true)} title={`Add tracks to “${list.name}”`}>
			<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={PLUS} /></svg>
			<span>Add tracks</span>
		</button>
		<button
			class="more"
			on:click={(e) => (menu = e.currentTarget)}
			aria-label={`More for “${list.name}”`}
			title={`More for “${list.name}”`}
		>
			<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={MORE} /></svg>
		</button>
	</div>

	{#if page.length}
		<ol class="songs" title={LIST_NOTE}>
			{#each page as track (track.id + ":" + track.at)}
				<li class:on={!!on_id && on_id === track.id} data-id={track.id}>
					{#if track.missing}
						<!-- A record the library no longer names: the card is kept, it is
						     not a press (there are no bytes to play), and the facts line
						     says the one true thing about it. -->
						<div class="song gone">
							<span class="no">{track.at + 1}</span>
							<span class="title">{track.title}</span>
							<span class="album">no longer in the library</span>
						</div>
					{:else}
						<button
							class="song"
							on:click={() => begin_at(album_of(list, rows), track.play)}
							title={`Play from “${track.title}”`}
						>
							<span class="no">
								{#if on_id === track.id}
									<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
										><path d={HEARD} /></svg
									>
								{:else}
									{track.at + 1}
								{/if}
							</span>
							<span class="title">{track.title}</span>
							<span class="album">{track.album}</span>
						</button>
					{/if}
					<!-- **The desk's hover arrows** (§3.6, audit row 10): the same two
					     presses the row's `⋯` carries, drawn at the row's right only for a
					     pointer that can hover; hidden below `(hover: hover)` and revealed
					     by the row's hover or focus, never standing in a hand's flow. -->
					{#if !track.missing}
						<span class="nudges">
							{#each NUDGES as one (one.id)}
								{@const act = row_acts(track).find((a) => a.id === one.id)}
								<button
									class="nudge"
									disabled={act.disabled}
									aria-label={act.word}
									title={act.title}
									on:click={act.run}
								>
									<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
										><path d={one.path} /></svg
									>
								</button>
							{/each}
						</span>
					{/if}
					<button
						class="more"
						on:click={(e) => (row_menu = { track, anchor: e.currentTarget })}
						aria-label={`More for “${track.title}”`}
						title={`More for “${track.title}”`}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={MORE} /></svg
						>
					</button>
				</li>
			{/each}
		</ol>
	{:else}
		<!-- **A list with no records** — §5.2's own words (§3.6): the only place
		     the app says both ways a record gets onto a list. -->
		<p class="said">Nothing here yet.</p>
		<p class="said">
			Press ＋ Add tracks, or open any album and press ＋ on a track.
		</p>
	{/if}
</div>

{#if menu}
	<Menu
		subject={{ kind: "list", title: list.name, detail: facts_of(list, rows) }}
		anchor={menu}
		{store}
		{rows}
		acts={page_acts()}
		on_close={() => (menu = null)}
	/>
{/if}

{#if row_menu}
	<Menu
		subject={{
			kind: "track",
			title: row_menu.track.title,
			detail: row_menu.track.missing ? "no longer in the library" : row_menu.track.album,
			/* **the tail's entry** (`@stores/queue`'s `after`, §7 C12): a list's
			   record is a record, so its menu offers *Play next* like any other —
			   the album that names it gives the two names the panel's row says. A
			   record the library no longer names has no bytes to queue, so it has
			   no tail entry either (and its own menu is *Take it off* alone). */
			after: row_menu.track.missing
				? undefined
				: queued(row_menu.track, album_by_track(albums, row_menu.track.id)),
		}}
		anchor={row_menu.anchor}
		{store}
		{rows}
		acts={row_acts(row_menu.track)}
		on_close={() => (row_menu = null)}
	/>
{/if}

{#if adding}
	<Library {list} {albums} {store} on_close={() => (adding = false)} />
{/if}

<style>
	/* ── the page's verbs ────────────────────────────────────────────────── */

	.list-page {
		display: flex;
		flex-direction: column;
		gap: 0.8em;
	}
	.verbs {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6em;
	}
	.verbs button {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		gap: 0.45em;
		box-sizing: border-box;
		min-height: 2.6rem;
		padding: 0.5em 1em;
		border-radius: 999px;
		font: inherit;
		font-size: 1.02em;
		font-weight: 600;
		line-height: 1;
		cursor: pointer;
	}
	.verbs button svg {
		width: 1em;
		height: 1em;
		flex: none;
	}
	/* The play is the page's one loud press; the question and the `⋯` are quiet
	   beside it — the album page's own grammar (§3.4). */
	.play {
		min-width: 8.5em;
		border: 1px solid color-mix(in srgb, var(--serration) 55%, transparent);
		background: color-mix(in srgb, var(--serration) 14%, var(--background-alt));
		color: var(--text-bright);
	}
	.play svg {
		color: var(--serration);
	}
	.play:hover {
		background: color-mix(in srgb, var(--serration) 22%, var(--background-alt));
	}
	.add {
		border: 1px solid transparent;
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
		color: var(--text-main);
	}
	.add:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 18%, transparent);
	}
	.verbs .more {
		display: grid;
		place-items: center;
		width: 2.6rem;
		height: 2.6rem;
		padding: 0;
		border: 0;
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
		color: var(--text-main);
	}
	.verbs .more:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 18%, transparent);
	}
	.verbs button:active {
		transform: scale(0.97);
	}

	/* ── the records: one card each, the family's grammar ────────────────── */

	/* **The card's list** (`docs/ui/rilti.md` §12.17): one column on a hand, two
	   at the house's desk line in the page's own column — row-major, so the
	   records read down then across exactly as the list is stored. */
	.songs {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	@media (min-width: 40rem) {
		.songs {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 0.6em 1.1em;
		}
	}
	/* **The plate** — `Lists.svelte`'s row to the pixel (§12.17): the same
	   padding, radius, ground and ring, and the on-state is the ring swapped to
	   the serration. A record's leading slot is its number, not a sleeve. */
	.songs li {
		display: flex;
		align-items: center;
		gap: 0.2em;
		min-width: 0;
		padding: 0.55em 0.65em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.songs li.on {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	/* the press is the card's body: the number's 1.8em column and the words',
	   with no padding of its own — the plate already holds both (§3.4, §3.6) */
	.songs .song {
		display: grid;
		grid-template-columns: 1.8em minmax(0, 1fr);
		grid-template-areas:
			"no title"
			"no album";
		align-items: center;
		gap: 0 0.55em;
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
	}
	button.song {
		cursor: pointer;
	}
	/* the number is the place in the list; the record that is on wears the
	   meter in the accent instead, which is the same mark a sleeve wears */
	.songs .no {
		grid-area: no;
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
	/* the name is the card's primary line and the album its facts line, both
	   ellipsized rather than widening the card (§12.17) */
	.songs .title {
		grid-area: title;
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.02em;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.songs .album {
		grid-area: album;
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.songs .gone .title {
		color: var(--text-muted);
		font-style: italic;
	}
	/* **The desk's hover arrows** (§3.6, audit row 10): *at the desk the arrows
	   also appear on hover/focus at the row's right, because a mouse makes two
	   presses cheaper than a menu.* Not a hand's control: below `(hover: hover)`
	   they are not drawn at all (the row's `⋯` is the phone's path); at a desk
	   they stand quiet until the row is under the pointer or the focus, so a
	   hand's flow keeps one play press and one `⋯` (F10). */
	.nudges {
		display: none;
		flex: none;
		gap: 0.1em;
	}
	@media (hover: hover) {
		.nudges {
			display: flex;
			opacity: 0;
			pointer-events: none;
			transition: opacity 0.12s ease;
		}
		.songs li:hover .nudges,
		.songs li:focus-within .nudges {
			opacity: 1;
			pointer-events: auto;
		}
	}
	.nudge {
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
	}
	.nudge svg {
		width: 0.9em;
		height: 0.9em;
	}
	.nudge:hover:not(:disabled) {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	/* the ends hold, exactly as the row's menu holds them (audit row 10's
	   disabled-at-the-ends rule, `§3.6`) */
	.nudge:disabled {
		opacity: 0.35;
		cursor: default;
	}

	/* **A row's verbs**: the `⋯`, 44×44, at the row's right end and outside the
	   play button — the lane clicks at a button's own centre (§6). */
	.songs .more {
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
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.songs .more svg {
		width: 1.05em;
		height: 1.05em;
	}
	.songs .more:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.songs li.on .no {
		color: var(--serration);
	}
	.said {
		margin: 0;
		max-width: 40em;
		color: var(--text-muted);
		font-size: 0.92em;
		line-height: 1.4;
	}
</style>
