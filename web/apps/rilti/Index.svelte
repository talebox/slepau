<script>
	/**
	 * Rilti's root — the shelf, the playing, what's next and the playlists
	 * (`docs/rilti.md`, slices 1–4).
	 *
	 * **Tabs: Play, Albums, Playlists.** The Play screen is the box's
	 * arithmetic over the member's own history (`POST /rilti/suggest`,
	 * `rank.rs`): the top few albums with the one line each was offered for,
	 * one tap to play one through the queue. The first pick is not stored —
	 * the same history in the same hour folds to the same pick, which is why
	 * a reload shows it again.
	 *
	 * **The shelf is grouped by the box** (`POST /rilti/shelf`), so this
	 * draws what it is handed and never folds a row itself — two phones cannot
	 * group the library differently. Tap an album and it plays through, track
	 * by track: the queue is this device's (`queue.js`) and the element is the
	 * shell's (`@stores/sound`), so the sound survives a route change. Every
	 * track start is reported to the box as one fact (`report.js`,
	 * `POST /rilti/played`).
	 *
	 * **A playlist is a fact** (slice 4, `post /rilti/playlist`): one shape for
	 * create, rename, reorder and delete, folded by the box LWW by
	 * `(counter, author, op_id)` — exactly one reorder survives, no conflict
	 * copies. The tab draws the fold (`GET /rilti/playlists`), resolves its
	 * stored ids against the rows kurji still lists (`playlists.js`), and
	 * plays one through slice 1's queue. Reorder is ↑/↓, deliberately not
	 * drag and drop.
	 *
	 * Deliberately absent (`docs/rilti.md` §"The slices"): a history screen,
	 * download, search, tag editing, a liked button, a second player, and
	 * playlists on more than one screen.
	 */
	import Gate from "@comps/Gate.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import { user_assert_logged_in, user_claims } from "@stores/user";
	import { sound, pause, play, toggle } from "@stores/sound";
	import { POSTER_Q } from "@utils/media";
	import { media_url } from "@utils/origin";
	import { fetchJson } from "@utils/network";
	import { load_shelf } from "./shelf.js";
	import {
		finished,
		item_of,
		next,
		previous,
		queue_of,
		track_of,
	} from "./queue.js";
	import { plays } from "./report.js";
	import { ask_of, now_s, picks_of } from "./suggest.js";
	import {
		album_of,
		change_of,
		deleted_of,
		lists_of,
		moved,
		playlist_of,
		resolved,
		without,
	} from "./playlists.js";

	/** Which of the three screens is on. Play first: §5's first screen. */
	let tab = "play";
	let albums = [];
	let picks = [];
	let rows = [];
	let lists = [];
	let loading = true;
	let complete = true;
	let said = "";
	let refused = "";
	let lists_said = "";
	let queue = null;
	/** The last track the queue left — the seed's "what just ended". */
	let last = null;

	/** **The playing is a fact** (`docs/rilti.md`, slice 2): every track start
	 *  becomes one `rilti/played` fact when the queue leaves it, and a skip
	 *  carries the position it was left at. Best effort by design — a play the
	 *  box refuses must never stop the album.
	 *
	 *  **One at a time, in the order the queue left them.** The spine mints a
	 *  fact's counter at commit, so two posts in flight can fold in either
	 *  order: a hand stepping quickly through an album got its history back
	 *  out of order (the pixels lane's `rilti-albums` walk found it — nine
	 *  two-second tracks, two pairs swapped). The chain is what makes "in the
	 *  order they were heard" true; a refusal is swallowed, so one lost fact
	 *  never stops the music nor the facts after it. */
	let reporting = Promise.resolve();
	const listening = plays((fact) => {
		reporting = reporting
			.then(() => fetchJson("/rilti/played", { body: fact, quiet: true }))
			.catch(() => {});
	});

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
			await load_lists();
			refresh();
		} catch (e) {
			// A socket refusal arrives as a reason, a door's as a sentence:
			// both are words a person reads, never an object.
			refused = typeof e === "string" ? e : (e?.message ?? "The shelf didn't answer.");
		} finally {
			loading = false;
		}
	}

	/** **The family's playlists, folded by the box** (`GET /rilti/playlists`):
	 *  one winner per list, newest first. The tab draws this order and never
	 *  guesses one locally. */
	async function load_lists() {
		try {
			const answer = await fetchJson("/rilti/playlists", {
				method: "GET",
				quiet: true,
			}).then((r) => r.json());
			lists = lists_of(answer);
			lists_said = "";
		} catch (e) {
			lists = [];
			lists_said = typeof e === "string" ? e : (e?.message ?? "The playlists didn't answer.");
		}
	}

	/** One playlist change, then the fold again: the box is the truth, and a
	 *  local reorder is never presented as saved before it is. */
	async function save(body) {
		try {
			await fetchJson("/rilti/playlist", { body });
			lists_said = "";
			await load_lists();
			refresh();
		} catch (e) {
			lists_said = typeof e === "string" ? e : (e?.message ?? "The playlist didn't save.");
		}
	}

	/** Make a playlist from an album: its tracks, in the album's own order. */
	function keep(album) {
		const at = now_s();
		const token =
			globalThis.crypto?.randomUUID?.() ??
			`${at}-${Math.random().toString(36).slice(2)}`;
		save(playlist_of(album, { owner: user_claims.user || "member", at, token }));
		tab = "playlists";
	}

	/** Move one track up or down: a new whole list at a new version. */
	const move = (list, at, by) =>
		save(change_of(list, now_s(), { tracks: moved(list.tracks, at, by) }));

	/** Take one track off the list. */
	const drop = (list, at) =>
		save(change_of(list, now_s(), { tracks: without(list.tracks, at) }));

	/** Delete the whole list: a tombstone fact, never an absence. */
	const forget = (list) => save(deleted_of(list, now_s()));

	/** Open an album: its queue, on its first track. An album opened over a
	 *  playing one leaves it as `stop` — a hand left it, not a skip. */
	function open(album) {
		listening.left($sound, "stop");
		queue = queue_of(album);
		start();
	}

	/** Open a playlist through the same queue: its tracks the library still
	 *  has, in the order the hand left them (`playlists.js`'s `album_of`). */
	function open_list(list) {
		open(album_of(list, rows));
	}

	/** Hand the shell's one element the track the queue is on, and remember
	 *  that this listen began now. */
	function start() {
		const track = track_of(queue);
		if (!track) return stop();
		listening.started(track);
		play(item_of(queue.album, track));
	}

	/** Previous/next, and the album's own end — forward past the last track
	 *  stops; back before the first does nothing. */
	function step(by) {
		const to = by > 0 ? next(queue) : previous(queue);
		if (!to) {
			if (by > 0) {
				// The album's own end: its last track ran out.
				listening.left($sound, "done");
				stop();
			}
			return;
		}
		// A track left for another is a skip, unless it is the one that ran out.
		listening.left($sound, finished($sound) ? "done" : "skip");
		queue = to;
		start();
	}

	function stop() {
		last = current?.id ?? last;
		listening.left($sound, "stop");
		queue = null;
		pause();
		refresh();
	}

	/**
	 * **Ask what's next** (`docs/rilti.md` §3): the box ranks the shelf over the
	 * member's own history — never anyone else's — and the same history in the
	 * same hour answers the same pick, so a reload asks again rather than
	 * remembering. A refusal leaves no rail rather than a wrong one, and never
	 * stops the music.
	 */
	async function refresh() {
		if (!albums.length) {
			picks = [];
			return;
		}
		try {
			const answer = await fetchJson("/rilti/suggest", {
				body: ask_of(albums, now_s(), {
					playing: track_of(queue)?.id,
					ended: last,
				}),
				quiet: true,
			}).then((r) => r.json());
			picks = picks_of(answer);
		} catch {
			picks = [];
		}
	}

	// **Played out is not paused** (`queue.js`'s `finished`): a track that
	// reached its end hands the album to the next one, so the queue does not
	// stop at a track's end; the album's own end is where it stops.
	$: if (queue && finished($sound)) step(1);

	$: current = queue ? track_of(queue) : undefined;

	$: title = tab === "play" ? "Play" : tab === "albums" ? "Albums" : "Playlists";
	$: blurb =
		tab === "play"
			? "What's next is the box's arithmetic over what you've heard — tap one and it plays through."
			: tab === "albums"
				? "Grouped by the tags kurji read: an album is its artist and album tag, and its tracks are in filename order — kurji reads no track number."
				: "The family's lists, in the order each hand left them. ↑↓ reorder, ✕ removes, and a tap on the name plays the list.";

	/** A cover is kurji's to draw — the album's first track with a picture —
	 *  at the gallery's poster rung, the key the policy pre-warms. */
	const cover_src = (id) => media_url(`/kurji/kurji/${id}?${POSTER_Q}`);

	/** `3 tracks`, `1 track` — the one plural on the screen. */
	const count_said = (n) => `${n} track${n === 1 ? "" : "s"}`;
