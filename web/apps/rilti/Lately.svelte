<script>
	/**
	 * **Lately** — the last albums played, as a strip of sleeves
	 * (`docs/ui/rilti.md` §3.1, §7 C9). The Play tab's dead lower half gets the
	 * one fact this room is built on: what this member listened to a moment
	 * ago, from the log the box already keeps (`GET /rilti/history`,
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
	 * The *when* under each sleeve is the ranker's own vocabulary
	 * (`lately.js::when_of`, the mirror of `rank.rs::when_of`), so the rail's
	 * *you finished it last night* and this strip's *last night* are one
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
		<!-- the strip scrolls at 390 (§3.1: four sleeves visible, overflow
		     scrolls) and becomes the desk's four-up grid (§3.1's two columns) -->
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
						<span class="by">{artist_name(row.album.artist)}</span>
						<span class="when">{row.when}</span>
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
	.strip {
		display: flex;
		gap: 0.8em;
		margin: 0;
		padding: 0 0 0.2em;
		overflow-x: auto;
		overscroll-behavior-x: contain;
		list-style: none;
	}
	.strip li {
		flex: none;
		width: 5.5em;
	}
	/* the row is the press: the sleeve, its album's name and the when, and the
	   box the sleeve was on says the row is on (`li.on`, §3.1) */
	.row {
		display: flex;
		flex-direction: column;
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
	.row:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.sleeve {
		display: block;
		min-width: 0;
		margin-bottom: 0.15em;
	}
	.row:hover :global(.cover) {
		transform: translateY(-2px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 16px 26px -16px oklch(0 0 0 / 0.55);
	}
	.strip li.on :global(.cover) {
		box-shadow:
			inset 0 0 0 1px var(--serration),
			0 0 0 2px color-mix(in srgb, var(--serration) 40%, transparent);
	}
	.name,
	.by,
	.when {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.name {
		color: var(--text-bright);
		font-size: 0.78em;
		line-height: 1.25;
	}
	.by {
		color: var(--text-main);
		font-size: 0.72em;
		line-height: 1.25;
	}
	.when {
		color: var(--text-muted);
		font-size: 0.72em;
		line-height: 1.25;
	}
	@media (min-width: 42rem) {
		/* the desk's column is 24em: a 4-up grid of 5.5em sleeves with the
		   section's air — 8 rows at most, so two lines and no scroll */
		.strip {
			display: grid;
			grid-template-columns: repeat(4, minmax(0, 1fr));
			gap: 0.8em 0.7em;
			overflow: visible;
		}
		.strip li {
			width: auto;
		}
	}
</style>
