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
			<!-- `out:slide|local`, and the modifier is the whole of it. `out:` alone
			     leaves the outro playing when the page *itself* is torn down, and
			     Svelte then keeps this page's DOM until the slide finishes — so the
			     row you are leaving is on screen at the same time as the page you
			     are arriving at, sliding over it, and the new page's own content
			     sits below until the old one goes (owner, 2026-10-06: *every row of
			     trash leaving as well as well's coming in yuk then the chunk cards
			     just snap up bc trash left at the end*). `|local` is Svelte's
			     answer: the slide belongs to the **block** — the row this listing
			     dropped, the reader's own Restore — never to the page's teardown. A
			     bidirectional `transition:` was the other half of the same bug
			     (the listing lands after this page is on screen, so it unfolded on
			     arrival). -->
			<div class="entry fr fac" out:slide|local>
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
