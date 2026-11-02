<script>
	/**
	 * **The media picker** — the component `Edit.svelte` mounts, and the whole
	 * of it: the surface, the listing, the selection and the two roads into a
	 * note. It replaced the pair of fixed `div`s that used to live inline in
	 * the editor (and `common/comps/AllSelectable.svelte`, a chunky *shared*
	 * component gluing another island's store and its 975-line `Media.svelte`
	 * into a bespoke listing whose cursor splices sat inline in a reactive
	 * block, untestable and reachable from nowhere but chunk).
	 *
	 * **One component, two poses, and the pointer picks** (`apps/tavla/lib/env.js`:
	 * touch decides the shape, width decides nothing): on a phone it *is* the
	 * screen — `Modal`'s `full`, full bleed with no backdrop, the way tavla's
	 * drawer takes the list — and on a desk a centred plate. `Modal` owns the
	 * dialog's machinery (Escape, the focus trap, the element focus returns
	 * to) and the `Takeover` inside it owns the gear's berth; this file owns
	 * only the sheet, insets and head row included. `Emojis.svelte` is the
	 * precedent, and the sibling picker.
	 *
	 * **One listing, two questions.** A library's own page — `views/{id}/paged`,
	 * kurji's one listing door (`slepau/kurji/src/socket.rs`) — and the box's
	 * own name search over it are the *same* ask with a `search` on it, so
	 * they are one list: the field's words change what the next ask asks, and
	 * the answer replaces what was there (`picker.js::land`). The id is the
	 * home view's, or whichever of the person's own saved views the row under
	 * the field is on — a view *is* this house's album (`docs/room.md`), so
	 * the picker browses the person's questions instead of minting a shelf.
	 * Nothing is filtered here: the door greps the names itself
	 * (`picker.js`'s head says which rule that is, and what is owed).
	 *
	 * **The Upload button is the library's door, not the note's** (owner,
	 * 2026-11-08: *shouldn't they show up in the picker first THEN allow me to
	 * pick them?*). It used to hand its files to the editor, which posted them
	 * and typed them straight into the note — so a batch uploaded from inside
	 * the picker never appeared as tiles and was already inserted before the
	 * person could pick anything. Now the picker posts the batch itself through
	 * the one road (`@stores/media::post_many` — one batch, one card, one
	 * `X-Batch`), asks the listing again (what the stream's own ping would do,
	 * so the order stays the box's), and selects the records that landed. The
	 * note is touched only by Insert, exactly as a picked tile always has been.
	 * That also means a record uploaded here is inserted **as the record**, the
	 * same rule a library pick gets: the words of a text file are not inlined
	 * (`comps/insert.js` needs the `File` for that, and only a drop or a paste
	 * into the editor has it).
	 *
	 * **A tile is the library's own record drawer**, asked the cell's own box:
	 * `Media.svelte` in `grid` mode — the room field's own idiom — draws the
	 * pre-warmed poster, a video's play mark, an audio waveform, a document's
	 * first page, and the family's card for a kind nothing can picture. Under
	 * it stands the record's own family mark (`file_icons.js`), so a tile the
	 * box cannot serve is never a hole. The cells are **a square the grid
	 * owns**: one measured number is both the column's width and the row's
	 * height, so every box is reserved before its bytes and a picture landing
	 * can move nothing.
	 *
	 * The rules are `./picker.js` — pure, `picker.test.js`'s cells — and this
	 * file is only what to paint.
	 */
	import Modal from "@comps/Modal.svelte";
	import { onDestroy, onMount } from "svelte";
	import { db, home_id$, views$ } from "../../kurji/store";
	import { pin_home } from "../../kurji/views.js";
	import { FAMILIES, OUTLINE, family_of } from "../../kurji/file_icons.js";
	import Media from "../../kurji/Media.svelte";
	import Loading from "@comps/Loading.svelte";
	import { poster_q_box } from "@utils/media";
	import media from "@stores/media";
	import { uploaded_ids } from "@utils/uploads";
	import { debounce, debounce_clear } from "@utils/timeout";
	import {
		accepts,
		at_end,
		empty_line,
		first_ask,
		land,
		next_ask,
		refused_line,
		select_landed,
		toggle,
		unseen_line,
	} from "@comps/picker.js";

	/** The chosen records, whole and in the order they were tapped — what the
	 *  editor inserts (`Edit.svelte::add_media_from_selected`). */
	export let on_insert;
	export let on_close;
	/** **The editor's own X is standing in this sheet's top-right corner** — a
	 *  finger, on the editor's takeover door (`Edit.svelte`'s `editor_close`).
	 *  Then the head pads that corner clear of the title, the upload door and
	 *  the `Insert`, and draws no close of its own: the editor's X is it (its
	 *  `close` asks `all_off` first, so a tap there puts this sheet away and
	 *  leaves the note). On a desk, and on the `/edit/{id}` route (where the
	 *  editor has no X), this stays false and the head keeps its own ×. */
	export let editor_close = false;
	/** The pose's own question in JS, where CSS cannot ask it: **does a
	 *  thumb land here** — `(pointer: coarse)`, `Modal`'s `full` axis and the
	 *  one `Emojis.svelte` reads. It decides one thing only: whether the field
	 *  takes the caret on open. */
	const coarse = () => globalThis.matchMedia?.("(pointer: coarse)")?.matches ?? false;

	/** The field's own settle — one key, this surface (`Search.svelte`'s own
	 *  250 ms: a keystroke asks when it stops, never once per letter). */
	const KEY = "media-picker";
	const SETTLE_MS = 250;
	/** The tiles' gap, in px — the columns and the cell are measured from the
	 *  same number, in one place (`Field.svelte`'s own idiom). */
	const GAP = 4;

	/** The view this listing is the answer of — the home view's, or whichever
	 *  of the person's own views the row is on */
	let asked;
	/** One list, whatever the question: what the box last answered */
	let items = [];
	/** …and whether that page was the end of it */
	let done = false;
	/** Has **any** page landed? Until one has, the list is not empty, it is
	 *  unanswered — and "nothing here yet" would be a line about the library
	 *  written before the library said a word. */
	let landed = false;
	/** An ask is out (a keystroke's search, or a step) */
	let asking = false;
	/** The door's own refusal, when it made one (`picker.js::empty_line`) */
	let said = "";
	/** The field's words, as typed, and the selection */
	let query = "";
	let selected = [];
	/** The batch's own records (**ids only**: a page hands equal records, not
	 *  the same objects) while the fresh page that will carry them is out.
	 *  `take` turns them into a selection the moment that page lands. */
	let pending = [];
	/** The last batch's refusals, `{name, why}` — the picker says which file
	 *  the card only counted (`refused_line`). */
	let failed = [];
	/** What the batch's page said when it did not carry all of it. */
	let unseen = "";

	let unsub;
	/** The person's own saved questions, the home view first (`pin_home`, the
	 *  tabs' own rule): a view *is* this house's album — a saved membership
	 *  over the library — so the picker browses them instead of inventing a
	 *  second kind of shelf. */
	let views = [];
	$: views = (({ home, rest }) => [home, ...rest].filter(Boolean))(pin_home($views$));
	// The home view's id, and only a *change* of it opens the listing again —
	// the id is what a rename leaves alone, and the person's own pick (a chip)
	// must not be yanked back to the floor by every ping.
	let home;
	$: if ($home_id$ && $home_id$ !== home) {
		home = $home_id$;
		open(home);
	}

	/**
	 * Take a view's own page: the view's id names the resource, and the
	 * subscription's own ask is the question the picker opens on — no words,
	 * one page. A ping re-asks it (`@stores/socket`'s `request_for`), so a
	 * library that moved under the picker is a fresh listing, which is why
	 * that ask carries the page size and not a cursor.
	 *
	 * `keep` holds the selection across a change of view — the chosen records
	 * are the library's, and a person who picked two out of one view and one
	 * out of the next has picked three.
	 */
	function open(id, keep = false) {
		unsub?.();
		debounce_clear(KEY);
		asked = id;
		items = [];
		done = false;
		landed = false;
		asking = false;
		said = "";
		query = "";
		// The listing is a new question; the batch's own news is not. A batch
		// still waiting for its page keeps waiting (its records are chosen out of
		// whatever page answers), and a refusal stays true wherever the person
		// browses — only the note about *this* listing goes.
		unseen = "";
		if (!keep) selected = [];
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
		landed = true;
		// `complete: false` is the door's honesty line (`socket.rs`'s
		// `dispatch`): the membership could not be resolved, or the cursor
		// this page was to resume from left the order. It never presents a
		// subset as the page, and this never presents the silence as an end.
		said = page.complete === false ? (page.reason ?? "") : "";
		asking = false;
		// **The batch's page is here.** The records it carries are chosen, the
		// way a tap would have chosen them, and what the page could not carry
		// says why above the grid (`unseen_line`).
		if (pending.length) {
			selected = select_landed(selected, items, pending);
			unseen = unseen_line(pending, items, query);
			pending = [];
		}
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
		// A change of question is not the batch's page any more: the note about
		// what it could not show was about the old one. A refusal stays — the
		// file really did not land — until the next batch.
		if (reset && !pending.length) unseen = "";
		asking = true;
		db.send(
			{ resource: `views/${asked}/paged`, value: JSON.stringify(ask) },
			undefined,
			(why) => {
				asking = false;
				said = typeof why === "string" ? why : "";
				// **A refused question is not a list.** A change of mind that the
				// door refused leaves the rows that answered the *old* question on
				// screen, under a field that no longer asks it — so they go, and the
				// refusal stands alone. A refused *step* keeps its list and says so
				// on the hint line above the grid.
				if (reset) {
					items = [];
					done = true;
					landed = true;
				}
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

	/** The record's own family mark, and its hue — `file_icons.js`'s one map,
	 *  the same reading `Media.svelte` paints a binary's card with
	 *  (`family_of`/`FAMILIES`, its own `family_tint`). */
	const family_of_item = (item) => FAMILIES[family_of(item?.meta?.type, item?.name)];
	const tint_of = (item) => {
		const hue = family_of_item(item).hue;
		return hue == null ? "" : `color: oklch(0.68 0.14 ${hue})`;
	};

	/**
	 * **The file door: the library's, through the one batch road.** `post_many`
	 * is what every other uploader in the tree calls — one batch, one card in
	 * the notification stack, one `X-Batch` — and it answers with the records
	 * that landed. They are the library's, not the note's: the listing is asked
	 * again (what the stream's own ping does, so the order stays the box's) and
	 * the new tiles are selected, which leaves the person a tap from Insert.
	 */
	function upload(e) {
		const files = Array.from(e.target.files ?? []);
		// Clearing it lets the same file be picked twice in a row.
		e.target.value = "";
		if (!files.length) return;
		failed = [];
		unseen = "";
		// The door's per-file report: the drop it was handed back by identity, so
		// a failure names its own file (`@stores/media`'s `on_file`). A failed
		// file is never silent — the card counts it, this says which and why.
		const report = (drop, _record, error) => {
			if (error) failed = [...failed, { name: drop?.file?.name ?? drop?.name ?? "", why: error }];
		};
		media.post_many(files, undefined, report).then((records) => {
			pending = uploaded_ids(records);
			if (pending.length) ask(true);
		});
	}

	// ── the cells: measured, never guessed ──────────────────────────────
	let gw = 0;
	let file;
	let find;
	/** The tile a thumb wants: bigger under a finger that is aiming at it. */
	$: cell_px = gw < 480 ? 96 : 112;
	$: cols = Math.max(2, Math.floor((gw + GAP) / (cell_px + GAP)));
	/** One number, twice: the column's own width (`1fr` over `cols`) and the
	 *  row's height, so a cell is square **by measurement** — nothing is left
	 *  for a picture's own shape to move. `0` until the grid has been measured
	 *  (`gw`), and no tile is mounted before then: a cell that asks the poster
	 *  door at a width it is about to abandon buys a rung nobody looks at. */
	$: cell = gw > 0 ? Math.max(1, (gw - (cols - 1) * GAP) / cols) : 0;
	$: chosen = new Set(selected.map((m) => m.id));

	// A fine pointer gets the caret in the field — the desk's own convenience.
	// A coarse one does not: a finger in the search box pops a keyboard over
	// the very grid it was about to tap (`Edit.svelte`'s own `is_touch$` rule,
	// one store, the same question).
	onMount(() => {
		if (!coarse()) find?.focus();
	});
	onDestroy(() => {
		unsub?.();
		debounce_clear(KEY);
	});
</script>

<Modal {on_close} full>
	<div class="picker">
	<header class="head" class:corner={editor_close}>
		{#if !editor_close}
			<button class="icon" title="Close" aria-label="Close" on:click={on_close}>×</button>
		{/if}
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
		<!-- **The whole of it is one row now** (owner, 2026-10-08): the insert
		     moves up here beside the upload, and the bottom action row is gone —
		     `Cancel` with it (the head's own × on a desk, the editor's X on a
		     finger). That is also what keeps the surface off the machine's berth
		     at the screen's bottom middle: nothing of the picker's is drawn
		     there. -->
		<button class="insert" disabled={!selected.length} on:click={() => on_insert?.(selected)}>
			Insert{selected.length ? ` ${selected.length}` : ""}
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

	<!-- **The ways into the library are the person's own.** Kurji already
	     keeps them: a *view* is a saved question over the whole library
	     (`docs/room.md`), so the picker browses the views the person made
	     instead of minting a shelf of its own — one row, and only when there
	     is a choice to make. The mark is `asked`: whichever view the grid is
	     really showing, never a second idea of it. -->
	{#if views.length > 1}
		<div class="views" role="group" aria-label="Which view">
			{#each views as view (view.id)}
				<button
					class="lens"
					class:active={asked === view.id}
					aria-pressed={asked === view.id}
					title={view.name}
					on:click={() => open(view.id, true)}
				>
					{view.name}
				</button>
			{/each}
		</div>
	{/if}

	<!-- **The door's own sentence keeps its home above the grid.** A refusal
	     at the bottom of a full grid is still a refusal, and silence is the one
	     thing it may never be (`picker.js::empty_line` says the rest); the
	     count rides with it, and the batch's own news comes first — a file that
	     never landed, then a landed record the listing on screen does not
	     carry. -->
	{#if refused_line(failed) || unseen || said || items.length}
		<p class="hint" class:bad={!!(refused_line(failed) || unseen || said)}>
			{refused_line(failed) || unseen || said || `${items.length} shown`}
		</p>
	{/if}

	<div
		class="tiles"
		class:measured={cell > 0}
		style="--cols: {cols}; --gap: {GAP}px; --cell: {cell}px"
		on:scroll={more}
		bind:clientWidth={gw}
	>
		{#if cell}
			{#each items as item (item.id)}
			<!-- The tile is the control: one box to aim at, and the record's own
			     name for a reader who cannot see it. -->
			<div
				class="tile"
				class:selected={chosen.has(item.id)}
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
				<!-- **The record's own mark, always underneath.** `Media`'s picture
				     lands over it, and a record the box cannot picture at all — a
				     legacy row, a codec nobody opened, a picture still being built
				     — keeps the family's mark instead of a hole. The room field's
				     cells layer exactly this way (`Field.svelte`'s `.own`). -->
				<svg
					class="mark"
					style={tint_of(item)}
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.5"
					stroke-linecap="round"
					stroke-linejoin="round"
					aria-hidden="true"
				>
					{#each OUTLINE as d}<path {d} />{/each}
					{#each family_of_item(item).glyph as d}<path {d} />{/each}
				</svg>
				<div class="face">
					<Media media={item} query={poster_q_box(item, cell, cell)} sizes="{cell}px" grid />
				</div>
			</div>
		{/each}
		{/if}
		{#if !landed || (!items.length && asking)}
			<p class="empty"><Loading size="2em" /></p>
		{:else if !items.length}
			<p class="empty">{empty_line(query, said)}</p>
		{/if}
	</div>
	</div>
</Modal>

<style>
	.picker {
		display: flex;
		flex-direction: column;
		gap: 0.5rem;
		height: 100%;
		min-height: 0;
		color: var(--text-main);
	}

	/* The sheet's own chrome holds its height; only the grid flexes. Without
	   this a full grid in a definite-height column shrinks the rows above and
	   below it — the view chips' labels were the first thing to lose their
	   line (`flex: 0 1 auto` and an over-full column). */
	.head,
	.find,
	.views,
	.hint {
		flex: none;
	}

	.head {
		position: relative;
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	/* **The corner the editor's X owns** (`editor_close`): the row's own
	   content — the title, the upload door, `Insert` — stops short of it, so
	   none of them sits under the X. The X is a square off the screen's own
	   edge (`--button-icon-size`), which is what fits here. */
	.head.corner {
		padding-right: var(--button-icon-size);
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

	/* The views row: the room's own tab grammar, one notch quieter — a
	   segment of the row's floor, no box (`Tabs.svelte`'s `.lens`). */
	.views {
		display: flex;
		align-items: stretch;
		gap: 0.25rem;
		overflow-x: auto;
	}
	.lens {
		flex: none;
		margin: 0;
		padding: 0.3em 0.7em;
		font-size: 0.9em;
		border: none;
		border-radius: 0;
		border-bottom: 2px solid transparent;
		background: none;
		color: var(--text-muted);
		white-space: nowrap;
		cursor: pointer;
	}
	.lens:hover {
		color: var(--text-bright);
	}
	.lens.active {
		color: var(--text-bright);
		font-weight: bold;
		border-bottom-color: var(--selection);
	}

	.tiles {
		flex: 1 1 auto;
		min-height: 0;
		/* The plate's own height is the dialog's (`Modal.svelte`'s
		   `max-height`), so on a desk the grid takes a bound of its own and
		   the head stays where it is. Under a finger the surface is the screen
		   and the grid takes what is left of it. */
		max-height: min(58vh, 28rem);
		overflow-y: auto;
		overflow-x: hidden;
		display: grid;
		grid-template-columns: repeat(var(--cols), 1fr);
		/* Before the first measurement there is nothing to lay out, so the rows
		   are their content's; from then on **the row is the cell**: a definite
		   height, the same number the column width comes from. An `auto` row
		   here lets Chrome hand a full grid's definite height round to its rows
		   and the pitch collapses (measured: 129px cells on a 72.23px pitch,
		   30 tiles in a 779px scroller). */
		grid-auto-rows: max-content;
		gap: var(--gap);
		align-content: start;
	}
	.tiles.measured {
		grid-auto-rows: var(--cell);
	}
	/* A phone's own insets, and the grid takes what is left of the screen: the
	   sheet *is* the screen there (`Modal`'s `full`, which pads nothing), so the
	   notch and the gesture bar are its edges. */
	@media (pointer: coarse) {
		.picker {
			padding: calc(env(safe-area-inset-top, 0px) + 0.5rem) 0.5rem
				calc(env(safe-area-inset-bottom, 0px) + 0.5rem);
		}
		.tiles {
			max-height: none;
			/* **The grid is the bottom of the surface now**, so its last row is
			   what would meet the machine's gear at the bottom middle — the
			   floor `Chrome.svelte` gives the notch itself. The pad lets the
			   grid scroll its last row clear of the berth. */
			padding-bottom: max(44px, var(--gear-notch-h, 0px));
		}
	}

	/* A square the grid owns — the row is the measured cell (`grid-auto-rows`
	   above) and the column is `1fr`, both from the same number. **The three
	   rings are this sheet's own, and all three stand over the picture**: the
	   global `.selectable`/`.selected` outlines sit *inside* the box
	   (`outline-offset: -3px`, `@styles/index.css`) and a grid tile's poster is
	   full-bleed (`Media`'s `grid` mode draws it `cover`), so a class ring is
	   visible only on a tile whose bytes have not landed — a ring that comes
	   and goes with the network is not a state. The overlay is where a ring
	   belongs here; the ground under it is a photograph. */
	.tile {
		position: relative;
		min-width: 0;
		overflow: hidden;
		border-radius: 6px;
		background: var(--background-alt);
		cursor: pointer;
	}
	/* The pointer's ring, over the picture (the class's own `:hover` outline is
	   not worn here — it would hide under the poster, `@styles/index.css`). */
	.tile::before {
		content: "";
		position: absolute;
		inset: 0;
		z-index: 2;
		pointer-events: none;
	}
	.tile:hover::before {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.tile.selected::after {
		content: "";
		position: absolute;
		inset: 0;
		z-index: 2;
		outline: 3px solid var(--tone-ok);
		outline-offset: -3px;
		pointer-events: none;
	}
	/* Where the keyboard is: the house's focus ring, over whichever of the
	   selection's two rings the tile already wears. */
	.tile:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	/* The mark and the picture are two layers of the one box: both positioned,
	   so their own order is the picture over the mark, and neither can fall
	   behind the tile's ground. */
	.mark {
		position: absolute;
		inset: 0;
		z-index: 0;
		margin: auto;
		width: 40%;
		height: 40%;
		color: var(--text-muted);
	}
	.face {
		position: absolute;
		inset: 0;
		z-index: 1;
	}

	.empty {
		grid-column: 1 / -1;
		margin: 1.5rem 0.25rem;
		color: var(--text-muted);
	}

	/* The count, or the door's own refusal, on its own line above the grid —
	   the home the action row used to give it. A refusal is a sentence, so it
	   wraps rather than sitting beside a button. */
	.hint {
		margin: 0;
		font-size: 0.85em;
		color: var(--text-muted);
	}
	.hint.bad {
		color: var(--tone-bad);
	}

	.insert {
		flex: none;
		margin: 0;
		padding: 0.45em 1em;
		border-radius: 8px;
		border: 1px solid var(--selection);
		background: var(--selection);
		color: var(--text-bright);
		cursor: pointer;
	}
	.insert:disabled {
		border-color: var(--border);
		background: none;
		color: var(--text-muted);
		cursor: default;
	}
</style>
