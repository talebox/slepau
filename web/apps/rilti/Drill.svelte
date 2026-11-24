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
	 * `search.js`'s (one rule, two callers: the library sheet has the other),
	 * and **nothing here plays**: an artist card opens the artist, an album card
	 * opens the album, and a record found opens its album's page with that row
	 * marked and scrolled into view (`on_find`) — an inert reveal.
	 *
	 * Where a person is standing is the page's (`drill.js`), so a tap here asks
	 * it to move rather than moving a copy: `on_into_artist`, `on_into_album`,
	 * `on_keep`.
	 */
	import { bar$ as bar, artist_lit, lit_key_of } from "@stores/bar";
	import { begin, queue$ } from "@stores/queue";
	import { duration_pretty } from "@utils/media";
	import { PLAY, PLUS } from "@comps/marks.js";
	import { albums_said, length_said } from "./browse.js";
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
	/** **the record a result opened its album on** (§3.2b): the album page
	 *  marks that row and scrolls it into view — inert, nothing plays */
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
	/** **a record found** (§3.2b): its album's page, that row marked */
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
						<button
							class="keep"
							on:click={() => on_keep(album)}
							title={`Make a list from “${album.title}”`}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={PLUS} /></svg
							>
							<!-- **the design's shorter word** (§3.3's `[＋ list]`, §4.1; audit
							     row 14): with the count and the length beside it the 390 foot is
							     three things in a 168px card, and `playlist` is the one that
							     doesn't fit. -->
							<span>list</span>
						</button>
					</div>
				</li>
			{/each}
		</ul>
	{/if}

	{#if groups.tracks.length}
		{#if searching}
			<h2 class="group">Tracks</h2>
		{/if}
		<!-- **A record, flat** (§3.2b): the sleeve 2.6em, the title, the album it
		     came from and its length. A press opens the album at that record —
		     marked and scrolled into view — and **nothing plays**: browsing never
		     starts a sound by surprise (`§2.4`), and this list is browsing. -->
		<ul class="tracks" title={FIND_NOTE}>
			{#each groups.tracks as { album, track } (album.key + ":" + track.id)}
				<li>
					<button
						class="track"
						on:click={() => on_find(album, track)}
						title={`Open “${album.title}” at “${track.title}”`}
					>
						<span class="sleeve"><Cover src={album.cover} /></span>
						<span class="say">
							<span class="name">{track.title}</span>
							<span class="by"
								>{[album.artist, album.title].filter(Boolean).join(" · ")}</span
							>
						</span>
						<span class="time">{duration_pretty(track.duration) ?? ""}</span>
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

	.shelf {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 1.2em 0.9em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* The desk's shelf breathes into the width: the sleeves are the same
	   object, larger — never a row of thumbnails beside a hole. */
	@media (min-width: 42rem) {
		.shelf {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
	@media (min-width: 64rem) {
		.shelf {
			grid-template-columns: repeat(4, minmax(0, 1fr));
		}
	}
	.shelf li {
		display: flex;
		flex-direction: column;
		gap: 0.2em;
		min-width: 0;
	}
	.shelf .open {
		display: flex;
		flex-direction: column;
		gap: 0.15em;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.shelf .open:active {
		transform: none;
	}
	.sleeve {
		position: relative;
		min-width: 0;
	}
	.play {
		position: absolute;
		right: 0.45em;
		bottom: 0.45em;
		display: grid;
		place-items: center;
		/* the sleeve's ▶ is the thumb floor's 44px (`docs/ui/rilti.md` §3.3, §7
		   C16): 2.75em off the card's own size, and its centre is the press the
		   lane clicks at */
		width: 2.75em;
		height: 2.75em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: color-mix(in srgb, var(--background-body) 86%, transparent);
		box-shadow:
			inset 0 0 0 1px color-mix(in srgb, var(--text-muted) 22%, transparent),
			0 1px 4px oklch(0 0 0 / 0.28);
		color: var(--text-bright);
		cursor: pointer;
		transition:
			background 0.12s ease,
			transform 0.12s ease;
	}
	.play svg {
		width: 0.9em;
		height: 0.9em;
	}
	.play:hover {
		background: var(--background-body);
	}
	.play:active {
		transform: scale(0.92);
	}
	.shelf .pick {
		display: grid;
		gap: 0.1em;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.shelf .pick:active {
		transform: none;
	}
	/* The sleeve is `Cover.svelte`'s, so the card's own lift and its lit ring
	   reach into that component's box — `:global`, and every one of these keeps
	   a local compound (`:hover`, `li.on`) so its weight beats the sleeve's own
	   base rule. */
	.shelf .open:hover :global(.cover) {
		transform: translateY(-2px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 2px 4px oklch(0 0 0 / 0.08),
			0 16px 28px -16px oklch(0 0 0 / 0.55);
	}
	.shelf .open:active :global(.cover) {
		transform: translateY(0);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 1px 2px oklch(0 0 0 / 0.1);
	}
	.shelf .open:focus-visible {
		outline: none;
	}
	.shelf .open:focus-visible :global(.cover) {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.shelf li.on :global(.cover) {
		box-shadow:
			inset 0 0 0 1px var(--serration),
			0 0 0 2px color-mix(in srgb, var(--serration) 40%, transparent),
			0 10px 20px -14px oklch(0 0 0 / 0.5);
	}
	.name {
		overflow: hidden;
		color: var(--text-bright);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.by,
	.count {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.86em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.foot {
		display: flex;
		align-items: center;
		gap: 0.4em;
		margin-top: 0.3em;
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
	/* the ＋ sits at the row's far end on a hand — a thumb's own corner — and
	   beside the facts at the desk, where the card grew and a line of two ends
	   is a glance that has to travel. */
	.foot .keep {
		margin-left: auto;
	}
	/* A card that grew at the desk keeps its facts together under the name — a
	   count at one edge and its button at the other were two things a glance
	   had to travel between. */
	@media (min-width: 42rem) {
		.foot {
			gap: 0.8em;
		}
		.foot .keep {
			margin-left: 0.15em;
		}
	}
	/* The ＋ playlist pill, the same object the page's *Try again* is
	   (`Index.svelte`'s `.try`): two components, two rules, because a shared
	   global `.keep` would be a name any island could mean. */
	.keep {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		/* **the thumb floor** (`docs/ui/rilti.md` §6, §7 C16): this pill was
		   85×25.7px — a miss on a hand, beside a sleeve that does play. Its own
		   em is 0.82 of the root, so the 44px is said in its own units (3.2em ≈
		   44.5px) rather than a second size that would drift. */
		box-sizing: border-box;
		min-height: 3.2em;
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
	.keep:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 18%, transparent);
	}
	.keep:active {
		transform: scale(0.97);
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
	.tracks {
		display: flex;
		flex-direction: column;
		max-width: 46em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.tracks li {
		min-width: 0;
	}
	.track {
		display: grid;
		grid-template-columns: 2.6em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.7em;
		box-sizing: border-box;
		width: 100%;
		/* **the thumb floor**: a track row is a press like any other (§6) */
		min-height: 2.6rem;
		padding: 0.4em 0.3em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition: background 0.12s ease;
	}
	.track:hover {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.track:active {
		background: color-mix(in srgb, var(--text-muted) 16%, transparent);
	}
	/* the sleeve: the record's own album, drawn by the one `Cover` */
	.tracks .sleeve {
		display: block;
		width: 2.6em;
		flex: none;
	}
	.track .say {
		display: grid;
		gap: 0.1em;
		min-width: 0;
	}
	.track .name {
		font-weight: 600;
	}
	.track .by {
		font-size: 0.86em;
	}
	.track .time {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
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
