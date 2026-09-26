<script>
	/**
	 * Pieces — the room where any part of talebox can be brought out and
	 * fiddled with, one section per piece. The wording is on purpose: a
	 * section is a *piece*, not a feature of one island, so the next thing
	 * that wants playing with lands here without a new room, and today's
	 * piece is kurji's run card.
	 *
	 * Same two rules as every room (`FedPlay.svelte`'s header): the real
	 * component, and the real seam it reads — never a copy of either. The
	 * card owns no state (`Ingest.svelte`'s header): it finds its row by id
	 * in the notification stack and reads the box's clock off `$snap$`, so
	 * this room stages exactly those two things — one row under one run id,
	 * the box's clock on the store the card itself imports — and then hands
	 * the id over. `pieces.js` holds the faces; a clock that is not the
	 * box's would be the one lie the card cannot tell.
	 */
	import { onDestroy, onMount } from "svelte";
	import Ingest from "../kurji/Ingest.svelte";
	import { notifications } from "@stores/notifications";
	import { run_notice } from "../kurji/ingest.js";
	import { snap$ } from "../kurji/store.js";
	import { BOX_NOW, faces, RUN } from "./pieces.js";

	const FACES = faces();
	let showing = FACES[0].key;

	/** Stage one face: the box's clock first (the card measures every age
	 * against it and may never read `Date.now()`), then the row into the
	 * stack, keyed by the run's id — a second click on the same id
	 * **replaces** the entry in place, which is the mechanism the card is
	 * built on. `timeout: 0` pins the card: on a run's page its 60 s clock
	 * is the run's own, and on the bench the run never ends. */
	const stage = (f) => {
		snap$.update((snap) => ({ ...(snap ?? {}), now: BOX_NOW }));
		notifications.add({ ...run_notice(f.row), timeout: 0 });
		showing = f.key;
	};

	onMount(() => stage(FACES[0]));
	// The run is this room's to take down, as kurji's page takes down its
	// run cards on destroy (`Index.svelte`'s contract).
	onDestroy(() => notifications.remove(RUN));
</script>

<div class="play-room">
	<h1>Pieces</h1>
	<p>
		Any piece of talebox, out on the bench — one section per piece, each
		the real component over the real seam it reads. Nothing here is a
		copy, and the room is no particular island's: whatever needs fiddling
		with next is another section.
	</p>

	<section class="piece">
		<h2>The run card</h2>
		<p class="what">
			kurji's status card for one run — the two-lane bar and the box's own
			sentence, drawn by <code>Ingest.svelte</code> exactly as a run's view
			draws it. The room stages the two things it reads: its row in the
			notification stack, keyed by the run's id, and the box's clock on
			<code>$snap$</code>.
		</p>

		<!-- The stage: the shipping component, nothing else. -->
		<div class="stage">
			<Ingest id={RUN} />
		</div>

		<div class="faces">
			{#each FACES as f}
				<button class:on={showing === f.key} on:click={() => stage(f)}>{f.label}</button>
			{/each}
		</div>
	</section>
</div>

<style>
	.piece {
		margin-block: 1.8em;
	}
	h2 {
		font-size: 1.05em;
		margin: 0 0 0.3em;
	}
	.what {
		font-size: 0.9em;
		opacity: 0.8;
		margin: 0 0 0.9em;
	}
	.stage {
		display: flex;
		justify-content: center;
		padding: 1.8em 1em;
		border: 1px solid var(--border, #ccc);
		border-radius: 8px;
	}
	.faces {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4em;
		margin-top: 0.9em;
	}
	.faces button {
		font-size: 0.85em;
		padding: 0.25em 0.55em;
	}
	.faces button.on {
		font-weight: 600;
		border-color: var(--links, #888);
	}
</style>
