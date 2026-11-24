<script>
	/**
	 * **Rilti's root — the page, and only the page**: the heading, the three
	 * tabs, the shelf they draw, the corner door and the bar (`docs/rilti.md`,
	 * slices 1–4). Every piece it used to carry is its own file now:
	 *
	 * - `shelf.js` — the shelf read and asked (`POST /rilti/shelf`);
	 * - `browse.js` — the artists/albums/tracks fold, pure;
	 * - `drill.js` — where the drill is standing and the words it says;
	 * - `playlists.js` / `lists.js` — the family's lists: the pure rules, and
	 *   the store and door that write them;
	 * - `Play.svelte`, `Drill.svelte` / `Tracks.svelte`, `Lists.svelte` — the
	 *   three tabs' shapes;
	 * - `Bar.svelte` — the room's one player strip, its facts and its transport;
	 * - `@comps/ScreenDoor.svelte` + `@stores/screen_door` — the screens a hand
	 *   could attach to, and the one owner of attach/detach and its claim.
	 *
	 * What is left here is the page's own: what the tabs are called, where the
	 * drill is standing (three words, from `drill.js`'s transitions), the shelf's
	 * load, and the ranker's ask.
	 *
	 * **Tabs: Play, Artists, Playlists.** The Play screen is the box's
	 * arithmetic over the member's own history (`POST /rilti/suggest`,
	 * `rank.rs`): the top few albums with the one line each was offered for,
	 * one tap to play one through the queue. The first pick is not stored —
	 * the same history in the same hour folds to the same pick, which is why
	 * a reload shows it again.
	 *
	 * **The Artists tab is a drill, not a shelf** (the owner, 2026-11-22):
	 *
	 *     Artists ›  one artist's albums  ›  one album's tracks
	 *
	 * and **an album plays from its tile; a track plays from its row** — the
	 * card's ▶ loads the album into the queue as the album and starts it (the
	 * owner's *"quickly put it AS the playlist and play it"*), while the sleeve
	 * opens the track list and a tap on track *n* opens the same album at *n*
	 * (`@stores/queue`'s `begin_at`), so the bar says `3 of 9`.
	 *
	 * **The shelf is grouped by the box** (`POST /rilti/shelf`), so this draws
	 * what it is handed — two phones cannot group the library differently. The
	 * queue is this device's (`@stores/queue`, the shell's store, so it outlives
	 * the island) and the element is the shell's (`@stores/sound`), so the sound
	 * survives a route change. Every track start is reported to the box as one
	 * fact (`report.js`, `POST /rilti/played`), posted from the queue's own
	 * store — a track heard out in chunk is recorded exactly like one heard here.
	 *
	 * **A playlist is a fact** (slice 4, `POST /rilti/playlist`): one shape for
	 * create, rename, reorder and delete, folded by the box LWW by
	 * `(counter, author, op_id)` — exactly one reorder survives, no conflict
	 * copies.
	 *
	 * **Three tabs, three shapes** — the house's own grammar, read off
	 * `apps/kurji` and `apps/chunk`: the Play tab is a *rail* (one row per
	 * offer, its sleeve, and the ranker's sentence under it), the Artists tab is
	 * a *drill* (sleeves down to a numbered track list), and the Playlists tab
	 * is a *list of rows* (a list's name, then its tracks, each moveable in
	 * place). One strip at the bottom is the room's only player, at both sizes.
	 *
	 * Deliberately absent (`docs/rilti.md` §"The slices"): a history screen,
	 * download, search, tag editing, a liked button, a second player, music with
	 * no album tag, and playlists on more than one screen.
	 */
	import { onDestroy } from "svelte";
	import Gate from "@comps/Gate.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import ScreenDoor from "@comps/ScreenDoor.svelte";
	import { CHEVRON } from "@comps/marks.js";
	import { user_assert_logged_in } from "@stores/user";
	import { screen_door } from "@stores/screen_door";
	import { last$, queue$, track_of } from "@stores/queue";
	import { fetchJson } from "@utils/network";
	import { load_shelf } from "./shelf.js";
	import { ask_of, cold_of, now_s, picks_of, quiet_of } from "./suggest.js";
	import { album_of as shelf_album_of, artist_of, artists_of } from "./browse.js";
	import {
		at_rest,
		blurb_of,
		into_album,
		into_artist,
		level_of,
		title_of,
		to_tab,
		up_of,
		up_word_of,
	} from "./drill.js";
	import { make_lists } from "./lists.js";
	import Bar from "./Bar.svelte";
	import Drill from "./Drill.svelte";
	import Lists from "./Lists.svelte";
	import Play from "./Play.svelte";

	/** **Where the drill is standing** (`drill.js`): the tab, the artist tag
	 *  tapped (`""` is the blank bucket, `null` the root) and the album key
	 *  opened below it. Three words of the island's own — none of this is a
	 *  fact, and no box is told where anybody is looking. */
	let place = at_rest();
	let albums = [];
	let picks = [];
	/** **Has this member played enough to be a history?** The box's own word with
	 *  the picks (`suggest.js::cold_of` — thinness, not emptiness), worn by the
	 *  Play tab's lede — a rail over a thin log is the one place the screen must
	 *  not sound like a memory. */
	let cold = false;
	/** …and the ranker's own refusal of a rail: every candidate was a brake or a
	 *  shrug, so the tab says *nothing stands out* instead of drawing an empty
	 *  list (`suggest.js::quiet_of`). */
	let quiet = false;
	/** …and the box's refusal, said in the tab instead of an empty rail that
	 *  would read as "nothing to suggest". */
	let ask_said = "";
	let rows = [];
	let loading = true;
	let complete = true;
	let said = "";
	let refused = "";
	/** The departure the rail was last asked about, and the queue's own key —
	 *  the store's `last$` object so the same stop never asks twice, and the
	 *  album on the bar so a press of play asks at once (the seed's `playing`
	 *  is what keeps it off the rail, and a stale answer never shows it). */
	let ranked = { last: $last$, key: $queue$?.key };
	/** The bar's own height, in px — measured by the bar, worn by the corner
	 *  door above it (`ScreenDoor`). */
	let bar_h = 0;
	/** **The player's panel is up** — bound from the bar (`Bar.svelte`), and the
	 *  reason the corner door goes away: the pill is fixed, and a fixed pill over
	 *  the album's list is a row nobody can press. The sheet carries the same
	 *  press, named, at its foot instead (the owner, 2026-11-28). */
	let player_open = false;
	/** The family's lists (`lists.js`): the fold, and the acts that change it. */
	const lists = make_lists({ refresh: () => refresh() });
	/** **The one hold on a screen** (`@stores/screen_door`): the corner's pills
	 *  and the bar's own attach press share it, so a press never leaves a second
	 *  claim behind. */
	const hold = screen_door();
	// crossing away is not a detach: the attachment is the session's (§7.2), and
	// only the claim this page took is this page's to give back
	onDestroy(hold.let_go);

	/** The shelf by artist, folded here (`browse.js`): the box said what an
	 *  album is; these say how a person walks it — the artists in tag order, the
	 *  one that is open, and the album below it. A tag or a key the reloaded
	 *  shelf no longer names falls back a level rather than drawing a stale
	 *  row. */
	$: artists = artists_of(albums);
	$: band = artist_of(albums, place.artist);
	$: opened = shelf_album_of(albums, place.album_key);
	$: level = level_of(opened, band);
	/** …and the words the page says about it: the heading, the line under it,
	 *  and the name the back chip wears (the level it goes back to). */
	$: up_word = up_word_of(level, band, opened);
	$: title = title_of(place.tab, level, opened, band);
	$: blurb = blurb_of(place.tab, level, opened, band, cold);

	/** One level up: an album back to its artist's albums, an artist back to
	 *  the root. */
	const up = () => (place = up_of(place, level));
	const on_tab = (name) => (place = to_tab(place, name));
	const on_artist = (entry) => (place = into_artist(place, entry));
	const on_album = (album) => (place = into_album(place, album));

	load();

	async function load() {
		loading = true;
		refused = "";
		try {
			const shelf = await load_shelf();
			albums = shelf.albums;
			rows = shelf.rows ?? [];
			complete = shelf.complete;
			said = shelf.said;
			await lists.load();
			refresh();
		} catch (e) {
			// A socket refusal arrives as a reason, a door's as a sentence:
			// both are words a person reads, never an object.
			refused = typeof e === "string" ? e : (e?.message ?? "The shelf didn't answer.");
		} finally {
			loading = false;
		}
	}

	/** Make a playlist from an album, then stand in the tab that holds it. */
	function keep(album) {
		lists.keep(album);
		// the tab, not the drill: a hand that was deep in the artists keeps its
		// place for when it comes back (a tab press resets it, `drill.js::to_tab`)
		place = { ...place, tab: "playlists" };
	}

	/**
	 * **Ask what's next** (`docs/rilti.md` §3): the box ranks the shelf over the
	 * member's own history — never anyone else's — and the same history in the
	 * same hour answers the same pick, so a reload asks again rather than
	 * remembering. A refusal leaves no rail rather than a wrong one, and never
	 * stops the music.
	 *
	 * **One answer at a time, and only the newest one draws** (`asking`): a start
	 * and a departure can be milliseconds apart (press play on the rail's own
	 * lead), and the box answers two asks in whatever order the wire and the rank
	 * finish — the slower one used to land last and draw the rail from the
	 * history it asked *before* the press.
	 */
	let asking = 0
	async function refresh() {
		const mine = ++asking;
		if (!albums.length) {
			picks = [];
			quiet = false;
			ask_said = "";
			return;
		}
		try {
			const answer = await fetchJson("/rilti/suggest", {
				body: ask_of(albums, now_s(), {
					playing: track_of($queue$)?.id,
					ended: $last$?.id,
				}),
				quiet: true,
			}).then((r) => r.json());
			// **the newest ask is the one that draws** (`asking` above)
			if (mine !== asking) return;
			picks = picks_of(answer);
			cold = cold_of(answer);
			quiet = quiet_of(answer);
			ask_said = "";
		} catch {
			// **A refusal is not an empty library.** Saying nothing here drew a
			// rail-less Play tab that read as "there is nothing to suggest",
			// which is a claim about the member's library the box never made.
			picks = [];
			quiet = false;
			ask_said = "The box didn't answer with a pick.";
		}
	}

	/** **The ranker is asked again when the music moves** — when a queue is left
	 *  (the bar's ✕ or the last track running out) *and* when one starts, which
	 *  is the queue's own `key`: pressing play must take the album on the bar out
	 *  of the rail in the same breath, or the seed's `playing` brake never gets
	 *  to say *it's on now* (`docs/rilti.md` §3). `last$` is the store's word for
	 *  a departure, a fresh object each time; a track step inside one album
	 *  keeps both, and none of them is news. */
	$: if ($last$ !== ranked.last || $queue$?.key !== ranked.key) {
		ranked = { last: $last$, key: $queue$?.key };
		refresh();
	}
