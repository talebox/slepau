<script>
	/**
	 * **A screen's card** (`docs/ui/rilti.dedup.md` §3) — one layout for every row
	 * the room draws: the sleeve where there is one, the two lines, the three
	 * transport glyphs (drawn always, dimmed where they cannot act), the row's one
	 * door, the clock, and the wave as the floor. What a shape changes is the
	 * words and the flags it was handed, never the bones: a row cannot be
	 * half-drawn because a prop happened to be empty.
	 *
	 * **It asks no store.** `row` is the caller's fold (`Screens.svelte`) and every
	 * verb leaves as an event, so the room keeps one fold of the playhead.
	 *
	 * **Three rows, one markup**: `shape` names which of the room's rows this is —
	 * `read` (the screen this hand is on), `sound` (this hand's own sound) and
	 * `screen` (a screen this hand is not on). It decides the row's hooks and its
	 * door's ink, and nothing else.
	 */
	import { createEventDispatcher } from "svelte";
	import Waveform from "@comps/Waveform.svelte";
	import { SCREEN } from "@comps/marks.js";

	const dispatch = createEventDispatcher();

	/** **One row's facts**, folded once by the caller:
	 *  - `device` — the screen it is about ("" for this hand's own sound)
	 *  - `attach` — the word the *card* is a door by; "" when the card is no press
	 *    (the screen this hand is on, this hand's own sound: §7.2 — a hand that
	 *    already answered *where to?*, and a hand scrubbing its own sound)
	 *  - `door` — the word the row's door glyph carries; "" draws none
	 *  - `sleeve`, `title`, `line`, `clock` — the drawing's ink, already folded
	 *  - `wave` — `{peaks, secs, position, playing}` or null: the floor, and the
	 *    Play/Pause glyph's own question
	 *  - `prev`, `toggle`, `skip` — what the screen can be asked to do. A false
	 *    flag draws the glyph **disabled**, never absent (the owner, 2026-11-29:
	 *    *"make them so the next/prev buttons don't hide but look disabled"*): a
	 *    row that loses a control moves every word and wave under it. */
	export let row = {
		device: "",
		attach: "",
		door: "",
		sleeve: "",
		title: "",
		line: "",
		clock: "",
		wave: null,
		prev: false,
		toggle: false,
		skip: false,
	};
	/** `"read"`, `"sound"` or `"screen"` — see the header. */
	export let shape = "screen";

	$: playing = !!row.wave?.playing;
</script>

<div
	class="screen"
	class:doored={!!row.attach}
	data-screen={shape === "sound" ? null : row.device}
	data-attached={shape === "read" ? "1" : null}
	data-local={shape === "sound" ? "1" : null}
