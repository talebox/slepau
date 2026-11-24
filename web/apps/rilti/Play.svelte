<script>
	/**
	 * **The Play tab** — what's next, as a recommendation a person can believe
	 * (`docs/rilti.md` §3, §5), and the facts beside it (`docs/ui/rilti.md`
	 * §3.1, §7 C9/C10): *Lately* — the last albums played, from the box's own
	 * log — and, at a desk, *Your lists*. At 390 the board is one column (the
	 * rail, then *Lately* under it); at ≥42rem it is the rail's 40em beside a
	 * 24em fact column, and the right column carries **no transport and no
	 * "now playing"** — the bar is on the same screen and is the room's one
	 * player.
	 *
	 * Its shape is deliberately not a list: **one lead** with room for its
	 * reason, and the few behind it as rows.
	 *
	 * **The lead is the tab's point.** A rail of equal rows made every offer
	 * look equally offered, and the ranker's one line — the whole reason this
	 * screen is not a shelf — was the smallest type on it. So the first pick
	 * gets a card: its sleeve, its name, the identity line
	 * (`artist · N tracks · length`, `docs/ui/rilti.md` §7 C1 — F2's fix, and
	 * today only the lead said the count), and the sentence the arithmetic
	 * earned it, in the reading ink. One tap anywhere on the card is the album
	 * into the queue and playing (`@stores/queue::begin`, the shell's queue, so
	 * it outlives the island). The rows behind it are the same object at rail
	 * size, because a person scanning for a second choice reads names, and a
	 * second hero would only argue with the first.
	 *
	 * **Every row carries the mark and the facts** (§3.1): the `▶` on the
	 * sleeve, so a row's meaning is not guesswork, and `artist · N tracks ·
	 * length`, so two albums of one artist can be told apart (F2). The reason
	 * is a sentence in the reading ink — the box's words verbatim — and
	 * *when* it happened is the box's now (§7 C8).
	 *
	 * **A row's `⋯`** (§7 C2) is the album menu: *Add to a list…* and *Go to
	 * the album*. It is the rail's one other press, outside the row's play
	 * button; the page owns the surface (`Menu.svelte`), so one menu serves
	 * this rail and the album's list.
	 *
	 * **The card a screen reader hears is the card's whole text** (§7 C17,
	 * F16): the `aria-label` *carries* the ranker's sentence — `Play “X”, by Y,
	 * Z tracks. <the reason>` — because an `aria-label` replaces the content,
	 * and the reason is the one thing this screen exists for.
	 *
	 * The first pick is not stored — the same history in the same hour folds to
	 * the same pick, which is why a reload shows it again. This component draws
	 * what it is handed and asks the queue nothing but which row is on.
	 *
	 * **The rail can be empty, and says so** (the owner, 2026-11-28): a pick
	 * must have a positive score (`rank::spread`), so a member who skipped
	 * everything has no offer — and *nothing stands out* is the tab's own line,
	 * in the cold lede's voice, rather than an empty list that reads as a bug.
	 */
	import { bar$ as bar, lit_key_of } from "@stores/bar";
	import { begin, queue$ } from "@stores/queue";
	import { CHEVRON, MORE, PLAY } from "@comps/marks.js";
	import { artist_name } from "./browse.js";
	import { count_said, identity_said } from "./drill.js";
	import { album_subject } from "./menu.js";
	import { cover_of, facts_of } from "./playlists.js";
	import Cover from "./Cover.svelte";
	import Lately from "./Lately.svelte";

	export let picks = [];
	/** **Nothing stood out** (`suggest.js::quiet_of`): every candidate scored
	 *  zero or a brake, so there is no offer to draw and the tab says so. */
	export let quiet = false;
	/** The page's `⋯` (`Menu.svelte`): the subject and the `⋯` that was pressed.
	 *  The page owns the surface because the album's own list opens the same
	 *  one (`Index.svelte`). */
	export let on_more = () => {};
	/** A way to the album's page — the menu's *Go to the album* row. */
	export let on_album = () => {};
	/** **The box refused the rank** — the page says it above the board, and the
	 *  rail draws no *no pick right now* over it (`docs/ui/rilti.md` §6). */
	export let refused = false;
	/** **Lately** (`lately.js::lately_of`): the last albums played, newest first. */
	export let lately = [];
	/** the family's lists (`lists.js`'s fold) — the desk's *Your lists* door */
	export let lists = [];
	/** the shelf's albums — a list's sleeve resolves its first record's album */
	export let albums = [];
	/** the audio listing — how long a list runs */
	export let rows = [];
	/** a list's page, from the desk's *Your lists* (`Index.svelte`) */
	export let on_open_list = () => {};
	/** *all N lists ›* / *Make one ›* — the Playlists lens (§5.2) */
	export let on_playlists = () => {};

	/** **A card's ring is the bar's album, never this hand's queue** (`@stores/bar::
	 *  lit_key_of`, the fold every container shares): the album the *screen* is on
	 *  while a cast stands, this hand's own otherwise — a cast never writes
	 *  `$queue$` (`@stores/queue::begin_at`), so reading it left the ring behind.
	 */
	$: on_key = lit_key_of($bar, $queue$);

	/** The album menu's subject: the record, all its ids, and the way to its
	 *  page (`docs/ui/rilti.md` §3.7 — a rail row's own press plays, so opening
	 *  the album is the `⋯`'s job). */
	const subject_of = (pick) => ({ ...album_subject(pick), go: () => on_album(pick) });

	/** What the card says to a screen reader (§7 C17): the press, the artist,
	 *  the count, and the ranker's own sentence — never a label that swallows
	 *  the one thing the screen exists for (F16). */
	const label_of = (pick) =>
		`Play “${pick.title}”, by ${artist_name(pick.artist)}, ${count_said(
			pick.tracks?.length ?? 0,
		)}. ${pick.why}`;

	const more_label = (pick) => `More about “${pick.title}”`;
