<script>
	/**
	 * The playground's front door — `docs/ui/plan.md`, "The motion layer".
	 *
	 * Sandboxes for the design docs, one vocabulary or surface each: **hue**
	 * (the palette), **gears** (the chrome's motion), **atoms** (the islands'
	 * motion), and the rest of `rooms` below. Gates, not destinations: when
	 * their knobs stop moving the values land in the code and the pages can go.
	 *
	 * One SPA, one router: `/play` is this door, the `rooms` below are the
	 * rooms. nginx rewrites every `/play*` path to this page (see
	 * `config/routes.toml`), and the router takes it from there — so a deep
	 * link works and there is no per-room html to drift.
	 *
	 * A room in `WHOLE` gets the screen to itself: no nav above it, full
	 * bleed, and a way back of its own. Strips is one — it's a whole
	 * interface being tuned, not a knob panel, and a row of sibling links
	 * over it reads as chrome that ships with it. Audio is the other: its
	 * own header carries the way back, because one screen's worth of room
	 * is the whole point of it.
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
	import Audio from "./Audio.svelte";
	import { PLAY_BASE } from "./room.js";
	import Door from "./Door.svelte";

	const rooms = [
		["hue", "Hue", "The palette — one main hue, a small offset per app."],
		["gears", "Gears", "The chrome's motion — the serration's swell, the tick, the visit, the jam."],
		["atoms", "Atoms", "The islands' motion — thresholds, the identity animation."],
		["fed", "Fed", "The family map — the doc on knobs, and the morph by hand."],
		["marks", "Marks", "The no-photo face — four marks, a wheel of hues, one hash."],
		["pieces", "Pieces", "The workbench — any piece of talebox, one section each, out to be fiddled with."],
		["strips", "Strips", "The view builder as filter strips — hover is a lens, touch commits."],
		["audio", "Audio", "Text out loud, a song, or a whole voice conversation — the box's own routes, dialled straight from the page."],
	];

	const getProps = ({ isCurrent }) => ({
		style: `font-weight:${isCurrent ? "bold" : "initial"}`,
	});

	const WHOLE = ["strips", "audio"];
	let path = typeof location === "undefined" ? "" : location.pathname;
	onMount(() => globalHistory.listen(({ location }) => (path = location.pathname)));
	$: whole = WHOLE.some((r) => path.startsWith(`${PLAY_BASE}/${r}`));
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
	<Route path="audio/:?section" component={Audio} />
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
