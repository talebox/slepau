<script>
	/**
	 * **The Artists tab is a drill, not a shelf** (the owner, 2026-11-22:
	 * *"wouldn't it be useful instead of albums to show grouping by artist THEN
	 * once an artist is selected all their albums, then once an album is
	 * selected all its songs"*). Two levels are drawn here — the artist tags the
	 * shelf's albums agree on, and one artist's albums — and a tap on an album's
	 * sleeve opens the third, the album's track list (`Tracks.svelte`).
	 *
	 * **The sleeve is the way in, the disc on it is the way to play.** One
	 * square cannot mean both, so an album's card is three taps: the art opens
	 * the track list, the ▶ on its corner puts that album in the queue as the
	 * album and starts it (the owner's *quickly put it AS the playlist and play
	 * it*), and the name under it opens too — a thumb lands on words as readily
	 * as on art. An artist's card is the first of those; it has nothing to play
	 * yet, so it has no ▶ and no foot.
	 *
	 * **The root has three kinds and a search** (`docs/ui/rilti.md` §3.2–§3.2b,
	 * §7 C13): the switch's words are the root's h1 (`kind`, `drill.js::KINDS`),
	 * and the field filters the library in place — while it holds a query the
	 * shelf is the matches, grouped by the kinds that answered. The search is
	 * `search.js`'s (one rule, two callers: the library sheet has the other).
	 * An artist card opens the artist and an album card opens the album; a
	 * **record's flat row plays it** — the owner, 2026-12-02: *"i tap on the
	 * track section in artists … instead of playing it which is at least what I
	 * expected it to do"* — and the 44×44 chevron at the row's right is the
	 * reveal (`on_find`), so the album's page is one press away instead of
	 * being what the whole row did.
	 *
	 * Where a person is standing is the page's (`drill.js`), so a tap here asks
	 * it to move rather than moving a copy: `on_into_artist`, `on_into_album`,
	 * `on_keep`.
	 */
	import { bar$ as bar, artist_lit, lit_key_of, mark_of } from "@stores/bar";
	import { sound } from "@stores/sound";
	import { begin, begin_at, queue$ } from "@stores/queue";
	import { duration_pretty } from "@utils/media";
	import { CHEVRON, PLAY, PLUS } from "@comps/marks.js";
	import { albums_said, at_of, length_said } from "./browse.js";
	import Cover from "./Cover.svelte";
	import { count_said, ALBUM_NOTE, FIND_NOTE, SHELF_NOTE } from "./drill.js";
	import { is_query, matches_said, search_of, shelf_tracks } from "./search.js";
	import Tracks from "./Tracks.svelte";

	/** which of the drill's levels is open: `artists`, `albums` or `tracks` */
	export let level = "artists";
	/** the artists the shelf folds to (`browse.js::artists_of`) */
	export let artists = [];
	/** the shelf's albums — the root's *Albums* and *Tracks* kinds, and the
	 *  search's own material (§3.2, §3.2b) */
	export let albums = [];
	/** the artist whose albums are open, or `null` at the root */
	export let band = null;
	/** the album whose tracks are open, or `null` above it */
	export let opened = null;
	/** **which kind the root is showing** (`drill.js::KINDS`, §3.2): `artists`,
	 *  `albums` or `tracks` — the h1's word and the shelf's shape */
	export let kind = "artists";
	/** **the search field's words** (§3.2b) — the shelf is the matches while
	 *  this holds a query */
	export let query = "";
	/** **the record a search opened its album on** (§3.2b): the album page
	 *  marks that row and scrolls it into view — the reveal the flat row's
	 *  chevron asks for; the row's own press plays instead */
	export let reveal = null;

	/** a tap on an artist — the page moves the drill */
	export let on_into_artist = () => {};
	/** a tap on an album's sleeve or name */
	export let on_into_album = () => {};
	/** the ＋: make a playlist from an album */
	export let on_keep = () => {};
	/** the album page's `⋯` and `＋ Add to a list` — the page owns the surface
	 *  (`Menu.svelte`), so one picker serves the rail and this list */
	export let on_more = () => {};
	export let on_picker = () => {};
	/** **a record found** (§3.2b): its album's page, that row marked — the flat
	 *  row's one *reveal* press, at the row's right */
	export let on_find = () => {};
	/** the search's *Clear the search* press — the page owns the field */
	export let on_clear = () => {};

	$: searching = is_query(query);
	$: found = search_of(albums, query);
	/** **A card's ring is the bar's container, never this hand's queue**
	 *  (`@stores/bar::lit_key_of`, the fold every container shares): the list the
	 *  *screen* is on while a cast stands, this hand's own otherwise — a cast never
	 *  writes `$queue$` (`@stores/queue::begin_at`), so reading it left the ring on
	 *  the album the palm had queued. An artist's card has no key in the echo, so
	 *  it is `artist_lit`'s: the lit album's own tag, off this page's shelf. */
	$: on_key = lit_key_of($bar, $queue$);
	/** **The record that is on**, for the flat list's mark (`Tracks.svelte`'s own
	 *  fold, `@stores/bar::mark_of`): the room's reading while a cast stands,
	 *  this hand's element otherwise — a row and the bar cannot name two records. */
	$: on_id = mark_of($bar, $queue$, $sound);
	/** **What this level draws**, in the design's order: one artist's albums at
	 *  the drill's middle level, the root's kind while it is not searching, and
	 *  the matches while it is. One fold, so a card and a row are drawn once
	 *  (§3.2–§3.2b: the switch and the search are the same shelf, filtered). */
	$: groups =
		level === "albums"
			? { artists: [], albums: band?.albums ?? [], tracks: [] }
			: searching
				? found
				: kind === "albums"
					? { artists: [], albums, tracks: [] }
					: kind === "tracks"
						? { artists: [], albums: [], tracks: shelf_tracks(albums) }
						: { artists, albums: [], tracks: [] };
