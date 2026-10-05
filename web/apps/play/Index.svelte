<script>
	/**
	 * The playground's front door — `docs/ui/plan.md`, "The motion layer".
	 *
	 * A room per vocabulary the design docs are settled in — **hue** (the
	 * palette), **gears** (the chrome's motion), **atoms** (the islands'
	 * motion) — and the ones that grew as the tree found questions only the eye
	 * could answer: **fed** (the family map), **marks** (the no-photo face),
	 * **pieces** (any piece of talebox, out on a bench), **strips** (the view
	 * builder as filters) and **type** (the root font size). Gates, not
	 * destinations: when their knobs stop moving the values land in the code
	 * and the pages can go.
	 *
	 * One SPA, one router: `/play` is this door, `/play/hue`, `/play/gears`,
	 * `/play/atoms` are the rooms. nginx rewrites every `/play*` path to this
	 * page (see `config/routes.toml`), and the router takes it from there — so a
	 * deep link works and there is no per-room html to drift.
	 *
	 * A room in `WHOLE` gets the screen to itself: no nav above it, full
	 * bleed, and a way back of its own. Strips is one — it's a whole
	 * interface being tuned, not a knob panel, and a row of sibling links
	 * over it reads as chrome that ships with it.
	 */
	import { onMount } from "svelte";
	import { Router, Route, Link, globalHistory } from "routing";
	import Gears from "./Gears.svelte";
	import AtomsPlay from "./AtomsPlay.svelte";
	import Hue from "./Hue.svelte";
	import FedPlay from "./FedPlay.svelte";
	import Marks from "./Marks.svelte";
	import Pieces from "./Pieces.svelte";
	import Strips from "./Strips.svelte";
	import Type from "./Type.svelte";
	import Door from "./Door.svelte";

	const rooms = [
		["hue", "Hue", "The palette — one main hue, a small offset per app."],
		["gears", "Gears", "The chrome's motion — the tick, the visit, the jam."],
		["atoms", "Atoms", "The islands' motion — thresholds, the identity animation."],
		["fed", "Fed", "The family map — the doc on knobs, and the morph by hand."],
		["marks", "Marks", "The no-photo face — four marks, a wheel of hues, one hash."],
		["pieces", "Pieces", "The workbench — any piece of talebox, one section each, out to be fiddled with."],
		["strips", "Strips", "The view builder as filter strips — hover is a lens, touch commits."],
		["type", "Type", "The root font size — the ramp, the share, the drawer's row."],
	];

	const getProps = ({ isCurrent }) => ({
		style: `font-weight:${isCurrent ? "bold" : "initial"}`,
	});

	const WHOLE = ["strips"];
	let path = typeof location === "undefined" ? "" : location.pathname;
	onMount(() => globalHistory.listen(({ location }) => (path = location.pathname)));
	$: whole = WHOLE.some((r) => path.startsWith(`/play/${r}`));
</script>

<Router basepath="/play">
	{#if !whole}
		<nav class="nav">
			<Link to="./" {getProps}>Play</Link>
			{#each rooms as [to, label]}
				<Link {to} {getProps}>{label}</Link>
			{/each}
		</nav>
	{/if}

	<Route path="hue" component={Hue} />
	<Route path="gears" component={Gears} />
	<Route path="atoms" component={AtomsPlay} />
	<Route path="fed" component={FedPlay} />
	<Route path="marks" component={Marks} />
	<Route path="pieces" component={Pieces} />
	<Route path="strips" component={Strips} />
	<Route path="type" component={Type} />
	<Route component={Door} {rooms} />
</Router>

<style>
	.nav {
		display: flex;
		gap: 0.75em;
		align-items: center;
		flex-wrap: wrap;
		padding: 1em;
		max-width: 44em;
		margin: 0 auto;
		border-bottom: 1px solid var(--border, #ccc);
	}
	:global(.play-room) {
		max-width: 44em;
		margin: 0 auto;
		padding: 1em;
	}
</style>
