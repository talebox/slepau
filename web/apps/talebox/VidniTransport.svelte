<script>
	/**
	 * **The room's one transport** (`docs/vidni.md` §7.3) — three buttons, in
	 * every shape the stage wears: the bed's **ring** (`@comps/Waveform`'s dial at
	 * the gear's own diameter, the three controls in its hollow), the **hairline**
	 * under a note or a picture, and a **video's guest strip** along the bottom.
	 * One transport, never two: this strip is what a hand presses, whichever shape
	 * it wears — and what the room's keys toggle (`Vidni.svelte::remote_key`),
	 * never a window a focus walks.
	 *
	 * **What this file owns**: the drawing of the three shapes, the words each
	 * button says, and the rule that a strip that goes away blurs what it held.
	 * **What it does not own**: which shape is up
	 * (`transport`, `shown`, `ring_shape`, `ring_up`), what a press *means* — the
	 * room's acts (`skip()`/`rewind()` on the bed, `present_step`/`present_toggle`
	 * on a video) are dispatched as events — nor whether the bed is on a session
	 * (`songs`, published by the room). It reads no store the room already reads:
	 * the numbers arrive as props.
	 *
	 * **Nothing here takes the focus** (the owner, 2026-11-30: the focus look was
	 * *"ugly"*): the three buttons are `tabindex="-1"`, and the room's remote is
	 * the page's key handler (`Vidni.svelte::remote_key`) — a television has no
	 * tab walk, and a centre press that landed on a focused control was the bug.
	 * The one state a control has is the press under a hand (`:active`).
	 */
	import { createEventDispatcher } from "svelte";
	import Waveform from "@comps/Waveform.svelte";
	/** The film's clock, `0:07 / 0:44` — `cue.js::clock_of`, the house's readout
	 *  (`@utils/media::played_pretty`, the one floored second every face reads). */
	import { clock_of } from "./cue.js";
	import { dip } from "@utils/dip";

	/** `"full" | "hairline" | "video" | "none"` — the shape the strip wears. */
	export let transport = "none";
	/** Is the strip on the glass? A video's is a guest (`stage.js::transport_shown`). */
	export let shown = false;
	/** Is the bed's ring the strip's shape (a bed is here, and no hairline/video)? */
	export let ring_shape = false;
	/** Is the ring *up* — the bed's layer has painted its first frame? */
	export let ring_up = false;
	/** Is the bed on a session? The two skips mean its items, and say so. */
	export let songs = false;
	/** The bed's element is playing (`@stores/sound`). */
	export let sound_playing = false;
	/** The presentation's video is playing (`@stores/screens`). */
	export let present_playing = false;
	/** The bed's clock, seconds — the ring's playhead. */
	export let position = 0;
	/** The dial's buckets, per record (`@stores/peaks`), `null` until they land. */
	export let peaks = null;
	/** The length the ring's buckets were built at, seconds. */
	export let secs = 0;
	/** The presentation video's own clock and name (`@stores/screens::present$`, and
	 *  the layer's `item.title`) — a film's transport is its own (`§7.3`). */
	export let present_position = 0;
	export let present_duration = 0;
	export let present_title = "";

	const dispatch = createEventDispatcher();

	/** the transport's strip, bound: a browser's own focus can still land inside a
	 *  strip that is going, and a ring nobody can see is worse than none */
	let strip;

	// **nothing invisible keeps the focus** (§7.3): the moment the strip goes, a
	// ring left on one of its buttons is a focus nobody can see or find again
	$: if (!shown && strip && strip.contains(document.activeElement)) document.activeElement.blur();
</script>

<!-- **A video's is away by default** (#154): a gesture brings it back for
     `STRIP_MS`, and a paused picture keeps it (`stage.js::transport_shown`).
     Hidden means hidden: `inert`/`aria-hidden`, `tabindex="-1"` and no
     pointer, so a tap, a D-pad and a focus ring all miss it. -->
