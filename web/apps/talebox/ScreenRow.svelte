<script>
	/**
	 * **A screen's row** (`docs/ui/rilti.dedup.md` §3) — every card the room draws,
	 * and the one place that row is spelled: a detached screen's facts, a screen
	 * holding nothing, the screen this hand is attached to, and this hand's own
	 * sound.
	 *
	 * **It asks no store.** Every fact arrives as a prop the caller folded, and
	 * every verb leaves as an event: that is the rule the room already keeps
	 * (`Screens.svelte`), and a row that read a store would be a sixth fold of the
	 * playhead — the thing this commit exists because there are five of.
	 *
	 * **Five states, two shapes** (§3's table). The facts shape is a screen
	 * holding something (facts, three transport glyphs, the wave as its floor)
	 * *and* the attached head — `here`: the screen mark in the accent, the let-go
	 * as the row's last glyph, no attach door — *and* this hand's own sound
	 * (`device=""`: the cast door). The sentence shape is a screen holding nothing
	 * (`attach` truthy: the whole line is the door) and the poses (`attach=""`: the
	 * same row with one sentence, the let-go carrying its word). **No state change
	 * can move a word, a clock or a wave** because they are all this markup with
	 * props — the invariant the plan bought.
	 *
	 * **Only a detached screen's card is a body door** (the owner, 2026-11-30: *"the
	 * hand row should have full control over seek"*, and of a detached card *"it
	 * should still behave the same clicking anywhere but the controls attaches"*).
	 * `class:doored` is drawn from `attach` alone, and it is what lets the ink fall
	 * through: the head and this hand's own sound have no body door, so their wave is
	 * a seeker and `Waveform`'s own `seek` reaches the caller.
	 *
	 * **The let-go is the row's last glyph**, and it carries its **word** only on
	 * a row with nothing else to press (§3): the head's transports say what the
	 * glyph does, a pose has nothing but the release to say — and its word is the
	 * caller's (`Detach from …`, `Let go and play here`, `Let go`).
	 *
	 * **No download chip, and no element door** (§3): the pill owns the element and
	 * its `Download` saves the bytes — this row has neither, and the cast card's one
	 * way in here is the `cast` glyph left of the controls (`$door$`). The element
	 * the pill used to hand on (`{el: root}`) is read by nothing (`Shell.svelte`'s
	 * `open_overlay` takes no event), so that door went rather than moved.
	 *
	 * The one dispatcher carries the row's seven verbs: `take`, `leave`, `toggle`,
	 * `prev`, `skip`, `seek`, `cast`.
	 */
	import { createEventDispatcher } from "svelte";
	import Waveform from "@comps/Waveform.svelte";
	import { LET_GO, SCREEN } from "@comps/marks.js";

	const dispatch = createEventDispatcher();

	/** the screen this row is about — the `{#each}` key and the door's target; ""
	 *  for this hand's own sound, the only row with no screen */
	export let device = "";
	/** the name it was given, or "" — an id is a handle, never glass
	 *  (`docs/vidni.md` §7.13). A sentence row is the one shape whose whole line
	 *  is the name, so it is the one shape that draws it; the head's name leads
	 *  the faint line instead and the mark takes the slot a detached row leaves
	 *  empty */
	export let name = "";
	/** **the screen mark**: this row IS the screen the hand is attached to — the
	 *  member's own mark in `--serration`, `data-attached="1"`, and the head's
	 *  let-go as its last glyph */
	export let here = false;
	/** the `data-quiet` hook's own value (`cue.js::room_pose`): `"1"` for a screen
	 *  that went quiet under the hand, `""` for the landing beside it, `null` for a
	 *  row that is not a pose — the hook is not a word this row draws, so the
	 *  caller hands it the fold's own value and nothing is re-spelled here */
	export let quiet = null;
	/** **the one sentence a sentence row owes** — landing, quiet, or where it
	 *  rests (`cue.js::rest_of`) — and "" for a row drawing facts (§3's table) */
	export let said = "";
	/** a picture of it, "" draws no box (kurji's own rung, `cue.js::poster_of`) */
	export let sleeve = "";
	/** the strong line: what is on it, or what kind of thing it is */
	export let title = "";
	/** the faint line, already led by the screen's name (`line_with_name`) */
	export let line = "";
	/** the row's clock as the caller folded it, "" draws none — a still has no
	 *  seconds (`transport_of`'s gate over `cue.js::screen_at`) */
	export let clock = "";
	/** the row's floor: `{peaks, secs, position, playing}`, or null — no floor */
	export let wave = null;
	/** the door: "" when the row is not a press (the attached head, a pose row).
	 *  The word is the row's whole label, so a row with no facts wears it too. */
	export let attach = "";
	/** **the row's transport is three glyphs, always** (the owner, 2026-11-29: *"for
	 *  the rows make them so the next/prev buttons don't hide but look disabled"*):
	 *  back, play/pause, next, in the pill's own order (`SoundPill`, §7.3). A flag
	 *  that is false draws the glyph **disabled** — dimmed and unpressable — never
	 *  absent: a row that loses a control moves every word and wave under it, and a
	 *  room whose rows change shape reads as a room that changed what it is. `skip`
	 *  is a session's next item or a film's own +10 s (§7.9). */
	export let prev = false;
	export let toggle = false;
	export let skip = false;
	/** the let-go: "" draws none; its **word** is drawn only where the row has
	 *  nothing else to press, and the caller says which word that is */
	export let let_go = "";
	/** this hand's own row's cast door (`$door$`), said — "" draws none */
	export let cast = "";
	/** **a row with nothing else to press** carries the let-go's word (§3): a
	 *  pose, or a still with no transport — the glyph alone would be a guess */
	$: worded = !prev && !toggle && !skip && !cast;

	/** this hand's own sound, by the one meaning `device=""` has (§3's table) */
	$: own = !device;
