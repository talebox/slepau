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
					on:click={toggle_rail}>✎</button
				>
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
						on:click={toggle_rail}>✎</button
					>
				</span>
			{:else}
				<Link class="lens" to={at(view_room_path(view.id))} title={view.name}>
					{view.name}
				</Link>
			{/if}
		{/each}
		<button class="lens plus" title="New view" on:click={fresh}>+</button>
	</nav>
	<div class="tools">
		<slot />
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

<style>
	.nav-row {
		display: flex;
		align-items: stretch;
		gap: 8px;
	}
	.tabs {
		display: flex;
		align-items: stretch;
		gap: 2px;
		flex: 1;
		overflow-x: auto;
	}
	.lens {
		display: flex;
		align-items: center;
		gap: 4px;
		padding: 10px 14px;
		font-size: 1.05em;
		background: none;
		border: none;
		border-radius: 0;
		border-bottom: 3px solid transparent;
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
	.edit {
		background: none;
		border: none;
		padding: 0 2px;
		font-size: 0.95em;
		color: inherit;
		opacity: 0.55;
		cursor: pointer;
	}
	.edit:hover,
	.edit.lit {
		opacity: 1;
	}
	.plus {
		font-size: 1.2em;
		padding: 10px 10px;
	}
	/* Inactive tabs are `Link`s, whose <a> is rendered by the routing
	   component and so misses the scope class — the parent gates the
	   reach (LensBar's own precedent). */
	.tabs :global(a.lens),
	.tools :global(a.lens) {
		display: flex;
		align-items: center;
		padding: 10px 14px;
		font-size: 1.05em;
		border-bottom: 3px solid transparent;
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
	.tools :global(a.side),
	.side {
		font-size: 0.95em;
		padding: 10px 8px;
	}
	.tools {
		display: flex;
		align-items: center;
		gap: 4px;
		position: relative;
		z-index: 1;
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
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 6px 10px;
		background: none;
		border: 1px solid transparent;
		border-radius: 999px;
		color: var(--text-muted);
		text-decoration: none;
		cursor: pointer;
	}
	.tools :global(.tool svg) {
		width: 16px;
		height: 16px;
	}
	.tools :global(.tool:hover) {
		color: var(--text-bright);
	}
	.tools :global(.tool.active) {
		color: var(--text-bright);
		background: var(--selection);
		border-color: var(--selection);
	}
	/* Albums/Attic/⋯ shrink out of the way on a phone — the tabs are the
	   room's spine; the side rooms keep one-character presence. */
	@media (max-width: 40em) {
		.tools :global(a.side),
		.side {
			padding: 10px 5px;
			font-size: 0.9em;
		}
	}
</style>
