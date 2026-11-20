<script>
	/**
	 * **A hand's one act** (`docs/vidni.md` §2, §3, §5.7): "play this on the
	 * screen", a picker of the screens that are up, and — once cast — the
	 * three things a hand may do to a screen. It lives in the shell, beside the
	 * one sound, because that is the surface that already names a record
	 * (`@stores/sound`): a video's and a sound's cast are the same act, and the
	 * record is whatever the shell is holding.
	 *
	 * **The picker is not a directory read.** There is no member-visible device
	 * list in this tree; a screen makes itself pickable by echoing its `stage`
	 * row (`@stores/screens::screens$`, the box's own freshness window). A device
	 * left in the list since made a hand is still offered — a pose replicates to
	 * nobody — so the *named device* refuses it and the sentence says so.
	 *
	 * **A hand reads the screen's clock** (`docs/vidni.md` §7.1, §7.7): once it
	 * has cast, the screen's own echo (`@stores/screens::claim`) draws a live
	 * strip here — the name if there is one, else the device id; `m:ss / m:ss`;
	 * and playing or paused. That is the answer the old one-row cue could not
	 * give, because the screen overwrote the hand's row with its own heartbeat.
	 * Drift correction (a `seek` when the echo is more than ~1.5 s off) is slice
	 * B's; the seam is this strip's clock.
	 *
	 * **The hand is told when it loses the screen** (§7.4): it holds the cue row it
	 * wrote (`@stores/screens::claim`), and a hand's act from another device
	 * after its own word is "Another hand took the screen." — said here, in the
	 * place it asked, because a hand's own act answered is not a notification.
	 */
	import { onDestroy } from "svelte";
	import { sound } from "@stores/sound";
	import { pose$ } from "@stores/pose";
	import { cast, claim, claimed$, refresh_screens, screens$ } from "@stores/screens";
	import { strip_of } from "./cue.js";

	/** The screen this hand most recently cast to, and the release of its row. */
	let device = "";
	let releasing = null;
	/** "" — the picker; otherwise the sentence the hand is owed. */
	let open = false;
	let said = "";
	let busy = false;

	$: hand = $pose$ === "hand";
	$: held = !!$sound.src;
	// **The live strip** (`docs/vidni.md` §7.7): the screen's own echo, read as
	// the name (or the device id), the clock and whether it is playing.
	$: strip = strip_of(device, $claimed$?.stage);
	// A hand with nothing held has nothing to cast: the act goes with the sound,
	// as the machine's gear goes with the pause.
	$: if (!hand || !held) close();

	/** The line under the picker: the screen's own answer first, then who has it. */
	$: status = $claimed$
		? $claimed$.taken
			? "Another hand took the screen."
			: $claimed$.row?.verb === "refused"
				? "This device is a hand — nothing was sent."
				: device
					? `Playing on ${device}`
					: ""
		: device
			? `Playing on ${device}`
			: "";

	function close() {
		releasing?.();
		releasing = null;
		device = "";
		open = false;
		said = "";
	}

	onDestroy(close);

	/** One write to the chosen screen. A failed write is said, never swallowed. */
	async function send(verb, extra = {}) {
		if (!device) return;
		busy = true;
		try {
			await cast(device, verb, extra);
			said = "";
		} catch (e) {
			said = e?.message ?? "The box wouldn't take that.";
		} finally {
			busy = false;
		}
	}

	/** **Send what the shell is holding** — the one act, to the screen this
	 *  hand has chosen. A hand that picks a second record on its own player
	 *  presses this again, and the screen changes under the cue. */
	function send_current() {
		send("play", {
			record: $sound.id || "",
			// the hand's believed kind — a hint the screen gates against the
			// record's fetched probe (`docs/vidni.md` §4)
			kind: $sound.kind || "audio",
		});
	}

	/** Cast to a screen, and start watching its row: the line, the three
	 *  controls, and whether another hand takes it (§2). */
	function pick(next) {
		close();
		device = next;
		releasing = claim(next);
		open = true;
		send_current();
	}

	/** Back to the list of screens that are up, keeping nothing. */
	function another() {
		releasing?.();
		releasing = null;
		device = "";
		said = "";
		refresh_screens();
		open = true;
	}

	function toggle() {
		if (open) return close();
		said = "";
		// The picker opens on the box's latest answer, not last minute's.
		refresh_screens();
		open = true;
	}

	/** What a picker row says a screen is showing, in the row's own words (a
	 *  `stage` row: `playing` and the element's clock). */
	const shown = (row) =>
		row.playing ? "playing" : row.position > 0 ? "paused" : "nothing playing";

	async function stop() {
		await send("stop");
		close();
	}
</script>