</script>

<!-- **A row that draws facts, or a screen holding nothing** (§3's table). -->
{#if !said}
	<div
		class="screen live"
		class:here
		class:doored={!!attach}
		class:paused={!here && !own && !wave?.playing}
		data-screen={device || null}
		data-attached={here ? "1" : null}
		data-local={own ? "1" : null}
		data-live={own || here ? null : wave?.playing ? "1" : ""}
	>
		<!-- **a detached screen's card is the door**: aiming anywhere at it takes it,
		     and its accessible name is where *Attach to Local* is said. A sibling under
		     everything this row draws, exactly as the pill's own door is, so the wave,
		     the words and the clock are one press (`doored` is what lets the ink through
		     to it). **The attached head, a pose and this hand's own sound have no door**
		     (§3): a hand already answered *where to?*, or is scrubbing its own sound. -->
		{#if attach}
			<button
				class="door"
				type="button"
				on:click={() => dispatch("take")}
				aria-label={attach}
				title={attach}
			>
				<!-- **the door says it is one** (the owner, 2026-11-28: *"can we add
				     (tastefully) a low opacity attach icon behind a detached screen to
				     show that tapping anywhere in it will attach"*) — and, since the
				     owner's third look, the plain **screen mark** rather than the attach
				     arrow: every row in the room is a screen, so the glyph's job is *what
				     kind of thing this is*, never the verb. Low and at the card's top
				     centre, on the door's own layer, so it sits under every word the row
				     draws and is never a control of its own (the owner, 2026-11-30: the
				     card, not the mark, is what a press attaches — *"clicking anywhere but
				     the controls attaches"*). -->
				<svg class="hint" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
					><path d={SCREEN} /></svg
				>
			</button>
		{/if}
		<div class="top">
			<!-- **the sleeve first** (the owner: *"can't we just pull the
			     cover/image whatever from kurji and reserve a bit of space on the
			     left to actually show that instead of this long ugly name?"*) -->
			{#if sleeve}
				<span class="pic" aria-hidden="true"
					><img src={sleeve} alt="" loading="lazy" /></span
				>
			{/if}
			<!-- **the screen mark is the door, not a badge** (the owner, 2026-11-29: *"bring
			     back the screen icon / detach action to the left of the controls"*): the row
			     that *is* the screen the hand is on says so where the hand can press it — the
			     `cast` door below wears the accent's ink in that state (`class:on={here}`) —
			     so the word slot keeps no second copy of the same glyph. -->
			<span class="what">
				<strong title={title}>{title}</strong>
				<span title={line}>{line}</span>
			</span>
			<!-- **this hand's own row's cast door** (the owner, 2026-12-03: *put the
			     cast button on the left side of the controls like we did in rilti's
			     player*) — `$door$`'s word, so no glyph for a door that cannot act
			     (`cue.js::cast_door_of`) -->
			{#if cast}
				<button
					class="go"
					class:on={here}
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
			<!-- **the transport is three glyphs in one order** (the pill's own, §7.3),
			     and a row that cannot act keeps its shape: a glyph whose flag is false
			     is `disabled` and dims, rather than vanishing with the press. The
			     middle one is that screen's own transport — nothing is claimed and
			     nothing is attached by pressing it. -->
			<button
				class="go"
				type="button"
				disabled={!prev}
				on:click={() => dispatch("prev")}
				aria-label="previous"
				title="previous"
			>
				<span class="back" aria-hidden="true"></span>
			</button>
			<button
				class="go"
				type="button"
				disabled={!toggle}
				on:click={() => dispatch("toggle")}
				aria-label={wave?.playing ? "Pause" : "Play"}
				title={wave?.playing ? "Pause" : "Play"}
			>
				{#if wave?.playing}<span class="pause" aria-hidden="true"></span>{:else}
					<span class="play" aria-hidden="true"></span>{/if}
			</button>
			<button
				class="go"
				type="button"
				disabled={!skip}
				on:click={() => dispatch("skip")}
				aria-label="next"
				title="next"
			>
				<span class="skip" aria-hidden="true"></span>
			</button>
			<!-- **the let-go, the row's last glyph** (§3): a screen with an arrow
			     leaving it — drawn, never typed (`docs/ui/chrome.md`) — and its word
			     only where it is the row's one live press -->
			{#if let_go}
				<button
					class="go leave"
					class:worded
					type="button"
					on:click={() => dispatch("leave")}
					aria-label={let_go}
					title={let_go}
				>
					<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"
						aria-hidden="true"><path d={LET_GO} /></svg
					>
					{#if worded}<span class="word">{let_go}</span>{/if}
				</button>
			{/if}
			<!-- **the row's reading comes last** (the owner, 2026-11-29: *"move the clock
			     after the actions"*): the presses sit where the thumb reaches for them and
			     the number is what the row has to say once the press is made -->
			<span class="say">
				{#if clock}
					<span class="clock">{clock}</span>
				{/if}
			</span>
		</div>
		<!-- **the wave is the row's floor**: a seeker only where there is something
		     to seek (`wave` is null for a picture over a stopped room) — words, not
		     a clock. Its `seek` leaves as an event the caller answers (the head's
		     `bar_seek`); a detached row's caller answers none.

		     **The face arrives as ink and is let go as a cut** — this row is a
		     **keyed `{#each}` item**, and Svelte 4 removes such an item with
		     `outro_and_destroy_block`: an `out:` here would hold the row's DOM in
		     the flow for every pending outro, ten frames of a row that no longer
		     exists (`#268`'s measured 122 px; `apps/talebox/screens.test.js` holds
		     it). A room's row leaving is a *cut*. -->
		{#if wave}
			<span class="wave" aria-hidden="true">
				<Waveform
					pose="strip"
					peaks={wave.peaks}
					secs={wave.secs}
					position={wave.position}
					playing={wave.playing}
					on:seek={(e) => dispatch("seek", e.detail)}
				/>
			</span>
		{/if}
	</div>
{:else if attach}
	<!-- **a screen holding nothing** is which screen it is and where it rests
	     (§7.5), dimmer, and the whole line is the door: the name leads because the
	     name is the whole of what there is to choose between, and the rest is the
	     quiet tail (the owner: *"this row of screen seems… invisible with just an
	     id and no background?"*) -->
	<button
		class="screen idle"
		type="button"
		data-screen={device}
		on:click={() => dispatch("take")}
		aria-label={attach}
		title={attach}
	>
		<!-- the same door, the same hint (the screen's mark, low, under the ink) -->
		<svg class="hint" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
			><path d={SCREEN} /></svg
		>
		<span class="where lead" title={name}>
			<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
				><path d={SCREEN} /></svg
			>
			{#if name}<span>{name}</span>{/if}
		</span>
		<span class="rest" title={said}>{said}</span>
	</button>
{:else}
	<!-- **a pose is the same row with one sentence** (§3): a screen at its gear,
	     the landing, the quiet — the mark and the name lead (the name said once),
	     the sentence is the tail, and the let-go carries its word because it is the
	     row's only press. The card, the height and the ink are the idle row's. -->
	<div
		class="screen pose"
		class:here
		data-screen={device || null}
		data-attached={here ? "1" : null}
		data-quiet={quiet}
	>
		<span class="where lead" title={name}>
			<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
				><path d={SCREEN} /></svg
			>
			{#if name}<span>{name}</span>{/if}
		</span>
		<span class="rest" title={said}>{said}</span>
		{#if let_go}
			<button
				class="go leave"
				class:worded
				type="button"
				on:click={() => dispatch("leave")}
				aria-label={let_go}
				title={let_go}
			>
				<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"
					aria-hidden="true"><path d={LET_GO} /></svg
				>
				{#if worded}<span class="word">{let_go}</span>{/if}
			</button>
		{/if}
	</div>
{/if}

<style>
	/* **a row is a card** like every surface it stands among — `--background` and
	   a hairline, an 8px corner — because the room hangs off the identity card and
	   reads as the same family of objects. */
	.screen {
		position: relative;
		/* the door is a positioned layer under the row's own ink, so the row needs
		   a context of its own — the pill's rule (`SoundPill.svelte`) */
		isolation: isolate;
		display: flex;
		flex-direction: column;
		min-width: 0;
		/* the sleeve clips, the wave's floor clips: one rounded box */
		overflow: hidden;
		border-radius: 8px;
		background: var(--background);
		border: 1px solid var(--border);
		color: var(--text-main);
	}
	/* **the row's one line of facts**, and a thumb's height (the house's tap
	   target: `kurji/Player`, `kurji/Scrub`) — the row is a control on a phone and
	   the glyph inside it is a second one */
	.top {
		position: relative;
		display: flex;
		align-items: center;
		gap: 0.5em;
		min-width: 0;
		min-height: 44px;
		padding: 0.3em 0.45em;
		/* **the line is the door's**, except for the one control in it: a row is a
		   press on the screen, and the box the words sit in must not eat it (the
		   glyph says `pointer-events: auto` back for itself) */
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
	/* everything the row draws is ink above the card's own layer */
	.wave,
	.what,
	.say {
		position: relative;
		z-index: 1;
	}
	/* **the ink falls through to the door — on a row that has one** (the owner,
	   2026-11-30): a detached screen's whole card is its attach press (*"clicking
	   anywhere but the controls attaches"*), while the attached head and this hand's
	   own sound have no body door — there the wave is a seeker, and `Waveform`'s own
	   `seek` reaches the caller (*"full control over seek"*). */
	.screen.doored .wave,
	.screen.doored .what,
	.screen.doored .say {
		pointer-events: none;
	}
	/* **the sleeve**: 2.4em of the row's own type — a real thumbnail, not a dot,
	   and never bigger than the row's line. A record's picture is what a hand
	   recognises across a room. */
	.pic {
		position: relative;
		z-index: 1;
		flex: 0 0 auto;
		width: 2.4em;
		height: 2.4em;
		border-radius: 0.28em;
		overflow: hidden;
		background: color-mix(in srgb, var(--text-main) 10%, transparent);
		pointer-events: none;
	}
	.pic img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	/* **the door that is the screen** (the owner, 2026-11-29: *"bring back the screen
	   icon / detach action to the left of the controls"*) — the accent's own ink on
	   the `cast` door, so the mark says which way the row is the hand's and the press
	   that carries it is the release. The slot it used to take in the words'
	   (`--serration` is the lit sleeve's, `SoundPill`'s `cast_on`) is empty again. */
	.go.on {
		color: var(--serration);
	}
	/* **the words are the elastic part**, never the wave: a title gives way with an
	   ellipsis rather than being squeezed by a graphic (the owner's row was a wave
	   with a truncated name in it) */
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
	/* **the right end of the row**: the clock over the screen's name. Both are
	   readings of the same edge, so they are one column and one alignment */
	.say {
		flex: 0 0 auto;
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 0.1em;
		min-width: 0;
		max-width: 40%;
	}
	.clock {
		font-size: 0.78em;
		opacity: 0.7;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	/* **the door's own hint** (the owner, 2026-11-28: *"can we add (tastefully) a
	   low opacity attach icon behind a detached screen to show that tapping
	   anywhere in it will attach"*) — the screen's mark at the card's top centre,
	   low enough to read as the card's own edge and never as a control: it sits on
	   the door's layer, under every word the row draws, and takes no pointer of its
	   own (the card does the taking — the mark is the door's *hint*, not the door). */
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
	/* **which screen it is** — the family's screen mark and the name a hand gave it
	   (§7.13), at every row's right end: *what* on the left, *where* on the right.
	   It is a label, not a tag: the same size, the same ink and the same place on
	   every kind of row the room draws. */
	.where {
		position: relative;
		z-index: 1;
		display: flex;
		align-items: center;
		gap: 0.3em;
		min-width: 0;
		max-width: 100%;
		font-size: 0.74em;
		opacity: 0.72;
		pointer-events: none;
	}
	.where svg {
		flex: 0 0 auto;
		width: 1em;
		height: 1em;
		opacity: 0.8;
	}
	.where span {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **the same mark, the accent's** on the row that is the screen the hand is on
	   (§3): one glyph, one hue, one meaning (rilti's bar wears it on the same
	   glass) */
	.screen.here .where svg {
		color: var(--serration);
	}
	/* **the wave is the row's floor** — the full width, under the words, the height
	   of a shape rather than of a hairline: a sound's outline at a glance, and the
	   part already played drawn brighter by `@comps/Waveform` itself */
	.wave {
		flex: 0 0 auto;
		height: 1.1em;
		margin: 0 0.45em 0.3em;
		opacity: 0.75;
	}
	/* a paused screen's shape is still drawn, quieter: the row is *still* what it
	   is playing, it is just not coming out of it (the owner's rule for the row:
	   a paused screen is owed a play button, not a name). The head keeps its bar's
	   ink and this hand's own sound its pill's — the row's own rule is the detached
	   screen's. */
	.screen.paused .wave {
		opacity: 0.45;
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
	/* **a glyph that cannot act is disabled, not absent** — the row keeps one shape
	   across every state (the owner, 2026-11-29), so a press the caller did not
	   offer stands there dimmed and holds nothing: never a hole where a next would
	   have been. */
	.go[disabled] {
		opacity: 0.3;
		cursor: default;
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
	/* **the let-go**, drawn: a screen with an arrow leaving it, stroked so the
	   screen reads as a frame rather than a filled box (the family's skeleton at
	   the marks' weight) */
	.leave svg {
		width: 1.05em;
		height: 1.05em;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	/* …and its word, where it is the row's only press (§3): the glyph stops being
	   a circle and becomes the small button the strip used to carry */
	.go.worded {
		width: auto;
		display: inline-flex;
		align-items: center;
		gap: 0.3em;
		padding: 0 0.3em;
		border-radius: 0.4em;
		font-size: 0.74em;
		opacity: 0.8;
	}
	.go.worded .word {
		white-space: nowrap;
	}
	.go.worded:hover,
	.go.worded:focus-visible {
		opacity: 1;
		background: color-mix(in srgb, var(--text-main) 8%, transparent);
	}
	/* **a screen holding nothing** and **a pose** are one row (§3): the name
	   leading (it is the whole of what there is to choose between), the sentence
	   or where it rests as the tail. *Still a row*, because a door nobody can see
	   is the one thing a door may not be (the owner: *"this row of screen seems…
	   invisible with just an id and no background?"*): the surface is the row's
	   and only the ink is quiet — a dimmed *fill* is what made a quiet screen look
	   like a faded box. */
	.screen.idle,
	.screen.pose {
		flex-direction: row;
		align-items: center;
		gap: 0.5em;
		min-height: 44px;
		padding: 0.35em 0.5em;
		font: inherit;
		text-align: left;
	}
	.screen.idle {
		cursor: pointer;
		opacity: 0.72;
		transition:
			opacity var(--speed, 0.2s) ease,
			border-color var(--speed, 0.2s) ease;
	}
	.screen.idle:hover,
	.screen.idle:focus-visible {
		opacity: 1;
		border-color: color-mix(in srgb, var(--text-main) 24%, transparent);
	}
	.screen.idle:focus-visible {
		outline: 2px solid currentColor;
		outline-offset: 2px;
	}
	/* **the page's own button margin is not this row's** — `water.css` gives every
	   `button` `margin-right/bottom: 6px` (the panel's form grammar), and inside a
	   card that is a control drifting off its own grid: the row places its presses
	   with its own grid and gaps, so they carry no margin of their own (§7.3's
	   three glyphs, the door, the idle name). */
	.screen button,
	.screen.idle {
		margin: 0;
	}
	.screen.idle .where.lead,
	.screen.pose .where.lead {
		flex: 1 1 auto;
		font-size: 0.82em;
		opacity: 0.95;
	}
	/* where it rests — or the one sentence a pose owes — is the tail, and the tail
	   is what gives way */
	.screen.idle .rest,
	.screen.pose .rest {
		position: relative;
		z-index: 1;
		flex: 0 1 auto;
		min-width: 0;
		font-size: 0.75em;
		opacity: 0.6;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* a pose's release ends the row, as the strip's did */
	.screen.pose .leave {
		margin-left: auto;
	}
</style>
