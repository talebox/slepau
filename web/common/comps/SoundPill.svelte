<script>
	/**
	 * **SoundPill** — a sound, as the family draws it: `▶ 〰 3:20` over its name.
	 *
	 * One capsule, three things and a whisper: play/pause, the wave itself (a
	 * scrub surface), one clock — **the length while paused, the head while
	 * playing or scrubbing** (the owner's sketch) — and the sound's own name,
	 * small and faint, woven through the wave rather than heading it.
	 *
	 * **Why it is a component.** It has three callers and they must never drift:
	 * `@comps/Player`'s strip pose (a chat, a note, a tile), the shell's
	 * launcher, where the machine carries it **under the identity card** while a
	 * sound is held, and home's own strips, under the identity strip. Three
	 * spellings of a pill would be three shapes the owner has to look at twice,
	 * so the capsule, the door, the clock's rule and the name are all here, and
	 * the callers only hand over state.
	 *
	 * **The pill is the door where it has one.** A press anywhere but the wave
	 * and the play button dispatches `open` with the pill's own element — a
	 * caller that grows the pill into a stage marks that one (`@utils/expand`).
	 * With no `open` there is no door: a record's inline embed is a transport,
	 * and the record it plays is not a place that strip can go.
	 *
	 * **While a hand is attached to a screen, the slot says so** (`docs/vidni.md`
	 * §7.13): `screen` is which one it is playing on, `place` where in a session
	 * it is, and `skip` adds the one transport a session has beyond play — the
	 * next item (§7.3). All three are the caller's (`@stores/bar`, one
	 * derivation), and all three are "" / false on a hand's own sound, so the
	 * slot stays a transport and a state rather than growing a second row.
	 *
	 * **The face is asked for here.** `@stores/peaks` is one ask per record for
	 * the whole session, so a pill beside a pill costs nothing — and the numbers
	 * a strip draws are the same numbers the viewer's dial draws.
	 *
	 * **So is the name** (`@stores/facts`). A pill in a note has no filename: the
	 * formatter emits a fallback `<a>` whose words are the record's *id*. So the
	 * name in the wave and the name a save lands as are the record's own
	 * (`facts.name`) whenever the caller has no better word — the caller's `under`
	 * first (a chat's attachment carries a filename), then the record's, then
	 * today's id. The store is imported here, not plumbed through `Player`: the
	 * shell's launcher and a note's inline embed mount the same pill, and one
	 * import means one ask.
	 */
	import { createEventDispatcher } from "svelte";
	import Waveform from "./Waveform.svelte";
	import Download from "./Download.svelte";
	import { id_of, peaks_of } from "@stores/peaks";
	import { as_named, facts_of } from "@stores/facts";
	import { duration_pretty } from "@utils/media";

	/** the whole body — the download's href, and the record the face is asked of */
	export let src = "";
	/** which record these bytes are, when `src` does not name one */
	export let id = "";
	/** is the shell's element playing *this* body */
	export let playing = false;
	/** the head, seconds */
	export let position = 0;
	/** the element's length, seconds — `0` while it is not known */
	export let length = 0;
	/** the sound's own name, small and faint, inside the wave */
	export let under = "";
	/** a refusal, `{message}`: the clock says `unavailable` instead of a time */
	export let refused = null;
	/** the door's words — `""` for a sound with nowhere to go */
	export let open = "";
	/** **which screen this hand is attached to** — its name, or `""` for the
	 *  hand's own sound (§7.13) */
	export let screen = "";
	/** where in the screen's session it is (`2 of 9`), or `""` */
	export let place = "";
	/** show the one transport a session has beyond play — its next item (§7.3) */
	export let skip = false;
	/** the download's filename; `""` draws none */
	export let name = "";
	/** the capsule's size, in em — `1` is the shell's pill, and a body in a
	 *  conversation is sized by its own length (`@utils/media::strip_scale`) */
	export let scale = 1;

	const dispatch = createEventDispatcher();

	/** the pill itself, for a door that has to hand its own box to the caller */
	let root = null;
	/** a hand on the wave: the clock reads the head while one is */
	let scrubbing = false;
	/** `{peaks, secs}` once `@stores/peaks` answers, `null` until */
	let face = null;
	let face_of = null;
	/** the record's facts (`@stores/facts`): its own filename, its length, `null`
	 *  until (and `null` is "as before", not a wait — every rung below it is
	 *  today's behaviour) */
	let facts = null;
	/** the record `facts` were asked for, so a re-render asks nothing twice */
	let facts_for = null;

	$: rid = id || id_of(src);
	$: if (rid && rid !== face_of) {
		face_of = rid;
		face = null;
		peaks_of(rid).then((v) => {
			// a later pill for another record already replaced this one
			if (face_of === rid) face = v;
		});
	}
	$: if (rid && rid !== facts_for) {
		facts_for = rid;
		facts = null;
		facts_of(rid).then((v) => {
			if (facts_for === rid) facts = v;
		});
	}

	/** the shape's own timeline: the payload's, so the head and the wave agree
	 *  before the element has measured anything */
	$: wave_secs = face?.secs > 0 ? face.secs : length;
	/** the clock's total, and the payload's when the element has none — a body
	 *  nobody may fetch (`preload="none"`) still knows how long it is; and the
	 *  record's own probe behind both, so a strip whose body is never fetched
	 *  at all still reads its length instead of `—:—` */
	$: total = length > 0 ? length : face?.secs || facts?.duration || 0;
	/** **The name in the wave**: the caller's word, then the record's own, then
	 *  today's id — and an id is never a name (`as_named`), because that is
	 *  exactly what a note's fallback anchor carries. While a hand is attached,
	 *  the screen it is playing on and the session's place lead the faint line:
	 *  the slot says *which screen and where in it*, not only *what* (§7.13). */
	$: titled = as_named(under, rid) || as_named(facts?.name, rid) || rid;
	$: on_wall = [screen, place, titled].filter(Boolean).join(" · ");
	/** …and the name a save lands as: the caller's own filename, else the
	 *  record's. **`""` when that is only the id** — `Download` passes nothing
	 *  then, so the door's own `Content-Disposition` names the file, where an id
	 *  would save `ganud_navuv_nohok_fosug` over a real name. */
	$: filed = as_named(name, rid) || as_named(facts?.name, rid);
	/** **Total while paused, current while playing or scrubbing** (the owner's
	 *  sketch): an idle strip is a thing's length, a live one is where you are.
	 *
	 *  **The spelling is `@utils/media::duration_pretty`'s** — the same clock
	 *  `Player.svelte` draws, so the pill and the player behind it cannot say two
	 *  seconds for one sound. The second shown stays **floored** here too
	 *  (`Player.svelte`'s note says why): `duration_pretty` rounds, and this face
	 *  has always played the second it is in. A length nobody knows is `—:—`,
	 *  never a `0:00` that reads as "nothing". */
	$: clock = refused
		? "unavailable"
		: playing || scrubbing
			? duration_pretty(Math.floor(position)) ?? "0:00"
			: duration_pretty(Math.floor(total)) ?? "—:—";
