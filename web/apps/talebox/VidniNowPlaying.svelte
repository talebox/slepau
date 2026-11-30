<script>
	/**
	 * **The room's now-playing line** (`docs/vidni.md` §7.3) — the bed's own
	 * name, who made it, and how far through it is: the one answer a television
	 * owes a person who walked in mid-song. It is **not** the transport's: the
	 * transport draws the three controls, and a caption in its row lands on them
	 * when the hairline is thin (the owner, 2026-11-26). So this is its own
	 * drawing, placed where a shape leaves room:
	 *
	 * - under the **ring** (`shape="ring"`), in the empty band below the dial;
	 * - in the **top-left corner** (`shape="corner"`) while a note or a picture
	 *   holds the middle and the hairline is at the bottom — clear of both.
	 *
	 * **What it does not own**: which record is playing, its clock, or whether it
	 * is a session — the room passes the sound store's own fields. It only draws
	 * them; a bed with no name yet draws nothing.
	 */
	/** The bed's record title (`@stores/sound::title`). */
	export let title = "";
	/** Its artist and album — the record's tags, empty when it has none. */
	export let artist = "";
	export let album = "";
	/** The bed's clock, seconds (`@stores/sound`). */
	export let position = 0;
	export let duration = 0;
	/** `"ring"` under the dial, `"corner"` while a note/picture holds the room. */
	export let shape = "ring";

	/** `m:ss`, the house's one clock spelling (`@utils/media::played_pretty`, the
	 *  same readout `SoundPill` and the strip draw — `cue.js::clock_of`). The
	 *  door floors the second and there is no dash: an unknown length draws no
	 *  clock at all here (the `{#if}` below), and a position the owner refuses is
	 *  `0:00`, never `—:—`. */
	import { clock_of } from "./cue.js";
</script>

{#if title || artist || album}
	<!-- **the box is reserved; only the words change in it** (the owner, 2026-12-06:
	     the title/artist/time strip must not jump when the item changes): all three
	     lines are always drawn while there is a name at all, so a record with an
	     artist after one without does not move the title's line — `.now` is
	     bottom-anchored, so an absent line would grow the box upward and lift every
	     line above it. An empty line still takes its own height (`.who`/`.clock`). -->
	<div class="now" class:corner={shape !== "ring"}>
		<p class="what" data-vidni-track>{title}</p>
		<p class="who" data-vidni-who>{artist}{artist && album ? " — " : ""}{album}</p>
		<p class="clock" data-vidni-clock>{duration > 0 ? clock_of(position, duration) : ""}</p>
	</div>
{/if}

<style>
	.now {
		position: absolute;
		display: flex;
		flex-direction: column;
		gap: 0.12em;
		max-width: min(70vw, 40rem);
		color: rgba(247, 247, 247, 0.86);
		text-align: center;
		pointer-events: none;
	}

	/* under the ring: the room's centre is the dial's own box, so the caption
	   sits **below the band**, not just below the rim — the dial's waveform band
	   and its tick are drawn on the ring itself, and a caption 2.4rem under the
	   rim had the tick crossing the title whenever a track was near its end (the
	   owner, 2026-11-27: "move the words lower so they don't clash"). The gap
	   scales with the room, so a ten-foot screen and a laptop both clear it. */
	.now:not(.corner) {
		left: 50%;
		transform: translateX(-50%);
		bottom: calc(50% - var(--room-dial) / 2 - clamp(3.6rem, 8vh, 5.4rem));
	}

	/* over a note or a picture: **the same now-playing line as the sound page,
	   in the bottom-right corner** — the corner the hairline's controls moved to
	   (the owner, 2026-11-26). One corner wears both, so a note or a picture
	   keeps the sound's own information without borrowing a video player's
	   bottom bar, and it is never in the hairline's row. */
	.now.corner {
		right: clamp(1rem, 3vw, 2.4rem);
		left: auto;
		top: auto;
		bottom: calc(clamp(1rem, 3vh, 2.4rem) + 4.2rem);
		text-align: right;
		padding: 0.4em 0.7em;
		border-radius: 0.6rem;
		background: rgba(0, 0, 0, 0.35);
		max-width: min(62vw, 34rem);
	}

	.now p {
		margin: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **one line each, even when the record says nothing on it**: the space is
	   reserved so a track change changes words, never the caption's geometry (the
	   ring's caption is bottom-anchored — an absent line moves everything above it) */
	.now .who,
	.now .clock {
		min-height: 1.2em;
	}

	.what {
		font-size: clamp(0.95rem, 2vmin, 1.4rem);
		font-weight: 600;
	}

	.who {
		font-size: clamp(0.75rem, 1.5vmin, 1rem);
		opacity: 0.76;
	}

	.clock {
		font-size: clamp(0.72rem, 1.4vmin, 0.95rem);
		opacity: 0.6;
		font-variant-numeric: tabular-nums;
	}
</style>