>
	<!-- **A detached screen's card is the door** (the owner, 2026-11-30: *"it
	     should still behave the same clicking anywhere but the controls attaches"*):
	     a sibling under everything the row draws, as the pill's own door is, and
	     `class:doored` is what lets the ink through to it. -->
	{#if row.attach}
		<button
			class="door"
			type="button"
			on:click={() => dispatch("take")}
			aria-label={row.attach}
			title={row.attach}
		>
			<!-- **and the door says it is one** (the owner, 2026-11-28): the low screen
			     mark at the card's top centre, on the door's own layer, under every word
			     the row draws and no control of its own. -->
			<svg class="hint" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
				><path d={SCREEN} /></svg
			>
		</button>
	{/if}
	<div class="top">
		<!-- the sleeve: 2.4em of the row's own type — a record is what a hand
		     recognises across a room (`cue.js::poster_of`) -->
		{#if row.sleeve}
			<span class="pic" aria-hidden="true"><img src={row.sleeve} alt="" loading="lazy" /></span>
		{/if}
		<!-- **the words are the elastic part**, never the wave: a title gives way with
		     an ellipsis rather than being squeezed by a graphic -->
		<span class="what">
			<strong title={row.title}>{row.title}</strong>
			<span title={row.line}>{row.line}</span>
		</span>
		<!-- **the row's one door**: the release at a screen this hand is on, the cast at
		     its own sound — the screen mark, in the accent where the row *is* the screen
		     the hand is on (§3). Its word is the caller's, so no glyph stands for a door
		     that cannot act (`cue.js::cast_door_of`). -->
		{#if row.door}
			<button
				class="go"
				class:on={shape === "read"}
				type="button"
				on:click={() => dispatch("door")}
				aria-label={row.door}
				title={row.door}
			>
				<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
					><path d={SCREEN} /></svg
				>
			</button>
		{/if}
		<!-- **three glyphs in the pill's own order** (§7.3), and the middle one is that
		     screen's transport: nothing is claimed and nothing attached by pressing it -->
		<button
			class="go"
			type="button"
			disabled={!row.prev}
			on:click={() => dispatch("prev")}
			aria-label="previous"
			title="previous"
		>
			<span class="back" aria-hidden="true"></span>
		</button>
		<button
			class="go"
			type="button"
			disabled={!row.toggle}
			on:click={() => dispatch("toggle")}
			aria-label={playing ? "Pause" : "Play"}
			title={playing ? "Pause" : "Play"}
		>
			{#if playing}<span class="pause" aria-hidden="true"></span>{:else}
				<span class="play" aria-hidden="true"></span>{/if}
		</button>
		<button
			class="go"
			type="button"
			disabled={!row.skip}
			on:click={() => dispatch("skip")}
			aria-label="next"
			title="next"
		>
			<span class="skip" aria-hidden="true"></span>
		</button>
		<!-- **the reading comes last** (the owner, 2026-11-29: *"move the clock after
		     the actions"*): the presses sit where the thumb reaches, the number is what
		     the row has to say once the press is made. A still draws none
		     (`cue.js::transport_of`). -->
		{#if row.clock}<span class="clock">{row.clock}</span>{/if}
	</div>
	<!-- **the wave is the row's floor**: a seeker only where there is something to seek.
	     **The face arrives as ink and is let go as a cut** — this row is a keyed
	     `{#each}` item, and an `out:` here would hold its DOM in the flow for every
	     pending outro (`#268`'s measured 122 px; `screens.test.js` holds it). -->
	{#if row.wave}
		<span class="wave" aria-hidden="true">
			<Waveform
				pose="strip"
				peaks={row.wave.peaks}
				secs={row.wave.secs}
				position={row.wave.position}
				playing={row.wave.playing}
				on:seek={(e) => dispatch("seek", e.detail)}
			/>
		</span>
	{/if}
</div>

<style>
	/* **a row is a card** like every surface it stands among — `--background` and a
	   hairline, an 8px corner — because the room hangs off the identity card (Shell). */
	.screen {
		position: relative;
		/* the door is a positioned layer under the row's ink, so the row needs a context of
		   its own — the pill's rule (`SoundPill.svelte`) */
		isolation: isolate;
		display: flex;
		flex-direction: column;
		min-width: 0;
		overflow: hidden;
		border-radius: 8px;
		background: var(--background);
		border: 1px solid var(--border);
		color: var(--text-main);
	}
	/* **the card's one band** — sleeve, words, three glyphs, the door, the clock, in that
	   order in every row — at a thumb's height (the house's tap target, `kurji/Player`). */
	.top {
		position: relative;
		z-index: 1;
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-width: 0;
		min-height: 44px;
		padding: 0.3em 0.45em;
		/* the band is the door's; the glyphs say `pointer-events: auto` back for
		   themselves, so aiming at the card attaches and aiming at a control presses it */
		pointer-events: none;
	}
	/* **the ink falls through to the door — on a row that has one** (the owner,
	   2026-11-30): a detached screen's whole card is its attach press, while the screen
	   this hand is on and its own sound have no body door, so there the wave is a seeker
	   and `Waveform`'s own `seek` reaches the caller (*"full control over seek"*). */
	.screen.doored .wave {
		pointer-events: none;
	}
	.door {
		position: absolute;
		inset: 0;
		z-index: 0;
		width: 100%;
		height: 100%;
		padding: 0;
		border: 0;
		border-radius: inherit;
		background: none;
		cursor: pointer;
	}
	/* the door's own hint (the owner, 2026-11-28: *"a low opacity attach icon behind a
	   detached screen to show that tapping anywhere in it will attach"*) — the screen's
	   mark at the card's top centre, on the door's layer: it takes no pointer of its
	   own, the card does the taking. */
	.hint {
		position: absolute;
		left: 50%;
		top: 0.15em;
		width: 2.2em;
		height: 2.2em;
		transform: translateX(-50%);
		opacity: 0.12;
		pointer-events: none;
	}
	.pic {
		position: relative;
		flex: 0 0 auto;
		width: 2.4em;
		height: 2.4em;
		border-radius: 0.28em;
		overflow: hidden;
		background: color-mix(in srgb, var(--text-main) 10%, transparent);
	}
	.pic img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.what {
		flex: 1 1 auto;
		display: flex;
		flex-direction: column;
		gap: 0.05em;
		min-width: 0;
	}
	.what strong {
		font-size: 0.86em;
		font-weight: 600;
		line-height: 1.25;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.what > span {
		font-size: 0.75em;
		line-height: 1.25;
		opacity: 0.58;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.clock {
		flex: 0 0 auto;
		font-size: 0.78em;
		opacity: 0.7;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	/* the wave is the row's floor: the full width under the words, the height of a shape
	   rather than of a hairline */
	.wave {
		position: relative;
		z-index: 1;
		flex: 0 0 auto;
		height: 1.1em;
		margin: 0 0.45em 0.3em;
		opacity: 0.75;
	}
	/* the row's controls, above the door — the pill's own bare glyphs */
	.go {
		position: relative;
		z-index: 2;
		flex: 0 0 auto;
		display: grid;
		place-items: center;
		width: 1.9em;
		height: 1.9em;
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: none;
		color: inherit;
		cursor: pointer;
		pointer-events: auto;
	}
	.go:focus-visible {
		outline: 2px solid currentColor;
		outline-offset: 1px;
	}
	/* a glyph that cannot act is disabled, not absent: the row keeps one shape across
	   every state, so a press the caller did not offer stands there dimmed */
	.go[disabled] {
		opacity: 0.3;
		cursor: default;
	}
	/* **the door that is the screen** (the owner, 2026-11-29: *"bring back the screen
	   icon / detach action to the left of the controls"*) — the accent's own ink, so
	   the mark says which way the row is the hand's */
	.go.on {
		color: var(--serration);
	}
	.go svg {
		width: 1.05em;
		height: 1.05em;
	}
	/* …and the two ends are the pill's own marks (`SoundPill`), the `|◁`/`▷|` pair
	   drawn rather than typed: one ink, no font to drift */
	.skip {
		position: relative;
		width: 0;
		height: 0;
		border-left: 0.5em solid currentColor;
		border-top: 0.34em solid transparent;
		border-bottom: 0.34em solid transparent;
	}
	.skip::after {
		content: "";
		position: absolute;
		right: -0.3em;
		top: -0.34em;
		width: 0.13em;
		height: 0.68em;
		background: currentColor;
	}
	.back {
		position: relative;
		width: 0;
		height: 0;
		border-right: 0.5em solid currentColor;
		border-top: 0.34em solid transparent;
		border-bottom: 0.34em solid transparent;
	}
	.back::after {
		content: "";
		position: absolute;
		left: -0.3em;
		top: -0.34em;
		width: 0.13em;
		height: 0.68em;
		background: currentColor;
	}
	.play {
		width: 0;
		height: 0;
		border-left: 0.6em solid currentColor;
		border-top: 0.38em solid transparent;
		border-bottom: 0.38em solid transparent;
	}
	.pause {
		width: 0.52em;
		height: 0.68em;
		border-left: 0.19em solid currentColor;
		border-right: 0.19em solid currentColor;
	}
	/* **a screen holding nothing is a row like any other** — one card, one opacity. The
	   `.idle`/`.pose` rules went with the shapes they were (4c): what tells a quiet
	   screen apart is its words, its missing wave and its dimmed glyphs. */

	/* **the page's own button margin is not this row's** — `water.css` gives every
	   `button` `margin-right/bottom: 6px` (the panel's form grammar), and inside a card
	   that is a control drifting off its own grid. */
	.screen button {
		margin: 0;
	}
</style>
