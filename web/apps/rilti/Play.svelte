<script>
	/**
	 * **The Play tab** — what's next, as a recommendation a person can believe
	 * (`docs/rilti.md` §3, §5). It is the box's arithmetic over the member's own
	 * history, and its shape is deliberately not a list: **one lead** with room
	 * for its reason, and the few behind it as rows.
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
	import { begin, queue$ } from "@stores/queue";
	import { MORE, PLAY } from "@comps/marks.js";
	import { artist_name } from "./browse.js";
	import { count_said, identity_said } from "./drill.js";
	import { album_subject } from "./menu.js";
	import Cover from "./Cover.svelte";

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

{#if picks.length}
	<ol class="shelf rail">
		{#each picks as pick, i (pick.key)}
			<li class:lead={i === 0} class:on={$queue$?.key === pick.key}>
				<button
					class="open"
					on:click={() => begin(pick)}
					aria-label={label_of(pick)}
					title={`Play “${pick.title}”`}
				>
					<span class="art">
						<Cover src={pick.cover} lit={$queue$?.key === pick.key} lazy={i > 1} />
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
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d={MORE} /></svg>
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
{/if}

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
</style>