</script>

<Notifications />
<Gate assert={user_assert_logged_in}>
	<main class="rilti">
		<header>
			<h1>{title}</h1>
			<p>{blurb}</p>
		</header>

		<nav class="tabs" aria-label="Rilti">
			<button class="lens" class:active={tab === "play"} on:click={() => (tab = "play")}>
				Play
			</button>
			<button class="lens" class:active={tab === "albums"} on:click={() => (tab = "albums")}>
				Albums
			</button>
			<button
				class="lens"
				class:active={tab === "playlists"}
				on:click={() => (tab = "playlists")}
			>
				Playlists
			</button>
		</nav>

		{#if refused}
			<p class="said bad">
				{refused}
				<button on:click={load}>Try again</button>
			</p>
		{:else if loading}
			<p class="said">Reading the library…</p>
		{:else if tab === "play"}
			{#if picks.length}
				<ul class="shelf">
					{#each picks as pick (pick.key)}
						<li class:on={queue?.album.key === pick.key}>
							<button class="open" on:click={() => open(pick)}>
								<span class="cover">
									{#if pick.cover}
										<img src={cover_src(pick.cover)} alt="" loading="lazy" />
									{:else}
										<span class="blank" aria-hidden="true">♪</span>
									{/if}
								</span>
								<span class="name">{pick.title}</span>
								<span class="by">{pick.artist || "Unknown artist"}</span>
								<span class="why">{pick.why}</span>
							</button>
						</li>
					{/each}
				</ul>
			{:else}
				<p class="said">Nothing to suggest yet — the shelf has no albums to offer.</p>
			{/if}
		{:else if tab === "albums"}
			{#if !albums.length}
				<p class="said">No albums yet — the library has no tagged music.</p>
			{:else}
				{#if !complete}
					<p class="said">
						This isn't the whole library{said ? `: ${said}` : "."}
					</p>
				{/if}
				<ul class="shelf">
					{#each albums as album (album.key)}
						<li class:on={queue?.album.key === album.key}>
							<button class="open" on:click={() => open(album)}>
								<span class="cover">
									{#if album.cover}
										<img src={cover_src(album.cover)} alt="" loading="lazy" />
									{:else}
										<span class="blank" aria-hidden="true">♪</span>
									{/if}
								</span>
								<span class="name">{album.title}</span>
								<span class="by">{album.artist || "Unknown artist"}</span>
								<span class="count">
									{count_said(album.tracks.length)}
								</span>
							</button>
							<button
								class="keep"
								on:click={() => keep(album)}
								title="Make a playlist from this album">＋ playlist</button
							>
						</li>
					{/each}
				</ul>
			{/if}
		{:else}
			{#if lists_said}
				<p class="said bad">{lists_said}</p>
			{/if}
			{#if !lists.length}
				<p class="said">No playlists yet — make one from an album.</p>
			{:else}
				<ul class="lists">
					{#each lists as list (list.id)}
						<li class:on={queue?.album.key === `playlist:${list.id}`}>
							<div class="head">
								<button class="open" on:click={() => open_list(list)}>
									<span class="name">{list.name}</span>
									<span class="by">
										{list.author || "Unknown"} · {count_said(list.tracks.length)}
									</span>
								</button>
								<button
									class="drop"
									on:click={() => forget(list)}
									aria-label="Delete {list.name}">✕</button
								>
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
												on:click={() => move(list, i, -1)}
												disabled={i === 0}
												aria-label="Move up">↑</button
											>
											<button
												on:click={() => move(list, i, 1)}
												disabled={i === list.tracks.length - 1}
												aria-label="Move down">↓</button
											>
											<button
												on:click={() => drop(list, i)}
												aria-label="Remove from the list">✕</button
											>
										</span>
									</li>
								{/each}
							</ol>
						</li>
					{/each}
				</ul>
			{/if}
		{/if}
	</main>

	{#if current}
		<!-- The bar's own numbers, as hooks: the pixels lane (`web/e2e/pixels/rilti.mjs`)
		     asserts the queue against the shell's one sound store, and a picture of a
		     bar cannot say which track it is on or that `$sound.playing` is true. -->
		<div
			class="now"
			data-playing={$sound.playing}
			data-track={current.id}
			data-index={queue.index + 1}
			data-tracks={queue.album.tracks.length}
			data-album={queue.album.key}
		>
			<span class="what">
				<strong>{current.title}</strong>
				<span>{queue.album.artist || "Unknown artist"} — {queue.album.title}</span>
			</span>
			<span class="acts">
				<button
					on:click={() => step(-1)}
					disabled={previous(queue) == null}
					aria-label="Previous track">⏮</button
				>
				<button on:click={toggle} aria-label={$sound.playing ? "Pause" : "Play"}>
					{$sound.playing ? "⏸" : "▶"}
				</button>
				<button
					on:click={() => step(1)}
					disabled={next(queue) == null}
					aria-label="Next track">⏭</button
				>
				<button on:click={stop} aria-label="Stop the album">✕</button>
			</span>
			<span class="at">{queue.index + 1} / {queue.album.tracks.length}</span>
		</div>
	{/if}
</Gate>

<style>
	.rilti {
		display: flex;
		flex-direction: column;
		gap: 1em;
		/* the one bottom inset: the now bar is the last thing, and the chrome
		   clears it the way every island clears the notch. */
		padding: calc(var(--serration-h, 0px) + 1em) 1em 5em;
		max-width: 80em;
		margin: 0 auto;
	}
	header h1 {
		margin: 0;
	}
	header p {
		margin: 0.25em 0 0;
		color: var(--text-muted);
		max-width: 44em;
	}
	.said {
		color: var(--text-muted);
	}
	.said.bad {
		color: var(--tone-bad, var(--text-main));
	}

	/* The house's tab grammar (`web/apps/kurji/Tabs.svelte`): a segment of
	   one bottom rule, never a box. The active one is bright and underlined. */
	.tabs {
		display: flex;
		gap: 0.25em;
		border-bottom: 1px solid var(--border);
	}
	.lens {
		padding: 0.45em 0.7em;
		margin-bottom: -1px;
		border: 0;
		border-bottom: 2px solid transparent;
		border-radius: 2px 2px 0 0;
		background: none;
		color: var(--text-muted);
		font: inherit;
		line-height: 1;
		cursor: pointer;
	}
	.lens:hover {
		color: var(--text-bright, var(--text-main));
	}
	.lens.active {
		color: var(--text-bright, var(--text-main));
		font-weight: 600;
		border-bottom-color: var(--selection);
	}

	.shelf {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(10em, 1fr));
		gap: 0.75em;
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.shelf li {
		display: grid;
		gap: 0.25em;
		align-content: start;
		min-width: 0;
	}
	.shelf .open {
		display: grid;
		gap: 0.15em;
		width: 100%;
		padding: 0;
		border: 0;
		border-radius: 2px;
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
		font: inherit;
	}
	.keep {
		justify-self: start;
		padding: 0.2em 0.5em;
		border: 1px solid var(--border);
		border-radius: 2px;
		background: none;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.8em;
		cursor: pointer;
	}
	.keep:hover {
		color: var(--text-bright, var(--text-main));
		border-color: var(--text-muted);
	}
	.cover {
		display: grid;
		place-items: center;
		aspect-ratio: 1;
		overflow: hidden;
		border-radius: 2px;
		background: var(--background-alt);
		border: 1px solid var(--border);
	}
	.shelf li.on .cover {
		border-color: var(--serration);
	}
	.cover img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.blank {
		font-size: 2em;
		color: var(--text-muted);
	}
	.name {
		font-weight: 600;
		color: var(--text-bright, var(--text-main));
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.by,
	.count {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.why {
		color: var(--text-muted);
		font-size: 0.85em;
		font-style: italic;
	}

	/* One playlist: its name (a tap plays it) and its tracks, each moveable
	   with the two arrows — the phone answer to a drag. */
	.lists {
		display: grid;
		gap: 1em;
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.lists > li {
		border: 1px solid var(--border);
		border-radius: 2px;
		padding: 0.5em 0.6em;
	}
	.lists > li.on {
		border-color: var(--serration);
	}
	.head {
		display: flex;
		align-items: center;
		gap: 0.5em;
	}
	.head .open {
		display: grid;
		gap: 0.1em;
		flex: 1;
		min-width: 0;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
		font: inherit;
	}
	.drop,
	.moves button {
		padding: 0.25em 0.5em;
		border: 1px solid var(--border);
		border-radius: 2px;
		background: none;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.9em;
		line-height: 1;
		cursor: pointer;
	}
	.drop:hover,
	.moves button:hover:not(:disabled) {
		color: var(--text-bright, var(--text-main));
		border-color: var(--text-muted);
	}
	.moves button:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.tracks {
		list-style: none;
		margin: 0.4em 0 0;
		padding: 0;
	}
	.tracks li {
		display: flex;
		align-items: center;
		gap: 0.6em;
		padding: 0.3em 0;
		border-top: 1px solid var(--border);
	}
	.tracks li:first-child {
		border-top: 0;
	}
	.no {
		width: 1.6em;
		flex: none;
		color: var(--text-muted);
		font-size: 0.85em;
		text-align: right;
	}
	.tracks .what {
		display: grid;
		flex: 1;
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
		font-size: 0.8em;
	}
	.tracks .missing .title {
		color: var(--text-muted);
		font-style: italic;
	}
	.moves {
		display: flex;
		gap: 0.25em;
		flex: none;
	}

	.now {
		position: sticky;
		bottom: 0;
		display: flex;
		align-items: center;
		gap: 1em;
		padding: 0.6em 1em;
		background: var(--background);
		border-top: 1px solid var(--border);
	}
	.now .what {
		display: grid;
		flex: 1;
		min-width: 0;
	}
	.now .what strong,
	.now .what span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.now .what span,
	.at {
		color: var(--text-muted);
		font-size: 0.9em;
	}
	.acts {
		display: flex;
		gap: 0.25em;
	}
	.acts button {
		font-size: 1.1em;
		line-height: 1;
		padding: 0.4em 0.6em;
		border-radius: 2px;
	}
	.acts button:disabled {
		opacity: 0.4;
		cursor: default;
	}
</style>
