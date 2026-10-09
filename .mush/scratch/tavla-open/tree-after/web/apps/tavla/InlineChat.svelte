<script>
	import { onDestroy, createEventDispatcher } from "svelte";
	import { derived } from "svelte/store";
	import { conversations, conversations_arrived } from "./store";

	/**
	 * A chat as a card inside another record's link
	 * (`@comps/Resolve.svelte`): its name, plain text — the card *is* the
	 * link, so nothing inside it may be one. `caption` is the link's own
	 * words, the name when the chat has none.
	 *
	 * **The member's own sidebar is the ask** (`store/views.js`), the one
	 * `conversations` view the drawer draws — so a card costs no second door
	 * and can never show a chat the reader is not in. A chat that arrived
	 * shows the card; the list *answering* without it is the fallback — a
	 * chat that isn't theirs is nobody's card, never a spinner for one. That
	 * is the same shape `chunk/comps/InlineNote.svelte` has, and for the
	 * same reason: the resolution's fallback is the plain link.
	 */
	export let id,
		text = undefined,
		caption = undefined;
	const dispatch = createEventDispatcher();

	let row = undefined;
	let done = false;
	// One view of both answers, so "arrived without it" can never be read a
	// beat before the row that did arrive (two subscriptions could).
	const held = derived(
		[conversations, conversations_arrived],
		([$rows, $arrived]) => ({ $rows, $arrived }),
	);
	/**
	 * **The verdict outlives the construction.** A store that already holds the
	 * row fires its subscriber synchronously, *inside* this component's own
	 * init — and Svelte attaches a parent's `on:ready` only after it has
	 * constructed this component, so a `ready` dispatched from the subscription
	 * would land before anyone is listening (measured: the card never showed
	 * for a list already loaded, and the resolution sat out its whole bound).
	 * One microtask is enough to be past that, and `done` keeps it to one
	 * verdict either way.
	 */
	const decide = ({ $rows, $arrived }) => {
		if (done) return;
		const found = Array.isArray($rows) ? $rows.find((c) => c.id === id) : undefined;
		if (found) {
			row = found;
			done = true;
			dispatch("ready");
		} else if ($arrived) {
			done = true;
			dispatch("fallback");
		}
	};
	const stop = held.subscribe((held_now) => queueMicrotask(() => decide(held_now)));
	onDestroy(stop);

	$: title = row?.title || caption || text || id;
</script>

{#if row}
	<span class="inline-chat">
		<b class="title">{title}</b>
	</span>
{/if}

<style>
	.inline-chat {
		display: inline-flex;
		max-width: 100%;
		padding: 0.45em 0.7em;
		border-radius: 0.6em;
		background: var(--background-alt);
		border: 1px solid var(--border);
		vertical-align: middle;
		text-align: left;
		color: var(--text-main);
	}
	.title {
		color: var(--text-bright);
	}
</style>
