<!--
	**Player** — the family's audio player: the chrome, never the element.

	Two islands hand-rolled their own `<audio>` (`kurji/Media.svelte`,
	`tavla/MediaBand.svelte`) and the play room needs the hard case of all: a
	`wav`/`flac`/`pcm` body that lands in one piece, and a stage `sse` stream
	whose 80 ms frames are scheduled into an `AudioContext` the moment they
	land, so the speech plays while later frames are still in flight. This is
	that, once — and the islands call it (`apps/play/*`, `apps/tavla/MediaBand`,
	`apps/kurji/Media`).

	**The element belongs to the shell now** (`@stores/sound`): one detached
	`<video>` for the whole session, so a crossing destroys this view and not
	the sound. This file is a *view* of that store — it reads the item's
	`playing`/`position`/`duration`, drives `play`/`toggle`/`seek` through it,
	and adopts the one element into a hidden engine box so the length can be
	measured and the browser keeps the element alive. For a video body the same
	adoption puts the picture in the box (`kind="video"`); for an audio body the
	box is `display: none` and the sound plays from nowhere at all.

	**The API, whole.**

	  props (in)
	    `src`      the whole body — a `blob:` or an `http(s):` URL, or `""`
	    `kind`     `"audio"` (the default) or `"video"` — only the picture differs
	    `title`    what the machine's transport and the OS call the item; the
	               label is the fallback
	    `href`     where the title/chevron goes: the record, or the chat it came
	               from — an in-shell path, so following it keeps the sound
	    `artwork`  a small image for `navigator.mediaSession`, when cheap
	    `name`     the download's filename; `""` draws no download
	    `label`    the element's own name (a voice, a file)
	    `rate`     the sample rate a live frame carries (default 24000)
	    `preload`  what the store may fetch before a hand asks — `"auto"`
	               (the default), `"metadata"` where the length is the point, or
	               `"none"` for a body nobody may want yet (kurji's tile)
	    `compact`  transport only — no timeline, no clock, no download
	    `on_error` `(refusal) => void`, `{status, code, message}`: a `src` the
	               element will not decode, and a `play()` the browser refused,
	               both come here — a control that silently does nothing is
	               the bug this exists to catch

	  props (out — bind them)
	    `current`  seconds (`0` until metadata lands)
	    `total`    the element's duration in seconds (`0` while unknown)
	    `playing`  the element is not paused
	    `live`     frames are being scheduled (`push`) right now
	    `landed`   s16le bytes heard live

	  methods (bind:this)
	    `play()` / `pause()` / `toggle()`
	    `seek(seconds, absolute = true)` — to a place, or by a step
	    `push(float32)`  one live frame, mono, at `rate`; the first opens the
	                     context and starts scheduling after what is queued
	    `end()`          the stream is over; the frames already scheduled keep
	                     playing out, and `live` goes false
	    `release()`      let go: the live context closes, and the *current*
	                     item stops — a room letting go of its own result. A
	                     crossing does nothing to it.

	**Two roads, one element.** A whole body is the store's element and the
	browser decodes it; the transport, the timeline and the download are ours
	because the injected chrome is not ours to style (kurji's video player's
	ruling, `kurji/Player.svelte`). A live stream is not an element at all — no
	media element can play a body it does not have — so the frames are
	`AudioBuffer`s queued end-to-end on one `AudioContext`; `release()` is what
	closes it, because closing at `end()` would cut the tail the listener is
	mid-way through.

	The room owns the fetch and the refusal vocabulary (`apps/play/speech.js`);
	the shell owns the element and this file owns the chrome.
-->
<script>
	import { onDestroy } from "svelte";
	import {
		sound,
		measured,
		play as sound_play,
		toggle as sound_toggle,
		pause as sound_pause,
		seek as sound_seek,
		adopt,
		release as unadopt,
		measure,
		stop as sound_stop,
	} from "@stores/sound";

	/** The whole body. `""` is "nothing yet" — not an empty URL. */
	export let src = "";
	/** `"audio"` or `"video"` — the store carries both; only the picture differs. */
	export let kind = "audio";
	/** What the machine and the OS call it. The label is the fallback. */
	export let title = "";
	/** Where the transport's second affordance goes — an in-shell path. */
	export let href = null;
	/** A small image for the OS notification, when one is cheap. */
	export let artwork = null;
	/** The download's filename; `""` draws none. */
	export let name = "";
	/** The element's own name, for a reader. */
	export let label = "";
	/** The sample rate a live frame carries. */
	export let rate = 24000;
	/** What the store may fetch before a hand asks (`<audio preload>`). */
	export let preload = "auto";
	/** Transport only: no timeline, no clock, no download. */
	export let compact = false;
	/** `(refusal) => void` — see the header. */
	export let on_error = undefined;

	export let current = 0;
	export let total = 0;
	export let playing = false;
	export let live = false;
	export let landed = 0;

	/** the box that adopts the one element — hidden for sound, the picture for video */
	let engine = null;
	/** the live road: one context, and when the next frame is due */
	let ctx = null;
	let at = 0;
	/** a measured length priming this strip, so it is asked for once */
	let primed = null;
	/** the last refusal already handed to `on_error` */
	let told = null;

	/** Is this strip's item the one the shell holds? */
	$: mine = !!src && $sound.src === src;
	$: current = mine ? $sound.position : 0;
	// A strip wants its length before anyone presses it: the current item's own
	// answer, or the one this device measured for that body earlier.
	$: total = mine ? $sound.duration || $measured[src] || 0 : $measured[src] || 0;
	$: playing = mine ? $sound.playing : false;

	/** A refusal is the current item's, and it is said once. */
	$: if (mine && $sound.error && $sound.error !== told) {
		told = $sound.error;
		on_error?.(told);
	}

	/** Adopt the one element while this strip is the one playing; give it back
	 *  when another item takes it. The box stays when the component is destroyed
	 *  by a crossing — the element is the shell's, not the tree's. */
	let hosted = null;
	$: {
		if (engine && mine) {
			if (hosted !== engine) hosted = engine;
			adopt(engine);
		} else if (hosted) {
			unadopt(hosted);
			hosted = null;
		}
	}

	// A strip whose length is the point asks for metadata, once. `preload="none"`
	// is a body nobody may want yet: it is not fetched here.
	$: if (src && src !== primed) {
		primed = src;
		if (preload !== "none") measure(src);
	}

	const mss = (s) => {
		const n = Number(s);
		if (!Number.isFinite(n) || n < 0) return "0:00";
		return `${Math.floor(n / 60)}:${String(Math.floor(n % 60)).padStart(2, "0")}`;
	};

	/** The click ends in sound: the store already holds the bytes, so one
	 *  `play()` is the whole second step. A browser that refuses is a result to
	 *  read (`on_error`). */
	export async function play() {
		if (!src) return;
		await sound_play({
			src,
			kind,
			title: title || label || name,
			href,
			artwork,
			preload,
		});
	}

	export function pause() {
		if (mine) sound_pause();
	}

	export function toggle() {
		if (mine) sound_toggle();
		else play();
	}

	/** One seek: absolute seconds, or a step from where the head is. Clamped
	 *  to the clip when the length is known, free when it is not (a FLAC body
	 *  carries no sample count, so `total` can stay 0). */
	export function seek(seconds, absolute = true) {
		const from = mine ? current : 0;
		sound_seek(absolute ? Number(seconds) : from + Number(seconds), true);
	}

	/** One live frame: mono floats at `rate`. Queued after what is already
	 *  scheduled — the seam between frames is the stage's own, not the
	 *  browser's — and the first call is what opens the context. */
	export function push(samples) {
		const floats = samples?.length ? samples : null;
		if (!floats) return;
		if (!ctx) {
			const Ctor = window.AudioContext || window.webkitAudioContext;
			try {
				ctx = new Ctor({ sampleRate: rate });
			} catch {
				ctx = new Ctor();
			}
			ctx.resume?.();
			at = ctx.currentTime;
		}
		live = true;
		const buf = ctx.createBuffer(1, floats.length, rate);
		buf.copyToChannel(floats, 0);
		const node = ctx.createBufferSource();
		node.buffer = buf;
		node.connect(ctx.destination);
		// **The start the frame got is what the next one queues behind.** The
		// pointer is seeded from the clock when the context opens and only ever
		// advances by a frame's own duration — but the clock keeps running
		// through the quiet between turns, so by the second turn of a
		// conversation `at` is well behind `currentTime`. Clamping without
		// writing back starts *every* frame at "now": an 80 ms frame arriving
		// every ~30 ms piles three copies of the same speech on top of each
		// other, which is heard as the answer doubled. Written back, the
		// pointer heals on the first frame of the turn and the frames queue
		// end-to-end as they do while a context is young.
		const when = Math.max(at, ctx.currentTime);
		node.start(when);
		at = when + buf.duration;
		landed += floats.length * 2;
	}

	/** The stream is over. The context stays open: the frames already scheduled
	 *  are the ones being heard, and `release()` is what closes it. */
	export function end() {
		live = false;
	}

	/** Let go of the live road and the counters. **The current item stops** —
	 *  this is an app letting go of its own result, not a crossing: a crossing
	 *  destroys this view and leaves an *audio* item playing (a video body stops
	 *  with its stage, below). */
	export function release() {
		live = false;
		landed = 0;
		if (ctx) {
			try {
				ctx.close();
			} catch {}
			ctx = null;
			at = 0;
		}
		if (mine) stop_item();
	}

	function stop_item() {
		sound_stop();
	}

	onDestroy(() => {
		// The sound outlives the tree: close the live road and hand the element
		// back, never pause audio. **A video is the exception** — a picture needs
		// a stage, and this view is the only one it has; leaving it lets the body
		// go rather than playing on behind a blank box.
		if (ctx) {
			try {
				ctx.close();
			} catch {}
			ctx = null;
		}
		if (hosted) unadopt(hosted);
		if (mine && $sound.kind === "video") sound_stop();
	});
</script>

{#if src || live}
	<div
		class="player"
		class:compact
		class:picture={src && $sound.kind === "video" && $sound.src === src}
		data-play="player"
		aria-label={label || "audio"}
	>
		<!-- The element is the engine, not the chrome: the store owns it, and
		     this box only adopts it for as long as this strip's item is the one
		     held. Sound is invisible; a picture (`kind="video"`) fills it. -->
		<div
			class="engine"
			class:picture={$sound.kind === "video" && $sound.src === src}
			bind:this={engine}
		></div>
		<!-- One wrapper so a video's picture can take a row of its own: for sound
		     the wrapper is `display: contents` and the row is the `.player` one. -->
		<div class="controls">
		{#if live}
			<span class="live" data-play="live"><i aria-hidden="true"></i>heard {Math.round(landed / 2 / rate)} s</span>
		{/if}
		{#if src}
			<button
				class="go"
				type="button"
				on:click={toggle}
				aria-label={playing ? "pause" : "play"}
				title={playing ? "pause" : "play"}
			>
				{#if playing}<span class="pause" aria-hidden="true"></span>{:else}<span class="play" aria-hidden="true"></span>{/if}
			</button>
			{#if !compact}
				<input
					class="strip"
					type="range"
					min="0"
					max={total || 0}
					step="0.01"
					value={current}
					disabled={total <= 0}
					aria-label="seek"
					on:input={(e) => seek(e.currentTarget.value, true)}
				/>
				<span class="clock" data-play="clock">{mss(current)} / {total > 0 ? mss(total) : "—:—"}</span>
			{/if}
			{#if name && !compact}
				<a class="get" href={src} download={name} data-play="download">download</a>
			{/if}
		{/if}
		</div>
	</div>
{/if}

<!-- The element is the engine, not the chrome: the store owns it, and the box
     above only adopts it for as long as this strip's item is the one held. -->

<style>
	.player {
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-height: 2.2em;
	}
	/* Sound is one row; a video puts the picture above that row. */
	.controls {
		display: contents;
	}
	.player.picture .controls {
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-width: 0;
	}
	.go {
		flex: 0 0 auto;
		width: 2em;
		height: 2em;
		display: grid;
		place-items: center;
		padding: 0;
		border-radius: 50%;
	}
	/* the two glyphs, drawn rather than typed: one ink, no font to drift */
	.play {
		width: 0;
		height: 0;
		border-left: 0.62em solid currentColor;
		border-top: 0.4em solid transparent;
		border-bottom: 0.4em solid transparent;
		margin-left: 0.15em;
	}
	.pause {
		width: 0.55em;
		height: 0.7em;
		border-left: 0.2em solid currentColor;
		border-right: 0.2em solid currentColor;
	}
	/* **The bar is ours, not the browser's.** A range input's own chrome is a
	   grey puck on a line you cannot see, which is what it looks like the moment
	   a dark island (tavla's band) inherits it — so the track and the thumb are
	   drawn here, in the element's own ink: a hairline, and a small round thumb.
	   Both engines need their own pseudo-elements; `appearance: none` on the
	   input is what lets them be styled at all. */
	.strip {
		flex: 1 1 auto;
		min-width: 0;
		width: auto;
		display: block;
		height: 0.9em;
		margin: 0;
		appearance: none;
		-webkit-appearance: none;
		background: transparent;
		cursor: pointer;
	}
	.strip::-moz-range-track {
		height: 2px;
		border-radius: 1px;
		background: var(--line, var(--border, #6b7c8c));
	}
	.strip::-moz-range-thumb {
		width: 0.7em;
		height: 0.7em;
		border: none;
		border-radius: 50%;
		background: currentColor;
	}
	.strip::-webkit-slider-runnable-track {
		height: 2px;
		border-radius: 1px;
		background: var(--line, var(--border, #6b7c8c));
	}
	.strip::-webkit-slider-thumb {
		-webkit-appearance: none;
		appearance: none;
		width: 0.7em;
		height: 0.7em;
		/* centred on the 2px track: (2px − 0.7em) / 2 */
		margin-top: -0.35em;
		border: none;
		border-radius: 50%;
		background: currentColor;
	}
	.strip:disabled {
		cursor: default;
		opacity: 0.45;
	}
	.clock {
		flex: 0 0 auto;
		font-size: 0.85em;
		opacity: 0.7;
		font-variant-numeric: tabular-nums;
	}
	.get {
		flex: 0 0 auto;
		font-size: 0.85em;
	}
	.live {
		display: inline-flex;
		align-items: center;
		gap: 0.35em;
		font-size: 0.85em;
		opacity: 0.8;
	}
	/* water.css's 6px button margin is a stacked form's rhythm; the transport
	   is one row, so its button centres on the strip. */
	button {
		margin: 0;
	}
	.live i {
		width: 0.5em;
		height: 0.5em;
		border-radius: 50%;
		background: var(--tone-ok, #2a8);
	}
	/* compact is an island's tile: one row, no strip, and a smaller circle */
	.compact .go {
		width: 1.7em;
		height: 1.7em;
	}
	.engine {
		display: none;
	}
	/* A video body: the picture takes the box, the transport is the row under
	   it. The height is the caller's (a modal caps it), and the picture fills
	   whatever it is given without ever cropping. */
	.player.picture {
		display: grid;
		grid-template-rows: minmax(0, 1fr) auto;
		gap: 0.4em;
	}
	.engine.picture {
		display: block;
		width: 100%;
		height: 100%;
		min-height: 0;
	}
	.engine :global(video) {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: #000;
	}
</style>
