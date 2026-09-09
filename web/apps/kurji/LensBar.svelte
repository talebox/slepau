<script>
	/**
	 * The one nav row every room in this island wears — Library, Albums,
	 * Attic — so moving between rooms never changes the furniture: same
	 * bar, same spot, only the room below swaps. `active` names the room
	 * wearing it. Tapping the already-active lens goes home *within* the
	 * room — the Library hands in `on_home` to clear its facets; the
	 * others default to walking to their own top. Room-specific tools
	 * ride the right edge (the slot).
	 *
	 * The corner belongs to the gear by decree, so the row starts past
	 * it (`.notch-clear` — the notch discipline, docs/ui/chrome.md).
	 */
	import { onMount, onDestroy } from "svelte";
	import { Link, navigate } from "routing";
	import { at } from "./base";
	import { ALBUMS_PATH } from "./albums";
	import { ATTIC_PATH } from "./attic";
	import { VIEWS_PATH } from "./views";

	/** "library" | "albums" | "attic" — the room wearing the bar. */
	export let active = "library";
	/** What tapping the active lens does. Default: the room's home. */
	export let on_home = undefined;

	const LENSES = [
		["library", "Library", "", "Everything you own, by the day it was taken"],
		["albums", "Albums", ALBUMS_PATH, "Albums — pictures on a shelf"],
		[
			"attic",
			"Attic",
			ATTIC_PATH,
			"The attic — your machines' files, as they came",
		],
		["views", "Views", VIEWS_PATH, "Views — build one from what you already have"],
	];
	const home = (path) => (on_home ? on_home() : navigate(at(path)));

	// The lenses scroll horizontally when the row overflows; a soft shadow
	// cast from the tools' left edge says "there's more this way" while it
	// does. `can_right` is recomputed on scroll and on every resize of the
	// row — a tool toggling repacks the widths, the viewport changes on
	// rotate/resize, and fonts settling late can flip it too.
	let lenses_el;
	let can_right = false;
	function measure() {
		const el = lenses_el;
		if (el) can_right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
	}
	let ro;
	onMount(() => {
		ro = new ResizeObserver(measure);
		if (lenses_el) ro.observe(lenses_el);
	});
	onDestroy(() => ro?.disconnect());
</script>

<div class="nav-row notch-clear">
	<nav
		class="lenses"
		bind:this={lenses_el}
		on:scroll={measure}
		class:more-right={can_right}
	>
		{#each LENSES as [key, label, path, title] (key)}
			{#if key === active}
				<button class="lens active" {title} on:click={() => home(path)}
					>{label}</button
				>
			{:else}
				<Link class="lens" to={at(path)} {title}>{label}</Link>
			{/if}
		{/each}
	</nav>
	<div class="tools"><slot /></div>
</div>

<style>
	.nav-row {
		display: flex;
		align-items: stretch;
		gap: 8px;
	}
	.lenses {
		display: flex;
		align-items: stretch;
		gap: 2px;
		flex: 1;
		overflow-x: auto;
	}
	.lens {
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
	/* The inactive lenses are `Link`s, whose <a> is rendered by the routing
	   component and so misses the scope class — the parent gates the reach.
	   Same story for the slotted tools below. */
	.lenses :global(a.lens) {
		display: flex;
		align-items: center;
		padding: 10px 14px;
		font-size: 1.05em;
		border-bottom: 3px solid transparent;
		color: var(--text-muted);
		white-space: nowrap;
		text-decoration: none;
	}
	.lenses :global(a.lens:hover) {
		color: var(--text-bright);
	}
	.tools {
		display: flex;
		align-items: center;
		gap: 4px;
		position: relative;
		z-index: 1;
	}
	/* The right-edge scroll cue: a 0-width caster on the tools' left edge,
	   cast leftward over the lenses' tail while more lenses live off-screen
	   right. It's a sibling (`::before` on `.tools`, which doesn't scroll)
	   so the lenses' `overflow-x: auto` can't clip it, and it's stretched
	   out to the toolbar's own top/bottom edges (the nav-row sits inside
	   the toolbar's padding: serration top, 4px + border bottom) so the
	   shadow runs the bar's full height instead of just the row. */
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
	.lenses.more-right + .tools::before {
		opacity: 1;
	}
	@media (prefers-color-scheme: dark) {
		.tools::before {
			box-shadow: -8px 0 6px -4px rgba(0, 0, 0, 0.4);
		}
	}
	/* No press-jump on the row: the active lens already carries the signal
	   (`border-bottom-color`), and the global `button:active` translate
	   reads as the whole bar shifting under a tap. */
	.lens:active,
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
</style>