</script>

<div class="pill" bind:this={root} style={`--strip-scale:${scale}`} data-play="pill" aria-label={on_wall || titled || "audio"}>
	{#if open}
		<!-- **The pill is the door**: one transparent button under the row, and the
		     wave and the play button painted above it with their own handlers — so
		     the two controls that mean something keep their press and everything
		     else (the clock, the name, the quiet) is the way in. A sibling overlay,
		     not a wrapper: a slider inside a button is neither valid nor one
		     control. -->
		<button
			type="button"
			class="door"
			aria-label={open}
			title={open}
			on:click={() => dispatch("open", { el: root })}></button>
	{/if}
	<button
		class="go"
		type="button"
		on:click={() => dispatch("toggle")}
		aria-label={playing ? "pause" : "play"}
		title={playing ? "pause" : "play"}
	>
		{#if playing}<span class="pause" aria-hidden="true"></span>{:else}<span
				class="play"
				aria-hidden="true"
			></span>{/if}
	</button>
	{#if skip}
		<!-- **the session's next item** (§7.3): one glyph, only while a screen's
		     session is what the bar is (§7.13) — a palm has no next. -->
		<button
			class="next"
			type="button"
			on:click={() => dispatch("skip")}
			aria-label="skip"
			title="skip"
		>
			<span class="skip" aria-hidden="true"></span>
		</button>
	{/if}
	<div class="wavebox">
		<Waveform
			pose="strip"
			peaks={face?.peaks ?? null}
			secs={wave_secs}
			{position}
			{playing}
			on:seek={(e) => dispatch("seek", e.detail)}
			on:scrub={(e) => {
				scrubbing = e.detail;
				dispatch("scrub", e.detail);
			}}
		/>
		{#if titled}
			<div class="under" title={on_wall}>{on_wall}</div>
		{/if}
	</div>
	<span class="clock" class:refused data-play="clock" title={refused?.message ?? ""}
		>{clock}</span
	>
	{#if name}
		<!-- The mark alone, in a chip: the pill has no room for a word, and the
		     chip's own title and accessible name say what it saves. **The name
		     is the record's own** (`@stores/facts`) — and `""` when all the
		     caller had was the id, so `Download` passes no `download` name at all
		     and the door's own `Content-Disposition` (which names the record)
		     decides the saved filename, where an id would have saved as
		     `ganud_navuv_nohok_fosug`. -->
		<span class="get">
			<Download
				href={src}
				name={filed}
				title={filed ? `save ${filed}` : "save the record"}
			/>
		</span>
	{/if}
</div>

<style>
	/* **The pill is the box** (the owner's sketch): one small capsule around the
	   transport, the wave and the clock, with the name woven through the wave.
	   The band that carries it (a chat's row, the launcher's corner) is
	   transparent around it, so the capsule is the one thing you see — and where
	   the band is itself a card (home's sound strip) the capsule keeps its shape
	   and gives up its fill instead (`--pill-fill`, above). */
	.pill {
		position: relative;
		/* **The capsule's layers are its own.** `.door` and the three layers over it
		   are positioned with a z-index, and this box carries none — so without a
		   context of its own they answer to the nearest ancestor that has one (the
		   chat pane), and the wave outranks a *dialog's* fixed background and paints
		   over the media picker (owner's eye, 2026-11-02). `isolate`, not
		   `z-index: 0`: the same reason `FaceStack` says it — the pill has no
		   business in the host's ladder, and the whole capsule then sits where its
		   box does in the tree, under whatever the host puts later. */
		isolation: isolate;
		display: flex;
		/* **The size is the caller's** (`--strip-scale`): the same capsule stands in
		   a note, the launcher and a viewer's tile, and only the caller knows which
		   of those it is. It multiplies the room's own type, so a phone and a
		   desktop keep their proportions. */
		font-size: calc(var(--strip-scale, 1) * 1em);
		align-items: center;
		gap: 0.42em;
		min-width: 0;
		width: 100%;
		padding: 0.25em 0.5em 0.25em 0.35em;
		/* **No outline** (owner, 2026-11-01): the capsule is its own surface, and a
		   hairline around it drew a second box inside whatever box it stood in — a
		   card's edge, a band's row. The fill is the shape. */
		border: 0;
		/* The radius is a *number of the capsule's own ems*, so a bigger strip would
		   get a rounder corner with it — the corner is the same hand's corner at
		   every size, so it is stated smaller than the one the launcher's pill wears
		   and lands at about the same pixels (owner, 2026-11-01). */
		border-radius: 0.5em;
		/* **The fill is the caller's too**, for the same reason the size is: a band
		   that is not a surface — a chat's row, the launcher's corner — gets the
		   capsule, and a band that *is* one (home's sound strip is a strip card)
		   gives it up with `--pill-fill: none`, because two boxes nested are a box
		   inside a box (owner, 2026-11-02). The shape never moves; only what it is
		   painted with is the screen's. */
		background: var(--pill-fill, var(--background-alt, #1a242f));
	}
	/* the door: the pill's own box, under everything it draws */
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
	/* Everything the pill draws sits above the door — and everything except the
	   wave and the play button *falls through* to it, so the clock, the name and
	   the quiet between them are the way into the record (the sketch's rule). */
	.go,
	.next,
	.wavebox,
	.clock,
	.get {
		position: relative;
		z-index: 1;
	}
	.clock {
		pointer-events: none;
	}
	/* …but the download *is* a control, and it stays one above the door: it is
	   how a sound with no viewer (a note's inline embed) is fetched at all. */
	.get {
		z-index: 2;
		pointer-events: auto;
	}
	.wavebox {
		pointer-events: none;
	}
	.wavebox :global(.face) {
		pointer-events: auto;
	}
	/* **A glyph, not a button-shaped button.** The sketch's transport is a bare ▷
	   on the pill's ink: a filled circle inside a capsule is a second shape
	   competing with the one that means something. The box stays (a thumb needs a
	   target, a keyboard a focus ring), it just stops being *drawn*. */
	.go {
		flex: 0 0 auto;
		display: grid;
		place-items: center;
		width: 1.75em;
		height: 1.75em;
		padding: 0;
		margin: 0;
		border: 0;
		border-radius: 50%;
		background: none;
		color: inherit;
		cursor: pointer;
	}
	.go:focus-visible {
		outline: 2px solid currentColor;
		outline-offset: 1px;
	}
	/* **The session's next item** (§7.3): the same bare glyph as the play button,
	   drawn rather than typed, and only while the caller says a screen's session
	   is what the bar is (§7.13): a palm has no next. */
	.next {
		flex: 0 0 auto;
		display: grid;
		place-items: center;
		width: 1.75em;
		height: 1.75em;
		padding: 0;
		margin: 0;
		border: 0;
		border-radius: 50%;
		background: none;
		color: inherit;
		cursor: pointer;
	}
	.next:focus-visible {
		outline: 2px solid currentColor;
		outline-offset: 1px;
	}
	/* a triangle against the bar it skips to — `▷|` read left to right */
	.skip {
		position: relative;
		width: 0;
		height: 0;
		border-left: 0.5em solid currentColor;
		border-top: 0.34em solid transparent;
		border-bottom: 0.34em solid transparent;
		margin-right: 0.36em;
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
	/* **The wave is the row's elastic part**, and its height is stated here rather
	   than left to the drawing's `100%`: the pill's two lines are a *rhythm*, and
	   `@comps/Waveform` fills whatever box it is given (right for a tile, wrong for
	   a capsule). The `:global` is load-bearing — a component's scoped
	   `height: 100%` has the same weight as a scoped rule here. */
	.wavebox {
		flex: 1 1 auto;
		min-width: 4em;
		display: flex;
		flex-direction: column;
		justify-content: center;
	}
	.pill .wavebox :global(.face) {
		flex: 0 0 auto;
		height: 1.6em;
		min-height: 0;
	}
	/* **The name is in the wave, not under it** (the owner: *centred and almost
	   intertwined with the path itself, low alpha*). It is the sound's identity
	   rather than a heading, so it is out of the layout entirely: placed across
	   the wave's box, low, faint, and never a target — the pill is the door
	   (`open`), so no button. */
	/* **The name arrives after the shape, in ink, not in words** (owner,
	   2026-11-02): the wave stands up from the floor and the name fades in over
	   it — the order a person learns the thing: the sound's body first, its
	   name second. `both` so the resting frame is the resting opacity (0.42)
	   and nothing depends on a fill mode being honoured mid-flight. */
	@keyframes name-in {
		from {
			opacity: 0;
			transform: translateY(0.12em);
		}
		to {
			opacity: 0.42;
			transform: none;
		}
	}
	.under {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0.05em;
		/* **A label, not the control** (owner, 2026-11-01): the name and the clock
		   are the room's type, so they are divided back out of the strip's own
		   scale — a bigger capsule carries a bigger wave, not bigger words. */
		font-size: calc(0.7em / var(--strip-scale, 1));
		line-height: 1;
		text-align: center;
		opacity: 0.42;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		/* …and it arrives after the shape does (`name-in` above). */
		animation: name-in 520ms ease-out 160ms both;
	}
	@media (prefers-reduced-motion: reduce) {
		.under {
			animation: none;
		}
	}
	.clock {
		flex: 0 0 auto;
		/* the same rule as the name: the time is a reading, and it stays at the
		   room's size however big the capsule it stands in */
		font-size: calc(0.95em / var(--strip-scale, 1));
		opacity: 0.7;
		font-variant-numeric: tabular-nums;
	}
	/* A refusal is a word, not a number, and it is the one thing on the strip that
	   is not a measurement — so it leans and does not pretend to a clock. */
	.clock.refused {
		font-style: italic;
		font-variant-numeric: normal;
	}
	/* The download is the *one* thing beyond the sketch's three, and it is here
	   because a sound with no door has no other way to fetch its body — a note
	   cannot open a viewer. It is a chip now (`@comps/Download`), kept at the
	   clock's size so the pill still reads as `▶ 〰 3:20` over its name. */
	.get {
		flex: 0 0 auto;
		font-size: 0.7em;
	}
</style>
