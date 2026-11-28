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
	 * **While a hand is attached to a screen, the slot says what it can do**
	 * (`docs/vidni.md` §7.13): `place` where in a session it is, `said` what kind of
	 * thing is up, and `skip` adds the one transport a session (or a film, whose
	 * skip is its own +10 s) has beyond play — the next item (§7.3). All three are
	 * the caller's (`@stores/bar`, one derivation), and both are "" / false on a
	 * hand's own sound. **Which screen it is, is not this component's**: the room
	 * draws it as its own strip under the bar (`Screens.svelte`), together with the
	 * one control that exists *only* while attached — the let-go — so a name and a
	 * release never crowd a transport out.
	 *
	 * **One capsule, whichever machine is playing.** The owner's rule is that the
	 * same bar does the same job for every medium — a sound in this hand, a
	 * screen's session, a film on the television — so `prev`, `skip` and the wave
	 * (the seek surface, `bar_seek`) are here once and the caller only says
	 * *which* media it is. **Two shapes, one component** (`bar`, below): a capsule
	 * where a sound has one line to itself (a chat's row, a note's embed), and the
	 * room's bar, where the words are the row's two lines and the wave is its floor.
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
	 * the kind word — **an id is never glass** (`docs/vidni.md` §7.13), and the
	 * two words themselves are `cue.js::words_of`'s, the same door rilti's bar and
	 * the room's rows read. The store is imported here, not plumbed through `Player`: the
	 * shell's launcher and a note's inline embed mount the same pill, and one
	 * import means one ask.
	 */
	import { createEventDispatcher } from "svelte";
	import Waveform from "./Waveform.svelte";
	import Download from "./Download.svelte";
	import { SCREEN } from "./marks.js";
	import { dip } from "@utils/dip";
	import { id_of, peaks_of } from "@stores/peaks";
	import { as_named, facts_of } from "@stores/facts";
	import { played_pretty } from "@utils/media";
	import { words_line, words_of } from "../../apps/talebox/cue.js";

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
	/** where in the screen's session it is (`2 of 9`) — or **the screen it is
	 *  playing on**, when a record's own player follows a screen it does not own
	 *  (`@stores/bar::playing_on`) — or `""` */
	export let place = "";
	/** show the one transport a session has beyond play — its next item (§7.3) */
	export let skip = false;
	/** **the back control**, the mirror of `skip` — and drawn for any media, not
	 *  only a list: a session's previous item, a film's own −10 s, a record's
	 *  start. "Back" always means something (§7.3). */
	export let prev = false;
	/** **the room's shape, not the capsule** (`bar`) — see the CSS's own note: the
	 *  words come out of the wave and into the layout, the sleeve gets a box, and the
	 *  wave becomes the bar's floor. One component, one set of handlers, two shapes:
	 *  a chat's row keeps a capsule where the sound has one line to itself. */
	export let bar = false;
	/** the download's filename; `""` draws none */
	export let name = "";
	/** **the sleeve of what this pill names** (`@stores/bar::cover`, kurji's rung):
	 *  a record's name is not a picture of it, and a hand across a room reads the
	 *  picture first. `""` draws no box at all, so a note's inline embed and a
	 *  chat's strip are unchanged. */
	export let cover = "";
	/** **is there anything to press** — a film's own clock, or a bed with a body.
	 *  `false` is a bar that names what is *up* with no transport of its own: a
	 *  picture or a note over a stopped room, an attached screen holding nothing
	 *  (`@stores/bar::transport`). Such a row keeps its words, its let-go and the
	 *  door, and grows no glyph, no seek and no clock — a playhead over nothing was
	 *  the owner's *"it still lets me seek"* (2026-11-27). */
	export let transport = true;
	/** **What kind of thing is up**, when there is nothing to press — `a picture`,
	 *  `a note`, `a reel` (`stage.js::word_of`). The slot says *what* it is looking
	 *  at, because a bar with no seeker and no clock must still answer *what is on
	 *  the screen* (the owner: *"does the screen state not say what kind of media
	 *  it has?"*, 2026-11-27). */
	export let said = "";
	/** **The cast door, before the transports** — the owner, 2026-12-03: *remove the
	 *  row that says this hand + cast button and instead put the cast button on the
	 *  left side of the controls like we did in rilti's player*. The caller names it
	 *  (`""` draws none — a door that cannot act is not a control) and hears the
	 *  press as `cast`.
	 *
	 *  **And no caller names it, at `ea89ee0d`.** This component's one mount is
	 *  `Player.svelte:668` (a chat's strip or a tile), which passes no `cast` and
	 *  listens for no `on:cast`; the room's rows are `ScreenRow`'s and their door is
	 *  its own (`docs/vidni.md` §7.13). So the button drawn below is reachable by
	 *  nothing today — kept, not rewritten, because a spec's sentence is not a
	 *  reason to delete a component's shape. */
	export let cast = "";
	/** **Is the door the accent's?** — true while this hand *is* on a screen, so the
	 *  one glyph says which way it will act (the owner, 2026-11-25: *that screen
	 *  icon … as a screen with zero colour it just looks like the act of attaching
	 *  to it as u press it*). rilti's bar wears the same state on the same glyph
	 *  (`Bar.svelte`'s `.attach.on`): one mark, one hue, one meaning —
	 *  `--serration`, the lit sleeve's own, on a faint plate so the state reads at
	 *  rest as well as under a thumb. */
	export let cast_on = false;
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
	/** **The pill's two words** — `cue.js::words_of`'s one ladder (§12.1, §12.8),
	 *  the same one rilti's bar and the room's rows draw: the record's own name
	 *  (the caller's `under`, then the facts door's, then the kind word — **an id
	 *  is never glass**, `docs/vidni.md` §7.13) over the faint line (the caller's
	 *  `place` and `said`, in the door's order). **The words are the door's**: the
	 *  pill only says which facts its callers handed it, so a sound in a chat and
	 *  the sound in the bar cannot be named two ways. */
	$: words = words_of({
		title: under,
		name: facts?.name ?? "",
		id: rid,
		kind: facts?.kind ?? "",
		place,
		phrase: said,
	});
	/** **The name in the wave**: the caller's word, then the record's own, then
	 *  the kind word — an id is never a name (`as_named`), because that is exactly
	 *  what a note's fallback anchor carries. */
	$: titled = words.strong;
	/** **the faint half of the words**: where in a session it is and what kind of
	 *  thing is up (`2 of 9`, `a picture over the music`) — the door's line, so
	 *  the capsule, the bar and the room's own head read one order. In the capsule
	 *  it is the rest of the woven line; in the bar it is the row's second line. */
	$: sub = words.faint;
	$: on_wall = words_line(words);
	/** …and the name a save lands as: the caller's own filename, else the
	 *  record's. **`""` when that is only the id** — `Download` passes nothing
	 *  then, so the door's own `Content-Disposition` names the file, where an id
	 *  would save `ganud_navuv_nohok_fosug` over a real name. */
	$: filed = as_named(name, rid) || as_named(facts?.name, rid);
	/** **Total while paused, current while playing or scrubbing** (the owner's
	 *  sketch): an idle strip is a thing's length, a live one is where you are.
	 *
	 *  **Both halves are `@utils/media::played_pretty`'s** — the one played
	 *  second the player behind this pill reads too, so the two cannot say two
	 *  seconds for one sound. A length nobody knows is `—:—`, never a `0:00`
	 *  that reads as "nothing". */
	$: clock = refused
		? "unavailable"
		: playing || scrubbing
			? played_pretty(position) ?? "0:00"
			: played_pretty(total) ?? "—:—";
