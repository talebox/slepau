<script>
	/**
	 * **The album, opened** — the page `docs/ui/rilti.md` §3.4 draws and §7 C5
	 * builds: its sleeve, its facts (the heading block's line, `drill.js::
	 * identity_said`), `▶ Play`, `＋ Add to a list`, then its records in the
	 * shelf's order, numbered from one, each with the length kurji measured.
	 *
	 * **This used to be a plain numbered list** (F6): no sleeve, no ▶, no
	 * verbs — to play the album through you went *up* a level and pressed the
	 * card you had just left. Now the two verbs are the album's own, where the
	 * album is: `▶ Play` is the whole record into the queue from track 1
	 * (`@stores/queue::begin`), and `＋ Add to a list` asks the picker the one
	 * question it has (`Menu.svelte`/`Picker.svelte`, §3.8).
	 *
	 * **A row's tap is still play-from-here** (`begin_at`), the whole album
	 * still the queue, so the bar says `3 of 9` and the rest follows; the row
	 * that is playing wears the meter where its number was. A row's `⋯` is the
	 * record's verbs — *Add to a list…* — a sibling *beside* the play button,
	 * never a button in a button (§3.4, and the lane clicks at a button's own
	 * centre).
	 *
	 * The lane's hooks are the block's: `header h1/p/back` stay the page's
	 * (`Index.svelte`), and the records stay `ol.songs` with one `li` per
	 * track — `.no`, `.title`, `.time` — exactly as the `tracks` checkpoint
	 * reads them.
	 *
	 * **The row's mark is the bar's record** (`@stores/bar::mark_of`, the fold the
	 * list page and the bar itself ask): while this hand has cast the album to a
	 * screen, the room's reading is what is on, and the queue's index is not — the
	 * mark and the bar cannot name two records.
	 */
	import { tick } from "svelte";
	import { bar$ as bar, mark_of } from "@stores/bar";
	import { sound } from "@stores/sound";
	import { begin, begin_at, queue$ } from "@stores/queue";
	import { duration_pretty } from "@utils/media";
	import { HEARD, MORE, PLAY, PLUS } from "@comps/marks.js";
	import { tracks_of } from "./browse.js";
	import { TRACKS_NOTE } from "./drill.js";
	import { album_subject, track_subject } from "./menu.js";

	/** the album the drill opened */
	export let opened;
	/** **the record a search opened this page on** (`docs/ui/rilti.md` §3.2b):
	 *  its row wears the mark and is scrolled into view — an inert reveal,
	 *  nothing plays */
	export let reveal = null;
	/** the page's `⋯` (`Menu.svelte`): the record and the `⋯` that was pressed */
	export let on_more = () => {};
	/** `＋ Add to a list` — the picker, directly (`Menu.svelte`'s second step) */
	export let on_picker = () => {};

	$: tracks = tracks_of(opened);
	/** **The record the bar is on** — the room's while a cast stands, this hand's
	 *  element's otherwise (one fold, `@stores/bar::mark_of`, the list page's too).
	 *  The mark follows that id, never the queue's index. */
	$: on_id = mark_of($bar, $queue$, $sound);

	/** **The found row, scrolled into view once** (§3.2b): the island's own
	 *  scroller (`.rilti .scroll`) is the nearest scrolling ancestor, so the
	 *  browser's own `scrollIntoView` is the whole of it — the bar stays put
	 *  over the column, and nothing here starts a sound. */
	let list = null;
	let reached = null;
	$: if (reveal && reveal !== reached) {
		reached = reveal;
		reveal_row(reveal);
	}
	async function reveal_row(id) {
		await tick();
		const row = [...(list?.children ?? [])].find((li) => li.dataset.id === id);
		row?.scrollIntoView?.({ block: "center" });
	}
</script>

<div class="album">
	<div class="verbs">
		<!-- **The album's own two verbs** (§3.4): a filled pill for the play, a
		     quiet one for the question. No `⋯` on the album: a menu with one row
		     is a lie, and the artist is one chip away. -->
		<button class="play" on:click={() => begin(opened)} title={`Play “${opened.title}”`}>
			<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={PLAY} /></svg>
			<span>Play</span>
		</button>
		<button
			class="add"
			on:click={() => on_picker(album_subject(opened))}
			title={`Add “${opened.title}” to a list`}
		>
			<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={PLUS} /></svg>
			<span>Add to a list</span>
		</button>
	</div>
</div>

