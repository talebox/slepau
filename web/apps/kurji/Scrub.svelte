<!--
	Seek-bar hover previews, from the server-built storyboard sheet.

	One webp tiles a frame every N seconds (`?type=image/webp&sprite=160`), N
	derived from the duration, so a whole video's scrub previews are a single
	request. The sheet's own pixel size tells us the tile geometry — no agreement
	to keep in sync with the executor beyond the 10×10 grid.

	Building a sprite is a transform, so it needs an account: this is for the
	owner's own view. They mint the artifact by watching, exactly like a crop.
-->
<script>
	import { onDestroy } from "svelte";
	import { retry_after } from "@utils/network";
	import { duration_pretty, sprite_url, tile_at, SPRITE_COLS } from "@utils/media";

	export let media = undefined;
	/** The `<video>` to seek; bound by the parent. */
	export let video = undefined;

	$: id = media?.id;
	$: url = sprite_url(id);
	$: duration = media?.meta?.probe?.duration ?? 0;

	// The sheet describes its own geometry once it has loaded, which is one less
	// thing that can silently disagree with the executor
	let sheet_w = 0;
	let sheet_h = 0;
	let failed = false;
	let attempt = 0;
	let timer;
	let sheet_src = url;

	// Reset when we're pointed at another media
	let last_url;
	$: if (url !== last_url) {
		last_url = url;
		sheet_w = sheet_h = attempt = 0;
		failed = false;
		clearTimeout(timer);
		sheet_src = url;
	}

	$: tile_w = sheet_w / SPRITE_COLS;
	$: tile_h = sheet_h / SPRITE_COLS;
	$: ready = tile_w > 0 && tile_h > 0 && duration > 0;

	function on_load(e) {
		sheet_w = e.target.naturalWidth;
		sheet_h = e.target.naturalHeight;
	}
	async function on_error() {
		// A cold sheet decodes the whole video, so 202 is the normal answer here,
		// not the exception
		const wait = attempt < 10 ? await retry_after(url) : undefined;
		if (!wait) {
			failed = true;
			return;
		}
		attempt++;
		clearTimeout(timer);
		timer = setTimeout(() => {
			// Cache-bust so the browser actually refetches
			sheet_src = `${url}&_=${attempt}`;
		}, wait * 1000);
	}
	onDestroy(() => clearTimeout(timer));

	let bar;
	let at = null;

	function position(e) {
		const rect = bar.getBoundingClientRect();
		const fraction = Math.min(Math.max((e.clientX - rect.left) / rect.width, 0), 1);
		at = { x: fraction * rect.width, t: fraction * duration, width: rect.width };
	}
	function on_leave() {
		at = null;
	}
	function on_click(e) {
		position(e);
		if (video && at) video.currentTime = at.t;
	}

	$: tile = at && ready ? tile_at(at.t, duration) : undefined;
	// Keep the popup inside the strip
	$: left = at && ready ? Math.min(Math.max(at.x - tile_w / 2, 0), at.width - tile_w) : 0;
</script>

{#if url}
	<!-- Hidden, and the reason the sheet exists at all: loading it is what asks
	     the server to build one -->
	<img src={sheet_src} alt="" on:load={on_load} on:error={on_error} class="sheet" />
{/if}

{#if duration > 0 && !failed}
	<div
		class="bar"
		bind:this={bar}
		on:mousemove={position}
		on:mouseleave={on_leave}
		on:click={on_click}
		title="Hover to preview, click to seek"
	>
		{#if tile}
			<div
				class="preview"
				style="left:{left}px;width:{tile_w}px;height:{tile_h}px;
					background-image:url({sheet_src});
					background-size:{sheet_w}px {sheet_h}px;
					background-position:{-tile.col * tile_w}px {-tile.row * tile_h}px"
			>
				<span>{duration_pretty(at.t) ?? "0:00"}</span>
			</div>
		{:else}
			<span class="hint">{ready ? "" : "Building scrub previews…"}</span>
		{/if}
	</div>
{/if}

<style>
	.sheet {
		display: none;
	}
	.bar {
		position: relative;
		height: 18px;
		margin-top: 4px;
		cursor: pointer;
		background: var(--background-alt, #2224);
		border-radius: 3px;
		overflow: visible;
	}
	.preview {
		position: absolute;
		bottom: 22px;
		background-repeat: no-repeat;
		border: 1px solid var(--selection, #888);
		border-radius: 3px;
		pointer-events: none;
		box-shadow: 0 2px 8px #0008;
	}
	.preview span {
		position: absolute;
		bottom: 2px;
		right: 2px;
		padding: 0 3px;
		font-size: 0.75em;
		background: #000a;
		color: #fff;
		border-radius: 2px;
	}
	.hint {
		position: absolute;
		inset: 0;
		text-align: center;
		font-size: 0.75em;
		line-height: 18px;
		opacity: 0.7;
	}
</style>
