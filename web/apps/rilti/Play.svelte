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
	 * Its shape is the family's: **a list of one card**, the ranker's sentence in
	 * each. The rail used to be one hero lead over smaller rows; the owner's
	 * call is *make everything a list of cards of the same rough size*, so the
	 * lead is the same card as the picks behind it and its difference is its
	 * sentence, not its box (`docs/ui/rilti.md` §12.17).
	 *
	 * **Every card says its reason.** The identity line
	 * (`artist · N tracks · length`, `docs/ui/rilti.md` §7 C1 — F2's fix) and
	 * the sentence the arithmetic earned it, in the reading ink. One tap
	 * anywhere on the card is the album into the queue and playing
	 * (`@stores/queue::begin`, the shell's queue, so it outlives the island).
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
	import { CHEVRON, DISC_HOLE, DISC_OUT, PLUS } from "@comps/marks.js";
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
	/** **The card's `＋`** — the picker's one question, asked for this album
	 *  (`Index.svelte`'s `open_picker`: the same surface the album page's own
	 *  `＋ Add tracks` opens, §3.8). */
	export let on_picker = () => {};
	/** The card's `◎` — the album's own page. */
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

	/** **The card's two acts are its own two buttons** (`docs/ui/rilti.md` §3.7,
	 *  2026-12-03): the rail's `⋯` opened a menu of exactly two rows — *Add to a
	 *  list…* and *Go to the album* — for a card that can wear both. The menu is
	 *  gone and the card draws a `＋` and a `◎` beside its play press (the owner:
	 *  *this can be collapsed to two buttons instead… no i mean WITHOUT the …*).
	 *  A rail row's own press plays, so the album's page and its lists are
	 *  these two presses' jobs and nothing else's. */
	const add_label = (pick) => `Add “${pick.title}” to a list`;
	const go_label = (pick) => `Go to “${pick.title}”`;

	/** What the card says to a screen reader (§7 C17): the press, the artist,
	 *  the count, and the ranker's own sentence — never a label that swallows
	 *  the one thing the screen exists for (F16). */
	const label_of = (pick) =>
		`Play “${pick.title}”, by ${artist_name(pick.artist)}, ${count_said(
			pick.tracks?.length ?? 0,
		)}. ${pick.why}`;
</script>

<!-- **The board** (`docs/ui/rilti.md` §3.1, §7 C10): the rail is the page's
     left column and *Lately* + *Your lists* its right one at a desk; at 390 it
     is one column, and *Lately* sits under the rail. The rail is the family's
     card list (§12.17) and stays one column at every width — a ranking reads
     top to bottom — while the lane's `.shelf li` is the same card it reads
     everywhere else. -->
<div class="board">
	<div class="rail-col">
		{#if picks.length}
			<ol class="shelf rail">
				{#each picks as pick, i (pick.key)}
					<li class:on={on_key === pick.key}>
						<button
							class="open"
							on:click={() => begin(pick)}
							aria-label={label_of(pick)}
							title={`Play “${pick.title}”`}
						>
							<span class="art">
								<Cover src={pick.cover} lit={on_key === pick.key} lazy={i > 1} />
							</span>
							<span class="name">{pick.title}</span>
							<span class="by">{identity_said(pick)}</span>
							<span class="why">{pick.why}</span>
						</button>
						<button
							class="act"
							on:click={() => on_picker(album_subject(pick))}
							aria-label={add_label(pick)}
							title={add_label(pick)}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={PLUS} /></svg
							>
						</button>
						<button
							class="act"
							on:click={() => on_album(pick)}
							aria-label={go_label(pick)}
							title={go_label(pick)}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={DISC_OUT} /><path d={DISC_HOLE} /></svg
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
	/* ── the Play rail: every pick the family's one card ─────────────────── */

	/* **The rail's other silence** — *nothing stands out* — said in the tab's
	   own voice, the way the heading's cold lede says where a thin history's
	   offers came from. */
	.said {
		margin: 0;
		max-width: 40em;
		color: var(--text-muted);
		font-size: 0.95em;
	}

	/* **The card's list — one column at every width** (`docs/ui/rilti.md`
	   §12.17): a ranking reads top to bottom, so the rail never takes the desk's
	   two columns the other blocks take. The lane reads `.rilti .shelf` on this
	   list too, so the class stays; a scoped `.shelf` never reaches it, so the
	   reset is said here. */
	.shelf.rail {
		display: flex;
		flex-direction: column;
		gap: 0.6em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* **The plate** — `Lists.svelte`'s row, the same five numbers (§12.17): the
	   padding, the radius, the ground and the ring, and the on-state is the ring
	   swapped to the serration. **The lead is the same card as the rows behind
	   it** — its difference is the sentence the ranker wrote for it, which every
	   pick carries, not a bigger box. */
	.rail li {
		display: flex;
		align-items: center;
		gap: 0.4em;
		min-width: 0;
		padding: 0.55em 0.65em;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.rail li.on {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	/* the card is the press (§3.1): the sleeve in the leading slot, then the
	   name, the identity line and the reason — one grid, the text centred
	   against the sleeve */
	.rail .open {
		display: grid;
		grid-template-columns: 2.9em minmax(0, 1fr);
		grid-template-areas:
			"art name"
			"art by"
			"art why";
		align-content: center;
		align-items: center;
		gap: 0.05em 0.6em;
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
	.rail .open:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}

	/* ── the card's leading slot, its lines, and its `⋯` ──────────────────── */

	/* **the leading slot**: the family's one sleeve at the card's 2.9em, lit on
	   the pick that is playing (`Cover`'s own meter). **No play disc on it**:
	   the whole card is the button (§3.1) and a press on it plays the pick, so a
	   mark that says *press me to play* is a second way in that says nothing the
	   row does not (the owner, 2026-11-24: *hitting the row already plays it…
	   so? no need*). */
	.rail .art {
		grid-area: art;
		align-self: center;
		display: block;
		width: 2.9em;
	}
	/* the card's primary line, ellipsized rather than widening the card */
	.rail .name {
		grid-area: name;
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.02em;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **The identity line** (§3.1, §7 C1): the artist, the records and the
	   running time on every row — the answer to *which of these is it* (F2). */
	.rail .by {
		grid-area: by;
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		font-variant-numeric: tabular-nums;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **The sentence the arithmetic earned** — in the reading ink, because it is
	   the tab's answer to *why this*, not a caption under an album's name. It is
	   the one third line a card carries here (§12.17), and the only thing the
	   lead has that the cards behind it do not. */
	.rail .why {
		grid-area: why;
		margin-top: 0.1em;
		color: var(--text-main);
		font-size: 0.92em;
		font-style: italic;
		line-height: 1.35;
	}
	/* The sleeve is `Cover.svelte`'s, so the card's lift and the sleeve's
	   innards at a card's size reach into that component's box — `:global`, and
	   the lift keeps a local compound so its weight beats the sleeve's own base
	   rule. */
	.rail :global(.cover) {
		border-radius: 7px;
		font-size: 0.55em;
	}
	.rail .open:hover :global(.cover) {
		transform: translateY(-1px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 10px 18px -12px oklch(0 0 0 / 0.5);
	}

	/* ── the card's two acts: its `＋` and its `◎` (44×44, §7 C2/C16) ───────────── */

	/* They sit at the card's trailing end, outside the card's play button and
	   never over it: a press at a card's centre (the lane clicks at an element's
	   own centre) must never land on the verbs. Two of them are two peers of the
	   same size, because a card's acts are the card's — a menu of two rows was a
	   surface between a hand and the card's own two errands (§3.7). */
	.rail .act {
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
	.rail .act svg {
		width: 1.05em;
		height: 1.05em;
	}
	.rail .act:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.rail .act:active {
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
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
		gap: 0.6em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* **The door is the card too** (§12.17): the desk's three lists are the
	   family's one card — the plate, the sleeve in the leading slot, the name
	   over its facts — because a door and a row are one object in two places. */
	.door {
		display: flex;
		align-items: center;
		gap: 0.6em;
		width: 100%;
		padding: 0.55em 0.65em;
		border: 0;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.door:hover {
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 10px 18px -12px oklch(0 0 0 / 0.45);
	}
	.door:active {
		background: color-mix(in srgb, var(--text-muted) 6%, var(--background-alt));
	}
	.door:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.door .sleeve {
		display: block;
		flex: none;
		width: 2.9em;
	}
	.door .sleeve :global(.cover) {
		border-radius: 7px;
		font-size: 0.55em;
	}
	.door .text {
		display: grid;
		gap: 0.05em;
		min-width: 0;
	}
	.door .name {
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.02em;
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.door .by {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		font-variant-numeric: tabular-nums;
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
