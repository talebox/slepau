<script>
	/**
	 * **The Play tab** — the box's arithmetic over the member's own history, as
	 * a rail: one row per offer, its sleeve, and the ranker's one line under it
	 * (`docs/rilti.md` §3). A tap is the album into the queue and playing
	 * (`@stores/queue::begin`, the shell's queue, so it outlives the island).
	 *
	 * The first pick is not stored — the same history in the same hour folds to
	 * the same pick, which is why a reload shows it again. This component draws
	 * what it is handed and asks the queue nothing but which row is on.
	 */
	import { begin, queue$ } from "@stores/queue";
	import Cover from "./Cover.svelte";

	export let picks = [];
</script>

<ul class="shelf rail">
	{#each picks as pick (pick.key)}
		<li class:on={$queue$?.key === pick.key}>
			<button class="open" on:click={() => begin(pick)} title={`Play “${pick.title}”`}>
				<Cover src={pick.cover} lit={$queue$?.key === pick.key} />
				<span class="name">{pick.title}</span>
				<span class="by">{pick.artist || "Unknown artist"}</span>
				<span class="why">{pick.why}</span>
			</button>
		</li>
	{/each}
</ul>

<style>
	/* ── the Play rail: one row per offer, its reason under it ───────────── */

	/* The lane reads `.rilti .shelf` on this list too, so the class stays; the
	   card grid's own rules are the drill's, and a scoped `.shelf` never reaches
	   this list — so the reset it used to inherit is said here. */
	.shelf.rail {
		display: flex;
		flex-direction: column;
		gap: 0.55em;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.rail li {
		display: flex;
		flex-direction: column;
		gap: 0.2em;
		min-width: 0;
	}
	.rail .open {
		display: grid;
		grid-template-columns: 3.6em minmax(0, 1fr);
		grid-template-rows: auto auto auto;
		grid-auto-flow: row;
		gap: 0.15em 0.8em;
		align-items: center;
		width: 100%;
		max-width: 46em;
		padding: 0.55em 0.7em;
		border: 0;
		border-radius: 10px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
		transition:
			box-shadow 0.16s ease,
			transform 0.16s ease;
	}
	.rail .open:hover {
		transform: translateY(-1px);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 10px 20px -16px oklch(0 0 0 / 0.5);
	}
	.rail .open:active {
		transform: translateY(0);
	}
	/* The row is the button, so the keyboard's place is the row: the outline a
	   card puts on its sleeve would be a ring around the thumbnail here. */
	.rail .open:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	.rail li.on .open {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	/* the rail's sleeve is smaller and squarer than a card's */
	.rail :global(.cover) {
		grid-row: 1 / span 3;
		border-radius: 6px;
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.rail :global(.cover:hover),
	.rail .open:hover :global(.cover),
	.rail .open:active :global(.cover) {
		transform: none;
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.rail li.on :global(.cover) {
		box-shadow: inset 0 0 0 1px var(--serration);
	}
	.rail :global(.blank svg) {
		width: 1.4em;
		height: 1.4em;
	}
	.rail :global(.mark) {
		left: 0.25em;
		bottom: 0.25em;
		width: 1.3em;
		height: 1.3em;
	}
	.rail .name {
		grid-column: 2;
	}
	.rail .by {
		grid-column: 2;
		font-size: 0.8em;
	}
	.rail .why {
		grid-column: 2;
		font-style: italic;
	}

	/* The row's two lines — the same facts a card's name and artist are, at the
	   rail's size (the card's own rules are `Drill.svelte`'s). */
	.name {
		overflow: hidden;
		color: var(--text-bright);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.by {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.86em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.why {
		color: var(--text-muted);
		font-size: 0.86em;
		line-height: 1.35;
	}
</style>
