<script>
	/**
	 * One voice in the roster, read as **one thing**.
	 *
	 * It used to be three unaligned lines — the name and slug styled like a
	 * link and a tag, the measured facts (`9.2 s · 115 frames · peak …`) right
	 * aligned and loudest, the character line left aligned — with the ▶
	 * floating at the far margin, belonging to nothing. Now:
	 *
	 *   row 1  who it is: the name, then its character, one button that picks
	 *          it (and opens its profile — the row already carries both)
	 *   row 2  the facts, demoted to a quiet line with the id and the kind
	 *   end    the audition, a real control centred with the row, not floating
	 *
	 * The measured facts are the least useful thing on the row and used to be
	 * the most prominent; here they are the quiet half, below the fold of the
	 * eye, and the one thing a finger reaches for is the audition.
	 */
	import { character_of, facts_of, is_deletable } from "./speech.js";

	export let row;
	/** Is this the composer's voice? */
	export let picked = false;
	/** The audition's state for this row: `""`, `"load"`, `"play"`. */
	export let audition = "";
	export let on_pick = () => {};
	export let on_preview = () => {};
	export let on_delete = () => {};
</script>

<li class="voice" class:picked data-play="voice-row" data-voice={row.id}>
	<button
		class="pick"
		data-play="pick"
		on:click={() => on_pick(row)}
		title="speak as this voice, and open its profile — the list already carries it"
	>
		<span class="name">{row.name || row.id}</span>
		{#if character_of(row)}<span class="character">{character_of(row)}</span>{/if}
	</button>

	<button
		class="audition"
		data-play="audition"
		on:click={() => on_preview(row)}
		title={audition ? "stop this audition" : "audition this voice — it does not touch your prompt"}
		aria-label={audition ? `stop the audition of ${row.name || row.id}` : `audition ${row.name || row.id}`}
	>
		{audition === "load" ? "…" : audition ? "■" : "▶"}
	</button>

	<span class="facts" data-play="facts">
		<span class="meta">
			<code>{row.id}</code>
			<span class="kind" class:mine={is_deletable(row)}>{row.kind}</span>
			{#if facts_of(row)}· {facts_of(row)}{/if}
		</span>
		{#if is_deletable(row)}
			<button class="delete" on:click={() => on_delete(row.id)} title="tombstone this voice">delete</button>
		{/if}
	</span>
</li>

<style>
	.voice {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		grid-template-rows: auto auto;
		align-items: center;
		column-gap: 0.6em;
		padding: 0.35em 0.45em;
		border-bottom: 1px solid var(--line, var(--border));
	}
	/* **This row's controls take no margin.** water.css gives every `button` a
	   6px bottom margin (a stacked form's rhythm) and the three here are grid
	   items, so the *margin box* is what the track sizes to and what `center`
	   centres: the row came out 6px taller than its own two lines and the ▶
	   sat 3px above the row's centre — a control belonging to nothing, which
	   is the thing this row was rebuilt to end (measured by the pixels lane's
	   `row_control_inside`, 2026-10-10: the row's mid 342.4, the ▶'s 338.9). */
	.voice button {
		margin: 0;
	}
	/* The name is a button and the row's whole first line is its target; a
	   finger gets the height from the two lines, not from shrinking the type. */
	.pick {
		grid-column: 1;
		grid-row: 1;
		display: flex;
		align-items: baseline;
		gap: 0.45em;
		flex-wrap: wrap;
		font: inherit;
		background: none;
		border: 0;
		padding: 0;
		text-align: left;
		cursor: pointer;
		min-width: 0;
	}
	.pick:hover .name {
		text-decoration: underline;
	}
	.name {
		font-size: var(--t-xl, 1.15em);
		font-weight: 600;
	}
	.character {
		font-size: var(--t-sm, 0.85em);
		opacity: 0.75;
	}
	.audition {
		grid-column: 2;
		grid-row: 1 / span 2;
		align-self: center;
		width: 2.2em;
		height: 2.2em;
		display: grid;
		place-items: center;
		padding: 0;
		border-radius: 50%;
	}
	.facts {
		grid-column: 1;
		grid-row: 2;
		/* the facts line and the delete are one row: the id/kind/figures
		   truncate, the control keeps its target */
		display: flex;
		align-items: center;
		gap: 0.4em;
		font-size: var(--t-xs, 0.75em);
		min-width: 0;
	}
	.meta {
		flex: 1 1 auto;
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		opacity: 0.65;
	}
	.facts code {
		opacity: 0.9;
	}
	.kind {
		border: 1px solid currentColor;
		border-radius: 3px;
		padding: 0 0.3em;
		margin: 0 0.25em;
	}
	.kind.mine {
		opacity: 0.95;
	}
	.delete {
		flex: 0 0 auto;
		font-size: var(--t-xs, 0.75em);
		padding: 0.1em 0.4em;
	}
	/* The chosen voice wears the room's own tint and a mark, so "which one am I
	   about to speak as" is readable from the list alone. */
	.voice.picked {
		background: color-mix(in srgb, var(--selection, #cef) 60%, transparent);
		box-shadow: inset 3px 0 0 var(--links, #2b6);
	}
	@media (pointer: coarse) {
		.voice {
			padding: 0.5em 0.45em;
		}
		.audition {
			width: 2.6em;
			height: 2.6em;
		}
		.delete {
			min-height: 2.2em;
			padding: 0.2em 0.5em;
		}
	}
</style>