</script>

<Notifications />
<Gate assert={user_assert_logged_in}>
	<!-- `#island` clips and does not scroll (`apps/talebox/shell.scss`), so this
	     is the island's own scroller — and the strip below the column is the one
	     thing that does not scroll with it. -->
	<main class="rilti" data-level={place.tab === "artists" ? level : place.tab}>
		<div class="scroll">
			<!-- The notch discipline, paid once for everything below:
			     `.serration-pad` pays the top edge, and `--notch-inset` says how
			     far this centred column already stands from the viewport's left
			     edge — so the `.notch-clear` heading owes the corner only the
			     remainder and no screen hard-codes a number (`apps/auth`'s
			     `Index.svelte` and `.doc` do exactly this). -->
			<div class="page serration-pad">
				<!-- The heading block is the one line that hits the corner, so it starts
				     past it — the h1 *and* the quiet line under it, which ran through the
				     gear's teeth when only the h1 wore the class. A block, not a line: the
				     paragraph's first line is in the same band (`apps/tavla/Sidebar`,
				     `.sidebar-top`). -->
				<header class="notch-clear">
					<!-- The drill's way back: one level up, wearing the name of the
					     level it goes to (the artist's tag, or *Artists* from an
					     artist). Inside the notch block, so the chip is held off the
					     gear exactly as the heading and its lede are. -->
					{#if place.tab === "artists" && level !== "artists"}
						<button class="back" on:click={up} title={`Back to ${up_word}`}>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={CHEVRON} /></svg
							>
							<span>{up_word}</span>
						</button>
					{/if}
					<h1>{title}</h1>
					<p>{blurb}</p>
				</header>

				<!-- The house's tab grammar (`apps/kurji/Tabs.svelte`): a segment of
				     one bottom rule, never a box; the active one is bright, bold and
				     underlined. -->
				<nav class="tabs" aria-label="Rilti">
					<button
						class="lens"
						class:active={place.tab === "play"}
						on:click={() => on_tab("play")}
					>
						Play
					</button>
					<button
						class="lens"
						class:active={place.tab === "artists"}
						on:click={() => on_tab("artists")}
					>
						Artists
					</button>
					<button
						class="lens"
						class:active={place.tab === "playlists"}
						on:click={() => on_tab("playlists")}
					>
						Playlists
					</button>
				</nav>

				{#if refused}
					<p class="said bad">
						{refused}
						<button class="try" on:click={load}>Try again</button>
					</p>
				{:else if loading}
					<p class="said">Reading the library…</p>
				{:else if place.tab === "play"}
					{#if !complete}
						<!-- The rail is ranked over what this page could read; a partial
						     library is a fact about the picks, so it is said here. -->
						<p class="said">
							This isn't the whole library{said ? `: ${said}` : "."}
						</p>
					{/if}
					{#if ask_said}
						<p class="said bad">
							{ask_said}
							<button class="try" on:click={refresh}>Try again</button>
						</p>
					{/if}
					{#if !albums.length}
						<p class="said">
							Nothing to play yet — the library has no albums in it.
						</p>
					{:else if picks.length || quiet}
						<Play {picks} {quiet} />
					{:else if !ask_said}
						<p class="said">No pick right now.</p>
					{/if}
				{:else if place.tab === "artists"}
					{#if !albums.length}
						<p class="said">No albums yet — the library has no tagged music.</p>
					{:else}
						{#if level === "artists" && !complete}
							<p class="said">
								This isn't the whole library{said ? `: ${said}` : "."}
							</p>
						{/if}
						<Drill
							{level}
							{artists}
							{band}
							{opened}
							on_into_artist={on_artist}
							on_into_album={on_album}
							on_keep={keep}
						/>
					{/if}
				{:else}
					{#if $lists.said}
						<p class="said bad">{$lists.said}</p>
					{/if}
					{#if !$lists.lists.length}
						<!-- An empty tab owes the next step, not a shrug: a list is
						     made from an album, and the albums are one press away. -->
						<p class="said">
							No playlists yet — a list is made from an album.
							<button class="try" on:click={() => on_tab("artists")}>Browse artists</button>
						</p>
					{:else}
						<Lists store={lists} {rows} />
					{/if}
				{/if}
			</div>
		</div>

		<!-- **The screens out there, in the corner** — the door the owner asked
		     for while the page is scrolling, or when nothing is playing here at
		     all. It reads the picker's own list and presses the page's one hold.

		     **And never over the player's panel.** The corner is `position:
		     fixed`, so it floats above whatever the list is doing — and a fixed
		     pill over the album's last row is a row nobody can press (the owner,
		     2026-11-28, with the screenshot). While the panel is up the sheet
		     says which screen it would play on, in words, at its own foot: one
		     door, drawn once. -->
		{#if !player_open}
			<ScreenDoor {bar_h} {hold} />
		{/if}

		<Bar bind:bar_h bind:open={player_open} {hold} />
	</main>
</Gate>

<style>
	/* The island's own scroller, and the strip: one column that scrolls over one
	   bar that does not (`apps/chunk/Index.svelte`'s `.main` is the precedent). */
	.rilti {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
	}

	/* The column. Its top is `.serration-pad`'s (the notch discipline), its
	   `--notch-inset` is what a `.notch-clear` line below owes the rest of, and
	   `--measure` is the column's own width — the bar's `.strip` keeps the same
	   68em (`Bar.svelte`) so its facts sit under the column they belong to,
	   while its hairline still runs the screen's whole width. The strip is not
	   inside this box, so the number is said in both places. */
	.page {
		--measure: 68em;
		--pad: 1.15em;
		--serration-gap: 0.9em;
		--notch-inset: calc(max(0px, (100vw - var(--measure)) / 2) + var(--pad));
		display: flex;
		flex-direction: column;
		gap: 1.15em;
		max-width: var(--measure);
		margin: 0 auto;
		padding-inline: var(--pad);
		padding-bottom: 1.8em;
	}
	/* The one line above the tabs. Its left margin is `.notch-clear`'s (the
	   notch discipline), and `margin-block` is here only so the block's own air
	   does not quietly take that indent away. */
	header {
		display: grid;
		gap: 0.3em;
	}
	header h1 {
		margin-block: 0;
		font-size: 1.9em;
		line-height: 1.1;
		letter-spacing: -0.01em;
	}
	header p {
		margin: 0;
		max-width: 40em;
		color: var(--text-muted);
		font-size: 0.95em;
	}
	/* **The drill's way up**: a quiet chip above the heading, wearing the name
	   of the level it goes back to. It sits *inside* the `.notch-clear` block,
	   so the chevron starts where the h1 does and neither owes the gear a
	   number of its own; the chevron is drawn (`@comps/marks.js`) like every
	   other mark here, because `‹` is a glyph the reader's font owns. */
	.back {
		justify-self: start;
		display: inline-flex;
		align-items: center;
		gap: 0.25em;
		margin-top: -0.15em;
		padding: 0.2em 0.55em 0.2em 0.3em;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.86em;
		line-height: 1;
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.back svg {
		width: 0.85em;
		height: 0.85em;
	}
	.back:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	.back:active {
		transform: scale(0.97);
	}

	.said {
		margin: 0;
		color: var(--text-muted);
	}
	.said.bad {
		color: var(--tone-bad, var(--text-main));
	}
	/* The page's one pill — a refusal's *Try again*. (The album card's ＋ is the
	   same object, and its rule is `Drill.svelte`'s: two components, two rules,
	   because a shared global `.try`/`.keep` would be a name any island could
	   mean.) */
	.try {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		padding: 0.35em 0.7em;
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

	/* The bar's one grammar (`apps/kurji/Tabs.svelte`): one height, one
	   baseline, one gap scale; a tab is a segment of the bar's bottom rule. */
	.tabs {
		display: flex;
		gap: 2px;
		height: 2.5em;
		border-bottom: 1px solid var(--border);
	}
	.lens {
		display: flex;
		align-items: center;
		flex: none;
		margin-bottom: -1px;
		padding: 0 0.85em;
		border: 0;
		border-bottom: 2px solid transparent;
		border-radius: 0;
		background: none;
		color: var(--text-muted);
		font: inherit;
		line-height: 1;
		white-space: nowrap;
		cursor: pointer;
	}
	.lens:hover {
		color: var(--text-bright);
	}
	.lens.active {
		color: var(--text-bright);
		font-weight: 700;
		border-bottom-color: var(--selection);
	}
	.lens:active {
		transform: none;
	}
</style>