</script>

<!-- **The board** (`docs/ui/rilti.md` §3.1, §7 C10): the rail is the page's
     left column and *Lately* + *Your lists* its right one at a desk; at 390 it
     is one column, and *Lately* sits under the rail. The rail's own markup is
     untouched — the lane's `.shelf li` is still the card it always was. -->
<div class="board">
	<div class="rail-col">
		{#if picks.length}
			<ol class="shelf rail">
				{#each picks as pick, i (pick.key)}
					<li class:lead={i === 0} class:on={on_key === pick.key}>
						<button
							class="open"
							on:click={() => begin(pick)}
							aria-label={label_of(pick)}
							title={`Play “${pick.title}”`}
						>
							<span class="art">
								<Cover src={pick.cover} lit={on_key === pick.key} lazy={i > 1} />
								<span class="go" aria-hidden="true">
									<svg viewBox="0 0 16 16" fill="currentColor"><path d={PLAY} /></svg>
								</span>
							</span>
							<span class="name">{pick.title}</span>
							<span class="by">{identity_said(pick)}</span>
							<span class="why">{pick.why}</span>
						</button>
						<button
							class="more"
							on:click={(e) => on_more(subject_of(pick), e.currentTarget)}
							aria-label={more_label(pick)}
							title={more_label(pick)}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={MORE} /></svg
							>
						</button>
					</li>
				{/each}
			</ol>
		{:else if quiet}
			<!-- **Nothing stands out** (`suggest.js::quiet_of`): the ranker offered
			     nothing because nothing earned a positive score. Saying it in the tab's
			     own voice — near the cold lede's *hardly anything played yet* — is the
			     difference between an answer and an empty list. -->
			<p class="said">Nothing stands out right now — no record has earned the next play.</p>
		{:else if !refused}
			<!-- §5.2's *no pick right now*, kept — it is the box's silence, not the
			     library's. A refused ask says its own line above the board and this
			     stays quiet under it. -->
			<p class="said">No pick right now.</p>
		{/if}
	</div>

	<aside class="side">
		<!-- **Lately** (`docs/ui/rilti.md` §3.1, §7 C9): the last albums played,
		     from the box's own log — nothing at all until there is a fact. -->
		<Lately rows={lately} />

		<!-- **Your lists** (§3.1's desk column): three doors and the count. It is
		     the desk's, not the hand's — the Playlists lens is one press above the
		     rail on a phone, and a fourth list block would be a second tab strip. -->
		<section class="yours">
			<h2 class="section">Your lists</h2>
			{#if lists.length}
				<ul class="doors">
					{#each lists.slice(0, 3) as list (list.id)}
						<li>
							<button
								class="door"
								on:click={() => on_open_list(list)}
								title={`Open “${list.name}”`}
							>
								<span class="sleeve">
									<Cover src={cover_of(list, albums, rows)} lazy={false} />
								</span>
								<span class="text">
									<span class="name">{list.name}</span>
									<span class="by">{facts_of(list, rows)}</span>
								</span>
							</button>
						</li>
					{/each}
				</ul>
				<button class="all" on:click={on_playlists}>
					all {lists.length} list{lists.length === 1 ? "" : "s"}
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={CHEVRON} /></svg
					>
				</button>
			{:else}
				<!-- §5.2's desk state: the words and the door that makes one -->
				<p class="said">
					No lists yet.
					<button class="all" on:click={on_playlists}>Make one <span aria-hidden="true">›</span></button>
				</p>
			{/if}
		</section>
	</aside>
</div>

<style>
	/* ── the Play rail: one lead card, then rows of the same object ───────── */

	/* **The rail's other silence** — *nothing stands out* — said in the tab's
	   own voice, the way the heading's cold lede says where a thin history's
	   offers came from. */
	.said {
		margin: 0;
		max-width: 40em;
		color: var(--text-muted);
		font-size: 0.95em;
	}

	/* The lane reads `.rilti .shelf` on this list too, so the class stays; the
	   card grid's own rules are the drill's, and a scoped `.shelf` never reaches
	   this list — so the reset it used to inherit is said here. */
	.shelf.rail {
		display: flex;
		flex-direction: column;
		gap: 0.5em;
		max-width: 52em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.rail li {
		position: relative;
		min-width: 0;
	}
	.rail .open {
		display: grid;
		width: 100%;
		border: 0;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition:
			box-shadow 0.16s ease,
			background 0.16s ease;
	}

	/* ── the row's one other press: its `⋯` (44×44, §7 C2/C16) ───────────── */

	/* It sits at the row's right end, outside the row's play button and never
	   over it: a press at a row's centre (the lane clicks at an element's own
	   centre) must never land on the verbs. */
	.rail .more {
		position: absolute;
		top: 50%;
		right: 0.2em;
		display: grid;
		place-items: center;
		width: 2.6rem;
		height: 2.6rem;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
		transform: translateY(-50%);
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.rail .more svg {
		width: 1.05em;
		height: 1.05em;
	}
	.rail .more:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.rail .more:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
	}
	/* …on the lead card it is the card's own corner, under the name's air */
	.rail .lead .more {
		top: 0.55em;
		right: 0.55em;
		transform: none;
	}

	/* ── the lead: a card, and the reason is the point of it ─────────────── */

	.rail .lead .open {
		grid-template-columns: 6.2em minmax(0, 1fr);
		grid-template-areas:
			"art name"
			"art by"
			"art why";
		gap: 0.1em 1em;
		align-content: center;
		padding: 0.85em 3.2em 0.85em 0.85em;
		border-radius: 14px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.rail .lead .open:hover {
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 14px 26px -20px oklch(0 0 0 / 0.55);
	}
	.rail .lead .open:active {
		background: color-mix(in srgb, var(--text-muted) 6%, var(--background-alt));
	}
	.rail .lead .open:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.rail .art {
		grid-area: art;
		position: relative;
		display: block;
		min-width: 0;
	}
	/* the quick press, drawn on the sleeve: the whole card is the button, and
	   this is the mark that says so without a second way in. **Every** row's
	   sleeve wears it (§3.1) — a row whose meaning had to be guessed was F4's
	   other half. */
	.rail .go {
		position: absolute;
		right: 0.4em;
		bottom: 0.4em;
		display: grid;
		place-items: center;
		width: 2.1em;
		height: 2.1em;
		border-radius: 999px;
		background: color-mix(in srgb, var(--background-body) 88%, transparent);
		box-shadow:
			inset 0 0 0 1px color-mix(in srgb, var(--text-muted) 22%, transparent),
			0 1px 4px oklch(0 0 0 / 0.3);
		color: var(--text-bright);
	}
	.rail .go svg {
		width: 0.9em;
		height: 0.9em;
	}
	.rail .name {
		grid-area: name;
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.15em;
		font-weight: 700;
		letter-spacing: -0.005em;
		line-height: 1.2;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **The identity line** (§3.1, §7 C1): the artist, the records and the
	   running time on every row — the answer to *which of these is it* (F2). */
	.rail .by {
		grid-area: by;
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.86em;
		font-variant-numeric: tabular-nums;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **The sentence the arithmetic earned** — in the reading size and the
	   reading ink, because it is the tab's answer to *why this*, not a caption
	   under an album's name. The lead gets the larger of the two sizes (§3's
	   scale) and every row the row's. */
	.rail .why {
		grid-area: why;
		margin-top: 0.15em;
		color: var(--text-main);
		font-size: 0.95em;
		font-style: italic;
		line-height: 1.35;
	}
	/* The desk has the room for a bigger sleeve; the hand does not. */
	@media (min-width: 42rem) {
		.rail .lead .open {
			grid-template-columns: 8em minmax(0, 1fr);
			gap: 0.12em 1.15em;
			padding: 1em 3.4em 1em 1em;
		}
	}

	/* ── …and the rows behind it: the same object at rail size ───────────── */

	.rail li:not(.lead) .open {
		grid-template-columns: 3.25em minmax(0, 1fr);
		grid-template-areas:
			"art name"
			"art by"
			"art why";
		gap: 0.08em 0.75em;
		align-content: center;
		padding: 0.45em 3em 0.45em 0.55em;
		border-radius: 10px;
		background: transparent;
	}
	.rail li:not(.lead) .open:hover {
		background: color-mix(in srgb, var(--text-muted) 8%, transparent);
	}
	.rail li:not(.lead) .open:active {
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.rail li:not(.lead) .open:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 1px;
	}
	.rail li:not(.lead) .name {
		font-size: 1.02em;
	}
	.rail li:not(.lead) .by {
		font-size: 0.8em;
	}
	.rail li:not(.lead) .why {
		font-size: 0.92em;
	}
	.rail li:not(.lead) .go {
		width: 2.2em;
		height: 2.2em;
	}

	/* The sleeve is `Cover.svelte`'s, so a card's lift and the on-air ring reach
	   into that component's box — `:global`, and every rule keeps a local
	   compound so its weight beats the sleeve's own base rule. */
	.rail :global(.cover) {
		border-radius: 8px;
	}
	.rail .lead .open:hover :global(.cover) {
		transform: translateY(-2px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 16px 26px -16px oklch(0 0 0 / 0.55);
	}
	.rail li.on :global(.cover) {
		box-shadow:
			inset 0 0 0 1px var(--serration),
			0 0 0 2px color-mix(in srgb, var(--serration) 40%, transparent);
	}
	.rail li.on .open {
		background: color-mix(in srgb, var(--serration) 6%, var(--background-alt));
	}
	.rail :global(.blank svg) {
		width: 1.5em;
		height: 1.5em;
	}

	/* ── the board: the rail, and the facts beside it (§3.1, C10) ──────────── */

	/* One column on a hand — the rail, then *Lately* under it — and two at a
	   desk: the rail's 40em and a 24em fact column (Lately + Your lists).
	   `minmax(0, …)` so a long title ellipsizes instead of widening the page.
	   `screens.test.js`'s C10 cell pins the two columns. */
	.board {
		display: flex;
		flex-direction: column;
		gap: 1.3em;
		min-width: 0;
	}
	.rail-col {
		min-width: 0;
	}
	.side {
		display: flex;
		flex-direction: column;
		gap: 1.3em;
		min-width: 0;
	}
	@media (min-width: 42rem) {
		.board {
			display: grid;
			grid-template-columns: minmax(0, 40em) minmax(0, 24em);
			align-items: start;
			gap: 1.5em;
			justify-content: start;
		}
	}

	/* ── Your lists: the desk's three doors (§3.1, §5.2) ─────────────────── */

	/* the family's lists are the desk's column — a phone has the Playlists lens
	   one press above the rail, and a block that repeated it would be the second
	   tab strip the design refuses */
	.yours {
		display: none;
	}
	@media (min-width: 42rem) {
		.yours {
			display: block;
		}
	}
	.yours .section {
		margin: 0 0 0.55em;
		color: var(--text-muted);
		font-size: 0.82em;
		font-weight: 600;
		letter-spacing: 0.01em;
	}
	.doors {
		display: flex;
		flex-direction: column;
		gap: 0.35em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.door {
		display: flex;
		align-items: center;
		gap: 0.6em;
		width: 100%;
		padding: 0.35em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.door:hover {
		background: color-mix(in srgb, var(--text-muted) 8%, transparent);
	}
	.door:active {
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.door:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 1px;
	}
	.door .sleeve {
		display: block;
		flex: none;
		width: 2.4em;
	}
	.door .text {
		display: flex;
		flex-direction: column;
		min-width: 0;
	}
	.door .name {
		overflow: hidden;
		color: var(--text-bright);
		font-size: 0.95em;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.door .by {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.8em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* the door under them — *all 3 lists ›*, or *Make one ›* in the empty state
	   (§5.2); the chevron is a drawn path, turned */
	.all {
		display: inline-flex;
		align-items: center;
		gap: 0.3em;
		min-height: 2.6rem;
		margin-top: 0.2em;
		padding: 0.3em 0.5em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: var(--text-main);
		font: inherit;
		font-size: 0.86em;
		cursor: pointer;
	}
	.all:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 10%, transparent);
	}
	.all svg {
		width: 0.85em;
		height: 0.85em;
		transform: rotate(180deg);
	}
</style>
