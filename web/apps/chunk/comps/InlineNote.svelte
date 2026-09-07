<script context="module">
	import { fetchE } from "@utils/network";

	/**
	 * One ask per note per minute, shared by every card of it on the page.
	 *
	 * The live preview re-injects the whole note on every keystroke, which
	 * re-mounts every card in it — and chunk's door answers one request
	 * every two seconds per address (`common::utils::rate_limit`), so cards
	 * that asked again each time would be refused by the fifth. A refusal
	 * isn't kept: the next card asks again, since access may have been
	 * granted since. HTTP and not the socket, because a refused resource
	 * must be a plain link and nothing else — the socket's `Err` paints the
	 * page's status, which a broken link in a note must never do.
	 */
	const KEEP_MS = 60_000;
	const notes = new Map();
	export function note_of(id, now = Date.now()) {
		const kept = notes.get(id);
		if (kept && now - kept.at < KEEP_MS) return kept.promise;
		const promise = fetchE(`/chunk/chunks/${id}`).then((r) => r.json());
		notes.set(id, { at: now, promise });
		promise.catch(() => {
			if (notes.get(id)?.promise === promise) notes.delete(id);
		});
		return promise;
	}
</script>

<script>
	import { createEventDispatcher } from "svelte";
	import { title_of } from "../pages/history.js";
	import { excerpt_of } from "./inline_note.js";

	/**
	 * A note as a card inside another note's link (`@comps/Resolve.svelte`):
	 * its title and one breath of its words, plain text — the card *is* the
	 * link, so nothing inside it may be one. `caption` is the link's own
	 * words, the title when the note has none.
	 */
	export let id,
		text = undefined,
		caption = undefined;
	const dispatch = createEventDispatcher();

	let note;
	note_of(id).then(
		(v) => ((note = v), dispatch("ready")),
		() => dispatch("fallback"),
	);
	$: title = title_of(note?.value) ?? caption ?? text ?? id;
	$: excerpt = excerpt_of(note?.value);
</script>

{#if note}
	<span class="inline-note">
		<b class="title">{title}</b>
		{#if excerpt}<span class="excerpt">{excerpt}</span>{/if}
	</span>
{/if}

<style>
	.inline-note {
		display: inline-flex;
		flex-direction: column;
		gap: 0.15em;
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
	.excerpt {
		font-size: 0.85em;
		color: var(--text-muted);
		overflow: hidden;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		-webkit-box-orient: vertical;
	}
</style>
