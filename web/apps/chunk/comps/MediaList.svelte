<script>
	/**
	 * **The picker's listing half** — what the media picker *is* once its
	 * surface has a pose (`MediaPicker.svelte`, the component the editor
	 * mounts). It replaced `common/comps/AllSelectable.svelte`: that was a
	 * chunky shared component gluing another island's *store* and its 975-line
	 * `Media.svelte` into a bespoke listing with its cursor splices inline in
	 * a reactive block, untestable and reachable from nowhere but chunk. Here
	 * the rules are `./picker.js` (pure, `picker.test.js`'s cells) and this
	 * file is only what to paint.
	 *
	 * **One listing, two questions.** The library's own page (the home view's,
	 * paged by cursor — `slepau/kurji/src/socket.rs`'s one listing door) and
	 * the box's own name search over it are the *same* ask with a `search`
	 * on it, so they are one list: the field's words change what the next ask
	 * asks and the answer replaces what was there (`picker.js::land`). The
	 * door greps the names; nothing is filtered here (`picker.js`'s head says
	 * which rule that is, and what is owed).
	 *
	 * **A tile is the library's own record drawer.** `Media.svelte` in `grid`
	 * mode is what the room's own grid draws a record with
	 * (`apps/kurji/Field.svelte`'s cells): the pre-warmed poster, the play
	 * mark, the first page of a document, and — for a kind nothing can picture
	 * — its family's card, never a hole. It is asked the cell's own box
	 * (`@utils/media`'s `poster_q_box`), the same scaling the field does, so a
	 * picker cell buys the rung it can paint and not the gallery's.
	 *
	 * The cells are **squares the grid owns**: a fixed track, `aspect-ratio:
	 * 1`, so every tile's box is reserved before any bytes and a picture
	 * landing can move nothing (the bug #358 chased in a column that guessed;
	 * here there is nothing to guess — see `docs`' own `jump` report).
	 */
	import { onDestroy, onMount } from "svelte";
	import { db, home_id$ } from "../../kurji/store";
	import Media from "../../kurji/Media.svelte";
	import Loading from "@comps/Loading.svelte";
	import { poster_q_box } from "@utils/media";
	import { debounce, debounce_clear } from "@utils/timeout";
	import {
		accepts,
		at_end,
		empty_line,
		first_ask,
		land,
		next_ask,
		toggle,
	} from "./picker.js";

	/** The chosen records, whole and in the order they were tapped — what the
	 *  editor inserts (`Edit.svelte::add_media_from_selected`). */
	export let on_insert;
	/** Files for the one upload door (`@stores/media`'s `post_many`), which
	 *  the editor owns: one drop is one batch is one card. */
	export let on_upload;
	export let on_close;
	/** A coarse pointer: the surface is the screen, so the sheet fills it and
	 *  no field takes the caret on its own (`MediaPicker.svelte` owns the
	 *  pose; this is its other half). */
	export let phone = false;

	/** The field's own settle — one key, this surface (`Search.svelte`'s own
	 *  250 ms: a keystroke asks when it stops, never once per letter). */
	const KEY = "media-picker";
	const SETTLE_MS = 250;
	/** The tiles' gap, in px — the columns and the cell are measured from the
	 *  same number, in one place (`Field.svelte`'s own idiom). */
	const GAP = 4;

	/** The view this listing is the answer of — the home view's id */
	let asked;
	/** One list, whatever the question: what the box last answered */
	let items = [];
	/** …and whether that page was the end of it */
	let done = false;
	/** An ask is out (a keystroke's search, or a step) */
	let asking = false;
	/** The door's own refusal, when it made one (`picker.js::empty_line`) */
	let said = "";
	/** The field's words, as typed, and the selection */
	let query = "";
	let selected = [];

	let unsub;
	$: if ($home_id$ && $home_id$ !== asked) open($home_id$);

	/**
	 * Take the home view's page: the view's own id names the resource, and the
	 * subscription's own ask is the question the picker opens on — no words,
	 * one page. A ping re-asks it (`@stores/socket`'s `request_for`), so a
	 * library that moved under the picker is a fresh listing, which is why
	 * that ask carries the page size and not a cursor.
	 */
	function open(id) {
		unsub?.();
		debounce_clear(KEY);
		asked = id;
		items = [];
		done = false;
		asking = false;
		said = "";
		query = "";
		selected = [];
		unsub = db
			.subscribeTo(`views/${asked}/paged`, {
				request_on: "subscription",
				value: JSON.stringify(first_ask("")),
			})
			.subscribe(take);
	}

	/** A page lands on the subscription whichever ask it answers (one
	 *  resource, many askers): this list takes the ones that answer the
	 *  question on screen and only those. */
	function take(page) {
		if (!accepts(page, query)) return;
		items = land(items, page);
		done = at_end(page);
		// `complete: false` is the door's honesty line (`socket.rs`'s
		// `dispatch`): the membership could not be resolved, or the cursor
		// this page was to resume from left the order. It never presents a
		// subset as the page, and this never presents the silence as an end.
		said = page.complete === false ? (page.reason ?? "") : "";
		asking = false;
	}

	/**
	 * Ask the question the picker is showing: its first page (`reset` — the
	 * field's words changed) or the next page of the list in hand. A step
	 * waits its turn — the scroll would otherwise stack asks at the bottom of
	 * a fast grid — while a change of question goes out on top of whatever is
	 * in flight: the older answer no longer answers the field and [`take`]
	 * drops it by that rule alone.
	 */
	function ask(reset = false) {
		if (!asked) return;
		if (asking && !reset) return;
		const ask = reset ? first_ask(query) : next_ask(items, done, query);
		if (!ask) return;
		said = "";
		asking = true;
		db.send(
			{ resource: `views/${asked}/paged`, value: JSON.stringify(ask) },
			undefined,
			(why) => {
				asking = false;
				said = typeof why === "string" ? why : "";
			},
		);
	}

	/** The field, settling. Its words are the question, so a search is asked
	 *  the moment the typing stops — and asking again is the whole answer to
	 *  a change of mind. */
	function settle() {
		debounce(() => ask(true), SETTLE_MS, KEY);
	}

	/** The grid's floor: another page when the hand reaches the end of the
	 *  list, and nothing at all when the list is through. */
	function more(e) {
		const el = e.target;
		if (el.scrollTop + el.clientHeight + 8 < el.scrollHeight) return;
		ask();
	}

	function pick(item) {
		selected = toggle(selected, item);
	}

	/** The file door: the shared upload road, which the editor owns (one
	 *  batch, one card, the landed records typed into the note). */
	function upload(e) {
		const files = Array.from(e.target.files ?? []);
		e.target.value = "";
		if (files.length) on_upload?.(files);
	}

	// ── the cells: measured, never guessed ──────────────────────────────
	let gw = 0;
	let file;
	let find;
	/** The tile a thumb wants: bigger under a finger that is aiming at it. */
	$: cell_px = gw < 480 ? 96 : 112;
	$: cols = Math.max(2, Math.floor((gw + GAP) / (cell_px + GAP)));
	$: cell = Math.max(1, (gw - (cols - 1) * GAP) / cols);
	$: chosen = new Set(selected.map((m) => m.id));

	// A fine pointer gets the caret in the field — the desk's own convenience.
	// A coarse one does not: a finger in the search box pops a keyboard over
	// the very grid it was about to tap (`Edit.svelte`'s own `is_touch$` rule,
	// one store, the same question).
	onMount(() => {
		if (!phone) find?.focus();
	});
	onDestroy(() => {
		unsub?.();
		debounce_clear(KEY);
	});
