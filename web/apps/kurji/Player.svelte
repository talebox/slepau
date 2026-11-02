<!--
	**The room's own player** (the owner's ruling, 2026-09-28: the browser's
	injected chrome is not ours to style, and two timelines for one video read
	as two trackers).

	The element is untouched and is still the engine: decode, poster,
	`preload="none"`, `<track>`, volume, and the media keys a system sends it.
	What we replaced is the *chrome* — a bar that differs per browser, per
	platform and per theme, and that we cannot style at all. Ours is one row,
	drawn in the house's own ink: play/pause, the strip (`Scrub.svelte`, the
	only timeline now), the clock (`time_readout`), mute, volume, full screen —
	and on a narrow screen it is two, the strip on a line of its own.

	Three manners matter, and none of them is decoration:

	- **A press on the picture plays it.** The picture's whole box belongs to
	  the player (`Details.svelte`'s `on_stage` says the same), so a click, a
	  tap and the big mark all toggle — and the mark stands while it is paused.
	- **The keys are the control's own** (Space/K, ←/→ five seconds, Home/End,
	  M, F) and they are consumed: the lightbox walks albums on arrows, and a
	  step in the video must not turn the page behind it (`Details.svelte`'s
	  guard knows fields and players; a video with focus is one).
	- **A refusal is said.** A `play()` the browser rejects, and a door with no
	  full screen at all, both get a sentence over the picture — a button that
	  does nothing is the bug, and the raw reason stays a `title` away.

	A narrow *pane* is its own case again — and the pane is this box's own
	width, not the window's: a desk whose right-hand panel leaves the stage
	narrow is the same case as a phone (the owner's report, 2026-10-07: the
	marks left the finger no room to seek, and the day's follow-up — *the
	desktop one, with the right side stealing space, looks crammed in
	comparison*). The row is a finger tall (44px), the volume slider steps
	aside on a phone (it has the hardware's volume), and **the strip takes a
	line of its own** — under 40em of this box's width the marks sat shoulder
	to shoulder with the timeline and left a 100px strip at 412 (164px with a
	thumb's bigger marks), a timeline nobody can aim at. Full screen is the one
	road Safari gives an element — the video's, where Apple's own player takes
	over and ours stands down (`fullscreen_of`).
-->
<script>
	import { duration_pretty, fullscreen_of, time_readout } from "@utils/media";
	// The cover under the picture is an `<img>`, so it is fetched by an element
	// and wears the loopback origin (`@utils/origin::media_url`) — the body it
	// covers does, through `@stores/sound`.
	import { media_url } from "@utils/origin";
	import { onDestroy } from "svelte";
	import { sound, play as sound_play, toggle as sound_toggle, pause as sound_pause, seek as sound_seek, stop as sound_stop, adopt, release as unadopt } from "@stores/sound";
	import { record_id } from "@utils/record";
	import Scrub from "./Scrub.svelte";

	export let media = undefined;
	/** The `<source>` the stage landed on — `Media.svelte`'s gate chose it. */
	export let src = undefined;
	export let poster = undefined;
	export let title = "";
	/** Whether to ask for scrub previews at all (`Scrub.svelte`'s `previews`):
	 *  the owner's detail stage asks, anything else gets the plain strip. */
	export let scrub = false;
	/** `Media.svelte`'s error road, kept whole: a source that fails is retried
	 *  by the tile's own machinery, never swallowed here. */
	export let on_error = undefined;

	/** our own wrapper: the full-screen element, so the chrome we drew goes
	 *  with the picture (`fullscreen_of`) */
	let shell;
	/** the box that adopts the shell's one element, and that element itself */
	let screen;
	let video;

	let playing = false;
	let muted = false;
	let volume = 1;
	/** the element is waiting on bytes — the ring over the picture */
	let waiting = false;
	/** …and why it wouldn't play, in our own words (the raw reason a `title`) */
	let refused = "";
	let reason = "";
	let full = false;

	/** the clock the readout reads; the strip keeps its own for the head */
	let now = 0;
	/** the last refusal this view already handed up */
	let told = null;
	/** the box this view adopted the one element into */
	let hosted = null;

	/** **The record this stage's bytes are** — the snapshot's own id, or the
	 *  URL's when a caller handed us one with no record beside it. */
	$: rid = media?.id || record_id(src);
	/** Is this stage's body the one the shell holds? **The record is the item**: a
	 *  note plays the formatter's rendition and the viewer asks its own query, and
	 *  the two strings are one record — comparing them drew a sound playing from a
	 *  conversation as a paused stage at `0:00`, and a press there re-pointed the
	 *  one element and restarted it. A body nothing can name is its own item by
	 *  its `src`. */
	$: mine = !!src && (rid ? $sound.id === rid : $sound.src === src);
	$: length = media?.meta?.probe?.duration ?? (mine ? $sound.duration : 0);
	$: clock = time_readout(now, length);

	/** The one element is the engine: its state is the store's, and this view is
	 *  a chrome over it. It adopts the element only while its own body is the
	 *  one held — a walk to another video gives it back (`@stores/sound`). */
	$: if (screen && mine) {
		video = adopt(screen);
		hosted = screen;
	} else if (hosted) {
		unadopt(hosted);
		hosted = null;
		video = null;
	}

	$: if (mine) {
		playing = $sound.playing;
		waiting = $sound.waiting;
		now = $sound.position;
		muted = $sound.muted;
		volume = $sound.volume;
	} else {
		playing = false;
		waiting = false;
		now = 0;
	}

	/** A refusal is the store's, and it is said once — and handed to the tile's
	 *  own retry machinery (`Media.svelte`'s `on_error`). */
	$: if (mine && $sound.error && $sound.error !== told) {
		told = $sound.error;
		reason = $sound.error.message || "";
		refused = $sound.error.code === "autoplay"
			? "The browser wouldn't start it — hover for why."
			: "This video wouldn't play — hover for why.";
		on_error?.($sound.error);
	} else if (mine && !$sound.error) {
		refused = "";
		reason = "";
	}

	/** Start this body through the shell's one element — the picture appears in
	 *  this view's own box because adoption follows `$sound.src` to `src`. */
	function start() {
		return sound_play({
			id: rid || "",
			src,
			kind: "video",
			title: title || media?.name || "",
			poster,
			preload: "none",
		});
	}

	function toggle() {
		if (!src) return;
		if (mine) sound_toggle();
		else start();
	}

	/** One seek, the same ±5 the timeline's own keys use. */
	function seek(by, absolute = false) {
		const from = mine ? $sound.position : 0;
		sound_seek(absolute ? by : from + by);
	}

	function set_volume(v) {
		volume = Number(v);
		if (!video) return;
		video.volume = volume;
		// Turning the slider up is asking to hear it: a muted player that stays
		// silent under a rising slider is the bug this catches.
		if (volume > 0 && video.muted) video.muted = false;
	}

	function toggle_mute() {
		if (!video) return;
		// Unmuting into a silent slider would be the same bug from the other
		// side: the volume we show is the volume you hear.
		if (video.muted && video.volume === 0) {
			video.volume = volume > 0 ? volume : 0.6;
			volume = video.volume;
		}
		video.muted = !video.muted;
	}

	function toggle_full() {
		const road = fullscreen_of(shell);
		if (road === "requestFullscreen") {
			shell.requestFullscreen().catch((e) => {
				reason = e?.message ? String(e.message) : "the browser gave no reason";
				refused = "Full screen was refused — hover for why.";
			});
			return;
		}
		// Safari on an iPhone: the video's own road, and Apple's player from
		// there on. `webkitEnterFullscreen` is a void call, so there is nothing
		// to catch and nothing to say.
		if (road === "webkitEnterFullscreen" && video?.webkitEnterFullscreen) {
			video.webkitEnterFullscreen();
			return;
		}
		refused = "This browser has no full screen for a video.";
		reason = "no requestFullscreen on the player and no webkitEnterFullscreen on the video";
	}

	function on_key(e) {
		// **A modifier's chord is never a player's key.** `k` plays, `m` mutes,
		// `f` goes full screen — but with Ctrl/⌘/Alt held the event belongs to
		// whoever the chord is: the browser's own find (Ctrl-F), the chrome's
		// search (Ctrl-K), the OS. Without this the player ate the shell's
		// keys and toggled playback on top of them.
		if (e.ctrlKey || e.metaKey || e.altKey) return
		const k = e.key;
		if (k === " " || k === "k" || k === "K") toggle();
		else if (k === "m" || k === "M") toggle_mute();
		else if (k === "f" || k === "F") toggle_full();
		else if (k === "ArrowLeft") seek(-5);
		else if (k === "ArrowRight") seek(5);
		else if (k === "Home") seek(0, true);
		else if (k === "End") seek(length, true);
		else return;
		e.preventDefault();
		e.stopPropagation();
	}

	onDestroy(() => {
		// A picture needs a stage. Leaving the room — or walking to another
		// record — lets this one go, which is the one kind of media that may
		// stop at a crossing (`@stores/sound`'s header).
		if (hosted) unadopt(hosted);
		if (mine) sound_stop();
	});
</script>

<svelte:document on:fullscreenchange={() => (full = document.fullscreenElement === shell)} />

<div class="player" bind:this={shell}>
	<!-- svelte-ignore a11y-no-noninteractive-tabindex a11y-no-noninteractive-element-interactions -->
	<div class="screen" tabindex="0" role="group" aria-label={title || "video"}
		on:click={toggle} on:keydown={on_key}>
		<!-- The shell's one `<video>` is adopted here while this body is the
		     held one (`@stores/sound`). It is created with `playsInline` and its
		     old WebKit spelling, so iOS keeps the picture in the room instead of
		     taking it into its own player — the one thing our chrome cannot
		     follow. `tabindex`/keys: the keys below are the picture's, and the
		     lightbox's arrows stand aside for it. -->
		<!-- **The cover, under the picture.** The shell's one element is only in
		     this box while this body is the one held, so a video nobody had pressed
		     was a black rectangle with a play mark — the cover was the element's
		     `poster`, and the element was elsewhere (the owner's report,
		     2026-11-02). The still is the record's poster (`@utils/media::poster_at`,
		     composed by the caller); the element paints over it once it is here. -->
		{#if poster}
			<img
				class="still"
				src={media_url(poster)}
				alt=""
				on:error={(e) => (e.currentTarget.hidden = true)}
			/>
		{/if}
		<div class="engine" bind:this={screen}></div>

		<!-- The mark that says "press the picture" while it is paused, and the
		     ring while it waits on bytes. Neither is a control of its own: the
		     picture is. -->
		{#if !playing && !waiting}
			<button class="big" title="Play" aria-label="Play" on:click|stopPropagation={toggle}>
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5.5v13l11-6.5z" /></svg>
			</button>
		{/if}
		{#if waiting}
			<span class="ring" aria-hidden="true"></span>
		{/if}
		{#if refused}
			<p class="say" title={reason}>{refused}</p>
		{/if}
	</div>

	<div class="row">
		<button
			class="mark"
			title={playing ? "Pause" : "Play"}
			aria-label={playing ? "Pause" : "Play"}
			on:click={toggle}
		>
			{#if playing}
				<svg viewBox="0 0 24 24" aria-hidden="true">
					<rect x="7" y="5.5" width="3.6" height="13" rx="1.2" />
					<rect x="13.4" y="5.5" width="3.6" height="13" rx="1.2" />
				</svg>
			{:else}
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M8 5.5v13l11-6.5z" /></svg>
			{/if}
		</button>

		<Scrub {media} {video} previews={scrub} />

		<span class="clock">{clock}</span>

		<button
			class="mark"
			title={muted ? "Unmute" : "Mute"}
			aria-label={muted ? "Unmute" : "Mute"}
			on:click={toggle_mute}
		>
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<path d="M5 9.4h3.1L13 5.9v12.2l-4.9-3.5H5z" />
				{#if muted}
					<path
						d="M16.6 9.6l4.8 4.8M21.4 9.6l-4.8 4.8"
						fill="none"
						stroke="currentColor"
						stroke-width="1.8"
						stroke-linecap="round"
					/>
				{:else}
					<path
						d="M16.4 9.2a4.4 4.4 0 0 1 0 5.6M19 6.9a7.9 7.9 0 0 1 0 10.2"
						fill="none"
						stroke="currentColor"
						stroke-width="1.8"
						stroke-linecap="round"
					/>
				{/if}
			</svg>
		</button>
		<input
			class="vol"
			type="range"
			min="0"
			max="1"
			step="0.05"
			value={volume}
			title="Volume"
			aria-label="Volume"
			on:input={(e) => set_volume(e.target.value)}
		/>

		<button
			class="mark"
			title={full ? "Leave full screen" : "Full screen"}
			aria-label={full ? "Leave full screen" : "Full screen"}
			on:click={toggle_full}
		>
			{#if full}
				<svg viewBox="0 0 24 24" aria-hidden="true">
					<path
						d="M9.5 4.5v5h-5M14.5 19.5v-5h5M14.5 4.5v5h5M9.5 19.5v-5h-5"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
						stroke-linecap="round"
						stroke-linejoin="round"
					/>
				</svg>
			{:else}
				<svg viewBox="0 0 24 24" aria-hidden="true">
					<path
						d="M4.5 9.5v-5h5M19.5 14.5v5h-5M4.5 14.5v5h5M19.5 9.5v-5h-5"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
						stroke-linecap="round"
						stroke-linejoin="round"
					/>
				</svg>
			{/if}
		</button>
	</div>
</div>

<style>
	/* The player is a column: the picture takes what is left, the row is as tall
	   as a hand needs. `min-height: 0` is load-bearing — a grid child that is a
	   scroller's parent must be allowed to shrink, or the row is pushed off.

	   It is also **the container the row below is judged by**: a container
	   query reads this box's own width, where the window's says nothing about
	   the stage a desk's right-hand panel left (`@container player`, below).
	   That costs `inline-size` containment — the element takes no inline size
	   from its contents (it is `width: 100%`, so it never did) and becomes a
	   containing block for absolutely-positioned descendants. The picture's
	   marks (`.big`, `.ring`, `.say`) anchor to `.screen`, their own
	   `position: relative` box one level in, so the containment moves none of
	   them. */
	.player {
		position: relative;
		display: grid;
		grid-template-rows: minmax(0, 1fr) auto;
		width: 100%;
		height: 100%;
		min-height: 0;
		container-type: inline-size;
		container-name: player;
		color: #fff;
	}
	.screen {
		position: relative;
		min-height: 0;
	}
	/* The adopted element is the shell's (`@stores/sound`), so it carries no
	   Svelte scope class: the picture is styled through `:global`, in the box
	   this view gave it. */
	.engine {
		position: absolute;
		inset: 0;
	}
	/* The cover: the record's poster still, until the shell's element has the
	   picture (`poster_at` composed the URL — a bare key would load nothing).
	   Absolute, so it neither sizes nor moves the box the stage gave this
	   player. */
	.still {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: #000;
	}
	.engine :global(video) {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: contain;
		background: #000;
	}
	/* The picture is a control with no words on it: the hand-shaped hint. */
	.screen:focus-visible,
	.big:focus-visible,
	.mark:focus-visible,
	.vol:focus-visible {
		outline: 2px solid var(--focus, #ffffffa6);
		outline-offset: 2px;
	}
	/* The mark over the picture: the same disc tavla's band draws, so a video
	   reads as one thing across the house. */
	.big {
		position: absolute;
		inset: 0;
		margin: auto;
		width: 64px;
		height: 64px;
		padding: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		border: none;
		border-radius: 50%;
		background: #0007;
		color: #fff;
		cursor: pointer;
	}
	.big svg {
		width: 26px;
		height: 26px;
		margin-left: 3px;
		fill: currentColor;
	}
	.big:hover {
		background: #000a;
	}
	/* The wait is the picture's own, and it is said: the same ring the tile
	   wears while it builds. */
	.ring {
		position: absolute;
		left: 50%;
		top: 50%;
		width: 34px;
		height: 34px;
		margin: -17px 0 0 -17px;
		opacity: 0.75;
		border: 3px solid currentColor;
		border-top-color: transparent;
		border-radius: 50%;
		animation: spin 0.8s linear infinite;
		pointer-events: none;
	}
	@keyframes spin {
		to {
			transform: rotate(360deg);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.ring {
			animation: none;
		}
	}
	/* A refusal, over the picture and under the hand: unmissable, with the raw
	   reason a `title` away (`docs/ui/plan.md` §The chat's own silence). */
	.say {
		position: absolute;
		left: 50%;
		bottom: 14px;
		transform: translateX(-50%);
		max-width: calc(100% - 28px);
		margin: 0;
		padding: 5px 12px;
		font-size: 0.85em;
		text-align: center;
		background: #000c;
		border: 1px solid #ffffff40;
		border-radius: 999px;
	}

	/* The row: everything the native bar had, drawn in one line on a desk. */
	.row {
		display: flex;
		align-items: center;
		gap: 4px;
		padding: 0 6px;
		min-height: 44px;
		background: #000;
	}
	/* The strip takes what is left — the widest thing in the row on purpose:
	   a timeline is what a hand reaches for most. `align-self` is explicit
	   because the marks are centred, and a centred line would leave the strip
	   at its own (empty) height. On a small screen it takes the whole of a
	   line — below. */
	.row :global(.bar) {
		flex: 1;
		min-width: 0;
		align-self: stretch;
	}
	.mark {
		flex: none;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 38px;
		height: 38px;
		padding: 0;
		color: #fff;
		background: none;
		border: none;
		border-radius: 50%;
		opacity: 0.85;
		cursor: pointer;
	}
	.mark:hover {
		opacity: 1;
		background: #ffffff26;
	}
	.mark svg {
		width: 20px;
		height: 20px;
		fill: currentColor;
	}
	.clock {
		flex: none;
		padding: 0 4px;
		font-size: 0.85em;
		font-variant-numeric: tabular-nums;
		opacity: 0.85;
		white-space: nowrap;
	}
	/* Our own volume slider: a rail and a bead, the same ink as the strip. */
	.vol {
		flex: none;
		width: 74px;
		margin: 0;
		appearance: none;
		-webkit-appearance: none;
		background: none;
		cursor: pointer;
	}
	.vol::-webkit-slider-runnable-track {
		height: 4px;
		border-radius: 999px;
		background: #ffffff3d;
	}
	.vol::-moz-range-track {
		height: 4px;
		border-radius: 999px;
		background: #ffffff3d;
	}
	.vol::-webkit-slider-thumb {
		appearance: none;
		-webkit-appearance: none;
		width: 12px;
		height: 12px;
		margin-top: -4px;
		border: none;
		border-radius: 50%;
		background: currentColor;
	}
	.vol::-moz-range-thumb {
		width: 12px;
		height: 12px;
		border: none;
		border-radius: 50%;
		background: currentColor;
	}
	/* **A narrow pane gives the strip a line of its own.** The line is the
	   *player's* own width, not the window's: the reported cram was a 900px
	   window whose right-hand panel left the stage 560px and the strip 248px of
	   a 9:19 timeline, which no viewport query can see — and the same 40em that
	   left the strip a 100px sliver at 412 (164px with a thumb's bigger marks)
	   cures both. Under it the strip takes the whole line (`order` first,
	   `flex-basis: 100%`) and the marks drop under it, a finger tall, play at
	   one end and the sound and full-screen marks at the other. A pane wider
	   than 40em keeps its one line. */
	@container player (max-width: 40em) {
		.row {
			flex-wrap: wrap;
		}
		.row :global(.bar) {
			order: -1;
			flex-basis: 100%;
		}
		/* The clock takes the room between the corner marks, so it sits on the
		   line's own centre. */
		.clock {
			flex: 1;
			text-align: center;
		}
	}
	/* The volume slider steps aside on a phone, and **only there**: a hand
	   holds the hardware's volume. It is not a width's business — once the
	   strip has a line of its own (above) the slider no longer takes it, and a
	   desk's narrow pane has no hardware volume to fall back on, so hiding it
	   by width would take away the only level control. */
	@media (pointer: coarse) {
		.vol {
			display: none;
		}
	}
	/* A phone's marks are a finger tall, and its clock a touch smaller. */
	@media (pointer: coarse) {
		.mark {
			width: 44px;
			height: 44px;
		}
		.clock {
			font-size: 0.8em;
		}
	}
</style>
