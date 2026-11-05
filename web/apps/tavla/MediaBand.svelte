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
	 * the uploader's extension, and a picture whose rung refuses falls back to
	 * **the record's own bytes** (`?raw=true`) and only then to a card: a band is
	 * never a broken image, and a name is the last word rather than the first.
	 *
	 * **Tapping a picture opens kurji's own deep screen** over the chat, with this
	 * message's own records as the walk — and the tap is not this file's
	 * (`lib/open_pictures.js`, `use:`d by the message itself, so a picture she
	 * wrote into her words and a call's picture in the ledger open the same
	 * way). **The band's other doors open that same walk**: a sound's strip and
	 * a card's link stand in the album too, so a message of pictures, sounds and
	 * a pdf is one album (below, `open_plain`/`open_media`).
	 */
	import { OUTLINE } from "../kurji/file_icons.js"
	import Player from "@comps/Player.svelte"
	import { app_base } from "@utils/base"
	import { bytes_to_pretty } from "@utils/utils"
	import { poster_q, VIDEO_POSTER_Q, VIDEO_STAGE_Q } from "@utils/media"
	import { band_url, media_url, raw_url, record_id, thumb_url } from "./lib/media.js"
	// `media_url` is this app's own record route builder (above); this is the
	// *element's* spelling of it — the core's loopback origin (`@utils/origin`),
	// which serves the same path with real HTTP instead of the scheme door's
	// buffered whole-body answer. Aliased, because both names are true.
	import { media_url as media_at } from "@utils/origin"
	import { kinds, dims_of } from "./lib/kinds.js"
	import {
		album_ids,
		after_refusal,
		animates,
		band_of,
		card_line,
		card_of,
		collage_of,
		shape_of,
	} from "./lib/media_band.js"
	import { remember, reserve_style, size_of, width_style } from "./lib/sizes.js"
	import { current_id } from "./store/views.js"
	import { room_href } from "./lib/link.js"
	import { load_stage, open_stage } from "./lib/gallery.js"
	import { can, mark, run } from "../../common/utils/expand.js"

	/** Tavla's own route space, for the transport's second affordance: the chat
	 *  this record was sent in — the one place a tap can go that keeps the sound
	 *  (a `/kurji/<id>` record page is a standalone door and a full page load). */
	const BASE = app_base("tavla")

	/** A message's files — the box's view shape (`{id, name, url}`), or the
	 *  composer's tray shape while a ghost is still on its way. */
	export let files = []

	/** The one tap that opens a record's deep screen from a card (a sound's strip
	 *  has its own, `open_plain`, because a transport opens plainly). Pictures go
	 *  through the message's own `lib/open_pictures.js`. **This door opens the
	 *  message's walk at the record, never a list of one** (`walk`): what a hand
	 *  lands on says where the stage starts, not how far it may go. It marks the
	 *  touched element and lets the viewer's stage take the same
	 *  `view-transition-name`, so a card grows into the stage instead of cutting
	 *  (`@utils/expand`). */
	async function open_media(file, el) {
		if (!file?.id) return;
		// No `startViewTransition` (or reduced motion): today's open, now.
		if (!can()) return open_stage(walk, file.id);
		mark(el);
		await run(async () => {
			await load_stage();
			open_stage(walk, file.id);
		});
	}

	/** **A sound opens plainly; a picture grows** (owner, 2026-11-02: *make the
	 *  strip of the sound on the chat not grow from the right*). What a picture's
	 *  open buys is `expand`'s view transition — the tile's box becomes the
	 *  stage, so the media is not a cut. A strip has no picture to carry and its
	 *  box has nothing in common with the stage's, so all the morph could do is
	 *  slide the stage out of wherever the strip happened to stand — on a
	 *  right-aligned row, in from the right. A transport is a door, not a
	 *  thumbnail: it opens at once. **The walk is the message's**, so the sound
	 *  the hand pressed is where the album starts, not the album's whole extent
	 *  (`walk`). */
	const open_plain = (file) => {
		if (file?.id) open_stage(walk, file.id);
	};

	const key_of = (file) => file.key ?? file.id ?? file.name

	// The door hands over both halves (`kinds.want` asks, `kinds.kinds$` is the
	// cache); Svelte's `$` reads a store *variable*, so the cache is named here
	// and `$kinds$` below is the subscription every message's band reads its
	// shape from.
	const kinds$ = kinds.kinds$

	// Every id is asked of the box once, however many messages carry it.
	$: for (const file of files || []) kinds.want(file.id)

	$: known = (file) => $kinds$[file?.id]
	// **The device's own memory of a record's shape** (`lib/sizes.js`): proof of a
	// picture before the box answers — a size is only ever learned from an `<img>`
	// that drew. It is what lets a first open after a page load draw the album
	// rather than three cards.
	$: sized = (file) => size_of(file.id) !== null
	$: band = band_of(files || [], $kinds$, sized)

	/** **The album this band declares to the walk** (`lib/media_band.js::album_ids`):
	 *  every record the message sent — the collage's pictures (whether or not it
	 *  had room to draw them) and then the rows under it: its sounds and any
	 *  card that is a record — in the message's own order. One album whatever
	 *  the kinds, so ←/→ walks a picture onto a sound and back, in the order the
	 *  message reads. `lib/open_pictures.js` reads it back at a tap (so a `+N`
	 *  is not where the walk ends — the owner's ask, 2026-10-09: *I should be
	 *  able to scroll through all of them, even if they're hidden behind a +6*),
	 *  and the band's own doors below hand it to the stage with the id the hand
	 *  pressed. The tiles and rows themselves are a *view* of this list, not the
	 *  list. */
	$: album = album_ids(band)
	/** The same declaration as the walk takes it (`lib/gallery.js::open_stage`'s
	 *  `list`, record ids in order) — `data-album` is one string for the DOM. */
	$: walk = album.split(" ").filter(Boolean)

	// **A picture's name is the last word, not the first.** A tile's `src` is a
	// *derived* version of the record (`thumb_url`/`band_url`), and a version the
	// box's planner could not build says nothing about the record: its own bytes
	// (`?raw=true`) are the ask the box answers for every record it holds. So a
	// refusal climbs `rung → raw → name`, once each (`lib/media_band.js::
	// after_refusal`), and a card stands only where both asks said no. The raw
	// step fires **only on a refusal** — never on the path a picture normally
	// takes — so a fill's fetch count does not move (`e2e/pixels/jank.mjs`).
	let stages = {}
	/** Is there a second ask behind this tile's rung? A picture's rung is a
	 *  *version* of the record; a video's still and a gif's own bytes are the only
	 *  ask of their kind (a clip's own bytes are not a picture). */
	const has_raw = (file) => {
		const kind = known(file)
		return shape_of(file, kind, sized(file)) === "picture" && !animates(kind)
	}
	/** **A stale `error` is not an error.** The tile's `src` changes under the
	 *  element — the kind door's answer re-points it a rung up (`picture_of`), a
	 *  page fill re-slices the window (`e2e/pixels/jank.mjs`) — and a *cancelled*
	 *  load fires `error` on the element it was asked for (a hard scroll's aborts,
	 *  the phone's own `NS_BINDING_ABORTED`). So the event is only about this file
	 *  while the element is still on the page *and* still asking what the tile
	 *  would ask for now — which is a real test because each picture is keyed by
	 *  the url it asks for (`{#key src_of(…)}`, in the markup): a re-pointed tile
	 *  is a *new* element, and the one whose load was dropped is off the page. */
	const no_picture = (e) => {
		const el = e.currentTarget
		const id = el.dataset.file
		const file = (files || []).find((f) => f.id === id)
		if (!file) return
		const next = after_refusal(stages[id], {
			stale:
				!el.isConnected ||
				![src_of(file, true), src_of(file, false)].includes(el.getAttribute("src")),
			fallback: has_raw(file),
		})
		if (next) stages = { ...stages, [id]: next }
	}
	/** Both asks refused: the name's turn (its card, in `rows` below). */
	const named = (file) => stages[file.id] === "name"

	// **A picture's box before its bytes land**: the shape the box itself
	// answered for the record (`lib/kinds.js`, one `HEAD` cached by id), and —
	// where it answered nothing — the shape this device last measured it in
	// (`lib/sizes.js`), so a band reserves instead of collapsing to nothing
	// and dragging the column under it. A tile whose shape **neither** has said
	// is not drawn at all (`lib/media_band.js::draw_of` holds it): a tile drawn
	// from a name is the 0 px box the bytes grow, so the row waits, and asks for
	// no bytes until the answer or the memory draws it. `reserved` is this
	// mount's own — once a picture's bytes are here it is drawn at its natural
	// size, cache or no cache, and the guess is dropped.
	let reserved = []
	const landed = (file) => (e) => {
		remember(file.id, e.currentTarget.naturalWidth, e.currentTarget.naturalHeight)
		reserved = [...reserved, file.id]
	}

	/** The one-picture tile's own height cap, **the sheet's own**
	 *  (`.tile.one img { max-height: 22rem }`, below): the reservation has to
	 *  name it, because a definite width clamped by `max-width` cannot pull its
	 *  height back through the ratio and reserve the box the bytes will fit
	 *  (`lib/sizes.js::reserve_style`). `sizes.test.js` holds the two spellings
	 *  together, so a cap moved in the sheet is a cap moved here. */
	const TILE_CAP = "22rem"

	/** One prepared tile per picture/video, in the message's own order.
	 *
	 * **A collage tile wears a reserved box too** — and there it is not only the
	 * tile's own height that waits: the collage is `width: 100%` of a
	 * *shrink-to-fit* band (`.msg`'s `align-items`, `index.scss`), so before the
	 * pictures' bytes the grid's `1fr` tracks are 0 wide and the whole album —
	 * its width first, then every tile's `aspect-ratio` height — is still to
	 * come. The record's own answer (`dims_of`) or this device's memory of it
	 * (`size_of`) is what each tile asks the layout for, so the tracks are sized
	 * from the answer and the bytes fill a box that is already there.
	 *
	 * The two boxes are not the same: the one picture that *is* the message
	 * wears the box it will fit into ([`reserve_style`] with this tile's own
	 * height cap), because nothing else owns its width; an album tile wears
	 * the **width alone** ([`width_style`]), because its crop is its cell's
	 * `aspect-ratio` and the cell keeps the width (`max-width: 100%`). */
	$: tiles = band.tiles
		.filter((file) => !named(file))
		.map((file) => {
			const size = dims_of(known(file)) ?? size_of(file.id)
			const here = reserved.includes(file.id)
			return {
				file,
				key: key_of(file),
				shape: shape_of(file, known(file), sized(file)),
				reserve: here ? "" : reserve_style(size, TILE_CAP),
				width: here ? "" : width_style(size),
			}
		})
	/** WhatsApp's collapse: a wide tile on top, the rest under it, `+N` on the last. */
	$: collage = collage_of(tiles)

	/** The rows under the pictures: audio strips, and every card — the files
	 *  that never were pictures, and the ones whose poster didn't come. */
	$: rows = [...band.others, ...band.tiles.filter((file) => named(file))].map(
		(file) => ({
			file,
			key: key_of(file),
			shape: shape_of(file, known(file), sized(file)),
			card: card_of(file, known(file), bytes_to_pretty),
		})
	)

	// An audio's length, off the *player's* own bound `total` — not the element
	// and not the box: the probe holds the same number, and asking for a second
	// copy of it to put a few characters on screen is not worth a door. One
	// entry per record, written by the player's own `loadedmetadata` (bound up
	// from the strip below).
	let lengths = {}

	/** The player's own refusals, one per record (`{status, code, message}`).
	 *  A strip whose play button does nothing is the bug the family player's
	 *  `on_error` exists to catch — so the word is drawn under the transport
	 *  rather than dropped. */
	let refused = {}
	const on_refusal = (id, refusal) => (refused = { ...refused, [id]: refusal })

	/** **What a tile's picture asks for first** — the record's own animation, a
	 *  video's pre-warmed still, or a rung on the picture ladder (a rung of a
	 *  still, rather than the whole file down a chat's throat) — and, where that
	 *  rung refused, the record's own bytes (below). The `<img>` is what fetches
	 *  it, so the answer is an element URL (`media_at`). */
	function src_of(file, big) {
		return media_at(picture_of(file, big))
	}

	function picture_of(file, big) {
		const kind = known(file)
		const url = media_url(file.id)
		if (shape_of(file, kind) === "video")
			return `${url}?${big ? VIDEO_STAGE_Q : VIDEO_POSTER_Q}`
		if (animates(kind)) return raw_url(url)
		// **Cherish the bytes you have**: the derived rung refused, so ask the
		// record's own (`no_picture`) — the one door the box answers for every
		// record it holds, whatever its planner made of that version.
		if (stages[file.id] === "raw") return raw_url(url)
		// Nothing answered yet: `poster_q`'s key for a record we can't inspect is
		// the one ask that resolves for every kind and is pre-warmed for each
		// (`@utils/media`) — the tile's own today, one rung up once the box has
		// said what this is.
		if (!kind || kind.failed) return `${url}?${poster_q({ id: file.id })}`
		return big ? band_url(url) : thumb_url(url)
	}

	// ── the tap ───────────────────────────────────────────────────────
	// A tile is a button so a hand and a keyboard both reach it; what a tap
	// *does* is the message's own (`lib/open_pictures.js`, `use:`d by
	// `UserMessage.svelte`/`AssistantMessage.svelte`): the picture the hand
	// landed on, and every other record the message draws, in the order it
	// draws them.
