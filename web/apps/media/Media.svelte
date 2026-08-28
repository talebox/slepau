<script>
	import { onDestroy } from "svelte";
	import { retry_after, upgrade_eta } from "@utils/network";
	import { dims_of, duration_pretty, kind_of, probe_of, srcset_for } from "@utils/media";
	import { bytes_to_pretty } from "@utils/utils";
	import { FAMILIES, family_of } from "./file_icons";
	import { make_query, query_from_uri } from "./store";
	import Scrub from "./Scrub.svelte";

	export let {
		media,
		query = "",
		/** `sizes` for the `srcset` the probe lets us build honestly */
		sizes = undefined,
		/** Owner-side scrub previews (building a sprite needs an account) */
		scrub = false,
		/** Grid mode: render the pre-warmed thumb but overlay kind scent
		 * (duration/play/filename), and a text tile for binaries. Details
		 * passes no `grid` and gets the real player, untouched. */
		grid = false,
		...rest
	} = $$props;

	$: q = query_from_uri(query) ?? {};
	// A request *for* an image is an image, whatever the source is: that's how
	// video posters, pdf pages and audio waveforms all land in the same grid
	$: wants_image = q.type?.startsWith("image") ?? false;
	$: kind = kind_of(media);
	// A binary has nothing to show either way — grid mode always gets the
	// text tile, whether the request wanted an image (a cell's thumb) or the
	// file itself (the stage): both would only be a broken element.
	$: as = grid && kind === "unknown"
		? "binary"
		: wants_image
			? "image"
			: kind === "video"
				? "video"
				: kind === "audio"
					? "audio"
					: kind === "document"
						? "document"
						: "image";
	// A binary has no pre-warmed thumb; the grid shows a text tile instead of
	// a broken <img>. The label is the mime's subtype (zip, x-gzip, …), with
	// the unreadable ones (`octet-stream`, empty) collapsed to "binary".
	$: kind_label =
		media?.meta?.type?.split("/").pop()?.split("+")[0]?.replace(
			"octet-stream",
			"binary",
		) || "file";
	// The tile's family icon: one hue and one mark per family (see file_icons),
	// so a shelf of binaries reads at a glance. Light chroma, hue does the work.
	$: family = FAMILIES[family_of(media?.meta?.type, media?.name)];
	$: family_tint = family.hue != null ? `color: oklch(0.68 0.14 ${family.hue})` : "";
	$: pages = probe_of(media)?.pages;
	// Past 1:2 vertical this is almost never a photo — it's a scroll capture,
	// and its middle is a random slab. The top is the part that means something.
	$: dims = dims_of(media);
	$: crop_top = grid && !!dims && dims[0] / dims[1] < 0.5;
	// A tiny source blown up to tile size is mush, and its smallness is itself
	// a property worth seeing: it sits at its own size on a card instead.
	$: tiny = grid && !!dims && dims[0] < 300 && dims[1] < 300;
	// Page count made physical: the cover sits on a stack of sheets peeking
	// out diagonally, one step per layer and log₂(pages) deep — a 142-page
	// manual should *look* thick. One box-shadow, alternating paper-edge and
	// shadow lines, plus a soft drop underneath for the depth.
	$: edge =
		grid && kind === "document" && pages > 1
			? Math.min(10, Math.round(2 + Math.log2(pages)))
			: 0;
	$: stack_style = edge
		? `width: calc(100% - ${edge}px); height: calc(100% - ${edge}px); box-shadow: ${Array.from(
				{ length: edge },
				(_, i) => `${i + 1}px ${i + 1}px 0 ${i % 2 ? "#8888" : "#dddd"}`,
			).join(", ")}, ${edge}px ${edge}px 5px #0007;`
		: "";

	$: src = `/media/media/${media?.id}${make_query(query)}`;
	$: srcset = wants_image ? srcset_for(media?.id, media, q) : undefined;
	// A document's first page is a pre-warmed image (`max=500_2`), so the
	// stage can show it without ever loading the PDF viewer — which renders
	// every page and is jank each time ←/→ lands on one.
	$: doc_q = { type: "image/webp", max: "2000_2" };
	$: doc_src = `/media/media/${media?.id}?type=image/webp&max=2000_2`;
	$: doc_srcset = srcset_for(media?.id, media, doc_q);
	$: duration = probe_of(media)?.duration;
	// A length is worth showing where the element can't: on a poster, not next to
	// a player's own controls
	$: badge = as === "image" && duration_pretty(duration);
	// Same idea for a document: the page count is the poster's one honest hint
	$: pages_badge = grid && kind === "document" && pages > 1 && `${pages} pages`;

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
	/** A document shows its first page until you ask for the reader */
	let doc_opened = false;
	// A skeleton is calm; a spinner is a claim that this is taking a while.
	// Only make the claim once it's true — a cached thumb landing in a frame
	// or two never earns one.
	let slow = false;
	let slow_timer;
	const SLOW_MS = 400;

	/**
	 * What the <video> branch actually renders. A media element ignores
	 * <source> swaps after load, so a new id/query must recreate it — but
	 * tearing it down before the new poster is cached flashes black. Same
	 * move as check_upgrade: warm the cache first, the old frame stays up
	 * the whole time, and the swap lands on ready bytes.
	 */
	let vid;
	let vid_stamp = 0;
	function swap_video(warm) {
		const next = { key, src, poster: video_poster, name: media?.name ?? "" };
		const stamp = ++vid_stamp;
		if (!warm) {
			// Nothing on stage to hold — mount straight away.
			vid = next;
			return;
		}
		fetch(next.poster)
			.catch(() => {})
			.finally(() => {
				if (stamp === vid_stamp) vid = next;
			});
	}

	// Reset only when id or query actually changes; list refreshes hand us
	// fresh objects for the same media, and resetting `loaded` then would
	// show a spinner that never clears (no new `load` event fires)
	let last_key;
	let last_as;
	$: key = `${media?.id}|${query}`;
	$: if (key !== last_key) {
		const was = last_as;
		last_key = key;
		last_as = as;
		error = undefined;
		building = false;
		attempt = 0;
		clearTimeout(timer);
		clearTimeout(upgrade_timer);
		upgrades = 0;
		// An image walking to an image keeps its element (only `retry_n` keys
		// it below), so the old pixels stay up until the new ones decode —
		// resetting `loaded` here would flash the opaque placeholder over them.
		if (!(as === "image" && was === "image")) loaded = as !== "image";
		doc_opened = false;
		if (as === "video") swap_video(was === "video");
		else vid = undefined;
	}

	$: watch_slow(loaded, building, error);
	function watch_slow(loaded) {
		clearTimeout(slow_timer);
		if (loaded) {
			slow = false;
			return;
		}
		slow_timer = setTimeout(() => (slow = true), SLOW_MS);
	}

	function on_load(e) {
		loaded = true;
		building = false;
		// Grid thumbs are the pre-warmed rungs themselves — a HEAD per cell
		// would be a hundred pointless round trips. The stage is one element.
		const url = e?.target?.currentSrc || e?.target?.src;
		if (!grid && url) check_upgrade(url);
	}
	/**
	 * A cached image is `complete` the moment the element exists, and its
	 * `load` still only fires a frame later — long enough to flash a
	 * placeholder over every cell a facet switch creates. Ask instead.
	 */
	function settled(node) {
		if (node.complete && node.naturalWidth) on_load({ target: node });
	}
	/**
	 * The bytes on screen may be a stand-in — a smaller rung the service
	 * handed out while the real one builds (`x-upgrade-eta`). Wait out the
	 * build, warm the cache with the real thing, and only then recreate the
	 * element: the old frame stays up the whole time, so the upgrade is a
	 * swap, not a flash. Capped so a build that keeps failing can't turn
	 * into a polling loop.
	 */
	let upgrades = 0;
	let upgrade_timer;
	async function check_upgrade(url) {
		if (upgrades >= 3) return;
		const wait = await upgrade_eta(url);
		if (!wait) return;
		clearTimeout(upgrade_timer);
		upgrade_timer = setTimeout(async () => {
			upgrades++;
			try {
				const r = await fetch(url, { cache: "reload" });
				if (!r.ok) return;
				// Still a stand-in? Look again — recreating now would refetch
				// the same rung for nothing.
				if (r.headers.has("x-upgrade-eta")) return check_upgrade(url);
			} catch {
				return;
			}
			retry_n++;
		}, wait * 1000);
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
			error = true;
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
		doc_opened = false;
		// Recreates the element so the browser refetches
		retry_n++;
	}
	onDestroy(() => {
		clearTimeout(timer);
		clearTimeout(slow_timer);
		clearTimeout(upgrade_timer);
	});
