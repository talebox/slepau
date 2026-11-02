<script>
	import { createEventDispatcher } from "svelte";
	import { poster_url } from "@utils/media";
	// The tile is an `<img>`, so its rung is asked over the core's loopback origin
	// (`@utils/origin::media_url`) rather than the scheme door.
	import { media_url } from "@utils/origin";

	/**
	 * A media as a tile inside a note's link (`@comps/Resolve.svelte`): the
	 * picture, and the link's own words under it when they aren't just the
	 * id. The picture's `load` is the ready and its `error` the fallback —
	 * a guest asking for what wasn't shared gets media's 404 and keeps the
	 * link. Nothing is drawn until the bytes are here.
	 */
	export let id,
		text = undefined,
		caption = undefined;
	const dispatch = createEventDispatcher();

	// The counter's own tile key, from the one place the kind→key rule lives:
	// a video's own `ss=1` frame when the id turns out to be one, the plain
	// gallery rung otherwise (pre-warmed for every kind, so a tile never
	// queues a build) — and one a guest may fetch, since it was built before
	// they came.
	const src = media_url(poster_url({ id }));
	let loaded = false;
</script>

<figure class="inline-media" class:loaded>
	<img
		{src}
		alt={caption ?? text ?? ""}
		on:load={() => ((loaded = true), dispatch("ready"))}
		on:error={() => dispatch("fallback")}
	/>
	{#if caption}<figcaption>{caption}</figcaption>{/if}
</figure>

<style>
	/* Nothing until the picture is here: the link's words stand in (Resolve) */
	.inline-media {
		display: none;
		margin: 0.2em 0;
		max-width: 100%;
	}
	.inline-media.loaded {
		display: inline-block;
	}
	img {
		display: block;
		max-width: 100%;
		max-height: 14em;
		border-radius: 0.5em;
	}
	figcaption {
		font-size: 0.85em;
		color: var(--text-muted);
		padding: 0.2em 0.1em 0;
	}
</style>
