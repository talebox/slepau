<script>
	/**
	 * Albums (docs/anchor.md, wave 2c) — the shelf, and one album open.
	 *
	 * An album is a note (see `albums.js`): the shelf lists the notes the
	 * "New album" flow made, a card each — cover, title, count. Opening one
	 * renders its embedded media as a grid; a tap opens the lightbox, and
	 * `view_list$` makes ←/→ walk the album, not the room. `Edit` opens the
	 * note itself — a cross-island link, so a plain `<a>` through `app_href`
	 * (AGENTS.md, "Shell & island navigation"), never `navigate()`.
	 *
	 * Errors stay quiet: a note deleted since the search just drops off the
	 * shelf (`list_albums` already folds it away).
	 *
	 * Mounts under `albums/*rest`: no splat is the shelf, the first segment
	 * is an album's note id.
	 */
	import { Link } from "routing";
	import { onDestroy } from "svelte";
	import { at } from "./base";
	import Tabs from "./Tabs.svelte";
	import Media from "./Media.svelte";
	import Empty from "./Empty.svelte";
	import Loading from "@comps/Loading.svelte";
	import { app_href } from "@stores/registry";
	import { plural } from "@utils/utils";
	import { poster_q } from "@utils/media";
	import { editing_id$, view_list$ } from "./store";
	import { ALBUMS_PATH, album_path, list_albums, read_album, reel_of } from "./albums";
	import { drop_subject, publish_subject } from "@stores/subject";
	import { load_line, load_state, refusal_line } from "./views";

	/** The route's splat: empty = the shelf, else the album's note id. */
	export let rest = "";

	let shelf; // undefined until the first answer; stays up while refreshing
	let shelf_error = "";
	let album;
	let gone = false;
	/** The refusal an album read ended with — `""` unless the door failed to
	 * answer and the note may still be there (K1: only a 404 is gone). */
	let album_refused = "";
	/** Answers landing after another walk started are dropped. */
	let stamp = 0;

	$: album_id = (rest ?? "").split("/").filter(Boolean)[0];
	$: load(album_id);

	// **An open album is the hand's subject, as a reel** (`docs/vidni.md` §7.12):
	// the owner's own answer — *"id say the album if the user is in an album
	// (kurji view)"*. The shelf is nobody's subject; a single picture is the
	// viewer's (its own claim), which lands later and wins.
	$: if (album && reel_of(album)) publish_subject("kurji-album", { session: reel_of(album) });
	$: if (!album || !reel_of(album)) drop_subject("kurji-album");
	onDestroy(() => drop_subject("kurji-album"));

	async function load(id) {
		const s = ++stamp;
		album = undefined;
		gone = false;
		album_refused = "";
		if (id) {
			let a;
			try {
				a = await read_album(id);
			} catch (e) {
				if (s !== stamp) return;
				if (load_state(e) === "gone") gone = true;
				else album_refused = load_line("this album", e);
				return;
			}
			if (s !== stamp) return;
			album = a ?? undefined;
			// A note that stopped being an album is not a 404 (`parse_album`
			// is strict) — but as an album it is gone, and keeps its own
			// sentence rather than a refusal's.
			gone = !a;
		} else {
			shelf_error = "";
			try {
				const list = await list_albums();
				if (s !== stamp) return;
				shelf = list;
			} catch (e) {
				if (s !== stamp) return;
				shelf = shelf ?? [];
				shelf_error = refusal_line("Couldn't read the albums", e);
			}
		}
	}

	/** The album's cells carry ids, not records — `poster_q` answers the one
	 * poster key that is right for whatever each id turns out to be (see
	 * `utils/media.js`: a video's own `ss=1` frame, stripped back to the
	 * gallery's plain rung for every other kind). */
	const poster = (id) => poster_q({ id });

	/** Open the lightbox on this one, and hand it the album to walk. */
	function open(media_id) {
		$view_list$ = album.ids;
		$editing_id$ = media_id;
	}
</script>

