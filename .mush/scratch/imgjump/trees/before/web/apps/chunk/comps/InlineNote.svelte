<script context="module">
	import { db } from "../store";
	import { CHUNK } from "@stores/resources/chunk.ts";

	/**
	 * One ask per note per minute, shared by every card of it on the page.
	 *
	 * The live preview re-injects the whole note on every keystroke, which
	 * re-mounts every card in it. The ask is the note's *view* over the
	 * socket (`chunks/<id>`) — the fields `props.title` and `body`, never a
	 * text to parse (`docs/notes.md`) — and the shared promise is what keeps
	 * a keystroke from asking again: the card that mounts second re-uses the
	 * answer the first one is still waiting on.
	 *
	 * A note that isn't ours to see answers `Err`, and `undefined` is the
	 * card's whole story for it: `Resolve` falls back to the plain link the
	 * words came in on. Never a hole, and never a spinner forever.
	 */
	const KEEP_MS = 60_000;
	const notes = new Map();
	export function note_of(id, now = Date.now()) {
		const kept = notes.get(id);
		if (kept && now - kept.at < KEEP_MS) return kept.promise;
		const promise = db
			.send_promise({ resource: CHUNK.note(id) })
			.then(([view]) => view)
			.catch(() => undefined);
		notes.set(id, { at: now, promise });
		return promise;
	}
</script>

<script>
	import { createEventDispatcher } from "svelte";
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
	note_of(id).then((v) => (v ? ((note = v), dispatch("ready")) : dispatch("fallback")));
	$: title = note?.props?.title || caption || text || id;
	$: excerpt = excerpt_of(note?.body);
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
