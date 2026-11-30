<script>
	/**
	 * **A sleeve** — the picture a record's card and the bar both wear, and the
	 * blank that stands in for an album with none.
	 *
	 * A sleeve is *lit* when it is the record the bar is on: the island's own
	 * accent (the serration's colour, the one ambient surface every screen
	 * keeps), and the meter on its corner. The three card lists and the bar drew
	 * this markup four times; one component now, because the contract the pixels
	 * lane reads (`.cover`, `.cover img`, `.cover .blank`, `.cover .mark`) is one
	 * shape.
	 *
	 * **Two rungs, and they are two because a video has no frame zero**: a
	 * video's poster is asked a millisecond in and a sound's is not
	 * (`@utils/media`'s two keys — `500_2` alone is a key nothing builds for a
	 * video, and frame 0 is a black tile). A record's own kind decides, and a
	 * cast record's kind is the screen's echo's.
	 */
	import { POSTER_Q, VIDEO_POSTER_Q, same_cover } from "@utils/media";
	import { media_url } from "@utils/origin";
	import { DISC_HOLE, DISC_OUT, HEARD } from "@comps/marks.js";

	/** the record's id, or `null` for an album with no picture */
	export let src = null;
	/** its kind — `"video"` asks the later poster rung */
	export let kind = "";
	/** is this the record the bar is on */
	export let lit = false;
	/** is this sleeve below the fold — the bar's own one never is */
	export let lazy = true;

	/** A cover is kurji's to draw — the record's own picture, or the waveform it
	 *  drew for a sound with none — at the gallery's poster rung, the key the
	 *  policy pre-warms. */
	const url = (id, kind) =>
		media_url(`/kurji/kurji/${id}?${kind === "video" ? VIDEO_POSTER_Q : POSTER_Q}`);

	/** **the URL this sleeve is drawing** — the picture the `<img>` holds, advanced
	 *  only when a *different* picture has landed.
	 *
	 *  **One picture, one drawing** (the owner, 2026-12-06: *"cover doesn't fade
	 *  in/out if it's the same cover"*): a re-render that names the same URL leaves
	 *  the element alone, and a different one is asked for off the glass first
	 *  (`@utils/media::same_cover` owns the decision). The old picture stays until
	 *  the new bytes decode, so a row or a bar never shows a frame of nothing where
	 *  its sleeve was — Svelte 4 re-points an `<img>` as soon as the attribute
	 *  changes, and an engine is free to blank it while the new body loads. */
	let drawn = "";
	let asked = "";
	$: want = src ? url(src, kind) : "";
	$: if (want !== asked) {
		asked = want;
		const target = want;
		const settle = () => {
			if (asked === target) drawn = target;
		};
		if (!want) drawn = "";
		else if (!drawn) drawn = want;
		else if (!same_cover(drawn, want) && typeof Image !== "undefined") {
			const next = new Image();
			next.onload = settle;
			next.onerror = settle;
			next.src = want;
		}
	}
</script>

<span class="cover">
	<!-- the sleeve is the URL drawn now (`drawn`): a same picture is never re-fetched,
	     and a different one replaces the old only once its bytes are in hand -->
	{#if src}
		<img src={drawn || url(src, kind)} alt="" loading={lazy ? "lazy" : undefined} />
	{:else}
		<span class="blank" aria-hidden="true">
			<svg viewBox="0 0 16 16" fill="currentColor"
				><path d={DISC_OUT} /><path d={DISC_HOLE} /></svg
			>
		</span>
	{/if}
	{#if lit}
		<span class="mark" aria-hidden="true">
			<svg viewBox="0 0 16 16" fill="currentColor"><path d={HEARD} /></svg>
		</span>
	{/if}
</span>

<style>
	/* A sleeve: square, rounded, off the page by a shadow. */
	.cover {
		position: relative;
		display: grid;
		place-items: center;
		aspect-ratio: 1;
		overflow: hidden;
		border-radius: 10px;
		background: var(--background);
		box-shadow:
			inset 0 0 0 1px var(--border),
			0 1px 2px oklch(0 0 0 / 0.07),
			0 10px 20px -14px oklch(0 0 0 / 0.5);
		transition:
			box-shadow 0.16s ease,
			transform 0.16s ease;
	}
	.cover img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	/* An album with no picture is still an album: the house's ink on the quiet
	   ground, and a record drawn in it — never a broken image box. */
	.blank {
		display: grid;
		place-items: center;
		color: color-mix(in srgb, var(--text-muted) 70%, transparent);
	}
	.blank svg {
		width: 2.6em;
		height: 2.6em;
	}
	/* …and the sleeve that is on wears its meter, in the accent, on a plate so
	   it reads over whatever art the album chose. */
	.mark {
		position: absolute;
		left: 0.5em;
		bottom: 0.5em;
		display: grid;
		place-items: center;
		width: 1.9em;
		height: 1.9em;
		border-radius: 999px;
		background: color-mix(in srgb, var(--background-body) 88%, transparent);
		box-shadow: 0 1px 3px oklch(0 0 0 / 0.3);
		color: var(--serration);
	}
	.mark svg {
		width: 1em;
		height: 1em;
	}
</style>
