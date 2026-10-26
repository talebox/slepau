<!--
	**Player** — the family's own audio player, for a body that arrives whole
	*and* for one still arriving.

	Two islands hand-rolled their own `<audio>` (`kurji/Media.svelte`,
	`tavla/MediaBand.svelte`) and the play room needs the hard case of all: a
	`wav`/`flac`/`pcm` body that lands in one piece, and a stage `sse` stream
	whose 80 ms frames are scheduled into an `AudioContext` the moment they
	land, so the speech plays while later frames are still in flight. This is
	that, once — and the islands call it (`apps/play/*`, `apps/tavla/MediaBand`,
	`apps/kurji/Media`). `kurji/Attic.svelte` still draws a bare `<audio>` of its
	own on a routed screen; it is not a live-stream caller of `push`, and it is
	not this file's to remove.

	**The API, whole.**

	  props (in)
	    `src`      the whole body — a `blob:` or an `http(s):` URL, or `""`
	    `name`     the download's filename; `""` draws no download
	    `label`    the element's own name (a voice, a file)
	    `rate`     the sample rate a live frame carries (default 24000)
	    `preload`  what the element may fetch before a hand asks — `"auto"`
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
	    `release()`      let go: the context closes, the counters clear

	**Two roads, one element.** A whole body is the `<audio>`'s own `src` and
	the browser decodes it; the transport, the timeline and the download are
	ours because the injected chrome is not ours to style (kurji's video
	player's ruling, `kurji/Player.svelte`). A live stream is not an element at
	all — no `<audio>` can play a body it does not have — so the frames are
	`AudioBuffer`s queued end-to-end on one `AudioContext`; `release()` is what
	closes it, because closing at `end()` would cut the tail the listener is
	mid-way through.

	The room owns the fetch and the refusal vocabulary (`apps/play/speech.js`);
	this owns the element, the clock, and the seam between frames.
-->
<script>
	import { onDestroy, tick } from "svelte";

	/** The whole body. `""` is "nothing yet" — not an empty URL. */
	export let src = "";
	/** The download's filename; `""` draws none. */
	export let name = "";
	/** The element's own name, for a reader. */
	export let label = "";
	/** The sample rate a live frame carries. */
	export let rate = 24000;
	/** What the element may fetch before a hand asks (`<audio preload>`). */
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

	let el = null;
	/** the live road: one context, and when the next frame is due */
	let ctx = null;
	let at = 0;
	/** what `src` was, so a landing body resets the clock exactly once */
	let seen = null;

	const mss = (s) => {
		const n = Number(s);
		if (!Number.isFinite(n) || n < 0) return "0:00";
		return `${Math.floor(n / 60)}:${String(Math.floor(n % 60)).padStart(2, "0")}`;
	};

	function refuse(code, message) {
		on_error?.({ status: 0, code, message });
	}

	/** The click ends in sound: the bytes are already the element's `src`, so
	 *  one `play()` after the DOM catches up is the whole second step. The tick
	 *  comes **first** — a prop assigned this turn has not reached the fragment
	 *  yet, so a check on `src` before it answers "nothing to play" and the room
	 *  looks dead. A browser that refuses is a result to read (`on_error`). */
	export async function play() {
		await tick();
		if (!el || !src) return;
		try {
			await el.play();
		} catch (e) {
			refuse(
				"autoplay",
				`${e?.name ?? "the browser"} would not start playback — ${e?.message ?? "no reason given"}`,
			);
		}
	}

	export function pause() {
		el?.pause();
	}

	export function toggle() {
		if (playing) pause();
		else play();
	}

	/** One seek: absolute seconds, or a step from where the head is. Clamped
	 *  to the clip when the length is known, free when it is not (a FLAC body
	 *  carries no sample count, so `total` can stay 0). */
	export function seek(seconds, absolute = true) {
		if (!el) return;
		const want = absolute ? Number(seconds) : el.currentTime + Number(seconds);
		const top = total > 0 ? total : el.duration || 0;
		el.currentTime = Math.max(0, top > 0 ? Math.min(want, top) : want);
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

	/** Let go of the live road and the counters. The caller owns the object
	 *  URL it handed in; this never revokes a string it did not mint. */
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
	}

	// A new body resets the clock; the element's own `loadedmetadata` fills
	// `total` in. A cleared `src` clears the element so an old clip cannot
	// keep playing behind a new request.
	$: if (src !== seen) {
		seen = src;
		current = 0;
		total = 0;
		playing = false;
		if (el) {
			el.pause();
			el.load();
		}
	}

	onDestroy(release);
</script>

{#if src || live}
	<div class="player" class:compact data-play="player" aria-label={label || "audio"}>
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
{/if}

<!-- The element is the engine, not the chrome: it is never drawn, and the
     controls above are the only ones the room has. -->
<audio
	bind:this={el}
	src={src || undefined}
	preload={preload}
	on:play={() => (playing = true)}
	on:pause={() => (playing = false)}
	on:ended={() => {
		playing = false;
		current = total;
	}}
	on:timeupdate={() => (current = el?.currentTime ?? 0)}
	on:seeked={() => (current = el?.currentTime ?? 0)}
	on:loadedmetadata={() => {
		const d = el?.duration;
		if (Number.isFinite(d)) total = d;
	}}
	on:error={() => {
		const e = el?.error;
		if (!src) return; // the clear's own abort, not a refusal
		refuse("audio", `${src} — ${e?.message || "the element would not play it"}`);
	}}
></audio>

<style>
	.player {
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-height: 2.2em;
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
	audio {
		display: none;
	}
</style>