</script>

<div
	class="pill"
	class:bar
	bind:this={root}
	style={`--strip-scale:${scale}`}
	data-play="pill"
	data-pose={bar ? "bar" : "capsule"}
	aria-label={on_wall || titled || "audio"}
>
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
	<!-- **the transport is three buttons in one order for every medium** (`prev`,
	     play/pause, `skip`): a bare glyph on the pill's ink, a filled circle inside a
	     capsule being a second shape competing with the one that means something
	     (§7.3). Back is drawn whenever the caller has a back to offer — a session's
	     previous item, a film's −10 s, a record's start. -->
	{#if cover}
		<span class="thumb" aria-hidden="true"><img src={cover} alt="" loading="lazy" /></span>
	{/if}
	<!-- **the door leads the transports** (`@comps/marks.js`'s screen, the same glyph
	     rilti's bar wears): one press, the cast card, before ⏮/▶/⏭ — the order the
	     room's own player settled on. -->
	{#if cast}
		<button
			class="go"
			class:on={cast_on}
			type="button"
			on:click={() => dispatch("cast")}
			aria-label={cast}
			title={cast}
		>
			<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
				><path d={SCREEN} /></svg
			>
		</button>
	{/if}
	{#if transport && prev}
		<button
			class="go"
			type="button"
			on:click={() => dispatch("prev")}
			aria-label="previous"
			title="previous"
		>
			<span class="back" aria-hidden="true"></span>
		</button>
	{/if}
	{#if transport}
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
	{/if}
	{#if transport && skip}
		<!-- **the session's next item** (§7.3): one glyph, only while a screen's
		     session is what the bar is (§7.13) — a palm has no next. -->
		<button
			class="go"
			type="button"
			on:click={() => dispatch("skip")}
			aria-label="skip"
			title="skip"
		>
			<span class="skip" aria-hidden="true"></span>
		</button>
	{/if}
	<!-- **The face arrives as ink and leaves as ink** (`@utils/dip`): the drawing
	     plays its own intro, and this host plays the outro — Svelte 4 cannot outro
	     a destroyed component, so the box that holds the face is where it goes. -->
	{#if transport}
		<div class="wavebox" out:dip>
			<Waveform
				pose="strip"
				peaks={face?.peaks ?? null}
				secs={wave_secs}
				{position}
				{playing}
				on:seek={(e) => transport && dispatch("seek", e.detail)}
				on:scrub={(e) => {
					scrubbing = transport && e.detail;
					if (transport) dispatch("scrub", e.detail);
				}}
			/>
		</div>
	{/if}
	<!-- **The words, once.** In the capsule they are the sound's own name, faint and
	     woven through the wave; in the bar they are the row's two lines — what is
	     on, then where in it (`sub`, the caller's place and kind). **A bar with
	     nothing to press says what kind of thing is up** (`said`), never the
	     record's name: a picture's name is the file it was uploaded as
	     (`tavla_f953e2a2-…`), and the sleeve beside it already says which picture it
	     is (the owner: *"look at how ugly the attached now looks"*, 2026-11-27). -->
	<div class="words" class:bare={!transport} title={on_wall}>
		{#if transport}
			<strong>{titled}</strong>
			{#if sub}<span>{sub}</span>{/if}
		{:else}
			<strong>{said || place || titled}</strong>
		{/if}
	</div>
	{#if transport}
		<span class="clock" class:refused data-play="clock" title={refused?.message ?? ""}
			>{clock}</span
		>
	{/if}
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
		border-radius: var(--pill-radius, 0.5em);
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
	.wavebox,
	.words,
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
	/* **The sleeve** (`cover`): what the bar names, as a picture of it. A record's
	   name is not a picture of it, and a hand across a room reads the picture
	   first — the owner's rule, which is why the bar reserved this box at all
	   (*"can't we just pull the cover/image whatever from kurji and reserve a bit of
	   space on the left"*). **It has a size of its own**: an `<img>` with none is
	   drawn at the picture's own pixels, which on a 500 px poster is a row eaten by
	   its sleeve and on a 24 px one a dot — the two ways this box went wrong before
	   it had a rule. */
	.thumb {
		flex: 0 0 auto;
		position: relative;
		z-index: 1;
		width: 2.2em;
		height: 2.2em;
		border-radius: 0.28em;
		overflow: hidden;
		background: color-mix(in srgb, var(--text-main) 10%, transparent);
		pointer-events: none;
	}
	.thumb img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	/* **A glyph, not a button-shaped button.** The sketch's transport is a bare ▷
	   on the pill's ink: a filled circle inside a capsule is a second shape
	   competing with the one that means something. The box stays (a thumb needs a
	   target, a keyboard a focus ring), it just stops being *drawn*.

	   **One box for the three transport glyphs** — `prev`, play and `skip` are the
	   same button at three places on the capsule, and three spellings of one box is
	   how a row goes ragged. */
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
	/* **the door is the accent's while this hand is on a screen** — and it is the
	   mark's colour, never a plate behind it (the owner, 2026-11-25: *can we make
	   this screen icon … not be a background and instead be a color on the stroke
	   of the icon itself*). `--serration` is the lit sleeve's own, so the one glyph
	   says which way it will act without growing a second button. */
	.go.on {
		color: var(--serration);
	}
	.go.on:hover {
		color: color-mix(in srgb, var(--serration) 80%, var(--text-bright));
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
	/* …and the same mark mirrored — `|◁`, the item before */
	.back {
		position: relative;
		width: 0;
		height: 0;
		border-right: 0.5em solid currentColor;
		border-top: 0.34em solid transparent;
		border-bottom: 0.34em solid transparent;
		margin-left: 0.36em;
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
	   rather than a heading, so in the capsule it is out of the layout entirely:
	   placed across the pill's box, low, faint, and never a target — the pill is the
	   door (`open`), so no button. */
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
	.words {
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
		/* the name is the way *in*, like the clock and the quiet: the door (`open`)
		   takes the press, never the label over it */
		pointer-events: none;
		/* …and it arrives after the shape does (`name-in` above). */
		animation: name-in 520ms ease-out 160ms both;
	}
	/* the two halves are one line in the capsule: the name, then where in it */
	.words strong {
		font-weight: inherit;
	}
	.words strong + span::before {
		content: " · ";
	}
	@media (prefers-reduced-motion: reduce) {
		.words {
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

	/* ── the bar pose (`bar`) ─────────────────────────────────────────────────

	   **The room's own shape**: the capsule is a *strip* (a chat's row, a note's
	   embed) where the sound has one line to itself; the room is a *list* of
	   screens, and a screen's bar there is a card with two lines and a wave under
	   them. The owner, looking at the list (2026-11-28): *"now look how ugly the
	   row is in home"* — a 580 px capsule that was 90% wave, with the name a faint
	   almost-invisible string inside it and the sleeve a dot.

	   So the words come out of the wave and into the layout, the sleeve gets a box
	   of its own, and the wave becomes the bar's **floor**: the whole width, the
	   height of a seeker, under the words rather than beside them. The transport is
	   the same three buttons in the same order — one component, one set of
	   handlers, two shapes, and the caller says which. */
	.pill.bar {
		/* the wave takes its own line, so the words get the width */
		flex-wrap: wrap;
		align-items: center;
		row-gap: 0;
		padding: 0.3em 0.45em 0;
	}
	/* the sleeve leads, the words take the slack, the glyphs and the clock end it */
	.pill.bar .thumb {
		order: 0;
	}
	.pill.bar .words {
		order: 1;
		position: static;
		flex: 1 1 0;
		min-width: 0;
		/* the reading is the room's type, not the strip's: the scale is the caller's
		   size, and a bar's words do not shrink with it */
		font-size: 0.86em;
		line-height: 1.3;
		text-align: left;
		opacity: 1;
		white-space: normal;
		animation: none;
		pointer-events: none;
	}
	.pill.bar .words strong,
	.pill.bar .words span {
		display: block;
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.pill.bar .words strong {
		font-weight: 600;
	}
	.pill.bar .words span {
		font-size: 0.85em;
		opacity: 0.6;
	}
	/* a still has no transport to wear, so its kind word is the whole of the bar and
	   it leans like the caption it stands in for */
	.pill.bar .words.bare strong {
		opacity: 0.75;
		font-weight: 500;
	}
	.pill.bar .words strong + span::before {
		content: none;
	}
	.pill.bar .go {
		order: 2;
	}
	.pill.bar .clock {
		order: 3;
	}
	.pill.bar .get {
		order: 4;
	}
	.pill.bar .wavebox {
		order: 9;
		flex: 1 0 100%;
		min-width: 0;
		margin-top: 0.28em;
	}
	.pill.bar .wavebox :global(.face) {
		height: 1.1em;
	}
</style>
