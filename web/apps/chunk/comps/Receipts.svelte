<script>
	/**
	 * A delete's receipt — the receipt-card pattern (6da8dc63, since retired
	 * from kurji's own inbox with lanli's card economy, `docs/lanli.md`
	 * seam 4): a card like the others, `Deleted "Grocery list"`. Undo puts
	 * it back (`POST /chunk/history/{id}/0` — a deleted note's step 0 is the
	 * delete), Got it puts the receipt away. More than one note opens to its
	 * rows. The trash view keeps the durable copy; this is the moment right
	 * after, on the page you deleted from. `store.js` files them.
	 */
	import { onDestroy } from "svelte";
	import { slide } from "svelte/transition";
	import { navigate } from "routing";
	import { at } from "../base";
	import { actions, db, receipts$ } from "../store";
	import notifications from "@stores/notifications";
	import {
		back_line,
		deleted_line,
		name_of,
		receipts_drop,
		receipts_prune,
		receipts_settle,
		step_of,
		undo_rows,
	} from "../pages/history.js";

	/** Sit below the gear's corner rather than beside it — for a view whose
	 * top-left is this card (docs/ui/chrome.md, the notch discipline) */
	export let drop = false;
	/** No padding of its own — for a page that already pads its column */
	export let bare = false;

	let open = {};
	let busy = false;

	// The trash is the truth about what is still gone: a note brought back
	// from the trash page (or anywhere else) leaves its receipt, or Undo
	// would restore its step 0 — the version before whatever was written
	// since — and call a live note "back". Watched only while a receipt is
	// up: it is one more view to ask for otherwise, on every page.
	let trash;
	let watching;
	$: if ($receipts$.length && !watching)
		watching = db.subscribeTo("views/trash").subscribe((v) => (trash = v));
	$: if (!$receipts$.length && watching) {
		watching();
		watching = undefined;
		trash = undefined;
	}
	$: if (Array.isArray(trash)) {
		const pruned = receipts_prune($receipts$, trash);
		if (pruned !== $receipts$) receipts$.set(pruned);
	}
	onDestroy(() => watching?.());

	/** Everything the receipt can bring back, one restore each; a refusal
	 * stops the run and the rest stay on the receipt (and in the trash). */
	async function undo(r) {
		if (busy) return;
		busy = true;
		const back = [];
		for (const row of undo_rows(r)) {
			try {
				await actions.chunks.restore(row.id, step_of(row));
				back.push(row);
			} catch (e) {
				notifications.addError(
					`Couldn't bring back ${name_of(row)} — ${e}. It's still in the trash.`,
				);
				break;
			}
		}
		receipts$.update((list) =>
			receipts_settle(
				list,
				r.key,
				back.map((row) => row.id),
			),
		);
		if (back.length) notifications.add(back_line(back));
		busy = false;
	}
	const got_it = (r) => receipts$.update((list) => receipts_drop(list, r.key));
	const to_trash = () => navigate(at("/trash"));
</script>

{#if $receipts$.length}
	<div class="receipts" class:notch-drop={drop} class:bare>
		{#each $receipts$ as r (r.key)}
			<div class="receipt" transition:slide>
				<div class="head">
					{#if r.rows.length > 1}
						<button
							class="chevron"
							title={open[r.key] ? "Hide them" : "Which ones"}
							on:click={() => (open[r.key] = !open[r.key])}
						>
							{open[r.key] ? "▾" : "▸"}
						</button>
					{/if}
					<span class="lead">
						{deleted_line(r)}
						<a
							class="detail"
							href={at("/trash")}
							on:click|stopPropagation|preventDefault={to_trash}>· Trash</a
						>
					</span>
					<div class="acts">
						{#if undo_rows(r).length}
							<button class="quiet" disabled={busy} title="Bring it back" on:click={() => undo(r)}>
								Undo
							</button>
						{/if}
						<button disabled={busy} on:click={() => got_it(r)}>Got it</button>
					</div>
				</div>
				{#if open[r.key]}
					<ul class="rows" transition:slide>
						{#each r.rows as row (row.id)}
							<li class:gone={row.gone}>{name_of(row)}</li>
						{/each}
					</ul>
				{/if}
			</div>
		{/each}
	</div>
{/if}

<style>
	.receipts {
		padding-inline: 1em;
		max-width: 48rem;
	}
	.receipts.bare {
		padding-inline: 0;
	}
	/* News, not a decision: the list's card shape, a touch quieter */
	.receipt {
		border: 1px solid var(--border);
		border-radius: 10px;
		margin-block: 0.7em;
		overflow: hidden;
		background: var(--background-alt);
	}
	.head {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 0.5em;
		padding: 0.45em 0.7em;
	}
	.lead {
		flex: 1 1 10em;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.detail {
		opacity: 0.7;
		font-size: 0.85em;
		color: inherit;
	}
	.acts {
		display: flex;
		gap: 0.5em;
		flex: none;
		margin-left: auto;
	}
	.acts button {
		margin: 0;
		white-space: nowrap;
	}
	.quiet {
		opacity: 0.75;
	}
	.chevron {
		background: none;
		border: none;
		padding: 0 0.3em;
		margin: 0;
		font-size: inherit;
		color: var(--text-muted);
		cursor: pointer;
	}
	.rows {
		margin: 0;
		padding: 0 1em 0.6em 2.4em;
		font-size: 0.9em;
		opacity: 0.85;
	}
	.gone {
		opacity: 0.6;
	}
</style>
