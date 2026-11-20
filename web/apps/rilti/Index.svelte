<script>
	/**
	 * Rilti's root — the shelf, the playing and what's next (`docs/rilti.md`,
	 * slices 1–3).
	 *
	 * **One screen, one tab: Albums.** The shelf is grouped by the box
	 * (`POST /rilti/shelf`), so this draws what it is handed and never folds a
	 * row itself — two phones cannot group the library differently. Tap an
	 * album and it plays through, track by track: the queue is this device's
	 * (`queue.js`) and the element is the shell's (`@stores/sound`), so the
	 * sound survives a route change. Every track start is reported to the box
	 * as one fact (`report.js`, `POST /rilti/played`), so the family's listening
	 * is real data before the ranker needs it.
	 *
	 * **What's next** is the box's arithmetic over that history
	 * (`POST /rilti/suggest`, `rank.rs`): the top few albums with the one line
	 * each was offered for, one tap to play one through the same queue. The
	 * first pick is not stored — the same history in the same hour folds to the
	 * same pick, which is why a reload shows it again.
	 *
	 * Deliberately absent (`docs/rilti.md` §"The slices"): a history screen,
	 * playlists, download, search, tag editing, a liked button, a second player.
	 */
	import Gate from "@comps/Gate.svelte";
	import Notifications from "@comps/Notifications.svelte";
	import { user_assert_logged_in } from "@stores/user";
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

	let albums = [];
	let picks = [];
	let loading = true;
	let complete = true;
	let said = "";
	let refused = "";
	let queue = null;
	/** The last track the queue left — the seed's "what just ended". */
	let last = null;

	/** **The playing is a fact** (`docs/rilti.md`, slice 2): every track start
	 *  becomes one `rilti/played` fact when the queue leaves it, and a skip
	 *  carries the position it was left at. Best effort by design — a play the
	 *  box refuses must never stop the album. */
	const listening = plays((fact) => {
		fetchJson("/rilti/played", { body: fact, quiet: true }).catch(() => {});
	});

	load();

	async function load() {
		loading = true;
		refused = "";
		try {
			const shelf = await load_shelf();
			albums = shelf.albums;
			complete = shelf.complete;
			said = shelf.said;
			refresh();
		} catch (e) {
			// A socket refusal arrives as a reason, a door's as a sentence:
			// both are words a person reads, never an object.
			refused = typeof e === "string" ? e : (e?.message ?? "The shelf didn't answer.");
		} finally {
			loading = false;
		}
	}

	/** Open an album: its queue, on its first track. An album opened over a
	 *  playing one leaves it as `stop` — a hand left it, not a skip. */
	function open(album) {
		listening.left($sound, "stop");
		queue = queue_of(album);
		start();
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

	/** A cover is kurji's to draw — the album's first track with a picture —
	 *  at the gallery's poster rung, the key the policy pre-warms. */
	const cover_src = (id) => media_url(`/kurji/kurji/${id}?${POSTER_Q}`);
</script>

<Notifications />
<Gate assert={user_assert_logged_in}>
	<main class="rilti">
		<header>
			<h1>Albums</h1>
			<p>
				Grouped by the tags kurji read: an album is its artist and album
				tag, and its tracks are in filename order — kurji reads no track
				number.
			</p>
		</header>

		{#if refused}
			<p class="said bad">
				{refused}
				<button on:click={load}>Try again</button>
			</p>
		{:else if loading}
			<p class="said">Reading the library…</p>
		{:else if !albums.length}
			<p class="said">No albums yet — the library has no tagged music.</p>
		{:else}
			{#if picks.length}
				<section class="next" aria-label="What's next">
					<h2>What's next</h2>
					<ul class="shelf">
						{#each picks as pick (pick.key)}
							<li class:on={queue?.album.key === pick.key}>
								<button on:click={() => open(pick)}>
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
				</section>
			{/if}
			{#if !complete}
				<p class="said">
					This isn't the whole library{said ? `: ${said}` : "."}
				</p>
			{/if}
			<ul class="shelf">
				{#each albums as album (album.key)}
					<li class:on={queue?.album.key === album.key}>
						<button on:click={() => open(album)}>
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
								{album.tracks.length} track{album.tracks.length === 1 ? "" : "s"}
							</span>
						</button>
					</li>
				{/each}
			</ul>
		{/if}
	</main>

	{#if current}
		<div class="now">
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
	.next h2 {
		margin: 0 0 0.4em;
		font-size: 1em;
		font-weight: 600;
		color: var(--text-muted);
	}

	.shelf {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(10em, 1fr));
		gap: 0.75em;
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.shelf li button {
		display: grid;
		gap: 0.15em;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		text-align: left;
		cursor: pointer;
		font: inherit;
	}
	.cover {
		display: grid;
		place-items: center;
		aspect-ratio: 1;
		overflow: hidden;
		border-radius: 0.5em;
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
	.what {
		display: grid;
		flex: 1;
		min-width: 0;
	}
	.what strong,
	.what span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.what span,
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
	}
	.acts button:disabled {
		opacity: 0.4;
		cursor: default;
	}
</style>
