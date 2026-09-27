<script>
	/**
	 * A message's files, the way a chat draws them rather than a file list:
	 * one picture **is** the message, several collapse into one collage, a
	 * video is its own frame with a play mark, an audio is a strip, and
	 * anything else is a card. The chip shape is what a *composer* wants — it
	 * was never what a transcript wanted (`docs/tavla.md`, "Media in a
	 * message").
	 *
	 * **The kind is the record's** (`lib/kinds.js`: one `HEAD` per id, cached),
	 * so a gif animates and a pdf is a card without either asking the name.
	 * Until the box answers — and where it can't — the reading falls back to
	 * the uploader's extension, and a picture that refuses to render falls
	 * back to a card: a band is never a broken image.
	 *
	 * Tapping a picture or a video opens kurji's own deep screen over the chat
	 * (`../kurji/stage.js` — one stage, and ←/→ walks the album this message is;
	 * the lightbox lives with its data, `docs/ui/plan.md` §3). A card is a link
	 * to the record, because a pdf's reader is the browser, not us.
	 */
	import { OUTLINE } from "../kurji/file_icons.js"
	import { bytes_to_pretty } from "@utils/utils"
	import { duration_pretty, poster_q, VIDEO_POSTER_Q, VIDEO_STAGE_Q } from "@utils/media"
	import { band_url, media_url, raw_url, thumb_url } from "./lib/media.js"
	import { kinds } from "./lib/kinds.js"
	import { animates, band_of, card_line, card_of, collage_of, shape_of } from "./lib/media_band.js"

	/** A message's files — the box's view shape (`{id, name, url}`), or the
	 *  composer's tray shape while a ghost is still on its way. */
	export let files = []

	const key_of = (file) => file.key ?? file.id ?? file.name

	// The door hands over both halves (`kinds.want` asks, `kinds.kinds$` is the
	// cache); Svelte's `$` reads a store *variable*, so the cache is named here
	// and `$kinds$` below is the subscription every message's band reads its
	// shape from.
	const kinds$ = kinds.kinds$

	// Every id is asked of the box once, however many messages carry it.
	$: for (const file of files || []) kinds.want(file.id)

	$: known = (file) => $kinds$[file?.id]
	$: band = band_of(files || [], $kinds$)

	// A poster the box couldn't serve drops the picture and keeps the name
	// (`FileChips`' own guarantee, kept where the pictures went): the record is
	// still a record, and its card still links to it.
	let broken = []
	const no_picture = (e) => (broken = [...broken, e.currentTarget.dataset.file])

	/** One prepared tile per picture/video, in the message's own order. */
	$: tiles = band.tiles
		.filter((file) => !broken.includes(file.id))
		.map((file) => ({ file, key: key_of(file), shape: shape_of(file, known(file)) }))
	/** WhatsApp's collapse: a wide tile on top, the rest under it, `+N` on the last. */
	$: collage = collage_of(tiles)

	/** The rows under the pictures: audio strips, and every card — the files
	 *  that never were pictures, and the ones whose poster didn't come. */
	$: rows = [...band.others, ...band.tiles.filter((file) => broken.includes(file.id))].map(
		(file) => ({
			file,
			key: key_of(file),
			shape: shape_of(file, known(file)),
			card: card_of(file, known(file), bytes_to_pretty),
		})
	)

	// An audio's length, off the element already loading the bytes: the probe
	// holds the same number, and asking the box for a second copy of it to put
	// a few characters on screen is not worth a door.
	let lengths = {}
	const measured = (id) => (e) => {
		const d = e.currentTarget.duration
		if (d > 0) lengths = { ...lengths, [id]: d }
	}

	/** What a tile's picture asks for: the record's own animation, a video's
	 *  pre-warmed still, or a rung on the picture ladder — never the raw bytes
	 *  of a still, which is a whole file down a chat's throat. */
	function src_of(file, big) {
		const kind = known(file)
		const url = media_url(file.id)
		if (shape_of(file, kind) === "video")
			return `${url}?${big ? VIDEO_STAGE_Q : VIDEO_POSTER_Q}`
		if (animates(kind)) return raw_url(url)
		// Nothing answered yet: `poster_q`'s key for a record we can't inspect is
		// the one ask that resolves for every kind and is pre-warmed for each
		// (`@utils/media`) — the tile's own today, one rung up once the box has
		// said what this is.
		if (!kind || kind.failed) return `${url}?${poster_q({ id: file.id })}`
		return big ? band_url(url) : thumb_url(url)
	}

	// ── the deep screen ───────────────────────────────────────────────
	// Kurji's lightbox, lazily: a chat that never taps a picture never loads
	// it, and one that does gets the room's own stage with this message's
	// album in the walk.
	let Stage = null
	let viewing = null
	$: album = band.tiles.map((file) => file.id)

	async function open(id) {
		if (!Stage) {
			try {
				Stage = (await import("../kurji/stage.js")).Stage
			} catch {
				// No stage to open: the tap leaves the band as it was rather
				// than pretending something happened.
				return
			}
		}
		viewing = id
	}
