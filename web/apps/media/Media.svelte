<script>
	import { onDestroy } from "svelte";
	import { retry_after } from "@utils/network";
	import { duration_pretty, kind_of, probe_of, srcset_for } from "@utils/media";
	import { make_query, query_from_uri } from "./store";
	import Scrub from "./Scrub.svelte";

	export let {
		media,
		query = "",
		/** `sizes` for the `srcset` the probe lets us build honestly */
		sizes = undefined,
		/** Owner-side scrub previews (building a sprite needs an account) */
		scrub = false,
		...rest
	} = $$props;

	$: q = query_from_uri(query) ?? {};
	// A request *for* an image is an image, whatever the source is: that's how
	// video posters, pdf pages and audio waveforms all land in the same grid
	$: wants_image = q.type?.startsWith("image") ?? false;
	$: kind = kind_of(media);
	$: as = wants_image
		? "image"
		: kind === "video"
			? "video"
			: kind === "audio"
				? "audio"
				: kind === "document"
					? "document"
					: "image";

	$: src = `/media/media/${media?.id}${make_query(query)}`;
	$: srcset = wants_image ? srcset_for(media?.id, media, q) : undefined;
	$: duration = probe_of(media)?.duration;
	// A length is worth showing where the element can't: on a poster, not next to
	// a player's own controls
	$: badge = as === "image" && duration_pretty(duration);

	// The pre-warmed poster keys, and they have to be *exactly* those: a poster
	// the service didn't pre-warm is a second build per media. `ss=1` because
	// frame 0 of real video is routinely black; `500_2` is the key the gallery
	// asks every media for, so an audio waveform (or cover art) and a pdf's first
	// page already exist under it.
	$: video_poster = `/media/media/${media?.id}?type=image/webp&max=1000_2&ss=1`;
	$: poster = `/media/media/${media?.id}?type=image/webp&max=500_2`;

	let loaded = false;
	let error;
	let building = false;
	let attempt = 0;
	let retry_n = 0;
	let timer;
	let player;

	// Reset only when id or query actually changes; list refreshes hand us
	// fresh objects for the same media, and resetting `loaded` then would
	// show a spinner that never clears (no new `load` event fires)
	let last_key;
	$: key = `${media?.id}|${query}`;
	$: if (key !== last_key) {
		last_key = key;
		error = undefined;
		building = false;
		attempt = 0;
		clearTimeout(timer);
		loaded = as !== "image";
	}

	function on_load() {
		loaded = true;
		building = false;
	}
	/**
	 * An element only ever says "error". Ask the server why: a build it predicts
	 * will be slow answers `202` + `Retry-After` rather than holding the
	 * connection, and that's a "not yet", not a failure.
	 */
	async function on_error() {
		const wait = attempt < 20 ? await retry_after(src) : undefined;
		if (!wait) {
			building = false;
			error = "Fetch error.";
			return;
		}
		attempt++;
		building = true;
		error = undefined;
		clearTimeout(timer);
		timer = setTimeout(retry, wait * 1000);
	}
	function retry() {
		error = undefined;
		building = false;
		loaded = as !== "image";
		// Recreates the element so the browser refetches
		retry_n++;
	}
	onDestroy(() => clearTimeout(timer));
</script>

{#key retry_n}
	{#if as === "video"}
		<video
			controls
			preload="none"
			poster={video_poster}
			title={media?.name ?? ""}
			bind:this={player}
			{...rest}
		>
			<source src={src} on:error={on_error} />
			<track kind="captions" />
		</video>
	{:else if as === "audio"}
		<!-- What `<video>` gets from a poster, `<audio>` has to be given: the
		     waveform (or the file's own cover art) sits behind the controls. -->
		<div class="audio">
			<img alt={media?.name ?? ""} src={poster} loading="lazy" />
			<audio controls preload="none" title={media?.name ?? ""} src={src} on:error={on_error}>
			</audio>
		</div>
	{:else if as === "document"}
		<!-- Browsers render pdfs natively, which is exactly why the service has no
		     viewing default for one — serve the original and let them. -->
		<object data={src} type={media?.meta?.type} title={media?.name ?? ""}>
			<img alt={media?.name ?? ""} src={poster} loading="lazy" />
		</object>
	{:else}
		<img
			on:error={on_error}
			on:load={on_load}
			alt={media?.name ?? ""}
			src={src}
			{srcset}
			{sizes}
			loading="lazy"
			{...rest}
		/>
	{/if}
{/key}

{#if scrub && as === "video"}
	<Scrub {media} video={player} />
{/if}

{#if badge}
	<span class="badge">{badge}</span>
{/if}

{#if !loaded || error || building}
	<div class="full backdrop">
		{#if error}
			<button class="retry" on:click|stopPropagation={retry}>
				{error}<br />Click to retry
			</button>
		{:else if building}
			<span class="building">Building…</span>
		{:else}
			<svg
				width="38"
				height="38"
				viewBox="0 0 38 38"
				xmlns="http://www.w3.org/2000/svg"
				style="padding:10%"
			>
				<defs>
					<linearGradient x1="8.042%" y1="0%" x2="65.682%" y2="23.865%" id="a">
						<stop stop-color="#fff" stop-opacity="0" offset="0%" />
						<stop stop-color="#fff" stop-opacity=".631" offset="63.146%" />
						<stop stop-color="#fff" offset="100%" />
					</linearGradient>
				</defs>
				<g fill="none" fill-rule="evenodd">
					<g transform="translate(1 1)">
						<path
							d="M36 18c0-9.94-8.06-18-18-18"
							id="Oval-2"
							stroke="url(#a)"
							stroke-width="2"
						>
							<animateTransform
								attributeName="transform"
								type="rotate"
								from="0 18 18"
								to="360 18 18"
								dur="0.9s"
								repeatCount="indefinite"
							/>
						</path>
					</g>
				</g>
			</svg>
		{/if}
	</div>
{/if}

<style>
	img,
	video,
	object {
		object-fit: contain;
		width: 100%;
		height: 100%;
	}
	.audio {
		display: grid;
		grid-template-rows: 1fr auto;
		width: 100%;
		height: 100%;
		min-height: 0;
	}
	.audio img {
		min-height: 0;
	}
	.audio audio {
		width: 100%;
	}
	.badge {
		position: absolute;
		right: 4px;
		bottom: 4px;
		padding: 0 4px;
		font-size: 0.8em;
		font-weight: bold;
		color: #fff;
		background: #000a;
		border-radius: 3px;
		pointer-events: none;
	}
	.backdrop {
		backdrop-filter: blur(5px);
		background: #0004;
	}
	.retry,
	.building {
		background: none;
		border: none;
		color: #fff;
		font-weight: bold;
	}
	.retry {
		cursor: pointer;
	}
	.full,
	.full > * {
		width: 100%;
		height: 100%;
		position: absolute;
		left: 0;
		top: 0;
	}
</style>
