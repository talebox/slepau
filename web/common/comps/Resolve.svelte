<script context="module">
	/**
	 * A universal link, resolved in place (docs/ui/plan.md, "Resolve").
	 *
	 * Give it any `/x/{id}` — or a bare id — and it asks the registry who
	 * renders that kind of resource, loads that island's inline view through
	 * the island's own `island.js` seam, and shows it where the link was:
	 * media inside a note, a note inside another note. Phase 1 is local:
	 * the view asks this box; another box's link stays a link until the
	 * 307-following phase.
	 *
	 * **The fallback is always the link.** No island claims the kind, the
	 * bundle didn't load, the resource was refused, or the bound ran out —
	 * `<a href="/x/{id}">the words the link had</a>`, never a hole and never
	 * a spinner forever. The words are the loading state too: nothing about
	 * this is ever blank. The decisions are `@utils/resolve`, tested without
	 * a DOM; this file is the mount.
	 *
	 * Standalone it draws the `<a>` (`wrap`); mounted inside one by
	 * `resolve_links` it draws only the inside.
	 */

	/**
	 * How an island's inline view is reached, by island name: the same seam
	 * `@stores/islands` dials for the root, so Parcel makes one bundle of
	 * each and a member who has opened the island pays nothing more. Here
	 * and not in the registry — an `import()` in that shared manifest is what
	 * lands in the guest door's bundle (the note at the top of it). The seam
	 * exports the view as `Inline`; an island without one is a plain link.
	 */
	const INLINE = {
		chunk: () => import("../../apps/chunk/island.js"),
		media: () => import("../../apps/media/island.js"),
	};
</script>

<script>
	import { REGISTRY } from "@stores/registry";
	import {
		parse_x,
		x_href,
		kind_of,
		island_of,
		caption_of,
		bounded,
		outcome,
		RESOLVE_MS,
	} from "@utils/resolve";

	/** A `/x/{id}` — or the bare id — and the words the link had. */
	export let href = undefined,
		id = undefined,
		text = undefined;
	/** Draw the `<a>` too. Off when mounted inside one (`resolve_links`). */
	export let wrap = true;

	const the_id = id ?? parse_x(href, globalThis.location?.origin);
	const entry = island_of(kind_of(the_id), REGISTRY);
	const load = entry && INLINE[entry.name];
	const link = the_id ? x_href(the_id) : href;
	const words = text || the_id || href;

	// The whole resolution — the island's bundle, then the view's own ask —
	// under one bound. The view says `ready` when it has something to show
	// and `fallback` when it hasn't; silence past the bound is the link.
	let View;
	let phase = load ? "loading" : "link";
	let settle;
	const settled = new Promise((r) => (settle = r));
	if (load)
		bounded(
			load().then((mod) => {
				if (!mod.Inline) return "link";
				View = mod.Inline;
				return settled;
			}),
			RESOLVE_MS,
		).then((r) => (phase = outcome(r)));
</script>

<svelte:element
	this={wrap ? "a" : "span"}
	href={wrap ? link : undefined}
	class="resolve"
	class:ready={phase === "ready"}
	data-kind={entry?.inline?.[0]}
>
	{#if phase !== "ready"}{words}{/if}
	{#if View && phase !== "link"}
		<svelte:component
			this={View}
			id={the_id}
			{text}
			caption={caption_of(text, the_id)}
			on:ready={() => settle("ready")}
			on:fallback={() => settle("link")}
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
