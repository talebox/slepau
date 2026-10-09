<script context="module">
	/**
	 * A universal link, resolved in place (docs/ui/plan.md, "Resolve").
	 *
	 * Give it any `/x/{id}` — or a bare id — and it asks the candidate kinds
	 * in turn (`@utils/resolve`, `kinds_of`), loads each island's inline view
	 * through the island's own `island.js` seam, and shows the first that
	 * says ready where the link was: media inside a note, a note inside
	 * another note, a chat or a message inside either. The id's shape *narrows* the
	 * candidates and the `app` a row came from settles them (`kinds_of`);
	 * nothing the shape can settle alone is asked of it any more, because
	 * tavla's conversations share a note's two quints. Phase 1 is local:
	 * the view asks this box; another box's link stays a link — the only
	 * 307 a door sends is a blob's, to one of its holders.
	 *
	 * **The fallback is always the link.** No island lists the kind, the
	 * bundle didn't load, the resource was refused, or the bound ran out —
	 * `<a href="/x/{id}">the words the link had</a>`, never a hole and never
	 * a spinner forever. The words are the loading state too: nothing about
	 * this is ever blank. The decisions are `@utils/resolve`, tested without
	 * a DOM; this file is the mount.
	 *
	 * **A link that resolved also knows where it goes.** The winning kind
	 * lands on its island's own page (`@utils/resolve`, `landing_of`) —
	 * chunk's well, tavla's room — and this component reports it (`resolved`)
	 * so `resolve_links` can repoint the anchor: that is how a dressed row
	 * stays *in the shell* instead of loading `/x/{id}` as a document
	 * (SHELL-4; the dressing is `resolve_links`, the same one a note's links
	 * get). A kind with no page (media) reports the universal link.
	 *
	 * Standalone it draws the `<a>` (`wrap`); mounted inside one by
	 * `resolve_links` it draws only the inside.
	 */

	/**
	 * How an island's inline view is reached is the door's to say
	 * (`@utils/resolve`, `INLINE`): the shell hands over the same seams
	 * `@stores/islands` dials for the roots, so a member who has opened the
	 * island pays nothing more; chunk's guest door hands over the views it
	 * carries. None dialed from here — this file is in every door's bundle,
	 * and a seam two targets dial is one bundle with its stylesheet in one
	 * of their folders (the note on `INLINE`). The seam exports the view as
	 * `Inline`; an island without one is a plain link.
	 */
</script>

<script>
	import { createEventDispatcher } from "svelte";
	import { IN_SHELL } from "@utils/base";
	import { REGISTRY } from "@stores/registry";
	import {
		INLINE,
		parse_x,
		x_href,
		kinds_of,
		island_of,
		landing_of,
		caption_of,
		bounded,
		outcome,
		RESOLVE_MS,
	} from "@utils/resolve";

	/** A `/x/{id}` — or the bare id — and the words the link had. */
	export let href = undefined,
		id = undefined,
		text = undefined;
	/** The island a row came from (`@utils/search`'s hit), when there is one;
	 *  it settles which kind of a colliding shape this is. */
	export let app = undefined;
	/** Draw the `<a>` too. Off when mounted inside one (`resolve_links`). */
	export let wrap = true;
	/** Draw no words of your own: the anchor's own content is the words, and
	 *  it stands until this view is ready (a search row, `resolve_links`). */
	export let bare = false;

	const dispatch = createEventDispatcher();
	const the_id = id ?? parse_x(href, globalThis.location?.origin);
	const kinds = kinds_of(the_id, app, REGISTRY);
	const words = text || the_id || href;

	let View = undefined;
	let kind = undefined;
	let land = undefined;
	let phase = kinds.length ? "loading" : "link";
	let gate;
	const ask = () => new Promise((r) => (gate = r));

	/**
	 * Ask the candidate islands in turn, keeping the first that says ready —
	 * the client's half of the door's ask-in-turn
	 * (`slepau/talebox/src/web/resolve.rs`), and the reason a two-quint id
	 * can be a note *or* a chat: the shape cannot answer, so the record's
	 * owner does. A view that fell back hands the turn to the next candidate;
	 * the whole walk lives under the one bound.
	 */
	async function first_ready() {
		for (const candidate of kinds) {
			const load = INLINE[island_of(candidate, REGISTRY)?.name];
			if (!load) continue;
			let mod;
			try {
				mod = await load();
			} catch {
				continue;
			}
			if (!mod.Inline) continue;
			kind = candidate;
			View = mod.Inline;
			if ((await ask()) === "ready") return "ready";
			View = undefined;
			kind = undefined;
		}
		return "link";
	}

	if (kinds.length) bounded(first_ready(), RESOLVE_MS).then((r) => (phase = outcome(r)));

	// Where the link goes once a kind won: its island's own page, the same
	// key the view was chosen by. Until then (and for a kind with no page),
	// the universal link, exactly as the author wrote it.
	$: link = phase === "ready" && land ? land : x_href(the_id);

	function on_ready() {
		const entry = island_of(kind, REGISTRY);
		// Only in the shell (SHELL-4 is a shell claim): a standalone door's
		// same record answers at `/x/{id}` with a page a guest may read,
		// where `/app/…` would meet them with a login wall.
		land = landing_of(kind, the_id, IN_SHELL ? entry?.prefix : undefined);
		gate?.("ready");
		dispatch("resolved", { href: land ?? x_href(the_id) });
	}
	function on_fallback() {
		gate?.("link");
	}
</script>

<svelte:element
	this={wrap ? "a" : "span"}
	href={wrap ? link : undefined}
	class="resolve"
	class:ready={phase === "ready"}
	data-kind={kind}
>
	{#if !bare && phase !== "ready"}{words}{/if}
	{#if View && phase !== "link"}
		<svelte:component
			this={View}
			id={the_id}
			{text}
			caption={caption_of(text, the_id)}
			on:ready={on_ready}
			on:fallback={on_fallback}
		/>
	{/if}
</svelte:element>

<style>
	/* A resolved view is one box in the line, however tall it is */
	.resolve.ready {
		display: inline-block;
		max-width: 100%;
		vertical-align: middle;
	}
</style>
