<script>
	/**
	 * The tabs ARE the views (`docs/room.md` §1; the prototype's twelve
	 * lines, `play/Strips.svelte` `nav.tabs`): **Library**, then every
	 * saved question by name, then `+`. The right edge carries the room's
	 * own tools (the slot), then Albums · Attic — real rooms, not
	 * questions — and `⋯`, the shelf where views are renamed and deleted.
	 *
	 * The active tab wears a ✎ that opens and closes the rail — browse vs
	 * build, one toggle, no navigation. Tapping the active tab's *name*
	 * goes home within the room (`on_home` — the Library blanks its
	 * narrowing, a view reloads its saved question). `+` is a blank
	 * question with the rail open: **nothing is minted until it's named**
	 * (the rail's name field is the save affordance).
	 *
	 * The corner belongs to the gear by decree, so the row starts past it
	 * (`.notch-clear` — the notch discipline, docs/ui/chrome.md).
	 */
	import { onMount, onDestroy, tick } from "svelte";
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import { ALBUMS_PATH } from "./albums";
	import { ATTIC_PATH } from "./attic";
	import { VIEWS_PATH, view_room_path } from "./views";
	import { db, question$, view_id$, rail_open$, blank_question } from "./store";

	/** "room" | "albums" | "attic" | "shelf" — which surface wears the bar. */
	export let room = "room";
	/** What tapping the active tab's name does. Default: blank the question. */
	export let on_home = undefined;

	const list$ = db.subscribeTo("views", { request_on: "subscription" });
	$: shelf = Array.isArray($list$) ? $list$ : [];
	$: active_id = room === "room" ? $view_id$ : null;

	function go_library() {
		view_id$.set(null);
		question$.set(blank_question());
		rail_open$.set(false);
		if (room !== "room") navigate(at(""));
	}
	const home = () => (on_home ? on_home() : go_library());
	/** `+`: a fresh question, rail open, no mint (docs/room.md §1). */
	function fresh() {
		view_id$.set(null);
		question$.set(blank_question());
		rail_open$.set(true);
		if (room !== "room") navigate(at(""));
	}
	const toggle_rail = () => rail_open$.update((v) => !v);

	// Keep the active tab in reach when the row overflows — a saved view
	// far down the shelf would otherwise be selected but invisible.
	let tabs_el;
	$: if (tabs_el && (active_id !== undefined || room)) {
		tick().then(() =>
			tabs_el
				?.querySelector(".active")
				?.scrollIntoView({ inline: "nearest", block: "nearest" }),
		);
	}

	// The right-edge scroll cue — LensBar's own machinery, kept: a soft
	// shadow cast from the tools' left edge while more tabs live
	// off-screen right, remeasured on scroll and resize.
	let can_right = false;
	function measure() {
		const el = tabs_el;
		if (el) can_right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
	}
	let ro;
	onMount(() => {
		ro = new ResizeObserver(measure);
		if (tabs_el) ro.observe(tabs_el);
	});
	onDestroy(() => ro?.disconnect());

	/** The builder's pencil, drawn rather than typed: the ✎ dingbat
	 * (U+270E) falls back to whatever the reader's system has — the owner's
	 * crop caught it rendered as a paperclip — so the one glyph that means
	 * "build" is an SVG and looks the same everywhere. */
	const PENCIL =
		"M12.146.146a.5.5 0 0 1 .708 0l3 3a.5.5 0 0 1 0 .708l-10 10a.5.5 0 0 1-.168.11l-5 2a.5.5 0 0 1-.65-.65l2-5a.5.5 0 0 1 .11-.168l10-10zM11.207 2.5 13.5 4.793 14.793 3.5 12.5 1.207 11.207 2.5zm1.586 3L10.5 3.207 4 9.707V10h.5a.5.5 0 0 1 .5.5v.5h.5a.5.5 0 0 1 .5.5v.5h.293l6.5-6.5zm-9.761 5.175-.106.106-1.528 3.821 3.821-1.528.106-.106A.5.5 0 0 1 5 12.5V12h-.5a.5.5 0 0 1-.5-.5V11h-.5a.5.5 0 0 1-.468-.325z";
</script>

