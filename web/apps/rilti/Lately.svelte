<script>
	/**
	 * **Lately** — the last albums played, as a list of the family's cards
	 * (`docs/ui/rilti.md` §3.1, §7 C9, §12.17). The Play tab's dead lower half
	 * gets the one fact this room is built on: what this member listened to a
	 * moment ago, from the log the box already keeps (`GET /rilti/history`,
	 * `lately.js::lately_of`).
	 *
	 * **A row is a press that plays the album** (§2.2 #5): the whole row is the
	 * button, because a sleeve on this screen is an offer and the strip is the
	 * tab's second door to the same queue an album card opens. Nothing else in
	 * the row acts — the album's own page is where its verbs live, and this is
	 * the fact that it was just played, not a second album card.
	 *
	 * **Nothing is drawn when the log is empty** (the slice's rule; §5.2's own
	 * line for the state is `Nothing played yet — as you listen, this fills
	 * with what you played.`, and the page says the fact by drawing no strip
	 * at all: the cold lede already explains where the offers came from, and a
	 * section that says *nothing yet* is a caption on an absence). A refusal of
	 * the read is the same silence for the same reason: the rail is the tab's
	 * answer, and Lately is its aside.
	 *
	 * The *when* in each card's facts line is the ranker's own vocabulary
	 * (`lately.js::when_of`, the mirror of `rank.rs::when_of`), so the rail's
	 * *you finished it last night* and this block's *last night* are one
	 * sentence, never two dialects. `screens.test.js`'s C9 cell pins the markup,
	 * and `lately.test.js` the fold and the whens.
	 */
	import { bar$ as bar, lit_key_of } from "@stores/bar";
	import { begin, queue$ } from "@stores/queue";
	import { artist_name } from "./browse.js";
	import { count_said } from "./drill.js";
	import Cover from "./Cover.svelte";

	/** `lately.js::lately_of`'s rows: `{key, album, at, when}`, newest first */
	export let rows = [];

	/** **A row's ring is the bar's album, never this hand's queue** (`@stores/bar::
	 *  lit_key_of`, the fold every container shares): the album the *screen* is on
	 *  while a cast stands, this hand's own otherwise — a cast never writes
	 *  `$queue$` (`@stores/queue::begin_at`), so a cast left the ring behind.
	 */
	$: on_key = lit_key_of($bar, $queue$);
</script>

{#if rows.length}
	<section class="lately">
		<div class="head">
			<h2 class="section">Lately</h2>
			<!-- **One album says so** (`docs/ui/rilti.md` §3.1, §5.2, audit row 11):
			     the line beside the section's own, and only at one — the empty log is
			     the page's silence, and more than one is the strip itself. -->
			{#if rows.length === 1}
				<p class="aside">One so far.</p>
			{/if}
		</div>
		<!-- **the strip is the family's card list** (`docs/ui/rilti.md` §12.17):
		     one column at every width, because this block stands in Play's side
		     column — the desk's four-up sleeve grid was the old grammar. -->
		<ol class="strip">
			{#each rows as row (row.key)}
				<li class:on={on_key === row.album.key}>
					<button
						class="row"
						on:click={() => begin(row.album)}
						aria-label={`Play “${row.album.title}”, by ${artist_name(
							row.album.artist,
						)}, ${count_said(row.album.tracks?.length ?? 0)}. ${row.when}.`}
						title={`Play “${row.album.title}”`}
					>
						<span class="sleeve">
							<Cover
								src={row.album.cover}
								lit={on_key === row.album.key}
								lazy={false}
							/>
						</span>
						<span class="name">{row.album.title}</span>
						<span class="facts">
							<span class="by">{artist_name(row.album.artist)}</span>
							<span class="when">{row.when}</span>
						</span>
					</button>
				</li>
			{/each}
		</ol>
	</section>
{/if}

<style>
	/* ── the section line and the strip ──────────────────────────────────── */

	/* §3's *section line*: 0.82em / 600 in the quiet ink — a reading aid over a
	   group of facts, once per section; **and the count's line beside it**
	   (§3.1: *One so far.*), so a one-album strip is a sentence and not a
	   lonely sleeve. */
	.head {
		display: flex;
		align-items: baseline;
		gap: 0.7em;
		margin-bottom: 0.55em;
	}
	.section {
		margin: 0;
		color: var(--text-muted);
		font-size: 0.82em;
		font-weight: 600;
		letter-spacing: 0.01em;
	}
	.aside {
		margin: 0;
		color: var(--text-muted);
		font-size: 0.82em;
		line-height: 1.3;
	}
	/* **The card's list — one column at every width** (`docs/ui/rilti.md`
	   §12.17): *Lately* stands in Play's side column, and a side column's block
	   stays one column at the desk. */
	.strip {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* **The plate** — `Lists.svelte`'s row, the same five numbers (§12.17): the
	   padding, the radius, the ground and the ring, and the on-state is the ring
	   swapped to the serration (the sleeve already wears `Cover`'s meter when it
	   is the one playing). */
	.strip li {
		padding: 0.55em 0.65em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.strip li.on {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	/* **The card is the press** (§2.2 #5): the sleeve in the leading slot and
	   the words beside it — the name over its facts, the when among them. */
	.row {
		display: grid;
		grid-template-columns: 2.9em minmax(0, 1fr);
		grid-template-areas:
			"sleeve name"
			"sleeve facts";
		align-content: center;
		align-items: center;
		gap: 0.05em 0.6em;
		width: 100%;
		padding: 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.row:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	/* **the leading slot**: the family's one sleeve at the card's 2.9em, with
	   `Cover.svelte`'s innards at a card's size (§12.17) */
	.sleeve {
		grid-area: sleeve;
		align-self: center;
		display: block;
		width: 2.9em;
	}
	.row :global(.cover) {
		border-radius: 7px;
		font-size: 0.55em;
	}
	.row:hover :global(.cover) {
		transform: translateY(-1px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 10px 18px -12px oklch(0 0 0 / 0.5);
	}
	.name {
		grid-area: name;
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.02em;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **the one facts line**: the artist, and the ranker's own when beside it
	   (`lately.js::when_of`, the mirror of `rank.rs::when_of`) — two elements, so
	   the lane and `screens.test.js` still read them apart, one line, so the
	   card is the family's height (§12.17) */
	.facts {
		grid-area: facts;
		display: flex;
		align-items: baseline;
		gap: 0.35em;
		min-width: 0;
	}
	.by,
	.when {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.by {
		flex: 0 1 auto;
	}
	/* the when is the fact this block exists for: it never shrinks to an
	   ellipsis while the artist's name can */
	.when {
		flex: none;
	}
</style>
