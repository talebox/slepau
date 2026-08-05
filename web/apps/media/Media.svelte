<script>
	import { make_query, query_from_uri } from "./store";

	export let {media, query="", ...rest} = $$props;
	$: is_video =
		!query_from_uri(query)?.type?.startsWith("image")
		&&
		media?.meta.type?.startsWith("video");

	let loaded = false;
	let error;
	let retry_n = 0;

	// Reset only when id or query actually changes; list refreshes hand us
	// fresh objects for the same media, and resetting `loaded` then would
	// show a spinner that never clears (no new `load` event fires)
	let last_key;
	$: key = `${media?.id}|${query}`;
	$: if (key !== last_key) {
		last_key = key;
		error = undefined;
		loaded = is_video;
	}

	function on_load() {
		loaded = true;
	}
	function on_error() {
		error = "Fetch error.";
	}
	function retry() {
		error = undefined;
		loaded = is_video;
		// Recreates the element so the browser refetches
		retry_n++;
	}
</script>

{#key retry_n}
	<!-- The poster's ss=1 (frame 0 of real video is routinely black) has to match
	     the pre-warmed key in the media DB's initial_versions, or the first
	     viewer waits on a second frame grab. -->
	{#if is_video}
		<video
			controls
			preload="none"
			poster="/media/media/{media.id}?type=image/webp&max=1000_2&ss=1"
			title={media?.name ?? ""}
			{...rest}
		>
			<source src="/media/media/{media.id}{make_query(query)}" />
			<track kind="captions" />
		</video>
	{:else}
		<img
			on:error={on_error}
			on:load={on_load}
			alt={media?.name ?? ""}
			src="/media/media/{media.id}{make_query(query)}"
			loading="lazy"
			{...rest}
		/>
	{/if}
{/key}

{#if !loaded || error}
	<div class="full backdrop">
		{#if error}
			<button class="retry" on:click|stopPropagation={retry}>
				{error}<br />Click to retry
			</button>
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
	video {
		object-fit: contain;
		width: 100%;
		height: 100%;
	}
	.backdrop {
		backdrop-filter: blur(5px);
		background: #0004;
	}
	.retry {
		cursor: pointer;
		background: none;
		border: none;
		color: #fff;
		font-weight: bold;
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