</script>

{#if files?.length}
	<div class="media">
		{#if collage.top}
			{#if !collage.rest.length}
				<!-- One picture is the message: its own aspect, fitted to the band. -->
				<button class="tile one" aria-label={collage.top.file.name} on:click={() => open(collage.top.file.id)}>
					<img src={src_of(collage.top.file, true)} alt="" data-file={collage.top.file.id} on:error={no_picture} />
					{#if collage.top.shape === "video"}<span class="play" />{/if}
				</button>
			{:else}
				<div class="collage cols{collage.rest.length}">
					<button class="tile top" aria-label={collage.top.file.name} on:click={() => open(collage.top.file.id)}>
						<img src={src_of(collage.top.file, true)} alt="" data-file={collage.top.file.id} loading="lazy" on:error={no_picture} />
						{#if collage.top.shape === "video"}<span class="play" />{/if}
					</button>
					{#each collage.rest as tile, i (tile.key)}
						<button class="tile" aria-label={tile.file.name} on:click={() => open(tile.file.id)}>
							<img src={src_of(tile.file, false)} alt="" data-file={tile.file.id} loading="lazy" on:error={no_picture} />
							{#if tile.shape === "video"}<span class="play" />{/if}
							{#if i === collage.rest.length - 1 && collage.more > 0}
								<!-- What didn't fit is not a row: it is a number on the last
								     tile, and the walk behind it holds the rest. -->
								<span class="more">+{collage.more}</span>
							{/if}
						</button>
					{/each}
				</div>
			{/if}
		{/if}

		{#each rows as row (row.key)}
			{#if row.shape === "audio"}
				<div class="audio">
					<div class="strip">
						<span class="strip-name">{row.file.name}</span>
						{#if lengths[row.file.id]}
							<span class="strip-time">{duration_pretty(lengths[row.file.id])}</span>
						{/if}
					</div>
					<audio
						controls
						preload="metadata"
						src={row.file.url}
						title={row.file.name}
						on:loadedmetadata={measured(row.file.id)}
					/>
				</div>
			{:else}
				<!-- A file whose kind no element can show: its family's own icon,
				     its name, and the facts the record answered with. -->
				<a class="card" href={row.file.url} target="_blank" rel="noreferrer" title={row.file.name}>
					<svg
						class="icon"
						style={row.card.icon.hue != null ? `color: oklch(0.68 0.14 ${row.card.icon.hue})` : ""}
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="1.5"
						stroke-linecap="round"
						stroke-linejoin="round"
						aria-hidden="true"
					>
						{#each OUTLINE as d}<path {d} />{/each}
						{#each row.card.icon.glyph as d}<path {d} />{/each}
					</svg>
					<span class="card-body">
						<span class="card-name">{row.file.name}</span>
						<span class="card-facts">{card_line(row.card)}</span>
					</span>
				</a>
			{/if}
		{/each}
	</div>
{/if}

<style>
	/* The band: one message's media, stacked. The parent owns its width (a
	   user's block is capped like their bubble, an assistant's runs the column). */
	.media {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}

	/* One picture is the message: no crop, no fixed shape — its own aspect,
	   fitted to the band. A portrait taller than the cap comes back narrower
	   instead of being cut. */
	.tile.one {
		align-self: flex-start;
		max-width: 100%;
		background: none;
		border: 0;
		padding: 0;
		cursor: pointer;
		line-height: 0;
	}
	.tile.one img {
		display: block;
		max-width: 100%;
		max-height: 22rem;
		width: auto;
		height: auto;
		border-radius: 0.4rem;
	}

	/* An album is *one* band however many pictures it holds: the wide tile on
	   top, the rest under it, every tile cropped to its cell so the block keeps
	   one shape. Six columns so two rest tiles split 3/3 and three split 2/2/2. */
	.collage {
		display: grid;
		grid-template-columns: repeat(6, 1fr);
		gap: 2px;
		width: 100%;
		overflow: hidden;
		border-radius: 0.4rem;
	}
	.tile {
		position: relative;
		display: block;
		grid-column: span 6;
		border: 0;
		padding: 0;
		background: none;
		cursor: pointer;
		line-height: 0;
		overflow: hidden;
	}
	.tile.top {
		aspect-ratio: 16 / 9;
	}
	.cols1 .tile:not(.top) {
		aspect-ratio: 16 / 9;
	}
	.cols2 .tile:not(.top) {
		grid-column: span 3;
		aspect-ratio: 1 / 1;
	}
	.cols3 .tile:not(.top) {
		grid-column: span 2;
		aspect-ratio: 1 / 1;
	}
	.tile img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}

	/* A video's only affordance is the mark: its still is a frame grab, and the
	   tap is what plays it (in kurji's viewer, where a video belongs). */
	.play {
		position: absolute;
		inset: 0;
		margin: auto;
		width: 2.6rem;
		height: 2.6rem;
		border-radius: 50%;
		background: rgba(0, 0, 0, 0.45) no-repeat center / 1.1rem 1.1rem
			url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='%23fff'%3E%3Cpath d='M8 5.5v13l11-6.5z'/%3E%3C/svg%3E");
	}

	/* The count of what the collage couldn't show, on the last tile. */
	.more {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		background: rgba(0, 0, 0, 0.42);
		color: #fff;
		font-size: 1.1rem;
		line-height: 1;
	}

	/* Audio: the player and the name (and the length once the bytes arrived). */
	.audio {
		display: flex;
		flex-direction: column;
		gap: 0.25rem;
		min-width: 0;
		padding: 0.4rem 0.5rem;
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		background: var(--background-alt, #1a242f);
	}
	.strip {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
		min-width: 0;
		font-size: 0.85rem;
	}
	.strip-name {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.strip-time {
		margin-left: auto;
		opacity: 0.65;
		font-variant-numeric: tabular-nums;
	}
	.audio audio {
		display: block;
		width: 100%;
		height: 2rem;
	}

	/* A card: the family's icon, the name, the facts. What the chip would have
	   been had the chip not been used for pictures too. */
	.card {
		display: inline-flex;
		align-items: center;
		gap: 0.5rem;
		max-width: 100%;
		padding: 0.4rem 0.6rem;
		border: 1px solid var(--border, #526980);
		border-radius: 0.4rem;
		background: var(--background-alt, #1a242f);
		color: inherit;
		text-decoration: none;
	}
	.card:hover .card-name {
		text-decoration: underline;
	}
	.icon {
		flex-shrink: 0;
		width: 1.9rem;
		height: 1.9rem;
	}
	.card-body {
		display: flex;
		flex-direction: column;
		gap: 0.1rem;
		min-width: 0;
	}
	.card-name {
		font-size: 0.9rem;
		line-height: 1.25;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.card-facts {
		font-size: 0.75rem;
		opacity: 0.65;
	}
</style>

{#if viewing && Stage}
	<!-- kurji's lightbox, over the chat: the machine takes its berth and the
	     album walks with ←/→ (`Details.svelte`). -->
	<svelte:component
		this={Stage}
		list={album}
		id={viewing}
		on_walk={(next) => (viewing = next)}
		on_close={() => (viewing = null)}
	/>
{/if}