</script>

{#if level === "tracks"}
	<Tracks {opened} {on_more} {on_picker} {reveal} />
{:else}
	{#if searching && found.count}
		<!-- §3.2b's count line: every hit once, over the groups that answered. -->
		<p class="matches">{matches_said(found.count)}</p>
	{/if}

	{#if groups.artists.length}
		{#if searching}
			<h2 class="group">Artists</h2>
		{/if}
		<!-- **Artists first** (the owner's drill, 2026-11-22): a person knows who
		     before they know which record, so the first level is the tags' own
		     names — a sleeve per artist, borrowed from one of their albums, and the
		     album count under it. The sleeve is *lit* while that artist's record is
		     the one on the bar. -->
		<ul class="shelf" title={SHELF_NOTE}>
			{#each groups.artists as entry (entry.artist)}
				{@const artist_on = artist_lit($bar, $queue$, albums, entry.artist)}
				<li class:on={artist_on}>
					<div class="sleeve">
						<button
							class="open"
							on:click={() => on_into_artist(entry)}
							title={`Open ${entry.name}`}
							aria-label={`${entry.name} — ${albums_said(entry.albums.length)}`}
						>
							<Cover
								src={entry.cover}
								lit={artist_on}
							/>
						</button>
					</div>
					<button class="pick" on:click={() => on_into_artist(entry)}>
						<span class="name">{entry.name}</span>
						<span class="by">{albums_said(entry.albums.length)}</span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}

	{#if groups.albums.length}
		{#if searching}
			<h2 class="group">Albums</h2>
		{/if}
		<!-- **One artist's albums** at the drill's middle level, the library's
		     whole shelf at the root's *Albums* kind, and the albums a query found —
		     one card, in album-title order, each one's ▶ putting that album in the
		     queue as the album, the sleeve opening its tracks. -->
		<ul class="shelf" title={ALBUM_NOTE}>
			{#each groups.albums as album (album.key)}
				<li class:on={on_key === album.key}>
					<div class="sleeve">
						<button
							class="open"
							on:click={() => on_into_album(album)}
							title={`Open “${album.title}”`}
							aria-label={`${album.title} — ${count_said(album.tracks.length)}`}
						>
							<Cover src={album.cover} lit={on_key === album.key} />
						</button>
						<!-- The quick play: the album as the queue, from its first track. -->
						<button
							class="play"
							on:click={() => begin(album)}
							aria-label={`Play “${album.title}”`}
							title="Play this album"
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={PLAY} /></svg
							>
						</button>
					</div>
					<button class="pick" on:click={() => on_into_album(album)}>
						<span class="name">{album.title}</span>
						<span class="by">{album.artist || "Unknown artist"}</span>
					</button>
					<div class="foot">
						<span class="count">
							{count_said(album.tracks.length)}
						</span>
						{#if length_said(album)}
							<span class="length">{length_said(album)}</span>
						{/if}
					</div>
					<!-- **the card's trailing press**: a 44px ＋ (the thumb floor's,
					     `docs/ui/rilti.md` §11.6 T1) in the card's last slot. Its label
					     is the press's accessible name now, and the card's facts are
					     `count · length`, the number first, which is the one it is for. -->
					<button
						class="keep"
						on:click={() => on_keep(album)}
						aria-label={`Make a list from “${album.title}”`}
						title={`Make a list from “${album.title}”`}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={PLUS} /></svg
						>
					</button>
				</li>
			{/each}
		</ul>
	{/if}

	{#if groups.tracks.length}
		{#if searching}
			<h2 class="group">Tracks</h2>
		{/if}
		<!-- **A record, flat — and the row plays it** (`docs/ui/rilti.md` §3.2b;
		     the owner, 2026-12-02: *"i tap on the track section in artists and the
		     whole layout jumps to showing you the song INSIDE the album instead of
		     playing it which is at least what I expected it to do"*). The album's
		     sleeve in the card's leading slot, the title, the album it came from,
		     its length, and two presses: the card itself is play-from-here (the
		     album as the queue, at that record — `begin_at`, the album page's own
		     road), and the 44×44 chevron at the card's trailing end is the *show
		     in the album* reveal (`on_find`) — the one press that takes the layout
		     away now says so. A search's track results are the same fold, so they
		     play too; that is the rule, not a side effect (§2.4: *a row's own press
		     plays*). -->
		<ul class="tracks" title={FIND_NOTE}>
			{#each groups.tracks as { album, track } (album.key + ":" + track.id)}
				{@const on = on_id === track.id}
				<li class:on={on}>
					<button
						class="track"
						on:click={() => begin_at(album, at_of(album, track))}
						title={`Play from “${track.title}”`}
					>
						<span class="sleeve"><Cover src={album.cover} lit={on} /></span>
						<span class="say">
							<span class="name">{track.title}</span>
							<span class="by"
								>{[album.artist, album.title].filter(Boolean).join(" · ")}</span
							>
						</span>
						<span class="time">{duration_pretty(track.duration) ?? ""}</span>
					</button>
					<!-- **the reveal is its own press, never inside the play** (§3.4's
					     one-focusable-control rule): a 44×44 chevron pointing into the
					     album, the drill's own mark mirrored — `on_find` still puts the
					     album's page on that row, marked and scrolled. -->
					<button
						class="show"
						on:click={() => on_find(album, track)}
						aria-label={`Show “${track.title}” in “${album.title}”`}
						title={`Show “${track.title}” in “${album.title}”`}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={CHEVRON} /></svg
						>
					</button>
				</li>
			{/each}
		</ul>
	{/if}

	{#if searching && !found.count}
		<!-- §5.2's own words, and the press that empties the field — a sentence
		     that names a door is a door. -->
		<p class="said">Nothing matches “{query}”.</p>
		<button class="try" on:click={on_clear}>Clear the search</button>
	{/if}
{/if}

<style>
	/* ── the cards: a sleeve, its name, its facts ────────────────────────── */

	/* ── the cards: a sleeve, its name, its facts — one per row ──────────── */

	/* **The card's list** (`docs/ui/rilti.md` §12.17): the artists' root, one
	   artist's albums and a search's matches are one list of the family's cards
	   — a sleeve in the leading slot, the name over its facts, the card's
	   presses at the trailing end. One column on a hand; two at the house's desk
	   line in the page's own column, row-major, so the shelf's `(artist, album)`
	   order is still the reading order. The `auto-fit` tile grid it replaces
	   drew a square of art with the name under it, four-up at a desk. */
	.shelf {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	@media (min-width: 40rem) {
		.shelf {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 0.6em 1.1em;
		}
	}
	/* **The plate** — `Lists.svelte`'s row, the same five numbers (§12.17): the
	   padding, the radius, the ground and the ring, and the on-state is the ring
	   swapped to the serration. */
	.shelf li {
		display: flex;
		align-items: center;
		gap: 0.6em;
		min-width: 0;
		padding: 0.55em 0.65em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.shelf li.on {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	/* **The leading slot** (§12.17): the family's one sleeve at the card's
	   2.9em — the way into the album's tracks (or the artist's albums), with the
	   quick play on its corner for an album. */
	.shelf .open {
		display: block;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		cursor: pointer;
	}
	.sleeve {
		position: relative;
		flex: none;
		width: 2.9em;
	}
	/* the sleeve's innards at a card's size (§12.17): `Cover.svelte`'s blank disc
	   (2.6em) and heard-meter (1.9em) are em-sized for a tile */
	.sleeve :global(.cover) {
		border-radius: 7px;
		font-size: 0.55em;
	}
	/* **the quick play** — the album as the queue, from its first track: a disc
	   on the sleeve's corner, sized to the 2.9em sleeve it sits on (a 44px press
	   would be the whole sleeve; the sleeve's own press opens the album). */
	.play {
		position: absolute;
		right: -0.3em;
		bottom: -0.3em;
		display: grid;
		place-items: center;
		width: 1.5em;
		height: 1.5em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: var(--background-body);
		box-shadow:
			inset 0 0 0 1px color-mix(in srgb, var(--text-muted) 22%, transparent),
			0 1px 4px oklch(0 0 0 / 0.28);
		color: var(--text-bright);
		cursor: pointer;
		transition: background 0.12s ease;
	}
	.play svg {
		width: 0.7em;
		height: 0.7em;
	}
	.play:hover {
		background: var(--background-body);
		color: var(--serration);
	}
	.play:active {
		transform: scale(0.92);
	}
	/* **The text column**: the name over its facts (`Lists.svelte`'s `.name` and
	   `.by`) — the card's press, so a thumb may land on the words as readily as
	   on the art. */
	.shelf .pick {
		display: grid;
		gap: 0.1em;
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
	.shelf .pick:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	/* The sleeve is `Cover.svelte`'s, so the card's own lift reaches into that
	   component's box — `:global`, and the rule keeps a local compound so its
	   weight beats the sleeve's own base rule. */
	.shelf .open:hover :global(.cover) {
		transform: translateY(-1px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 10px 18px -12px oklch(0 0 0 / 0.5);
	}
	.shelf .open:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	/* the card's primary line: bright at 600, ellipsized rather than widening
	   the card (`Lists.svelte`'s `.name`, §12.17) */
	.name {
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.02em;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **the facts line** (§12.17): one muted 0.82em line under the name — the
	   artist on an album's card, the album count on an artist's */
	.by {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **the card's trailing facts**: the record count and the running time, at
	   the card's far end before its trailing press. The count keeps its own cell
	   so it stays the one thing it is (the lane reads `.count` as the tracks'
	   number, never a sentence about the album), and the two shrink rather than
	   spill the card (`docs/ui/rilti.md` §11.6 T1). */
	.foot {
		display: flex;
		align-items: center;
		gap: 0.35em;
		flex: 0 1 auto;
		min-width: 0;
		overflow: hidden;
	}
	.count {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* The album's own running time, beside its record count and said in a
	   sibling so the count itself stays the one thing it is (the lane reads
	   `.count` as the tracks' number, never as a sentence about the album). */
	.length {
		color: color-mix(in srgb, var(--text-muted) 78%, transparent);
		font-size: 0.78em;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.length::before {
		content: "·";
		margin-right: 0.35em;
		opacity: 0.6;
	}
	/* **the ＋ is the card's trailing press** — a 44×44 square
	   (`docs/ui/rilti.md` §11.6 T1): it was an 85×25.7 pill whose word pushed
	   the count out of its own foot. The design's own object: `--background-alt`,
	   a 1px `--border`, the PLUS mark, and the album it would list as its
	   accessible name. */
	.keep {
		display: grid;
		place-items: center;
		flex: none;
		box-sizing: border-box;
		/* **the thumb floor** (`docs/ui/rilti.md` §6, §7 C16): 2.6rem ≈ 44px */
		width: 2.6rem;
		height: 2.6rem;
		padding: 0;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--background-alt);
		color: var(--text-muted);
		font: inherit;
		line-height: 1;
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.keep:hover,
	.keep:focus-visible {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 18%, var(--background-alt));
	}
	.keep:active {
		transform: scale(0.94);
	}
	.keep svg {
		width: 0.95em;
		height: 0.95em;
	}

	/* ── the root's search: a count line, the groups, and a record flat ───── */

	/* §3.2b's count line: 0.82em muted, over the groups it counts. */
	.matches {
		margin: 0;
		color: var(--text-muted);
		font-size: 0.82em;
	}
	/* the group line: a reading aid, once each — the same voice the panel's
	   section lines wear (`Bar.svelte`'s `.section`) */
	.group {
		margin: 0;
		color: var(--text-muted);
		font-size: 0.8em;
		font-weight: 600;
		line-height: 1.2;
	}
	/* **A record, flat — and the card plays it** (§3.2b, §12.17): the album's
	   sleeve in the leading slot, the title over the album it came from, the
	   length at the card's far end, and the reveal's chevron beside it as the
	   card's trailing press. */
	.tracks {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	@media (min-width: 40rem) {
		.tracks {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
			gap: 0.6em 1.1em;
		}
	}
	/* the plate, and **the card that is on** wears its ring in the serration —
	   its sleeve already carries the HEARD mark through `Cover`'s `lit` */
	.tracks li {
		display: flex;
		align-items: center;
		gap: 0.2em;
		min-width: 0;
		padding: 0.55em 0.65em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.tracks li.on {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	.track {
		display: grid;
		grid-template-columns: 2.9em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.55em;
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
	.track:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.track .say {
		display: grid;
		gap: 0.1em;
		min-width: 0;
	}
	.track .by {
		font-size: 0.82em;
	}
	.track .time {
		color: var(--text-muted);
		font-size: 0.82em;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	/* **the reveal** (§3.2b): the drill's way-in chevron (`@comps/marks.js`'s
	   `CHEVRON`, mirrored to point *into* the album), 44×44, quiet until
	   pressed — the one press on this row that takes the layout away. */
	.show {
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
	.show svg {
		width: 0.95em;
		height: 0.95em;
		/* the mark points up-left (the way *up*) on the back chip; here it points
		   into the album */
		transform: scaleX(-1);
	}
	.show:hover,
	.show:focus-visible {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.show:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
	}
	.said {
		margin: 0;
		color: var(--text-muted);
	}
	/* the page's one quiet pill, the same object a refusal's *Try again* is
	   (`Index.svelte`'s `.try`) — the press §5.2's empty search names */
	.try {
		align-self: start;
		justify-self: start;
		display: inline-flex;
		align-items: center;
		box-sizing: border-box;
		min-height: 2.6rem;
		padding: 0.35em 0.8em;
		border: 1px solid transparent;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
		color: var(--text-muted);
		font: inherit;
		font-size: 0.82em;
		line-height: 1;
		cursor: pointer;
	}
	.try:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 18%, transparent);
	}
	.try:active {
		transform: scale(0.97);
	}
</style>