<ol class="songs" bind:this={list} title={TRACKS_NOTE} data-album={opened.key}>
	{#each tracks as track (track.id)}
		<li class:on={!!on_id && on_id === track.id} class:found={reveal === track.id} data-id={track.id}>
			<button
				class="song"
				on:click={() => begin_at(opened, track.no - 1)}
				title={`Play from “${track.title}”`}
			>
				<span class="no">
					{#if on_id === track.id}
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={HEARD} /></svg
						>
					{:else}
						{track.no}
					{/if}
				</span>
				<span class="title">{track.title}</span>
				<span class="time">{duration_pretty(track.duration) ?? ""}</span>
			</button>
			<button
				class="more"
				on:click={(e) => on_more(track_subject(opened, track), e.currentTarget)}
				aria-label={`More for “${track.title}”`}
				title={`More for “${track.title}”`}
			>
				<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={MORE} /></svg>
			</button>
		</li>
	{/each}
</ol>

<style>
	/* ── the album's two verbs ────────────────────────────────────────────── */

	/* The face (the sleeve and the facts it belongs to) is the page header's
	   (`Index.svelte`'s `.face`), so at the desk the sleeve stands beside the
	   facts instead of under them, and the verbs are the page's first line of
	   doing (`docs/ui/rilti.md` §3.4, audit row 6). */
	.album {
		display: flex;
	}
	.verbs {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: center;
		gap: 0.6em;
	}
	@media (min-width: 42rem) {
		.verbs {
			/* **the verbs join the facts' line at the header's right end**
			   (`docs/ui/rilti.md` §11.6 T8): right-aligned in the block the page's
			   grid puts at the facts' own line, so the header ends with the sleeve
			   and the records do not wait a verbs band out. */
			justify-content: flex-end;
		}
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
	/* The play is the album's one loud press; the question is quiet beside it
	   — the same grammar the album card's foot uses. */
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
	.verbs button:active {
		transform: scale(0.97);
	}

	/* ── the drill's track list: number, title, length ───────────────────── */

	/* A reading column of rows, one play each: the number, the title, the
	   length — the album's own order down the page — and the row's `⋯` beside
	   the play button, never inside it (§3.4). */
	.songs {
		display: flex;
		flex-direction: column;
		max-width: 46em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* **the row a search opened on** (§3.2b): a ring in the selection ink, and
	   it stays while the hand is on the page — it is the reason they are here,
	   and nothing about it plays. */
	.songs li.found {
		border-radius: 8px;
		box-shadow: inset 0 0 0 2px color-mix(in srgb, var(--selection) 70%, transparent);
	}
	.songs li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
	}
	.songs li:first-child {
		border-top: 0;
	}
	.songs .song {
		display: grid;
		grid-template-columns: 1.9em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.7em;
		width: 100%;
		min-height: 2.8em;
		padding: 0.5em 0.4em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition: background 0.12s ease;
	}
	.songs .song:hover {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.songs .song:active {
		background: color-mix(in srgb, var(--text-muted) 16%, transparent);
	}
	/* The number is the place in the album; the track that is on wears the
	   meter in the accent instead, which is the same mark a sleeve wears. */
	.songs .no {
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
	.songs .title {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.songs .time {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
	}
	/* **A row's verbs**: the `⋯`, 44×44, at the row's right end and outside the
	   play button — the lane clicks at a button's own centre, and a nested
	   press would be a press on the row (§6). */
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
	.songs li.on .title {
		color: var(--text-bright);
		font-weight: 600;
	}
	.songs li.on {
		background: color-mix(in srgb, var(--serration) 7%, transparent);
	}

	/* **At the desk the album is two columns** (`docs/ui/rilti.md` §11.6 T4): a
	   single 874px row held a 710px title cell for a 90px word and put the time
	   600px from the title. Two columns of the same 46em measure (2 × 418 at
	   1600) halve the page's height, and `columns` lays out column-major — 1–5
	   down the left, 6–9 down the right — so DOM order is untouched: `ol.songs`
	   with its `li[data-id]`, `.song`, `.no`, `.title` and `.time` read the same
	   list they read at the hand. `break-inside: avoid` keeps a press whole. */
	@media (min-width: 40rem) {
		.songs {
			display: block;
			columns: 2;
			column-gap: 2em;
		}
		.songs > li {
			break-inside: avoid;
			/* **no row rules at the desk** (`docs/ui/rilti.md` §11.6 T4): in a
			   multi-column flow the first row of the second column is not
			   `:first-child`, so its `border-top` drew a 1px line across the top of
			   the right column and nothing across the left — a rule that says
			   "column" when the design's drawing says no rules between records. */
			border-top: 0;
		}
	}
</style>