{#if hand && held}
	<div class="cast" class:open>
		<button
			class="act"
			aria-label="Play on the screen"
			title="Play on the screen"
			on:click={toggle}
		>
			<!-- one screen, one arrow going into it -->
			<svg viewBox="0 0 24 24" aria-hidden="true">
				<path d="M3 5h18v12H3zM8 21h8" />
				<path class="in" d="M9 9.5 12 12l-3 2.5" />
			</svg>
		</button>
		{#if open}
			<div class="picker">
				{#if device}
					<p class="line" data-cast-status>{status}</p>
					<!-- the screen's own echo: its name (or the device id), its clock,
					     and whether it is playing (`docs/vidni.md` §7.7) -->
					{#if strip}
						<p class="strip" data-cast-strip>
							<span class="who" data-cast-name>{strip.name}</span>
							<span class="clock" data-cast-clock>{strip.clock}</span>
							<span class="what" data-cast-what>{strip.said}</span>
						</p>
					{/if}
					{#if said}<p class="said">{said}</p>{/if}
					<div class="acts">
						<button on:click={send_current} disabled={busy}>Play this</button>
						<button on:click={() => send("pause")} disabled={busy}>Pause</button>
					</div>
					<div class="acts">
						<button on:click={() => send("skip")} disabled={busy}>Skip</button>
						<button on:click={stop} disabled={busy}>Stop</button>
						<button class="another" on:click={another}>Another screen…</button>
					</div>
				{:else}
					<p class="line">Play on the screen…</p>
					{#each $screens$ as row (row.device)}
						<button class="screen" on:click={() => pick(row.device)}>
							<span class="name">{row.device}</span>
							<span class="what">{shown(row)}</span>
						</button>
					{:else}
						<p class="said">No screen is up. Turn one on and it will say so here.</p>
					{/each}
				{/if}
			</div>
		{/if}
	</div>
{/if}

<style>
	/* A hand's corner: one act, and the picker it opens. Fixed, because the
	   shell's corner stack is the launcher's and a hand is not always in it. */
	.cast {
		position: fixed;
		right: 1.2rem;
		bottom: 1.2rem;
		z-index: 30;
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.7rem;
	}

	.act {
		width: 3rem;
		height: 3rem;
		/* **The button's own padding and margin, off.** water.css dresses every
		   `<button>` with 10px of padding, 30px each side, and a 6px right/bottom
		   margin. At 3rem a side (51px in a hand, 57px on a desk) the 30px inline
		   padding left the icon a content box of no width at all — so the cast act
		   drew as a blank pale disc — and the same padding floored the button's
		   min-content width at 62px while its height stayed 3rem, which is why it
		   was an ellipse on a phone (62×51 measured) and only looked round on a
		   desk (62×57). The identity card's doors (`Identity.svelte`'s `.act`)
		   reset both for exactly this reason; this is the same button in its
		   floating pose. */
		padding: 0;
		margin: 0;
		display: grid;
		place-items: center;
		border-radius: 999px;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		box-shadow: 0 2px 14px rgba(0, 0, 0, 0.18);
		cursor: pointer;
	}

	.act svg {
		width: 60%;
		height: 60%;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.7;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	.act svg .in {
		stroke-width: 2;
	}

	.picker {
		min-width: min(18rem, 78vw);
		max-width: 22rem;
		padding: 0.7rem;
		border-radius: 0.8rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		box-shadow: 0 6px 28px rgba(0, 0, 0, 0.22);
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
	}

	.line {
		margin: 0 0.2rem 0.2rem;
		font-size: 0.88rem;
		opacity: 0.85;
	}

	/* The screen's live echo — legible, not a debug line: the name on one line
	   (a screen has almost no input, so a hand may name it, §7.4), and its clock
	   and state under it. Tabular figures so the moving seconds do not jitter. */
	.strip {
		margin: 0 0.2rem 0.35rem;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.15rem 0.6rem;
		font-variant-numeric: tabular-nums;
	}

	.strip .who {
		font-size: 0.95rem;
		font-weight: 600;
	}

	.strip .clock {
		font-size: 1.15rem;
		letter-spacing: 0.02em;
	}

	.strip .what {
		font-size: 0.82rem;
		opacity: 0.7;
		text-transform: lowercase;
	}

	.said {
		margin: 0 0.2rem;
		font-size: 0.82rem;
		opacity: 0.7;
	}

	.screen,
	.acts button {
		display: flex;
		justify-content: space-between;
		gap: 0.8rem;
		padding: 0.55rem 0.7rem;
		border-radius: 0.5rem;
		border: 1px solid transparent;
		background: rgba(127, 127, 127, 0.12);
		color: inherit;
		font: inherit;
		cursor: pointer;
		text-align: left;
	}

	.screen:hover,
	.acts button:hover {
		background: rgba(127, 127, 127, 0.22);
	}

	.screen .name {
		font-weight: 600;
	}

	.screen .what {
		opacity: 0.65;
	}

	.acts {
		display: flex;
		gap: 0.4rem;
	}

	.acts button {
		flex: 1;
		justify-content: center;
	}
</style>