</script>

<div class="picker" class:phone>
	<header class="head">
		<button class="icon" title="Close" aria-label="Close" on:click={on_close}>×</button>
		<h2>Insert media</h2>
		<button class="icon" title="Upload" aria-label="Upload" on:click={() => file?.click()}>
			<svg fill="currentColor" viewBox="0 0 16 16" aria-hidden="true">
				<path
					d="M.5 9.9a.5.5 0 0 1 .5.5v2.5a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-2.5a.5.5 0 0 1 1 0v2.5a2 2 0 0 1-2 2H2a2 2 0 0 1-2-2v-2.5a.5.5 0 0 1 .5-.5z"
				/>
				<path
					d="M7.646 1.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1-.708.708L8.5 2.707V11.5a.5.5 0 0 1-1 0V2.707L5.354 4.854a.5.5 0 1 1-.708-.708l3-3z"
				/>
			</svg>
		</button>
		<input
			class="file"
			type="file"
			multiple
			bind:this={file}
			on:change={upload}
			tabindex="-1"
			aria-hidden="true"
		/>
	</header>

	<div class="find">
		<input
			class="words"
			type="search"
			bind:this={find}
			bind:value={query}
			on:input={settle}
			placeholder="Search media…"
			autocomplete="off"
			autocapitalize="off"
			spellcheck="false"
			aria-label="Search media"
		/>
		{#if asking}
			<Loading size="1.2em" />
		{/if}
	</div>

	<div class="tiles" style="--cols: {cols}; --gap: {GAP}px" on:scroll={more} bind:clientWidth={gw}>
		{#each items as item (item.id)}
			<!-- The tile is the control: one box to aim at, and the record's own
			     name for a reader who cannot see it. -->
			<div
				class="tile"
				class:selected={chosen.has(item.id)}
				class:selectable={!chosen.has(item.id)}
				role="button"
				tabindex="0"
				aria-pressed={chosen.has(item.id)}
				title={item.name ?? item.id}
				on:click={() => pick(item)}
				on:keydown={(e) => {
					if (e.key === "Enter" || e.key === " ") {
						e.preventDefault();
						pick(item);
					}
				}}
			>
				<Media media={item} query={poster_q_box(item, cell, cell)} sizes="{cell}px" grid />
			</div>
		{/each}
		{#if !items.length && !asking && asked}
			<p class="empty">{empty_line(query, said)}</p>
		{/if}
		{#if !asked}
			<p class="empty"><Loading size="2em" /></p>
		{/if}
	</div>

	<footer class="acts">
		<!-- The door's own sentence, wherever it came from: a refusal at the
		     bottom of a full grid is still a refusal, and silence is the one
		     thing it may never be. -->
		<span class="hint" class:bad={!!said}>{said || `${items.length} shown`}</span>
		<button class="quiet" on:click={on_close}>Cancel</button>
		<button class="insert" disabled={!selected.length} on:click={() => on_insert?.(selected)}>
			Insert{selected.length ? ` ${selected.length}` : ""}
		</button>
	</footer>
</div>

<style>
	.picker {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		height: 100%;
		min-height: 0;
		color: var(--text-main);
	}

	.head {
		position: relative;
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.head h2 {
		flex: 1;
		margin: 0;
		font-size: 1.05em;
		font-weight: 600;
		color: var(--text-bright);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	button.icon {
		flex: none;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 2.2rem;
		height: 2.2rem;
		padding: 0.55rem;
		margin: 0;
		border: 1px solid var(--border);
		border-radius: 8px;
		background: var(--background);
		color: var(--text-main);
		font-size: 1.2rem;
		line-height: 1;
		cursor: pointer;
	}
	button.icon:hover {
		color: var(--text-bright);
	}
	/* The upload door's own control, never painted: the button above is the
	   only hand that reaches it, and the files it carries go out as one batch
	   (`@stores/media`'s `post_many`). */
	.file {
		position: absolute;
		width: 1px;
		height: 1px;
		opacity: 0;
		pointer-events: none;
	}

	.find {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.words {
		flex: 1;
		min-width: 0;
		margin: 0;
		padding: 0.5em 0.7em;
		font-size: 1em;
		border-radius: 8px;
		background: var(--background);
	}

	.tiles {
		flex: 1 1 auto;
		min-height: 0;
		/* The plate's own height is the dialog's (`Modal.svelte`'s
		   `max-height`), so on a desk the grid takes a bound of its own and
		   the head and the action row stay where they are. Under a finger the
		   surface is the screen and the grid takes what is left of it. */
		max-height: min(58vh, 28rem);
		overflow-y: auto;
		overflow-x: hidden;
		display: grid;
		grid-template-columns: repeat(var(--cols), 1fr);
		gap: var(--gap);
		align-content: start;
	}
	.picker.phone .tiles {
		max-height: none;
	}

	/* A square the grid owns: the track is fixed, so every tile's box is
	   reserved before a byte arrives and a picture landing moves nothing.
	   The selection ring is the house's own (`.selectable`/`.selected`,
	   `@styles/index.css`) — the island's focus ring, then `--tone-ok`. */
	.tile {
		position: relative;
		aspect-ratio: 1;
		min-width: 0;
		overflow: hidden;
		border-radius: 6px;
		background: var(--background-alt);
	}
	/* Where the keyboard is: the house's focus ring, over whichever of the
	   selection's two rings the tile already wears. */
	.tile:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}

	.empty {
		grid-column: 1 / -1;
		margin: 1.5rem 0.25rem;
		color: var(--text-muted);
	}

	.acts {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.hint {
		flex: 1;
		font-size: 0.85em;
		color: var(--text-muted);
	}
	.hint.bad {
		color: var(--tone-bad);
	}
	.acts button {
		margin: 0;
		padding: 0.45em 1em;
		border-radius: 8px;
		cursor: pointer;
	}
	.quiet {
		border: 1px solid var(--border);
		background: none;
		color: var(--text-muted);
	}
	.quiet:hover {
		color: var(--text-bright);
	}
	.insert {
		border: 1px solid var(--selection);
		background: var(--selection);
		color: var(--text-bright);
	}
	.insert:disabled {
		border-color: var(--border);
		background: none;
		color: var(--text-muted);
		cursor: default;
	}
</style>