</script>

{#if as === "video"}
	<!-- Keyed on the `vid` snapshot, not the live values: a media element
	     ignores changes to its <source> children after load, so a new
	     id/query must *recreate* the player — and `vid` only advances once
	     the new poster is warm, so the old frame holds until the swap. -->
	{#if vid}
		{#key `${vid.key}#${retry_n}`}
			<video
				controls
				preload="none"
				poster={vid.poster}
				title={vid.name}
				bind:this={player}
				{...rest}
			>
				<source src={vid.src} on:error={on_error} />
				<track kind="captions" />
			</video>
		{/key}
	{/if}
{:else if as === "audio"}
	{#key `${key}#${retry_n}`}
		<!-- What `<video>` gets from a poster, `<audio>` has to be given: the
		     waveform (or the file's own cover art) sits behind the controls. -->
		<div class="audio">
			<img alt={media?.name ?? ""} src={poster} loading="lazy" />
			<audio controls preload="none" title={media?.name ?? ""} src={src} on:error={on_error}>
			</audio>
		</div>
	{/key}
{:else if as === "document"}
	{#key `${key}#${retry_n}`}
		{#if doc_opened}
			<!-- The native reader, on demand only: it renders every page, so it's
			     not something to spring on each ←/→ landing. -->
			<object data={src} type={media?.meta?.type} title={media?.name ?? ""}>
				<img alt={media?.name ?? ""} src={poster} loading="lazy" />
			</object>
		{:else}
			<!-- First page as a still, from the pre-warmed thumb up the image
			     ladder. Cheap to show, and the button below is the only thing
			     that ever wakes the reader. -->
			<button
				class="doc-open"
				title="Open document"
				on:click|stopPropagation={() => (doc_opened = true)}
			>
				<img
					use:settled
					on:error={on_error}
					on:load={on_load}
					class="fade"
					class:shown={loaded}
					alt={media?.name ?? ""}
					src={doc_src}
					srcset={doc_srcset}
					sizes="100vw"
					loading="lazy"
				/>
				<span class="doc-pill">Open document</span>
			</button>
		{/if}
	{/key}
{:else if as === "binary"}
	<div class="binary">
		<svg
			class="file-icon"
			style={family_tint}
			viewBox="0 0 24 24"
			fill="none"
			stroke="currentColor"
			stroke-width="1.5"
			stroke-linecap="round"
			stroke-linejoin="round"
		>
			<path d="M14 3v4a1 1 0 0 0 1 1h4" />
			<path
				d="M17 21H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h7l5 5v11a2 2 0 0 1-2 2z"
			/>
			{#each family.glyph as d}
				<path {d} />
			{/each}
		</svg>
		<span class="name">{media?.name || "untitled"}</span>
		<span class="meta-line">
			<span class="chip">{kind_label}</span>
			<span class="size">{bytes_to_pretty(media?.meta?.size)}</span>
		</span>
	</div>
{:else}
	<!-- Keyed on `retry_n` alone: a live <img> keeps its old pixels through
	     an src/srcset swap, so walking ids never flashes the placeholder.
	     The retry and upgrade paths still recreate it to force a refetch. -->
	{#key retry_n}
		<img
			use:settled
			on:error={on_error}
			on:load={on_load}
			class="fade"
			class:shown={loaded}
			class:cover={grid}
			class:crop-top={crop_top}
			class:tiny={tiny}
			style={stack_style}
			alt={media?.name ?? ""}
			src={src}
			{srcset}
			{sizes}
			loading="lazy"
			{...rest}
		/>
	{/key}
{/if}

{#if scrub && as === "video"}
	<Scrub {media} video={player} />
{/if}

	{#if badge}
		<span class="badge">{badge}</span>
	{/if}

	{#if grid}
		{#if kind === "audio" || kind === "video"}
			<span class="play-glyph" aria-hidden="true">▶</span>
		{:else if kind === "document"}
			<!-- On the cover, not the cell: the stack peeks out clean behind them -->
			<span class="filename" style={edge ? `right: ${edge}px; bottom: ${edge}px;` : ""}
				>{media?.name}</span
			>
		{/if}
		{#if pages_badge}
			<span class="pages-badge" style={edge ? `right: ${4 + edge}px;` : ""}
				>{pages_badge}</span
			>
		{/if}
	{/if}

<!-- Nothing is loading over the picture: the placeholder *is* the tile until
     there's something to show. Opaque (an unloaded <img> would otherwise
     leak its alt text through), theme-coloured, and quiet — a slow sweep,
     and a spinner only once slow is honest. -->
{#if !loaded || error || building}
	<div class="place" class:sweep={!error}>
		{#if error}
			<button class="hint retry" on:click|stopPropagation={retry}>
				Couldn't load — retry
			</button>
		{:else if building}
			<span class="hint">Building…</span>
		{:else if slow}
			<span class="ring" aria-hidden="true"></span>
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
	.doc-open {
		position: relative;
		display: block;
		width: 100%;
		height: 100%;
		padding: 0;
		margin: 0;
		border: none;
		background: none;
		cursor: pointer;
		color: #fff;
	}
	.doc-open img {
		object-fit: contain;
		width: 100%;
		height: 100%;
	}
	.doc-pill {
		position: absolute;
		left: 50%;
		bottom: 16px;
		transform: translateX(-50%);
		padding: 6px 14px;
		background: #000a;
		border-radius: 999px;
		font-size: 0.9em;
		white-space: nowrap;
		pointer-events: none;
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
	/* Top corner: the bottom belongs to the filename strip and duration */
	.pages-badge {
		position: absolute;
		right: 4px;
		top: 4px;
		padding: 0 4px;
		font-size: 0.8em;
		font-weight: bold;
		color: #fff;
		background: #000a;
		border-radius: 3px;
		pointer-events: none;
	}
	/* Grid tiles are shaped to the media (clamped), so cover only ever crops
	   past the clamp — the stage keeps contain. */
	img.cover {
		object-fit: cover;
	}
	img.cover.crop-top {
		object-position: 50% 0;
	}
	/* Never upscaled: shown at its own size, on a card */
	img.cover.tiny {
		object-fit: scale-down;
		padding: 12px;
		background: var(--background-alt);
	}
	img.fade {
		transition: opacity 0.25s ease;
	}
	img.fade:not(.shown) {
		opacity: 0;
	}
	/* `--place-bg`/`--place-fg` let a host pick the placeholder's key: the
	   grid takes the page's, the lightbox's black stage its own. */
	.place {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		overflow: hidden;
		color: var(--place-fg, var(--text-muted));
		background: var(--place-bg, var(--background));
	}
	.place.sweep::before {
		content: "";
		position: absolute;
		inset: 0;
		background: linear-gradient(
			105deg,
			transparent 30%,
			currentColor 50%,
			transparent 70%
		);
		opacity: 0.18;
		transform: translateX(-100%);
		animation: sweep 1.6s ease-in-out infinite;
	}
	@keyframes sweep {
		to {
			transform: translateX(100%);
		}
	}
	.hint {
		position: relative;
		max-width: 90%;
		background: none;
		border: none;
		padding: 0;
		font-size: 0.85em;
		text-align: center;
		color: inherit;
	}
	.retry {
		cursor: pointer;
		text-decoration: underline;
	}
	.retry:hover {
		filter: brightness(1.4);
	}
	.ring {
		position: relative;
		width: 22px;
		height: 22px;
		opacity: 0.7;
		border: 2px solid currentColor;
		border-top-color: transparent;
		border-radius: 50%;
		animation: spin 0.8s linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.place.sweep::before {
			animation: none;
			opacity: 0;
		}
		img.fade {
			transition: none;
		}
	}
	.binary {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		align-items: center;
		justify-content: center;
		gap: 8px;
		padding: 16px;
		text-align: center;
		background: var(--background-alt);
		border: 1px solid var(--border);
		color: var(--text-main);
	}
	.binary .file-icon {
		width: 40px;
		height: 40px;
		color: var(--text-muted);
		flex-shrink: 0;
	}
	.binary .name {
		font-size: 0.95em;
		color: var(--text-bright);
		word-break: break-word;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.binary .meta-line {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 0.8em;
		color: var(--text-muted);
	}
	.binary .chip {
		padding: 1px 6px;
		border-radius: 3px;
		background: var(--background);
		text-transform: uppercase;
		letter-spacing: 0.04em;
		font-size: 0.85em;
	}
	.binary .size {
		white-space: nowrap;
	}
	.play-glyph {
		position: absolute;
		left: 50%;
		top: 50%;
		transform: translate(-50%, -50%);
		display: flex;
		align-items: center;
		justify-content: center;
		width: 48px;
		height: 48px;
		border-radius: 50%;
		background: #000a;
		color: #fff;
		font-size: 1.4em;
		pointer-events: none;
	}
	.filename {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		padding: 4px 6px;
		font-size: 0.8em;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: #fff;
		background: #000a;
		pointer-events: none;
	}
</style>