<div
	class="transport"
	class:hairline={transport === "hairline"}
	class:video={transport === "video"}
	class:ring={ring_shape}
	class:up={ring_up}
	class:away={!shown}
	data-vidni-transport={transport}
	aria-hidden={shown ? undefined : "true"}
	inert={shown ? undefined : true}
	bind:this={strip}
>
	{#if ring_shape}
		<!-- **the ring**: the family's own dial (`pose="ring"` — the same
		     drawing the viewer's player wears), in the gear's own box, so the
		     cross-fade is in place and the rim lands where the teeth were. The
		     dial's angle *is* the seek position (its arc and head are the
		     progress), which is why the ring does not turn: a turning dial
		     would move the playhead. It leaves as ink (`@utils/dip`): the box
		     plays the out, and the drawing stays mounted for its length. -->
		<div class="dial" data-vidni-ring={ring_up ? "up" : "down"} out:dip>
			<Waveform
				pose="ring"
				{peaks}
				{secs}
				{position}
				playing={sound_playing}
				on:seek={(e) => dispatch("seek", e.detail)}
			/>
		</div>
	{/if}
	{#if transport === "video"}
		<!-- **A film's chrome** (§7.3): the title at the top, the clock at the
		     bottom, and a black gradient from each edge — present only while the
		     strip is (`shown`), so a film with no gesture on it is the film
		     alone. Fixed, so the title is at the room's top whatever the bottom
		     strip's own box is. -->
		<div class="video-scrim top" aria-hidden="true"></div>
		<div class="video-top">
			{#if present_title}<p class="video-title">{present_title}</p>{/if}
		</div>
		<div class="video-scrim bottom" aria-hidden="true"></div>
		{#if present_duration > 0}
			<p class="video-time">{clock_of(present_position, present_duration)}</p>
		{/if}
	{/if}
	<div class="row">
		<button
			tabindex="-1"
			aria-label={transport === "video"
				? "Back 10 seconds"
				: songs
					? "Previous song"
					: "Back to the start"}
			on:click={() => dispatch("back")}
		>
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<path d="M11 6 5 12l6 6M19 6l-6 6 6 6" />
			</svg>
		</button>
		<button
			class="go"
			tabindex="-1"
			aria-label={transport === "video"
				? present_playing
					? "Pause"
					: "Play"
				: sound_playing
					? "Pause"
					: "Play"}
			on:click={() => dispatch("toggle")}
		>
			{#if transport === "video" ? present_playing : sound_playing}
				<!-- Two bars, **stroked**: this path has no area, so a filled
				     one is an invisible button (seen on WebKitGTK 2026-11-21) —
				     `.bars` turns the fill off and the stroke on. -->
				<svg class="bars" viewBox="0 0 24 24" aria-hidden="true">
					<path d="M8 5v14M16 5v14" />
				</svg>
			{:else}
				<svg viewBox="0 0 24 24" aria-hidden="true">
					<path d="M7 4l13 8-13 8z" />
				</svg>
			{/if}
		</button>
		<button
			tabindex="-1"
			aria-label={transport === "video"
				? "Forward 10 seconds"
				: songs
					? "Next song"
					: "Forward 10 seconds"}
			on:click={() => dispatch("forward")}
		>
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<path d="M13 6l6 6-6 6M5 6l6 6-6 6" />
			</svg>
		</button>
	</div>
</div>

<style>
	.transport {
		position: absolute;
		inset: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		/* **one proportion for every shape**: the skips are a fixed fraction of
		   the play, so the ring, the hairline and a video's strip read as one
		   family — each shape changes `--go` only. */
		--go: clamp(5.5rem, 14vmin, 9rem);
		--skip: calc(var(--go) * 0.72);
		gap: clamp(1.5rem, 5vw, 3.5rem);
		/* the strip is the whole room so the group can sit on its centre; only
		   the controls take a press (`@stores/screens`' hairline is under a note) */
		pointer-events: none;
	}

	/* **The row is the same three buttons in every shape** — `display: contents`
	   leaves them the strip's own flex items, so the hairline, the video's strip
	   and the ring's hollow lay out from the rules below and never from a second
	   copy of the markup. */
	.transport .row {
		display: contents;
	}

	/* **The ring** (§7.3): the dial fills the gear's own box, and the transport
	   sits in its hollow — the skips just outside the rim, the way the house puts
	   them either side of the middle. It fades on the same 2 s as the gear it
	   replaces, and its hidden state must not be pressable (an invisible button
	   is the worst of both). */
	.transport.ring {
		--go: clamp(5rem, 11vmin, 7rem);
		/* the rim's own half, less the control's: the row is centred on the room, so
		   each gap places a skip just past the band (measured: the four-fifths bound
		   the lane holds is met at both sizes) */
		gap: calc(var(--room-dial) / 2 - var(--go) / 2 - 8px);
		opacity: 0;
		transition: opacity var(--vidni-fade, 2000ms) ease-in-out;
	}

	.transport.ring.up {
		opacity: 1;
	}

	.transport.ring:not(.up) button {
		pointer-events: none;
	}

	.transport .dial {
		position: absolute;
		inset: 0;
		margin: auto;
		width: var(--room-dial);
		height: var(--room-dial);
		/* the dial's *band* is a scrub surface of its own (its grip opts back in);
		   the black around it stays the room's ground */
		pointer-events: none;
	}

	.transport button {
		pointer-events: auto;
		display: grid;
		place-items: center;
		width: var(--skip);
		height: var(--skip);
		padding: 0;
		border-radius: 999px;
		/* **no outline on the glass** (the owner, 2026-11-27): three white rings
		   read as three buttons on a control panel, and the room is not one. The
		   glyphs sit on the room; the primary keeps its own dark body so the
		   play/pause is still the one you can find from a sofa. No focus ring
		   follows: these controls are not tab stops any more (2026-11-30). */
		border: 0;
		background: none;
		color: #fff;
		cursor: pointer;
	}

	.transport button:hover {
		background: rgba(0, 0, 0, 0.6);
	}

	/* **A press is the only state a control has** (the owner, 2026-11-30: the
	   focus look was *"ugly"*). The ring that used to be drawn here — 3px, then
	   a dark halo so it could be read over a pale cover — is gone with the walk
	   that found it: the buttons are `tabindex="-1"` and a remote's centre is
	   the page's key (`Vidni.svelte::remote_key`), so a control is never focused
	   by a television and the glass stays one calm picture. `:active` is kept
	   for the hand on the glass (`transforms` would move the glyph off its
	   mezzotint; an ink behind it is enough). */
	.transport button:active {
		background: rgba(0, 0, 0, 0.72);
	}

	.transport .go {
		width: var(--go);
		height: var(--go);
	}

	/* **The hairline** (`docs/vidni.md` §7.3, the owner's word): the bed's own
	   ten-foot controls, thinned to a quiet cluster in the **bottom-right
	   corner** while a note or a picture has the middle. **Not** a bottom-centre
	   strip: that is a video player's shape, and a picture with those controls
	   reads as a film (the owner, 2026-11-26) — a corner pill says "the music is
	   still here" without borrowing a video's chrome. Still tappable — a hand on
	   the glass can pause what is playing under the words. */
	.transport.hairline {
		--go: clamp(2.2rem, 4.2vmin, 2.8rem);
		inset: auto clamp(1rem, 3vw, 2.4rem) clamp(1rem, 3vh, 2.4rem) auto;
		height: auto;
		gap: clamp(0.6rem, 1.6vw, 1rem);
		padding: 0.4rem 0.6rem;
		border-radius: 999px;
		border: 1px solid rgba(247, 247, 247, 0.18);
		background: rgba(0, 0, 0, 0.35);
	}

	.transport.hairline button,
	.transport.hairline .go {
		background: rgba(0, 0, 0, 0.3);
		opacity: 0.82;
	}

	/* **The video's own transport** (`docs/vidni.md` §7.3): the same three
	   controls, on a strip along the bottom of the room — sofa-sized, not the
	   hairline's thinned ten-foot row, because this is the film's only chrome.
	   Its scrim is a gradient to black and it has **no 1px rule**: a rule is the
	   hairline's word for "the bed is under a note or a picture", and a video has
	   nothing under it. */
	.transport.video {
		/* **smaller than the sofa's 140 px**, but never under the lane's 56 px
		   reach (`docs/vidni.md` §7.3: a control read from a sofa, even while a
		   film plays) — `--skip` is 0.72 of this. */
		--go: clamp(4.9rem, 8vmin, 5.2rem);
		inset: auto 0 0 0;
		height: clamp(6rem, 15vmin, 9rem);
		align-items: center;
		gap: clamp(2rem, 6vw, 4.5rem);
		transition: opacity 200ms ease-in-out, visibility 0s;
	}

	/* the two gradient edges a film's chrome needs, and nothing else: a title's
	   band at the top and the controls' band at the bottom */
	.video-scrim {
		position: fixed;
		left: 0;
		right: 0;
		pointer-events: none;
	}

	.video-scrim.top {
		top: 0;
		height: clamp(6rem, 16vmin, 10rem);
		background: linear-gradient(to bottom, rgba(0, 0, 0, 0.78), rgba(0, 0, 0, 0));
	}

	.video-scrim.bottom {
		bottom: 0;
		height: clamp(7rem, 18vmin, 11rem);
		background: linear-gradient(to top, rgba(0, 0, 0, 0.82), rgba(0, 0, 0, 0));
	}

	.video-top {
		position: fixed;
		top: clamp(1rem, 3vh, 2rem);
		left: clamp(1rem, 3vw, 2.4rem);
		right: clamp(1rem, 3vw, 2.4rem);
		pointer-events: none;
	}

	.video-title {
		margin: 0;
		font-size: clamp(1.05rem, 2.4vmin, 1.7rem);
		font-weight: 600;
		color: #f7f7f7;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	.video-time {
		position: fixed;
		right: clamp(1rem, 3vw, 2.4rem);
		bottom: clamp(0.5rem, 1.4vh, 0.9rem);
		margin: 0;
		font-size: clamp(0.72rem, 1.5vmin, 1rem);
		font-variant-numeric: tabular-nums;
		color: rgba(247, 247, 247, 0.72);
		pointer-events: none;
	}

	/* **Away** (§7.3): not drawn, not pressed and not read. An `opacity: 0`
	   alone is still a button a tap finds, and `visibility: hidden` is what
	   takes it off the glass for good — the owner's bug has a second half — so
	   the strip goes `visibility: hidden` once its fade has run (`transition`
	   holds it for the 200ms) and it carries `aria-hidden`/`inert`
	   (`VidniTransport.svelte`). Its buttons are `tabindex="-1"` in every shape,
	   shown or away. */
	.transport.video.away {
		opacity: 0;
		visibility: hidden;
		transition: opacity 200ms ease-in-out, visibility 0s 200ms;
	}

	/* **And not pressed.** `shell.scss` lets every control under #chrome opt back
	   into the pointer with an ID (`#chrome :is(a[href], button)`), which no
	   class-only rule can outrank — so this one names the chrome it is under, or
	   an invisible strip would still take the tap. */
	#chrome .transport.video.away button {
		pointer-events: none;
	}

	.transport svg {
		width: 46%;
		height: 46%;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.transport.hairline svg {
		width: 54%;
		height: 54%;
		stroke-width: 2.2;
	}

	.transport .go svg {
		fill: currentColor;
		stroke: none;
	}

	/* The pause mark is two strokes, not a shape: filled, it draws nothing. */
	.transport .go svg.bars {
		fill: none;
		stroke: currentColor;
		stroke-width: 3;
		stroke-linecap: round;
	}

	/* the cut: the fade is the only motion this cut removes — the ring and the
	   video's strip */
	@media (prefers-reduced-motion: reduce) {
		.transport.ring,
		.transport.video,
		.transport.video.away {
			transition: none;
		}
	}
</style>