</script>

{#if files?.length}
	<div class="media" data-album={album}>
		{#if collage.top}
			{#if !collage.rest.length}
				<!-- One picture is the message: its own aspect, fitted to the band. -->
				<button class="tile one" aria-label={collage.top.file.name}>
					<!-- **The bytes, off the scroll's own frames.** A log draws a
					     window of `PAGE` rows and a page fill re-slices it, so a hard
					     scroll mounts half a window of pictures in one frame: eager,
					     every one of them is fetched and decoded in that frame, and on
					     an engine that decodes on the main thread (Firefox) the scroll
					     stalls under them while Chromium hands the same work off.
					     `lazy` asks only for what is near the eye — the collage's own
					     choice below — and `async` lets the decode leave the frame;
					     the box is reserved already
					     (`lib/sizes.js::reserve_style`), so a picture landing a frame
					     later moves nothing. -->
					<!-- **Keyed on the url it asks for** (`no_picture`): a picture
					     whose `src` moves is a new element, so the load the old one
					     abandoned cries on an element that is off the page. -->
					{#key src_of(collage.top.file, true)}
						<img
							src={src_of(collage.top.file, true)}
							alt=""
							data-file={collage.top.file.id}
							style={collage.top.reserve}
							loading="lazy"
							decoding="async"
							on:load={landed(collage.top.file)}
							on:error={no_picture}
						/>
					{/key}
					{#if collage.top.shape === "video"}<span class="play" />{/if}
				</button>
			{:else}
				<div class="collage cols{collage.rest.length}">
					<button class="tile top" aria-label={collage.top.file.name}>
						{#key src_of(collage.top.file, true)}
							<img
								src={src_of(collage.top.file, true)}
								alt=""
								data-file={collage.top.file.id}
								style={collage.top.width}
								loading="lazy"
								decoding="async"
								on:load={landed(collage.top.file)}
								on:error={no_picture}
							/>
						{/key}
						{#if collage.top.shape === "video"}<span class="play" />{/if}
					</button>
					{#each collage.rest as tile, i (tile.key)}
						<button class="tile" aria-label={tile.file.name}>
							{#key src_of(tile.file, false)}
								<img
									src={src_of(tile.file, false)}
									alt=""
									data-file={tile.file.id}
									style={tile.width}
									loading="lazy"
									decoding="async"
									on:load={landed(tile.file)}
									on:error={no_picture}
								/>
							{/key}
							{#if tile.shape === "video"}<span class="play" />{/if}
							{#if i === collage.rest.length - 1 && collage.more > 0}
								<!-- What didn't fit is not a row: it is a number on the last
								     tile, and the walk behind it holds the rest. Its own record
								     is the *first* hidden picture, so a tap on the `+N` opens the
								     walk where the collage stopped rather than on the fourth
								     picture the overlay happens to cover. -->
								<span class="more" data-record={record_id(collage.hidden.file.url)}>+{collage.more}</span>
							{/if}
						</button>
					{/each}
				</div>
			{/if}
		{/if}

		{#each rows as row (row.key)}
			{#if row.shape === "audio"}
				<!-- The strip: the family's player (`@comps/Player.svelte`) — the pill,
				     with the name in its wave and the length off its own bound `total`.
				     `preload="metadata"`: the length is the point, the body is not. -->
				<div class="audio">
					<!-- **The name lives in the strip, in the wave** (`Player`'s own
					     `under_name`), because a heading over a waveform makes the waveform
					     a thumbnail (the owner's sketch). **The pill is the door into the
					     record's deep screen**, and the deep screen is this message's album
					     (`open_plain`): `open` is the door's words, and a press on the wave
					     or the play button is not that press — the player says so
					     (`@comps/SoundPill`'s own `door`, a sibling under its two
					     controls). -->
					<Player
						src={row.file.url}
						label={row.file.name}
						artwork={thumb_url(row.file.url)}
						href={$current_id ? room_href(BASE, $current_id) : null}
						preload="metadata"
						open="open the record"
						on:open={() => open_plain(row.file)}
						bind:total={lengths[row.file.id]}
						on_error={(refusal) => on_refusal(row.file.id, refusal)}
					/>
					{#if refused[row.file.id]}
						<span class="refused" title={refused[row.file.id].message}>
							{refused[row.file.id].message}
						</span>
					{/if}
				</div>
			{:else}
				<!-- A file whose kind no element can show: its family's own icon,
				     its name, and the facts the record answered with. -->
				<a
					class="card"
					href={row.file.url}
					target="_blank"
					rel="noreferrer"
					title={row.file.name}
					on:click|preventDefault={(e) => open_media(row.file, e.currentTarget)}
				>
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
	   instead of being cut. Before the bytes land the tile wears the reserved
	   box (`lib/sizes.js::reserve_style`, from the box's own answer for
	   the record or the device's memory): the width the fitted picture will
	   take — its own, with this box's height cap (`max-height: 22rem`, below)
	   carried back through the ratio — and the ratio beside it, so the column
	   under it does not move when it arrives. */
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
		/* **The cell owns the width; the reserved box only asks for one.** A tile
		   before its bytes wears the record's own answer as an inline
		   `width: <w>px` (`MediaBand.svelte`), which is what makes the album's
		   shrink-to-fit band reach the column and the tracks size from the
		   answer rather than from nothing — and it is also a width the cell must
		   never give up: the tile's own `aspect-ratio` is the crop, and a picture
		   wider than its cell would be drawn at its own scale instead
		   (`object-fit` reads *this* box). */
		max-width: 100%;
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

	/* Audio: **the pill is the thing you see** (`@comps/Player.svelte` draws it —
	   border, radius, padding, the name under the wave). The band is the row
	   that carries it and nothing else: chrome here would be a block around a
	   capsule, and its own padding would put a second margin inside the pill.
	   The player is elastic (`flex-basis` 14rem) because the wave is: a capsule
	   sized by its own content would collapse to a stub in a narrow chat. */
	.audio {
		display: flex;
		min-width: 0;
	}
	/* The strip's name is the pill's own line now (`Player` draws it in the wave,
	   centred and faint), and the pill is the door — so there is no second target
	   in the band and nothing here to style. */
	/* **One row when there is room** (`▶ 〰 3:20`, the owner's own sketch of
	   this strip): the player takes the band's width and its wave is the elastic
	   part (`@comps/Player.svelte`); the name is *inside* the player now, under
	   the wave, so nothing competes with it for the row. */
	.audio :global(.player) {
		flex: 1 1 14rem;
		min-width: 0;
	}
	/* A refusal is a result to read: it wraps under the transport, never a
	   button that swallows the click. */
	.refused {
		flex: 1 1 100%;
		font-size: 0.8rem;
		opacity: 0.8;
		color: var(--tone-bad, #b4565f);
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
