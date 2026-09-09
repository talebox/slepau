<script>
	/**
	 * The playground's front door — `docs/ui/interiors.md`, "The motion layer".
	 *
	 * Three sandboxes live here, one per vocabulary the design docs are settled
	 * in: **hue** (the palette), **gears** (the chrome's motion), and **atoms**
	 * (the islands' motion). Gates, not destinations: when their knobs stop
	 * moving the values land in the code and the pages can go.
	 *
	 * One SPA, one router: `/play` is this door, `/play/hue`, `/play/gears`,
	 * `/play/atoms` are the rooms. nginx rewrites every `/play*` path to this
	 * page (see `config/routes.toml`), and the router takes it from there — so a
	 * deep link works and there is no per-room html to drift.
	 */
	import { Router, Route, Link } from "routing";
	import Gears from "./Gears.svelte";
	import AtomsPlay from "./AtomsPlay.svelte";
	import Hue from "./Hue.svelte";
	import FedPlay from "./FedPlay.svelte";
	import Marks from "./Marks.svelte";
	import Strips from "./Strips.svelte";
	import Door from "./Door.svelte";

	const rooms = [
		["hue", "Hue", "The palette — one main hue, a small offset per app."],
		["gears", "Gears", "The chrome's motion — the tick, the visit, the jam."],
		["atoms", "Atoms", "The islands' motion — thresholds, the identity animation."],
		["fed", "Fed", "The family map — the doc on knobs, and the morph by hand."],
		["marks", "Marks", "The no-photo face — four marks, a wheel of hues, one hash."],
		["strips", "Strips", "The view builder as filter strips — hover is a lens, touch commits."],
	];

	const getProps = ({ isCurrent }) => ({
		style: `font-weight:${isCurrent ? "bold" : "initial"}`,
	});
</script>

<Router basepath="/play">
	<nav class="nav">
		<Link to="./" {getProps}>Play</Link>
		{#each rooms as [path, label]}
			<Link to={path} {getProps}>{label}</Link>
		{/each}
	</nav>

	<Route path="hue" component={Hue} />
	<Route path="gears" component={Gears} />
	<Route path="atoms" component={AtomsPlay} />
	<Route path="fed" component={FedPlay} />
	<Route path="marks" component={Marks} />
	<Route path="strips" component={Strips} />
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
