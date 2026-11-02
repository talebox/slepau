<script>
	/**
	 * The trash — `/trash`: what you deleted lately and can still bring back.
	 * `views/trash` over the socket (`GET /chunk/trash` is the same list),
	 * refreshed on every `chunks` ping like the other views. A row is a
	 * deleted note's step 0 — the delete itself — and Restore is
	 * `POST /chunk/history/{id}/0`: the note comes back under its old id, so
	 * every link to it works again. Your own notes only: a deleted note has
	 * no share line left, so its owner is who gets to say (`db::trash`).
	 *
	 * **And a way out.** The trash is a page you *arrive* at — the drawer's own
	 * Trash row stands on every page (`comps/Drawer.svelte`), and the notes list
	 * has a link of its own (`pages/Well.svelte`) — so the back mark goes where
	 * the reader came from, which is what `history.back()` is for and the road
	 * `pages/History.svelte`'s own mark already takes. It is not the *tree* case
	 * that made the well's back mark the wrong verb (there `history.back()`
	 * landed in the editor a note had been opened over): nothing on this page
	 * pushes an entry of its own.
	 */
	import { slide } from "svelte/transition";
	import { navigate } from "routing";
	import { at } from "../base";
	import { actions, db } from "../store";
	import notifications from "@stores/notifications";
	import { in_app, pending$ } from "@stores/bridge";
	import Offline from "@comps/Offline.svelte";
	import PassedSince from "@comps/PassedSince.svelte";
	import { bytes_to_pretty } from "@utils/utils";
	import { is_offline } from "@utils/network";
	import { TRASH_LINE, name_of, quoted, step_of } from "./history.js";

	const rows$ = db.subscribeTo("views/trash");
	$: rows = Array.isArray($rows$) ? $rows$ : undefined;

	/** **The trash has no mirror of its own.** `views/trash` is a page only the
	 *  box answers (`docs/offline.md`, "What still needs a box"): fetched online
	 *  it is cached and answers last-known, so a listing that answered keeps its
	 *  rows however stale. A device that never visited it waits on a request
	 *  nobody will answer, and "Asking the server…" for ever reads as a page
	 *  still loading. One sentence for that, and only for the state the machine
	 *  has already declared (`@stores/bridge`'s `pending$`). */
	$: offline = in_app && $pending$?.state === "offline";

	let busy = {};
	async function restore(row) {
		if (busy[row.id]) return;
		busy[row.id] = true;
		try {
			await actions.chunks.restore(row.id, step_of(row));
			notifications.add(`${quoted(row)} is back.`);
		} catch (e) {
			// **Offline, a restore is a refusal, not a status.** The wire's own
			// words (`503 Couldn't reach your family's boxes: …`) name a code and a
			// box a person cannot act on; the true sentence names the note and the
			// fact (`@utils/offline`). A box that answered "no" still says why.
			notifications.addError(
				is_offline(e)
					? `Couldn't bring back ${name_of(row)} — the box isn't here.`
					: `Couldn't bring back ${name_of(row)} — ${e}`,
			);
		}
		delete busy[row.id];
		busy = busy;
	}
	const history_of = (row) => navigate(at(`/history/${row.id}`));
</script>

<!-- The page pads the serration and says how far in it stands; the heading is
     the one line that would hit the corner (docs/ui/chrome.md). -->
<div class="trash page serration-pad">
	<div class="head fr fac notch-clear">
		<button class="back" title="Back" on:click={() => history.back()}>
			<svg fill="currentColor" viewBox="0 0 16 16">
				<path
					fill-rule="evenodd"
					d="M11.354 1.646a.5.5 0 0 1 0 .708L5.707 8l5.647 5.646a.5.5 0 0 1-.708.708l-6-6a.5.5 0 0 1 0-.708l6-6a.5.5 0 0 1 .708 0z"
				/>
			</svg>
		</button>
		<h2>Trash</h2>
	</div>

	{#if !rows && offline}
		<Offline />
	{:else if !rows}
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
	/* **Where this column actually stands** (owner, 2026-10-08: *the trash row
	   doesn't need this whole padding on the left bc of the gear IF its not
	   touching it*). The page is a centred 800px column (`.page`, `index.css`),
	   so on a desk the gear's corner is nowhere near the heading — but `1em`
	   claimed the content stood 16px from the viewport's edge, and
	   `.notch-clear` therefore indented the heading by the gear's whole width
	   for nothing (measured: 84px of air at 1280, where the heading stood 352px
	   in and its own rows 268px). This is `.doc`'s arithmetic, spelled here
	   because an island's page is not inside `.doc` (`index.css`): how far the
	   centred column stands, plus this page's own padding. A phone is
	   unchanged — there the column really does stand at the edge. */
	.trash {
		padding-inline: 1em;
		padding-bottom: 40vh;
		--serration-gap: 1em;
		--notch-inset: calc(max(0px, (100vw - 800px) / 2) + 1em);
		max-width: 48rem;
	}
	/* **The heading is a row now** (`pages/History.svelte`'s own head, same
	   shape): the back mark and the word ride one line, and the notch dodge is
	   the row's rather than the `h2`'s. */
	.head {
		gap: 0.5em;
	}
	.head h2 {
		margin: 0;
	}
	.back {
		margin: 0;
		padding: 0.3em;
		width: 2em;
		height: 2em;
		background: none;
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