<div class="main">
	<div class="toolbar serration-pad">
		<!-- The same bar every room wears (Tabs, docs/room.md §1) — tapping
		     Albums while here walks back to the shelf. The context row below
		     only exists once an album is open, like the Attic's crumbs. -->
		<Tabs room="albums" />
		{#if album_id}
			<nav class="crumbs notch-clear" aria-label="Where you are">
				<Link class="crumb" to={at(ALBUMS_PATH)}>Albums</Link>
				<span class="sep" aria-hidden="true">/</span>
				<span class="crumb here" aria-current="page"
					>{album?.title ?? "…"}</span
				>
				{#if album}
					<div class="grow" />
					<!-- The album is a note: editing it — reorder, retitle, write
					     around the pictures — happens where notes live. Another
					     island, so a real <a>, never navigate(). -->
					<a
						class="edit"
						href={app_href("chunk", `/app/edit/${album_id}`)}
						title="This album is a note — edit it to retitle or reorder"
						>Edit ✏️</a
					>
				{/if}
			</nav>
		{/if}
	</div>

	{#if album_id}
		{#if gone}
			<Empty title="This album is gone." emoji="🍂" />
		{:else if album_refused}
			<!-- K1: the read failed, the album didn't. Only the door's own
			     404 may say "gone" (`load_state`). -->
			<div class="tip fc">
				<span>{album_refused}</span>
				<button on:click={() => load(album_id)}>Try again</button>
			</div>
		{:else if !album}
			<div class="hint"><Loading size="48px" /></div>
		{:else}
			<div class="head-line">
				<h2>{album.title}</h2>
				<span class="count">{plural(album.ids.length, "picture")}</span>
			</div>
			<div class="cells">
				{#each album.ids as mid (mid)}
					<div class="cell clickable" on:click={() => open(mid)}>
						<Media media={{ id: mid }} query={poster(mid)} />
					</div>
				{/each}
			</div>
		{/if}
	{:else if !shelf}
		<div class="hint"><Loading size="48px" /></div>
	{:else if shelf_error && !shelf.length}
		<div class="tip fc">
			<span>{shelf_error}</span>
			<button on:click={() => load(undefined)}>Try again</button>
		</div>
	{:else if !shelf.length}
		<Empty
			title="No albums yet — select some pictures and start one."
			emoji="📚"
		/>
	{:else}
		<div class="cards">
			{#each shelf as a (a.id)}
				<Link class="card" to={at(album_path(a.id))}>
					<div class="cover">
						<Media media={{ id: a.cover }} query={poster(a.cover)} />
					</div>
					<span class="title">{a.title}</span>
					<span class="count">{plural(a.ids.length, "picture")}</span>
				</Link>
			{/each}
		</div>
	{/if}
</div>

<style>
	.main {
		position: absolute;
		inset: 0;
		overflow: auto;
	}
	.toolbar {
		position: sticky;
		top: 0;
		z-index: 1;
		background: var(--background-body);
		/* 0: the active tab's underline is a segment of this border
		   (`Tabs.svelte`'s one grammar) */
		padding-bottom: 0;
		border-bottom: 1px solid var(--border);
	}
	.crumbs {
		display: flex;
		align-items: center;
		gap: 2px;
		overflow-x: auto;
		white-space: nowrap;
	}
	/* `:global`: the Link component renders the <a>, so it misses the
	   scope class; the parent gates the reach. Same for `.card` below. */
	.crumbs :global(.crumb) {
		padding: 10px 6px;
		color: var(--text-muted);
		text-decoration: none;
		flex: none;
	}
	.crumbs :global(a.crumb:hover) {
		color: var(--text-bright);
	}
	.crumbs :global(.here) {
		color: var(--text-bright);
		font-weight: bold;
	}
	.sep {
		color: var(--text-muted);
		flex: none;
	}
	.grow {
		flex: 1;
	}
	.edit {
		flex: none;
		padding: 10px 12px;
		color: var(--text-muted);
		text-decoration: none;
	}
	.edit:hover {
		color: var(--text-bright);
	}

	/* The shelf: a card per album — cover, title, count. */
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(10rem, 1fr));
		gap: 12px;
		padding: 12px;
	}
	.cards :global(.card) {
		display: flex;
		flex-direction: column;
		gap: 2px;
		color: inherit;
		text-decoration: none;
		min-width: 0;
	}
	.cards :global(.card:hover .cover) {
		outline: 1px solid var(--selection);
	}
	.cover {
		position: relative;
		overflow: hidden;
		aspect-ratio: 1;
		border-radius: 6px;
		background: var(--background-alt);
	}
	.title {
		margin-top: 4px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.count {
		color: var(--text-muted);
		font-size: 0.85em;
	}

	/* One album open: its media as square cells, gallery-style. */
	.head-line {
		display: flex;
		align-items: baseline;
		gap: 0.6em;
		padding: 0 12px;
	}
	.head-line h2 {
		margin: 0.6em 0 0.4em;
	}
	.cells {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
		gap: 4px;
		padding: 0 12px 1em;
	}
	.cell {
		position: relative;
		overflow: hidden;
		aspect-ratio: 1;
		background: var(--background-alt);
	}
	.clickable {
		cursor: pointer;
	}
	.clickable:hover {
		outline: 1px solid var(--selection);
	}
	/* The stage's <img> fits-to-contain by default; a cell crops instead —
	   same move the gallery's grid mode makes with its `cover` class. */
	.cell :global(img),
	.cover :global(img) {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.hint {
		display: flex;
		align-items: center;
		justify-content: center;
		padding: 1.5em;
	}
	.tip {
		gap: 0.8em;
	}
</style>
