<script>
	/**
	 * The trash — `/trash`: what you deleted lately and can still bring back.
	 * `views/trash` over the socket (`GET /chunk/trash` is the same list),
	 * refreshed on every `chunks` ping like the other views. A row is a
	 * deleted note's step 0 — the delete itself — and Restore is
	 * `POST /chunk/history/{id}/0`: the note comes back under its old id, so
	 * every link to it works again. Your own notes only: a deleted note has
	 * no share line left, so its owner is who gets to say (`db::trash`).
	 */
	import { slide } from "svelte/transition";
	import { navigate } from "routing";
	import { at } from "../base";
	import { actions, db } from "../store";
	import notifications from "@stores/notifications";
	import PassedSince from "@comps/PassedSince.svelte";
	import { bytes_to_pretty } from "@utils/utils";
	import { TRASH_LINE, name_of, quoted, step_of } from "./history.js";

	const rows$ = db.subscribeTo("views/trash");
	$: rows = Array.isArray($rows$) ? $rows$ : undefined;

	let busy = {};
	async function restore(row) {
		if (busy[row.id]) return;
		busy[row.id] = true;
		try {
			await actions.chunks.restore(row.id, step_of(row));
			notifications.add(`${quoted(row)} is back.`);
		} catch (e) {
			notifications.addError(`Couldn't bring back ${name_of(row)} — ${e}`);
		}
		delete busy[row.id];
		busy = busy;
	}
	const history_of = (row) => navigate(at(`/history/${row.id}`));
</script>

<!-- The page pads the serration and says how far in it stands; the heading is
     the one line that would hit the corner (docs/ui/chrome.md). -->
<div class="trash page serration-pad">
	<h2 class="notch-clear">Trash</h2>

	{#if !rows}
		<p class="detail">Asking the server…</p>
	{:else if !rows.length}
		<div class="tip fc">
			<span>Nothing in the trash.</span>
			<span class="detail">{TRASH_LINE}</span>
		</div>
	{:else}
		<p class="detail">{TRASH_LINE}</p>

		{#each rows as row (row.id)}
			<!-- `out:`, not `transition:` — the listing lands *after* this page is
			     on screen (`views/trash` is asked for on mount), so a bidirectional
			     slide unfolded the whole page on every visit: the header sat over
			     400ms of rows growing out of nothing. A page that is already here
			     has no entrance to play; a row leaving is the reader's own Restore,
			     and only that slides. -->
			<div class="entry fr fac" out:slide>
				<div class="about">
					<div class="name">{name_of(row)}</div>
					<div class="detail">
						deleted <PassedSince epoch_seconds={row.at} /> ago
						{#if bytes_to_pretty(row.bytes)}· {bytes_to_pretty(row.bytes)}{/if}
						· <a
							href={at(`/history/${row.id}`)}
							on:click|stopPropagation|preventDefault={() => history_of(row)}
							>History</a
						>
					</div>
				</div>
				<button disabled={busy[row.id]} on:click={() => restore(row)}>Restore</button>
			</div>
		{/each}
	{/if}
</div>

<slot />

<style>
	.trash {
		padding-inline: 1em;
		padding-bottom: 40vh;
		--serration-gap: 1em;
		--notch-inset: 1em;
		max-width: 48rem;
	}
	.detail {
		opacity: 0.7;
		font-size: 0.85em;
		font-weight: normal;
	}
	.detail a {
		color: inherit;
	}
	.entry {
		border: 1px solid var(--border);
		border-radius: 10px;
		margin-block: 0.7em;
		padding: 0.5em 0.7em;
		gap: 0.7em;
		background: var(--background-alt);
	}
	.about {
		flex: 1;
		min-width: 0;
	}
	.name {
		overflow-wrap: anywhere;
	}
	.entry button {
		margin: 0;
		flex: none;
	}
</style>
