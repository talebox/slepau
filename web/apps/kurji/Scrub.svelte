<!--
	The timeline of the room's own player (`Player.svelte`): the strip a hand
	drags, and the only seek control the app has. The video's own chrome is ours
	there, so this is not a second tracker beside the browser's — it *is* the
	track.

	One webp tiles a frame every N seconds (`?type=image/webp&sprite=160`), N
	derived from the duration, so a whole video's frames are a single request.
	The sheet's own pixel size tells us the tile geometry — no agreement to keep
	in sync with the executor beyond the 10×10 grid.

	Building a sprite is a transform, so it needs an account: `previews` is the
	owner's own view asking (`Media.svelte`'s `scrub`, the detail stage), and a
	surface that doesn't ask keeps the same strip with no sheet behind it.

	**The strip is the video, painted** (the owner's eye, 2026-09-28: a flat
	slab of the room's own paint said nothing, and a thin line with a click
	handler on it was brittle to use). So the sheet is *read*, not only hovered:
	the strip wears the atlas's own colours as a ribbon (`timeline_of`), a
	hairline at every change of picture it can see, a scrim over what is still
	to come, and a head that follows the video's own clock.

	**A drag chooses; the lift seeks** (the owner's ruling, 2026-09-28). While a
	hand is down the head and the scrim *preview* where it would drop, and the
	frame under it is the atlas's answer — the video itself does not move until
	the hand lets go, and then it moves once, exactly: `fastSeek` on every
	pointermove was a decoder chasing a hand, which is a stutter, not a seek.
	A cancelled touch (the browser took the gesture — a vertical swipe on a
	phone is the room's own scroll) and a capture lost off-window only end the
	drag, and the head goes back to where the video really stands. The keys are
	the exception, and honestly so: ←/→ five seconds and Home/End act at once,
	because a key press has no lift to wait for.

	**The drag is the pointer's, not the capture's** (the owner's report,
	2026-10-26: *stuck grabbing the scrubber*). The strip presses
	`setPointerCapture`, but any other control on the stage may take the capture
	away in the same dispatch — the lightbox's zoom surface did, over an `<img>`
	this strip used to hide inside the picture — and then no `pointerup` and no
	`lostpointercapture` ever reaches the strip, `dragging` stood forever, the
	head and the readout stayed pinned where the hand left them and the video
	never moved. So the lift and the cancel are watched on the **window**, the
	drag is one pointer's id (`drag.js`), and the sheet is loaded **off the
	document**: a hidden sprite is not the picture, and must not make a video
	zoomable.
-->
<script>
	import { onDestroy } from "svelte";
	import { retry_after } from "@utils/network";
	// **The sheet is an `<img>` nobody sees**, fetched and decoded by an
	// off-document `Image` — so it rides the core's loopback origin
	// (`@utils/origin::media_url`) like every other element's body. The
	// retry's own ask stays a door path: it is a `HEAD`, not a fetch of the
	// picture (`on_error`).
	import { media_url } from "@utils/origin";
	import { begin, end } from "./drag.js";
	import {
		SPRITE_COLS,
		duration_pretty,
		scrub_note,
		sprite_tiles,
		sprite_url,
		tile_at,
		timeline_of,
	} from "@utils/media";

	export let media = undefined;
	/** The `<video>` to seek; bound by the player that owns it. */
	export let video = undefined;
	/** Whether to ask the server for the storyboard sheet at all (the header:
	 *  minting a sprite needs an account, and this is the owner's own detail
	 *  stage asking). With no sheet the strip is still the timeline — a plain
	 *  rail, the scrim, the head, and the drag. */
	export let previews = true;

	$: id = media?.id;
	$: url = previews ? sprite_url(id) : undefined;
	$: duration = media?.meta?.probe?.duration ?? 0;

	// The sheet describes its own geometry once it has loaded, which is one less
	// thing that can silently disagree with the executor
	let sheet_w = 0;
	let sheet_h = 0;
	let failed = false;
	let attempt = 0;
	let timer;
	let sheet_src = url;

	/** The atlas as the strip's own paint: the ribbon, and where the picture
	 *  changes (`timeline_of`). Empty while there is no sheet to read. */
	let ribbon = "";
	let cuts = [];

	// Reset when we're pointed at another media
	let last_url;
	$: if (url !== last_url) {
		last_url = url;
		sheet_w = sheet_h = attempt = 0;
		failed = false;
		ribbon = "";
		cuts = [];
		played = 0;
		at = null;
		held = null;
		clearTimeout(timer);
		sheet_src = url;
	}

	$: tile_w = sheet_w / SPRITE_COLS;
	$: tile_h = sheet_h / SPRITE_COLS;
	$: ready = tile_w > 0 && tile_h > 0 && duration > 0;

	/** **The sheet is read, never drawn.** It loads as an `Image` off the
	 *  document, because the strip stands *on the picture* (the player's row is
	 *  the lightbox's stage) and `Details.svelte`'s `natural_of` takes any
	 *  `<img>` there as the picture's own geometry: the hidden 1600×900 sprite
	 *  made a video zoomable and pannable, and its zoom surface took the
	 *  pointer capture in the very dispatch that gave it to the strip. Off the
	 *  document it is the strip's own paint and nothing else's. */
	function load_sheet(u) {
		const im = new Image();
		im.onload = () => {
			sheet_w = im.naturalWidth;
			sheet_h = im.naturalHeight;
			read_sheet(im);
		};
		im.onerror = () => on_error();
		im.src = media_url(u);
	}
	// Every attempt is a fresh load: the retry's cache-buster (`&_=n`) is a new
	// value of `sheet_src`, so it asks again.
	$: if (sheet_src) load_sheet(sheet_src);
	/** **The sheet, read once.** Ten pixels square is the whole read: a tile
	 *  becomes one colour (drawing the sheet at 10×10 is the browser's own
	 *  downscale), and `timeline_of` says what to draw with them. A canvas that
	 *  refuses — no 2d context, a sheet the browser calls tainted — leaves the
	 *  plain rail standing: the strip is a control either way, and nothing here
	 *  is worth a thrown error over. */
	function read_sheet(el) {
		try {
			const c = document.createElement("canvas");
			c.width = SPRITE_COLS;
			c.height = SPRITE_COLS;
			const g = c.getContext("2d");
			if (!g) return;
			g.imageSmoothingEnabled = true;
			g.drawImage(el, 0, 0, SPRITE_COLS, SPRITE_COLS);
			const read = timeline_of(
				g.getImageData(0, 0, SPRITE_COLS, SPRITE_COLS),
				SPRITE_COLS,
				sprite_tiles(duration)
			);
			ribbon = read.ribbon;
			cuts = read.cuts;
		} catch {
			ribbon = "";
			cuts = [];
		}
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

	// ── the strip's own state ──────────────────────────────────────────
	/** How far into the video the head stands, 0–1: the ribbon's scrim and the
	 *  head's place read it. The element is the parent's (`bind:this`), so the
	 *  component listens to it rather than polling it — the same way the sheet's
	 *  own url is watched above. */
	let played = 0;
	let watched;
	let off;
	$: if (video !== watched) {
		off?.();
		watched = video;
		off = watch(video);
	}
	/** The player's own events — a play, and a seek — and nothing in between: a
	 *  paused video costs nothing, there is no clock of ours to keep. */
	function watch(el) {
		if (!el) return undefined;
		const sync = () =>
			(played = duration > 0 ? Math.min(Math.max(el.currentTime / duration, 0), 1) : 0);
		sync();
		el.addEventListener("timeupdate", sync);
		el.addEventListener("seeked", sync);
		return () => {
			el.removeEventListener("timeupdate", sync);
			el.removeEventListener("seeked", sync);
		};
	}

	let bar;
	/** The rail: the *track's* own box. A press maps to it, not to the strip — the
	 *  strip keeps a berth on each side (the head's), and the hand aims at the
	 *  line it can see. */
	let rail;
	/** Where the hand last pointed: the readout's own instant, and its tile. */
	let at = null;
	/** Whose hand is holding the strip down — a pointer id, or `null`
	 *  (`drag.js`). The readout stands for as long as a hand does; the *seek*
	 *  waits for that hand's own lift — see the header. */
	let held = null;
	$: dragging = held !== null;

	/** What the pointer means: its fraction of the **rail** — the line a hand aims
	 *  at, and the strip keeps a berth on each side for the head — and where it
	 *  stands in the *strip's* own box, which is what the readout is placed by. */
	function pointed(x) {
		const strip = bar.getBoundingClientRect();
		const line = (rail ?? bar).getBoundingClientRect();
		return {
			fraction: Math.min(Math.max((x - line.left) / line.width, 0), 1),
			x: Math.min(Math.max(x - strip.left, 0), strip.width),
			width: strip.width,
		};
	}
	/** **Every move over the strip** — a hand down, and a pointer only passing
	 *  over it. Both only *read*: where the hand stands, and which frame stands
	 *  there. Moving the video is the lift's business (`release`). */
	function track(e) {
		if (!bar || !seekable) return;
		const point = pointed(e.clientX);
		at = { x: point.x, t: point.fraction * duration, width: point.width };
	}
	/** The seek itself: one call, and the exact frame — never a keyframe stand-in. */
	function land(t) {
		if (!video) return;
		const want = duration > 0 ? Math.min(Math.max(t, 0), duration) : Math.max(t, 0);
		video.currentTime = want;
		if (duration > 0) played = want / duration;
	}
	function grab(e) {
		// **The left hand, and only it**: a right-click belongs to whatever menu a
		// door may want on the strip, a second finger is a pinch, and neither is a
		// seek. Pointer capture for as long as the hand is down: without it a drag
		// that leaves the strip stops choosing, and a sideways drag on a phone must
		// not scroll the room instead (`touch-action: pan-y`, below).
		if (!bar || held !== null) return;
		held = begin(held, e, seekable);
		if (held === null) return;
		try {
			bar.setPointerCapture?.(e.pointerId);
		} catch {
			// A capture this element may not take is a nicety lost, not a drag:
			// the lift is the window's (`release` below).
		}
		track(e);
	}
	/** **The lift.** `pointerup` is the seek — the only one a drag makes — while
	 *  a cancelled touch and a capture lost off-window only end the drag, which
	 *  drops the readout and leaves the head on the video's own clock. */
	function release(e, how) {
		const out = end(held, e, how);
		if (out.seek === null) return;
		held = out.held;
		if (out.seek && at) land(at.t);
		// A finger has no hover to leave: the readout goes with the hand.
		if (e?.pointerType !== "mouse") at = null;
	}
	/** A move anywhere: while the drag is this pointer's, the readout follows
	 *  the hand even when the capture went to someone else. */
	function move(e) {
		if (e.pointerId === held) track(e);
	}
	function leave() {
		// The readout follows the hand on a desk, and a drag owns it until the
		// lift.
		if (held === null) at = null;
	}
	/** **The strip's own keys.** The lightbox's arrows walk the album
	 *  (`Details.svelte`'s guard knows fields and players, not a slider), so a
	 *  key this control uses is consumed here — or a step in the video would
	 *  turn the page behind it. */
	function on_key(e) {
		if (!seekable) return;
		const here = video?.currentTime ?? played * duration;
		const step = e.key === "ArrowLeft" ? -5 : e.key === "ArrowRight" ? 5 : 0;
		if (step) land(here + step);
		else if (e.key === "Home") land(0);
		else if (e.key === "End") land(duration);
		else return;
		e.preventDefault();
		e.stopPropagation();
	}
	onDestroy(() => {
		clearTimeout(timer);
		off?.();
		// No state outlives the element that could have ended it.
		held = null;
	});

	$: tile = at && ready ? tile_at(at.t, duration) : undefined;
	// Keep the popup inside the strip
	$: left = at && ready ? Math.min(Math.max(at.x - tile_w / 2, 0), at.width - tile_w) : 0;
	// The strip never leaves without a word: `scrub_note` is the reason when
	// it has no previews (no length yet, or a sheet that wouldn't build), and
	// `seekable` is whether the strip can still be used as one. A strip nobody
	// asked for previews on says nothing: there is nothing missing.
	$: note = previews ? scrub_note({ duration, failed }) : "";
	$: seekable = duration > 0;
	// The rail is inset in the strip (the head's own berth), so the head rides
	// the *rail's* span, not the strip's — and while a hand is down it stands
	// where that hand would drop it; the rest of the time, on the video's clock.
	$: shown = dragging && at && duration > 0 ? Math.min(Math.max(at.t / duration, 0), 1) : played;
	$: head_at = `calc(var(--rail-inset, 8px) + ${shown} * (100% - 2 * var(--rail-inset, 8px)))`;
</script>

<!-- **The lift is the window's** (`release`): the strip's own capture can be
     taken away inside the same dispatch that gave it, and a lift delivered to
     whoever holds it must still end the drag. -->
<svelte:window
	on:pointermove={move}
	on:pointerup={(e) => release(e, "pointerup")}
	on:pointercancel={(e) => release(e, "pointercancel")}
/>

<!-- The strip never leaves without a word: no length yet, or a sheet the
     door wouldn't build, both keep their strip and say so (`scrub_note`,
     `media.js`); a seekable one keeps its pointer manners and its keys. -->
<div
	class="bar"
	class:idle={!seekable}
	class:dragging
	bind:this={bar}
	role="slider"
	tabindex={seekable ? 0 : undefined}
	aria-label="Seek"
	aria-valuemin="0"
	aria-valuemax={Math.round(duration)}
	aria-valuenow={Math.round(video?.currentTime ?? played * duration)}
	aria-valuetext={duration_pretty(video?.currentTime ?? played * duration) ?? undefined}
	on:pointerdown={grab}
	on:pointermove={track}
	on:lostpointercapture={(e) => release(e, "lostpointercapture")}
	on:pointerleave={leave}
	on:keydown={on_key}
	title={seekable ? "Drag to seek — hover to preview" : undefined}
>
	<!-- **The rail**: the track itself, a groove the ribbon and the scrim live
	     inside. It is clipped, so the head is its sibling on the strip. -->
	<span class="rail" bind:this={rail} aria-hidden="true">
		{#if ribbon}<span class="atlas" style="background:{ribbon}"></span>{/if}
		<!-- What is still to come, veiled: the atlas is the whole video, and the
		     head says where in it you stand. -->
		<span class="scrim" style="left:{shown * 100}%"></span>
		<!-- A change of picture, where the atlas can see one. -->
		{#each cuts as cut}
			<span class="cut" style="left:{cut * 100}%"></span>
		{/each}
	</span>
	<span class="head" style="left:{head_at}" aria-hidden="true"></span>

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
	{:else if note}
		<span class="hint">{note}</span>
	{:else if previews && !ready}
		<!-- **Only when it has something to say** (`common/utils/media.test.js`:
		     the strip says why it has no previews, *and only then*): a ready strip
		     is the seek bar, and an empty `<span class="hint">` in it was an
		     element that said nothing (the owner's eye, 2026-09-28). -->
		<span class="hint">Building scrub previews…</span>
	{/if}
</div>

<style>
	/* **The strip fills the room its player gives it** (`Player.svelte`) — the
	   rest of the row's line on a wide pane, the whole line where the pane is
	   narrow (the player's own width is the judge, its `@container`) — and
	   that room is tall enough to hit without aiming; what you *see* is the
	   rail, and it keeps a berth on each side for the head (`--rail-inset`). The
	   sideways drag is ours while a vertical one stays the room's own scroll
	   under a finger (`touch-action`). */
	.bar {
		--rail-h: 12px;
		--rail-inset: 8px;
		position: relative;
		/* The row's own cross size, and never less than a finger's: the strip is
		   the hit area whether or not a player is stretching it. */
		min-height: 44px;
		cursor: pointer;
		touch-action: pan-y;
		overflow: visible;
	}
	@media (pointer: coarse) {
		.bar {
			--rail-h: 14px;
			--rail-inset: 11px;
		}
	}
	/* No length to seek along: the rail stays (it is the shape of the thing),
	   quiet — the video's own controls are the control. */
	.bar.idle {
		cursor: default;
	}
	.bar.idle .rail,
	.bar.idle .head {
		opacity: 0.6;
	}
	/* The rail: a groove with a hairline edge — the track — and the ribbon, the
	   scrim and the cuts live *inside* it, so the head is its sibling. */
	.rail {
		position: absolute;
		left: var(--rail-inset);
		right: var(--rail-inset);
		top: 50%;
		height: var(--rail-h);
		transform: translateY(-50%);
		box-sizing: border-box;
		border: 1px solid var(--border, #526980);
		border-radius: 999px;
		background: var(--background-alt, #2224);
		overflow: hidden;
		pointer-events: none;
	}
	/* The atlas, worn as the strip's own paint (`timeline_of`). */
	.atlas {
		position: absolute;
		inset: 0;
	}
	.scrim {
		position: absolute;
		inset: 0 0 0 auto;
		background: #000000a6;
	}
	.cut {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 1px;
		background: #ffffffb0;
	}
	/* The head rides the rail; it is the one bright mark on the strip, and it
	   hangs over the rail's own edge so the hand can hold it. */
	.head {
		position: absolute;
		top: 50%;
		width: 14px;
		height: 14px;
		transform: translate(-50%, -50%);
		border-radius: 50%;
		background: var(--text-main, #eee);
		box-shadow: 0 1px 3px #0008;
	}
	.bar.dragging {
		cursor: grabbing;
	}
	.bar.dragging .head {
		background: var(--text-bright, #fff);
	}
	.preview {
		position: absolute;
		bottom: calc(50% + var(--rail-h));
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
		display: flex;
		align-items: center;
		justify-content: center;
		text-align: center;
		font-size: 0.75em;
		opacity: 0.7;
		pointer-events: none;
	}
</style>
