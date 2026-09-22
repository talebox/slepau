<script>
	/**
	 * The tabs ARE the views (`docs/room.md` §1; the prototype's twelve
	 * lines, `play/Strips.svelte` `nav.tabs`): **the room's own view
	 * first** — the one the listing marks `root` (`library` at birth,
	 * whatever the person renamed it to) — then every other saved question
	 * by name, then `+`. Every room wears this one bar, and it is only the
	 * tabs — nothing sits to their right.
	 *
	 * The home view is pinned by its marker and **excluded from the rest**
	 * (`views.js`'s `pin_home`): the server sorts by `created`, and the home
	 * view is the newest on a migrated box, so a row drawn as "home, then
	 * every view by name" would draw it twice, last. Its name is the
	 * record's own — there is no `Library` string left to hardcode. A
	 * listing that arrives with no `root` view is not this build's
	 * contract: the row re-asks (`needs_home`), and **never promotes a view
	 * or invents one**.
	 *
	 * The active tab wears a ✎ that opens and closes the rail — browse vs
	 * build, one toggle, no navigation. Tapping the active tab's *name*
	 * goes home within the room (`on_home` — a saved view, the home view
	 * included, reloads its *stored* question, so "everything" is always
	 * one tap away). `+` is a blank question at its own address
	 * (`BASE/new`, `docs/room.md` §1) with the rail open: **nothing is
	 * minted until it's named** (the rail's name field is the save
	 * affordance) — and while it is the question on screen, `+` wears the
	 * active mark, because no saved view is.
	 *
	 * The corner belongs to the gear by decree, so the row starts past it
	 * (`.notch-clear` — the notch discipline, docs/ui/chrome.md).
	 */
	import { onMount, onDestroy, tick } from "svelte";
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import { view_room_path, pin_home, needs_home } from "./views";
	import { db, question$, view_id$, rail_open$, blank_question } from "./store";

	/** "room" | "albums" | "attic" | "shelf" — which surface wears the bar.
	 * Only the room tracks the loaded view; elsewhere the tabs are links. */
	export let room = "room";
	/** What tapping the active tab's name does — the room's own home (its
	 * stored question, reloaded). */
	export let on_home = undefined;
	/** The record the room has loaded, when it has one: the tab whose view
	 * it is wears *its* name, so the rail's rename lands on the row at
	 * once instead of waiting for the `views` ping. */
	export let loaded = null;

	const list$ = db.subscribeTo("views", { request_on: "subscription" });
	$: listing = Array.isArray($list$) ? $list$ : undefined;
	$: pinned = pin_home(listing ?? []);
	// A listing from a box that hasn't minted the home view yet: ask again
	// (`views.js`'s `needs_home`) — once per listing, so a box that keeps
	// answering otherwise cannot turn this into a loop.
	let asked_for = null;
	$: if (listing && needs_home(listing) && asked_for !== listing) {
		asked_for = listing;
		db.maybe_request_views();
	}
	$: in_room = room === "room";
	$: active_id = in_room ? ($view_id$ ?? null) : undefined;
	/** The name a tab wears: the loaded record's own while it is the one
	 * loaded, the listing's otherwise. */
	const name_of = (v) => (loaded && v && loaded.id === v.id ? loaded.name : v?.name);

	/** The active home tab's own tap: the room's home, or — on a surface
	 * that doesn't track the loaded view — the front door, which is the
	 * home view's own address. */
	function go_home() {
		if (on_home) on_home();
		else navigate(at(""));
	}
	/** `+`: a fresh question at its own address, rail open, no mint
	 * (`docs/room.md` §1 — naming is the mint). In the room the URL follows
	 * through Room's own `view_id$ === null` watcher; elsewhere this walks
	 * there. */
	function fresh() {
		view_id$.set(null);
		question$.set(blank_question());
		rail_open$.set(true);
		if (room !== "room") navigate(at("/new"));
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
	// shadow cast from the tabs' right edge while more live off-screen
	// right, remeasured on scroll and resize. Outside the scroller, so
	// overflow can't clip it.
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

<div class="nav-row notch-clear" class:more-right={can_right}>
	<nav class="tabs" bind:this={tabs_el} on:scroll={measure}>
		{#if pinned.home}
			{#if in_room && active_id === pinned.home.id}
				<span class="lens active">
					<button class="name" title={pinned.home.name} on:click={go_home}>
						{name_of(pinned.home)}
					</button>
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
				<!-- The bare route is the home view's own address (`Room.svelte`),
				     so a tab for it is a Link there like any other view's. -->
				<Link class="lens" to={at("")} title={pinned.home.name}>
					{name_of(pinned.home)}
				</Link>
			{/if}
		{/if}
		{#each pinned.rest as view (view.id)}
			{#if view.id === active_id}
				<span class="lens active">
					<button class="name" title={view.name} on:click={go_home}>
						{name_of(view)}
					</button>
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
					{name_of(view)}
				</Link>
			{/if}
		{/each}
		<!-- The `+` scratch (`BASE/new`) is the one question with no view:
		     while it is on screen it wears the active mark. -->
		<button
			class="lens plus"
			class:active={in_room && active_id === null && !!pinned.home}
			title="New view"
			on:click={fresh}>+</button>
	</nav>
</div>

<style>
	/* The bar's one grammar (docs/room.md §1, "the bar"): **one height, one
	   baseline, one size, one gap scale** — and, since the tools and places
	   were cut, the bar is only its tabs. A **view tab** (`.lens`) is a
	   segment of the bar's own bottom rule: a 2px underline when it's the
	   question you're looking at, bold and bright, never a box. The active
	   tab's ✎ is the one control inside a control (a button may not hold a
	   button, and the name and the ✎ are two different taps); `+` closes
	   the row, a box of its own so it can't read as part of the last tab's
	   name.

	   The values are this bar's own — a repo-wide type ramp is a decision
	   nobody has taken (no shared scale exists to join). */
	.nav-row {
		--bar-h: 2.5em;
		--item-gap: 0.25em;
		--seam: 2px;
		display: flex;
		align-items: stretch;
		position: relative;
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
	/* `+` mints a question — a box of its own at the tabs' tail, so it
	   can't read as part of the last tab's name. While the `+` scratch is
	   the question on screen (`view_id$ === null` in the room), it wears
	   the active mark — the row's own underline, boxed. */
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
	.plus.active {
		color: var(--text-bright);
		font-weight: bold;
		border-color: var(--selection);
	}
	/* Inactive tabs are `Link`s, whose <a> is rendered by the routing
	   component and so misses the scope class — the parent gates the
	   reach (LensBar's own precedent). */
	.tabs :global(a.lens) {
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
	.tabs :global(a.lens:hover) {
		color: var(--text-bright);
	}
	/* The right-edge scroll cue — LensBar's own note: a 0-width caster on
	   the bar's right edge, outside the scroller so overflow can't clip
	   it, stretched to the bar's own height. */
	.nav-row::after {
		content: "";
		position: absolute;
		top: 0;
		bottom: 0;
		right: 0;
		width: 0;
		box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.16);
		pointer-events: none;
		opacity: 0;
		transition: opacity 0.15s ease;
	}
	.nav-row.more-right::after {
		opacity: 1;
	}
	@media (prefers-color-scheme: dark) {
		.nav-row::after {
			box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.4);
		}
	}
	/* No press-jump on the row: the active tab already carries the signal,
	   and the global `button:active` translate reads as the whole bar
	   shifting under a tap. */
	.lens:active,
	.name:active,
	.edit:active {
		transform: none;
	}
</style>
