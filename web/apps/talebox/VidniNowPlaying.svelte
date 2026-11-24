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

	/** `m:ss`, the house's one clock spelling (`Player.svelte`, `SoundPill`). */
	const clock = (n) => {
		const s = Math.max(0, Math.floor(Number(n) || 0));
		return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
	};
</script>

{#if title || artist || album}
	<div class="now" class:corner={shape !== "ring"}>
		{#if title}<p class="what" data-vidni-track>{title}</p>{/if}
		{#if artist || album}
			<p class="who" data-vidni-who>{artist}{artist && album ? " — " : ""}{album}</p>
		{/if}
		{#if duration > 0}
			<p class="clock" data-vidni-clock>{clock(position)} / {clock(duration)}</p>
		{/if}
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
	   sits just below its rim — clear of the three controls either side */
	.now:not(.corner) {
		left: 50%;
		transform: translateX(-50%);
		bottom: calc(50% - var(--room-dial) / 2 - 2.4rem);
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