<div class="nav-row notch-clear">
	<nav class="tabs" bind:this={tabs_el} on:scroll={measure} class:more-right={can_right}>
		{#if room === "room" && !active_id}
			<span class="lens active">
				<button class="name" title="Everything you own" on:click={home}>Library</button>
				<button
					class="edit"
					class:lit={$rail_open$}
					title={$rail_open$ ? "Close the rail" : "Build — narrow this down"}
					on:click={toggle_rail}
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
						<path d={PENCIL} />
					</svg>
				</button>
			</span>
		{:else}
			<button class="lens" title="Everything you own" on:click={go_library}>Library</button>
		{/if}
		{#each shelf as view (view.id)}
			{#if view.id === active_id}
				<span class="lens active">
					<button class="name" title={view.name} on:click={home}>{view.name}</button>
					<button
						class="edit"
						class:lit={$rail_open$}
						title={$rail_open$ ? "Close the rail" : "Edit this view"}
						on:click={toggle_rail}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true">
							<path d={PENCIL} />
						</svg>
					</button>
				</span>
			{:else}
				<Link class="lens" to={at(view_room_path(view.id))} title={view.name}>
					{view.name}
				</Link>
			{/if}
		{/each}
		<button class="lens plus" title="New view" on:click={fresh}>+</button>
	</nav>
	<div class="tools" class:has-tools={$$slots.default}>
		<slot />
		<!-- the places are one group, so the hairline between "what this room
		     does" and "where else you can be" is the group's own edge -->
		<div class="places">
			{#if room === "albums"}
				<button class="lens side active" title="Albums — pictures on a shelf">Albums</button>
			{:else}
				<Link class="lens side" to={at(ALBUMS_PATH)} title="Albums — pictures on a shelf">
					Albums
				</Link>
			{/if}
			{#if room === "attic"}
				<button class="lens side active" title="The attic — your machines' files, as they came"
					>Attic</button
				>
			{:else}
				<Link
					class="lens side"
					to={at(ATTIC_PATH)}
					title="The attic — your machines' files, as they came"
				>
					Attic
				</Link>
			{/if}
			{#if room === "shelf"}
				<button class="lens side active" title="Your views — rename or delete">⋯</button>
			{:else}
				<Link class="lens side" to={at(VIEWS_PATH)} title="Your views — rename or delete">⋯</Link>
			{/if}
		</div>
	</div>
</div>

<style>
	/* The bar's one grammar (docs/room.md §1, "the bar"): **one height, one
	   baseline, one size, one gap scale** — a control's *treatment* says
	   what it is, and nothing else does. The four kinds:
	
	   - a **view tab** (`.lens` in `.tabs`) — a segment of the bar's own
	     bottom rule: a 2px underline when it's the question you're
	     looking at, bold and bright, never a box;
	   - a **place to go** (`.side`: Albums · Attic · ⋯) — the same word and
	     the same height, no underline ever: it leaves the room, it does
	     not ask a different question;
	   - an **action** (`.tool`, slotted by the room: Biggest, Search) — a
	     bordered pill, glyph and word at one size, because it does
	     something *to* the room rather than being somewhere in it;
	   - a **search** is an action with an input behind it (`Room`'s own
	     `.search`); nothing about the button says otherwise until it's lit.

	   The values are this bar's own — a repo-wide type ramp is a decision
	   nobody has taken (no shared scale exists to join). */
	.nav-row {
		--bar-h: 2.5em;
		--zone-gap: 0.75em;
		--item-gap: 0.25em;
		--seam: 2px;
		display: flex;
		align-items: stretch;
		gap: var(--zone-gap);
		height: var(--bar-h);
		font-size: 1em;
		line-height: 1;
	}
	.tabs {
		display: flex;
		align-items: stretch;
		gap: var(--seam);
		flex: 1;
		min-width: 0;
		overflow-x: auto;
	}
	.lens {
		display: flex;
		align-items: center;
		gap: var(--item-gap);
		flex: none;
		padding: 0 0.7em;
		font-size: 1em;
		line-height: 1;
		background: none;
		border: none;
		border-radius: 0;
		border-bottom: 2px solid transparent;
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
	/* A place is not a tab: the current room is told by weight and colour,
	   and the underline stays the question's alone. */
	.lens.active.side {
		border-bottom-color: transparent;
	}
	/* The active tab is a span holding two buttons — a button may not
	   hold a button, and the name and the ✎ are two different taps. */
	.lens.active .name {
		background: none;
		border: none;
		padding: 0;
		font: inherit;
		color: inherit;
		cursor: pointer;
		max-width: 12em;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* The ✎ is the one control inside a control: a box, so it reads as a
	   tap of its own and not as a stray glyph in the tab's name. */
	.edit {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 1.6em;
		height: 1.6em;
		margin: 0;
		padding: 0;
		border: 1px solid transparent;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
		color: inherit;
		font: inherit;
		font-size: 0.9em;
		line-height: 1;
		opacity: 0.7;
		cursor: pointer;
	}
	.edit svg {
		width: 1em;
		height: 1em;
	}
	.edit:hover {
		opacity: 1;
	}
	.edit.lit {
		opacity: 1;
		border-color: color-mix(in srgb, var(--selection) 70%, transparent);
	}
	/* `+` mints a question — an action at the tabs' tail, a box of its own
	   so it can't read as part of the last tab's name. */
	.plus {
		align-self: center;
		width: 1.8em;
		height: 1.8em;
		padding: 0;
		margin-left: 0.5em;
		justify-content: center;
		border: 1px solid var(--border);
		border-radius: 999px;
		font-size: 1em;
	}
	.plus:hover {
		border-color: color-mix(in srgb, var(--text-bright) 40%, var(--border));
	}
	/* Inactive tabs are `Link`s, whose <a> is rendered by the routing
	   component and so misses the scope class — the parent gates the
	   reach (LensBar's own precedent). */
	.tabs :global(a.lens),
	.tools :global(a.lens) {
		display: flex;
		align-items: center;
		gap: var(--item-gap);
		flex: none;
		padding: 0 0.7em;
		font-size: 1em;
		line-height: 1;
		border-bottom: 2px solid transparent;
		color: var(--text-muted);
		white-space: nowrap;
		text-decoration: none;
		max-width: 14em;
		overflow: hidden;
	}
	.tabs :global(a.lens:hover),
	.tools :global(a.lens:hover) {
		color: var(--text-bright);
	}
	.tools {
		display: flex;
		align-items: center;
		gap: var(--item-gap);
		flex: none;
		position: relative;
		z-index: 1;
	}
	/* A place is an action's box without its border: the same 1.8em height,
	   so a glyph or a word here sits on the bar's one baseline; the current
	   room is bold + bright + a quiet ground, never the tab's underline. */
	.tools :global(a.side),
	.side {
		height: 1.8em;
		padding: 0 0.5em;
		border-radius: 4px;
	}
	.side:hover {
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	.side.active {
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	/* A hairline between "what this room does" (the slotted actions) and
	   "where else you can be" (the places) — only when both are on the bar
	   (the shelf/albums/attic rooms slot no tools of their own). */
	.places {
		display: flex;
		align-items: center;
		gap: var(--item-gap);
	}
	.tools.has-tools .places {
		margin-left: var(--item-gap);
		padding-left: 0.7em;
		border-left: 1px solid var(--border);
	}
	/* The right-edge scroll cue — see LensBar's note: a 0-width caster on
	   the tools' left edge, outside the scroller so overflow can't clip
	   it, stretched to the toolbar's own edges. */
	.tools::before {
		content: "";
		position: absolute;
		top: calc(-1 * (var(--serration-h, 0px) + var(--serration-gap, 4px)));
		bottom: calc(-4px - 1px);
		left: 0;
		width: 0;
		box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.16);
		pointer-events: none;
		opacity: 0;
		transition: opacity 0.15s ease;
	}
	.tabs.more-right + .tools::before {
		opacity: 1;
	}
	@media (prefers-color-scheme: dark) {
		.tools::before {
			box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.4);
		}
	}
	/* No press-jump on the row: the active tab already carries the signal,
	   and the global `button:active` translate reads as the whole bar
	   shifting under a tap. */
	.lens:active,
	.name:active,
	.edit:active,
	.tools :global(.tool:active) {
		transform: none;
	}
	/* The tools are slotted by the room, so they miss this scope too. */
	.tools :global(.tool) {
		display: inline-flex;
		align-items: center;
		gap: var(--item-gap);
		height: 1.8em;
		margin: 0;
		padding: 0 0.6em;
		font: inherit;
		font-size: 1em;
		line-height: 1;
		background: none;
		border: 1px solid var(--border);
		border-radius: 999px;
		color: var(--text-muted);
		text-decoration: none;
		white-space: nowrap;
		cursor: pointer;
	}
	/* A glyph is the word's peer, not a bigger thing beside it — sized in
	   the bar's own em, so it holds its baseline everywhere. */
	.tools :global(.tool svg) {
		width: 1em;
		height: 1em;
		flex: none;
	}
	.tools :global(.tool:hover) {
		color: var(--text-bright);
		border-color: color-mix(in srgb, var(--text-bright) 40%, var(--border));
	}
	.tools :global(.tool.active) {
		color: var(--text-bright);
		border-color: var(--selection);
		background: color-mix(in srgb, var(--selection) 20%, transparent);
	}
	/* A phone: the bar stacks. One row cannot hold the notch (52px of the
	   390 the shell leaves us) + the tools + the tab you are on: the old
	   bar clipped the active tab to "Lib|" at 390 and showed *no* tab at
	   320 (measured 2026-09-21). Two rows, each with the grammar above —
	   the tabs keep the full width under the notch and scroll; the tools
	   sit under them (actions left, Albums·Attic·⋯ right). An action keeps
	   its glyph and gives up its word (the title still says it); everything
	   else is the same size as at 1600px. */
	@media (max-width: 40em) {
		.nav-row {
			flex-direction: column;
			align-items: stretch;
			height: auto;
			gap: 0;
		}
		.tabs {
			flex: none;
			height: var(--bar-h);
		}
		.tools {
			height: var(--bar-h);
			justify-content: space-between;
		}
		/* the cue marked the tabs' right edge while the two shared a row;
		   stacked, the tabs own their own right edge and the caster would
		   point at the tools' */
		.tabs.more-right + .tools::before {
			opacity: 0;
		}
		.tools :global(.tool span) {
			display: none;
		}
		.tools :global(.tool) {
			padding: 0 0.5em;
		}
	}
</style>
