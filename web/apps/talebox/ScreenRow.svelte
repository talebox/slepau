<script>
	/**
	 * **A row** (`docs/ui/rilti.dedup.md` §3, `docs/ui/rilti.md` §3, §12.8) — the one
	 * component that draws every row the system has: the room's cards, the screens
	 * panel's picker rows, and rilti's player strip. The owner, 2026-12-03, on the
	 * dedup audit's advice to leave rilti's strip alone: *bar too* — a third drawing
	 * of the same card is the disease, not a redesign.
	 *
	 * **One card, five shapes.** What a shape changes is the ink and the geometry its
	 * surface really has, never the bones: a row cannot be half-drawn because a prop
	 * happened to be empty.
	 *
	 * - `read` (the screen this hand is on), `sound` (this hand's own sound) and
	 *   `screen` (a screen it is not on) — the room's card: the sleeve where there is
	 *   one, the two lines, the three transport glyphs, the row's one door, the clock,
	 *   and the wave as the floor. The shape decides the hooks, the door's ink, and —
	 *   through `identity` below — the mark the card wears and the lead of its faint
	 *   line: a shape is an identity, not only a layout.
	 * - `panel` — the screens panel's picker row (`docs/vidni.md` §7.10, §7.13): a
	 *   screen holding something is its live echo (`.echo`'s two rows), a screen
	 *   holding nothing is one press — its name, its state, its home — and **the card
	 *   itself is the door**. Every `data-cast-*` hook is drawn here now; the panel
	 *   keeps its own presses, its wrapper and the facts beside a row.
	 * - `bar` — rilti's player strip (`docs/ui/rilti.md` §12.8): the sleeve and its
	 *   words as one press (`row.open`), the transport as `marks.js`' marks, the
	 *   numbers riding the peaks' band instead of a line of their own (`row.readout`,
	 *   `row.place`, `row.say`). Its geometry is the bar's own, and that is the one
	 *   reason the band is drawn here rather than in `Bar.svelte`.
	 *
	 * **It asks no store for a row's facts.** `row` is the caller's fold
	 * (`Screens.svelte`, `ScreensPanel.svelte`, `rilti/Bar.svelte`) and every verb
	 * leaves as an event, so the each surface keeps its own fold of the playhead.
	 * Its one subscription is the page's **upgrade pin** (`@stores/upgrade`), which
	 * is not a fact about the row: it is how the browser's own memory of a URL is
	 * argued with (`slepau/kurji/src/ends.rs:493-497` — the sleeve's import says
	 * the rest).
	 */
	import { createEventDispatcher } from "svelte";
	import { dip } from "@utils/dip";
	import Waveform from "@comps/Waveform.svelte";
	import { BACK, CROSS, FORWARD, HAND, PAUSE, PLAY, SCREEN } from "@comps/marks.js";
	/** **the one separator** (`cue_read.js:469`'s `WORDS_SEP`) — the faint line's
	 *  lead joins the words the same way every other line does; the row spells no
	 *  `" · "` of its own. */
	import { WORDS_SEP } from "./cue.js";
	/** **the bar's sleeve is `Cover`'s** — one drawing of a record's art, its blank
	 *  disc and its lit meter (`docs/ui/rilti.md` §12.17). The room's sleeve arrives
	 *  as a URL the caller folded (`row.sleeve`); the bar's is a record id the box
	 *  draws, so only the bar shape reaches for the component. */
	import Cover from "../rilti/Cover.svelte";
	/** **The room's sleeve is a URL a stand-in may already have painted** — a rung
	 *  still building is served as the original's bytes with `no-store` +
	 *  `x-upgrade-eta` (`slepau/kurji/src/ends.rs:493-511`), and the browser reuses
	 *  a same-document image by URL whatever the headers say. So the bytes shown
	 *  come from the page's pin when there are any (`@stores/upgrade`, the very
	 *  list `Media.svelte`'s viewer paints from), and the element asks on load
	 *  whether the URL it just fetched was final. The `src` swap onto an
	 *  already-fetched `blob:` is a swap, not a flash: no element is re-created, and
	 *  the row is keyed by device (`Screens.svelte`), so it survives repaints. */
	import { upgrade_of, upgrade_when_ready, upgraded$ } from "@stores/upgrade";

	const dispatch = createEventDispatcher();

	/** **One row's facts**, folded once by the caller:
	 *  - `device` — the screen it is about ("" for this hand's own sound)
	 *  - `attach` — the word the *card* is a door by; "" when the card is no press
	 *    (the screen this hand is on, this hand's own sound: §7.2 — a hand that
	 *    already answered *where to?*, and a hand scrubbing its own sound). The
	 *    panel's picker row is a door too, and says the same word.
	 *  - `door` — the word the row's one door carries; "" draws none. The door is a
	 *    press wherever it is drawn, and its *glyph* is `door_mark`'s: a row already
	 *    wearing the palm draws none (one card, one of the two marks)
	 *  - `sleeve`, `title`, `line`, `clock` — the drawing's ink, already folded
	 *  - `wave` — `{peaks, secs, position, playing, seekable?}` or null: the floor,
	 *    and the Play/Pause glyph's own question. `seekable: false` is a face this
	 *    hand cannot press (a screen it is not on): the peaks, the head and the
	 *    clock stay, the scrub goes — an act a hand cannot write is not a control.
	 *  - `prev`, `toggle`, `skip` — what the screen can be asked to do. A false
	 *    flag draws the glyph **disabled**, never absent (the owner, 2026-11-29:
	 *    *"make them so the next/prev buttons don't hide but look disabled"*): a
	 *    row that loses a control moves every word and wave under it.
	 *
	 *  …then the two surfaces the room does not have:
	 *
	 *  - the panel's (`here`): `row` (its raw stage row — the echo's index and
	 *    session hooks), `name`, `state`, `home`, `held`, `age`, `over`, `error`,
	 *    `strip` (the live echo, `cue.js::strip_of_bar`) and `pending` (the act in
	 *    flight, `claim.pending`).
	 *  - the bar's: `open` (the word the sleeve-as-a-press carries; "" draws a
	 *    `span`, never a disabled button), `sleeve_kind`, `act` (an act on its way,
	 *    on the loud line), `said`/`tone` (the faint line's one sentence, and its
	 *    ink), `stopped` (the sound's failure line, which replaces the faint line),
	 *    `door_on` (the door is the accent's), `prev_say`/`skip_say` (a film's ends
	 *    are ±10 s, a track's are tracks — the row keeps both names), `take` (the
	 *    ✕'s word; "" draws none), `readout`/`place` (the two numbers on the band)
	 *    and `say` ("Playing on <screen>", which takes the band's left end). */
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
		// the panel's
		here: false,
		row: null,
		name: "",
		state: "",
		home: "",
		held: "",
		age: "",
		over: "",
		error: "",
		strip: null,
		pending: null,
		// the bar's
		open: "",
		sleeve_kind: "",
		act: "",
		said: "",
		tone: "sending",
		stopped: "",
		door_on: false,
		prev_say: "",
		skip_say: "",
		take: "",
		readout: "",
		place: "",
		say: "",
		own: false,
	};
	/** `"read"`, `"sound"`, `"screen"`, `"panel"` or `"bar"` — see the header. */
	export let shape = "screen";
	/** **whether the surface that draws this row draws another** — the count is the
	 *  caller's fact, never a row's: the row is handed one card and cannot see the
	 *  list. Only the *identity* mark needs it, because the palm is what tells this
	 *  body's row apart from a screen's (`identity` below) — and the default is
	 *  `true`, so a caller that names no count keeps today's mark. `Screens.svelte:543`
	 *  is the one surface that draws a `sound` row; the panel's and the bar's shapes
	 *  wear no mark at all. */
	export let many = true;

	/** **What a shape says about itself** — and the only place that says it: the
	 *  mark it wears, that mark's ink, and the lead of its faint line. The four
	 *  shapes were already one card; what they were not was one *identity*, so a
	 *  screen's row and this hand's own row drew two identical lines and nothing
	 *  said which one was the body the page is (the owner, 2026-12-03: *how can I
	 *  tell my hand from the screen when it just prints "" if its a hand?*).
	 *
	 *  - `sound` — the palm, in the row's muted ink, in the low slot a detached
	 *    screen's door wears its frame in, and *This device* leads the faint line
	 *    where a screen's name goes (`cue_read.js:657`, `words_of`'s `as_named`);
	 *  - `read` — the screen's frame, in the accent: the row this hand is on;
	 *  - `screen` — the screen's frame, unlit: a screen it is not on, and only a
	 *    door wears it;
	 *  - `panel`, `bar` — no mark at all: the picker and the strip are not the
	 *    hand, and the bar already carries its own door.
	 *
	 *  **`This device` is a fold from the shape, never a prop**: no caller hands
	 *  it over, so a screen's row cannot say it. It is the owner's own word
	 *  (*Shouldn't it say This device or something in bold?*), in the slot a
	 *  screen's name has and not in the strong line — the strong line is the
	 *  record's title. It is not *this hand*: that row was killed on 2026-12-03. */
	const IDENTITY = {
		sound: { mark: HAND, ink: "muted", lead: "This device" },
		read: { mark: SCREEN, ink: "accent", lead: "" },
		screen: { mark: SCREEN, ink: "", lead: "" },
		panel: { mark: null, ink: "", lead: "" },
		bar: { mark: null, ink: "", lead: "" },
	};
	/** the shape's answer — an unknown shape is a screen's (`shape`'s own default).
	 *  **A lone row wears no palm**: the hand's mark is what tells this body's row
	 *  apart from a screen's, so with a single row it has nothing to tell apart (the
	 *  owner, 2026-12-03: *"that icon for the hand should only appear when there's
	 *  more than 1 row"*); the lead stays, because the words still name the body.
	 *  Every other mark is a door's, and a door needs no neighbour. */
	const identity = (shape, many) => {
		const id = IDENTITY[shape] ?? IDENTITY.screen;
		return id.mark === HAND && !many ? { ...id, mark: null } : id;
	};
	$: ident = identity(shape, many);
	/** **One row wears one of the two marks** (the owner, 2026-12-05: *"on my phone
	 *  just now I saw both cast + hand superimposed"*): the palm says *which body
	 *  this is* (the low slot at the card's top centre, `identity`'s `many`) and the
	 *  door's screen says *this card sends* (`.go`, at the row's end) — on the
	 *  hand's own row the two drew one card a glyph's width apart. **The palm keeps
	 *  the ink**: it is the identity the owner asked for, and the only thing saying
	 *  this body's row apart from a screen's. **The door keeps its box and its
	 *  word** — the press, its `aria-label` and its `title` are unchanged, and what
	 *  draws it is still `row.door` (`cue.js::cast_door_of`'s answer, never a
	 *  glyph) — and gives up the drawing. A lone row wears no palm (`many` false),
	 *  so there the door draws the screen's: the two are exclusive by `many`, and
	 *  this fold is that fact, so no caller can hand the card both. */
	const door_mark = (mark) => (mark === HAND ? null : SCREEN);
	$: door_glyph = door_mark(ident.mark);
	/** **the faint line, with the lead its shape owns** — prefixed here, where the
	 *  caller's facts stay the caller's: `Screens.svelte`'s `palm_line` is the
	 *  artist over the album, and *This device* is the row's own word about the
	 *  body it draws. A shape with no lead joins nothing and the line is its own. */
	$: faint = [ident.lead, row.line].filter(Boolean).join(WORDS_SEP);

	$: playing = !!row.wave?.playing;
	/** **the sleeve's real bytes, where the page has them** — the row's own path is
	 *  the key (`@stores/upgrade::key_of`), and a pin is only ever read here, never
	 *  written: the ask is `upgrade_when_ready`'s, on the element's `load`. */
	$: sleeve = upgrade_of($upgraded$, row.sleeve) ?? row.sleeve;
</script>

{#if shape === "bar"}
	<!-- **The bar's strip** (`docs/ui/rilti.md` §12.8): the sleeve and its two words
	     are ONE press — the album's own page, the door the rail's *Go to the album*
	     opens — and the transport is the row's right end, where the numbers used to
	     sit (the owner, 2026-11-24: *move controls to the right… the album
	     cover/artist name area can become tappable to navigate to the album*).

	     **The sleeve and the words are one press — when there is a door.** `row.open`
	     is the page's own key (`Index.svelte`'s `bar_open`), so a cast bar opens the
	     page the screen is playing from, and only a record streamed alone (or a film)
	     has none and keeps a `span`.

	     **Not a `disabled` button**: a `<button disabled>` dims everything inside it —
	     the sleeve and both lines at the UA's own opacity — which is what made the bar
	     look washed out on a cast (the owner, 2026-12-03: *why is the name/cover lower
	     opacity when attached?*). The shape is `HEAD`'s own (`<svelte:element
	     this={…}>`), and the honest one: a control that cannot act is not a control. -->
	<div class="strip">
		<svelte:element
			this={row.open ? "button" : "span"}
			class="open"
			on:click={row.open ? () => dispatch("open") : undefined}
			role={row.open ? "button" : undefined}
			aria-label={row.open || undefined}
			title={row.open || undefined}
		>
			<Cover src={row.sleeve} kind={row.sleeve_kind} lazy={false} />
			<span class="what" aria-live="polite">
				<!-- **the words cross-fade; the box does not move** (the owner, 2026-12-06:
				     the title/artist/time strip must not jump when the item changes): each line
				     is one grid cell, so the keyed outgoing and incoming copies occupy the very
				     same spot for `dip`'s 170 ms — the old words fade out where they stood while
				     the new ones fade in there, and the sleeve, the five presses and the row's
				     height never move. The key is the *track* (`row.title`): a `sending…`
				     suffix or an act's sentence swaps in place, as news should. -->
				<span class="line loud">
					{#key row.title}
						<strong transition:dip
							>{row.title}{#if row.act}<i class="sending"> · {row.act}</i>{/if}</strong
						>
					{/key}
				</span>
				<span class="line faint">
					{#key row.line}
						{#if row.stopped}
							<span class="stopped" transition:dip>{row.stopped}</span>
						{:else if row.said}
							<span class={row.tone} transition:dip>{row.said}</span>
						{:else}
							<span transition:dip>{faint}</span>
						{/if}
					{/key}
				</span>
			</span>
		</svelte:element>
		<span class="acts">
			<!-- **the door**, and it is here whenever a screen is (the owner,
			     2026-12-03): one glyph, the accent while this hand is on a screen,
			     and a press that asks which when there is more than one. -->
			{#if row.door}
				<button
					class="attach"
					class:on={row.door_on}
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
			<!-- **the bar's transport is `marks.js`' ink, the room's is CSS-drawn**
			     (§12.16): the two are not the same glyph at the pixel level — the bar's
			     marks are the 16×16 filled paths in a 2.6rem round press, the room's are
			     `border`-drawn triangles in a 1.9em grid — so the shape chooses the ink
			     and the accessible names stay distinct (a film's prev is ±10 s, a
			     track's is a track: *"Back 10 seconds"* vs *"previous"*). -->
			{#if row.toggle}
				<button
					type="button"
					on:click={() => dispatch("prev")}
					disabled={!row.prev}
					aria-label={row.prev_say}
					title={row.prev_say}
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={BACK} /></svg
					>
				</button>
				<button
					class="main"
					type="button"
					on:click={() => dispatch("toggle")}
					aria-label={playing ? "Pause" : "Play"}
					title={playing ? "Pause" : "Play"}
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={playing ? PAUSE : PLAY} /></svg
					>
				</button>
				<button
					type="button"
					on:click={() => dispatch("skip")}
					disabled={!row.skip}
					aria-label={row.skip_say}
					title={row.skip_say}
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={FORWARD} /></svg
					>
				</button>
			{/if}
			<!-- **the presentation's one act** (§12.2, §12.10, B3): the `✕` that takes
			     what is up on the screen down, only where `strip.faint.act` says a
			     dismiss can act. Its word is the fold's (`Take the picture down`). -->
			{#if row.take}
				<button
					class="take"
					type="button"
					on:click={() => dispatch("take")}
					aria-label={row.take}
					title={row.take}
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={CROSS} /></svg
					>
				</button>
			{/if}
		</span>
	</div>
	<!-- **The foot is the peaks, and the numbers ride on them** (the owner,
	     2026-12-03: *push up those numbers into the seeker/peaks — they're not
	     interactive anyway*): the seek is the one thing a thumb reaches for, and
	     information that cannot be pressed does not get a line of its own. **Playing
	     on <screen>** takes the line the numbers left, and only when the screen has a
	     name — a device id is not a name. **The two bands are not the same band**, and
	     this block is the row's one geometry branch: the room's wave is the floor
	     under an ink column that already carries the clock, while the bar has no ink
	     column, so the same drawing carries the readout on its own band. One branch,
	     because it is a difference of geometry and not of ink. -->
	<div class="foot">
		<div class="progress" aria-hidden={row.own ? undefined : "true"}>
			<Waveform
				pose="strip"
				peaks={row.wave?.peaks ?? null}
				secs={row.wave?.secs ?? 0}
				position={row.wave?.position ?? 0}
				playing={playing}
				on:seek={(e) => dispatch("seek", e.detail)}
				on:scrub={(e) => dispatch("scrub", e.detail)}
			/>
			<!-- **The numbers are information, never a press** — over the peaks,
			     centred while they are the band's only sentence, and **sliding to
			     the right end** when *Playing on* takes the left one (the owner,
			     2026-12-03: *the numbers only look good on the right with the
			     playing on text there*): one move on attach and detach, no line, no
			     second layout. -->
			<span class="at" class:side={!!row.say}>
				{#if row.readout}<span class="clock">{row.readout}</span>{/if}
				{#if row.place}<span class="place">{row.place}</span>{/if}
			</span>
			{#if row.say}<span class="playing">{row.say}</span>{/if}
		</div>
	</div>
{:else if shape === "panel"}
	<!-- **The picker's row** (`docs/vidni.md` §7.10, §7.13) — the card `ScreensPanel`
	     used to draw for itself. It keeps every `data-cast-*` hook: the pixel harness
	     (`web/e2e/pixels/screens.mjs`, `vidni.mjs`) and `cast.test.js` read them.

	     A screen holding something is its **live echo**: the name on one line with
	     the clock and the place, and the faint line under it — the state word, what is
	     up over the bed, why nothing played, where it lands. A screen holding nothing
	     is **one press**: the whole card is the door, and the row says *Attach* at its
	     end (§7.5's *"if inactive just their name/id slightly dimmer"* is the panel's
	     wrapper, `.screen-row.idle`). The panel's presses, its facts column and its
	     name prompt are still the panel's — this is the drawing, not the form. -->
	{#if row.here}
		{#if row.strip}
			<p
				class="echo"
				data-cast-strip
				data-cast-index={row.row?.bed?.index != null ? Number(row.row.bed.index) + 1 : ""}
				data-cast-session={row.row?.bed?.source ?? ""}
				data-cast-over={row.row?.show?.record ?? ""}
				data-cast-home={row.strip.home_said}
				data-cast-pending={row.pending?.verb ?? ""}
				data-cast-pending-title={row.pending?.title ?? ""}
			>
				<span class="row">
					<span class="who" data-cast-name>{row.name}</span>
					<span class="tick" data-cast-clock>{row.strip.clock}</span>
					{#if row.strip.place}<span class="place" data-cast-place>{row.strip.place}</span>{/if}
				</span>
				<span class="row">
					<span class="what" data-cast-what>{row.strip.said}</span>
					{#if row.title}<span class="title" data-cast-title>{row.title}</span>{/if}
					{#if row.strip.over_said}
						<span class="over" data-cast-over-said>{row.strip.over_said}</span>
					{/if}
					{#if row.strip.error_said}
						<span class="error" data-cast-error-said>{row.strip.error_said}</span>
					{/if}
					<span class="home" data-cast-home-said>{row.strip.home_said}</span>
					{#if row.held}<span class="held" data-cast-held>{row.held}</span>{/if}
					{#if row.age}<span class="age">{row.age}</span>{/if}
					{#if row.pending}
						<span class="sending" data-cast-sending
							>{row.pending.title ? `sending ${row.pending.title}…` : "sending…"}</span
						>
					{/if}
				</span>
			</p>
		{/if}
	{:else}
		<!-- **a screen holding nothing is its name and where it rests**, dimmer
		     (§7.5), and the whole line is the door. **A device id is a handle, never
		     glass** (§7.13): the row draws the name a hand gave it and nothing when
		     there is none; the id stays the panel's key and this press's label. -->
		<button
			class="pick"
			type="button"
			on:click={() => dispatch("take")}
			aria-label={row.attach}
			title={row.attach}
		>
			{#if row.name}<span class="name" data-cast-name>{row.name}</span>{/if}
			<span class="what" data-cast-what>{row.state}</span>
			<span class="home" data-cast-row-home>{row.home}</span>
			{#if row.held}<span class="held" data-cast-held>{row.held}</span>{/if}
		</button>
	{/if}
{:else}
	<div
		class="screen"
		class:doored={!!row.attach}
		data-screen={shape === "sound" ? null : row.device}
		data-attached={shape === "read" ? "1" : null}
		data-local={shape === "sound" ? "1" : null}
	>
		<!-- **the shape's mark, in the card's low slot** — the one place the card
		     says which of the two it is before either word does. A detached screen's
		     door wears the screen's frame (the owner, 2026-11-28: *"a low opacity
		     attach icon behind a detached screen"*); this hand's own body wears the
		     palm, in the row's muted ink, because the owner's screenshot put a screen
		     named `Local` over his own sound as two identical lines and nothing said
		     which was his hand (2026-12-03). The row this hand is *on* wears its mark
		     at the row's end instead (`.go.on`), and the picker and the strip are not
		     the hand at all (`identity`). **A lone row wears no palm**: the mark tells
		     two rows apart, so with one there is nothing to say (`identity`'s `many`). -->
		{#if ident.mark && (row.attach || ident.ink === "muted")}
			<svg
				class="hint"
				class:muted={ident.ink === "muted"}
				viewBox="0 0 16 16"
				fill="currentColor"
				aria-hidden="true"><path d={ident.mark} /></svg
			>
		{/if}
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
			></button>
		{/if}
		<div class="top">
			<!-- the sleeve: 2.4em of the row's own type — a record is what a hand
			     recognises across a room (`cue.js::poster_of`), and the bytes are the
			     pinned ones where the page has them (see the store's import above) -->
			{#if row.sleeve}
				<span class="pic" aria-hidden="true"
					><img
						src={sleeve}
						alt=""
						loading="lazy"
						on:load={() => upgrade_when_ready(row.sleeve)}
					/></span
				>
			{/if}
			<!-- **the words are the elastic part**, never the wave: a title gives way with
			     an ellipsis rather than being squeezed by a graphic -->
			<span class="what">
				<strong title={row.title ?? ""}>{row.title ?? ""}</strong>
				<!-- **a prop a caller forgot is no word, never `undefined`**: the line
				     this span drew was the literal string `undefined` on the palm's own
				     row (the owner, 2026-12-03); the lead and the join drop a line that is
				     not there rather than spelling one. -->
				<span title={faint}>{faint}</span>
			</span>
			<!-- **the row's one door**: the release at a screen this hand is on, the cast at
			     its own sound — **the screen mark**, in the accent where the row *is* the
			     screen the hand is on (§3). It is not the shape's identity mark (the bar's
			     door draws the same frame): a lone sound row wears no palm (`identity`),
			     and the door it casts through is still a screen's. Its word is the caller's,
			     so no glyph stands for a door that cannot act (`cue.js::cast_door_of`) —
			     and a row already wearing the palm draws no glyph here at all
			     (`door_mark`), which leaves the press, its box and its word. -->
			{#if row.door}
				<button
					class="go"
					class:on={ident.ink === "accent"}
					type="button"
					on:click={() => dispatch("door")}
					aria-label={row.door}
					title={row.door}
				>
					{#if door_glyph}<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={door_glyph} /></svg
						>{/if}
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
		     pending outro (`#268`'s measured 122 px; `screens.test.js` holds it).
		     **`seekable: false` keeps the peaks and the clock and drops the scrub** (the
		     owner: *"you can remove the inert scrubber on detached rows but keep the
		     peaks and position of current track on that detached row"*): a screen this
		     hand cannot write a `seek` at owes a picture of the second, not a control. -->
		{#if row.wave}
			<span class="wave" aria-hidden="true">
				<Waveform
					pose="strip"
					peaks={row.wave.peaks}
					secs={row.wave.secs}
					position={row.wave.position}
					playing={row.wave.playing}
					seekable={row.wave.seekable !== false}
					on:seek={(e) => dispatch("seek", e.detail)}
				/>
			</span>
		{/if}
	</div>
{/if}

<style>
	/* ── the room's card ─────────────────────────────────────────────────── */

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
	/* **the hand's mark is the row's identity, not a door's whisper** — the same
	   slot and the same 16×16 ink, in the row's muted colour at an opacity a glance
	   can catch: the door's 0.12 says *this whole card is a press*, while this one
	   has to be read beside a screen's row as *which body this is* (the owner's
	   two identical lines, 2026-12-03). */
	.hint.muted {
		color: var(--text-muted);
		opacity: 0.32;
	}
	.pic {
		position: relative;
		flex: 0 0 auto;
		width: 2.4em;
		height: 2.4em;
		margin: 0.1em;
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
	/* **the room's two words** — scoped to its band: the bar has a `.what` of its own
	   (a different size and a different ink), and one rule for both would size one
	   surface with the other's numbers. */
	.top .what {
		flex: 1 1 auto;
		display: flex;
		flex-direction: column;
		gap: 0.05em;
		min-width: 0;
	}
	.top .what strong {
		font-size: 0.86em;
		font-weight: 600;
		line-height: 1.25;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.top .what > span {
		font-size: 0.75em;
		line-height: 1.25;
		opacity: 0.58;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.top .clock {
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

	/* ── the panel's picker row ──────────────────────────────────────────── */

	/* **the picker's card is a `<button>`** — the whole line is the door (§7.10) —
	   and it is **not** the room's card: a grey row that wraps its words rather than a
	   stacked box, so it wears `.pick` and not `.screen`. A skin that has to un-set its
	   parent's border, radius, background and flow is not a skin, it is a second card
	   wearing the first one's class. */
	.pick {
		display: flex;
		flex-direction: row;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.15rem 0.7rem;
		width: 100%;
		min-width: 0;
		overflow: visible;
		padding: 0.55rem 0.7rem;
		border-radius: 0.5rem;
		border: 1px solid transparent;
		background: rgba(127, 127, 127, 0.12);
		color: inherit;
		font: inherit;
		cursor: pointer;
		text-align: left;
		overflow-wrap: anywhere;
	}
	/* the inline density is the account page's, a shade quieter (§7.13) */
	:global(.inline) .pick {
		padding: 0.45rem 0.55rem;
		background: rgba(127, 127, 127, 0.07);
		border-radius: 0.45rem;
	}
	/* **the row that can take you is a door you can see** (the owner, 2026-11-29:
	   *"i can't really tell what attaches what doesn't"*) — the press that attaches
	   is the only `.screen` button a row draws, so the caption may be stated once,
	   quietly, at the end of the line it belongs to */
	.pick::after {
		content: "Attach";
		margin-left: auto;
		font-size: 0.72rem;
		opacity: 0.5;
		white-space: nowrap;
	}
	.pick:hover,
	.pick:focus-visible {
		background: rgba(127, 127, 127, 0.22);
	}
	.pick .name {
		font-size: 0.95rem;
		font-weight: 600;
	}
	/* **one line, punctuated** — state, home and holder are one quiet sentence about
	   the name, so they carry the middot between them rather than floating as three
	   separate words in a flex gap */
	.pick .what::before,
	.pick .home::before,
	.pick .held::before {
		content: "·";
		margin-right: 0.4em;
		opacity: 0.6;
	}
	.pick .what,
	.pick .home {
		font-size: 0.8rem;
		opacity: 0.65;
	}
	.pick .held {
		font-size: 0.75rem;
		opacity: 0.6;
	}

	/* **the screen's live echo** (§12.8, B6): the name on one line (never the id,
	   §7.13) with the clock and the place, and the faint line under it — the state
	   word, what is up over the bed, why nothing played, where it lands. It is the
	   bar's strip in the panel's grammar, which is why it is the panel's shape and
	   not the room's card. `.echo`, not `.strip`: the bar's band is the `.strip`. */
	.echo {
		display: grid;
		gap: 0.15rem 0.6rem;
		margin: 0 0.2rem;
		font-variant-numeric: tabular-nums;
	}
	:global(.inline) .echo {
		margin: 0;
	}
	/* **two rows** — the loud channel (the screen's name, the clock, the place) over
	   the faint one (the state word and the phrase). A row wraps inside itself rather
	   than turning five facts into a paragraph. */
	.echo .row {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.15rem 0.6rem;
		min-width: 0;
	}
	.echo .who {
		font-size: 0.95rem;
		font-weight: 600;
	}
	.echo .place,
	.echo .title {
		font-size: 0.85rem;
		opacity: 0.8;
	}
	.echo .tick {
		font-size: 1.15rem;
		letter-spacing: 0.02em;
	}
	.echo .what {
		font-size: 0.82rem;
		opacity: 0.7;
		text-transform: lowercase;
	}
	/* **what is up over the bed** (§7.3, §7.12) — the echo's `present`, as one
	   phrase: `a picture over the music`. */
	.echo .over {
		font-size: 0.82rem;
		opacity: 0.85;
	}
	/* **why nothing played** (§7.6) — the echo's `error`, beside `over_said`. */
	.echo .error {
		font-size: 0.82rem;
		opacity: 0.95;
		font-style: italic;
	}
	.echo .home {
		font-size: 0.82rem;
		opacity: 0.7;
	}
	.echo .held,
	.echo .age {
		font-size: 0.75rem;
		opacity: 0.6;
	}

	/* ── the bar's strip ─────────────────────────────────────────────────── */

	/* **The row**: the sleeve and the words are one press (the album's page), the
	   transport is the row's right end, where the numbers used to sit. **It does not
	   float and it does not scroll away** — `Bar.svelte`'s `.now` is that surface;
	   this is the row inside it, at the page's own width. */
	.strip {
		display: flex;
		align-items: center;
		gap: 0.5em;
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		padding: 0.45em 0.7em 0.2em;
	}
	.open {
		flex: 1 1 auto;
		min-width: 0;
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		align-items: center;
		gap: 0.6em;
		padding: 0.25em 0.35em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		/* **the font is inherited, like every other box here** — the sleeve is
		   `2.35em` and the two lines `1.05em`/`0.9em` of it, and a `<button>` does
		   not inherit a font (the UA's 13.33px would shrink the sleeve, the name and
		   the row). That is the 59.8 against 64.5 the owner measured between the
		   detached and attached bar: `font: inherit` is on `HEAD`'s `button.what`
		   and it went missing in this pass's rewrite. */
		font: inherit;
		text-align: left;
	}
	/* the press is a control only where a page can open (`svelte:element` in the
	   markup): a `span` there is the same box with no cursor and no wash */
	:global(button).open {
		cursor: pointer;
	}
	:global(button).open:hover {
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	:global(button).open:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.open :global(.cover) {
		width: 2.35em;
		height: 2.35em;
	}
	/* **The two words** — the loud line, then the faint one under it: a column, so a
	   name and its sentence never run into one row. Scoped to the band: the room's
	   `.what` is smaller and faded, the bar's is the bright loud line. */
	.strip .what {
		display: flex;
		flex-direction: column;
		justify-content: center;
		gap: 0.1em;
		min-width: 0;
	}
	/* **each line is one cell, and its words stack in it** — a change of track is a
	   cross-fade where the words stood, never a taller row (`transition:dip` on the
	   keyed copies) or a moved sleeve. The grid keeps the height at one line while
	   the outgoing and incoming copies overlap; `min-width: 0` lets each copy
	   ellipsize inside the cell rather than widening it. */
	.strip .what .line {
		display: grid;
		min-width: 0;
	}
	.strip .what .line > * {
		grid-area: 1 / 1;
		min-width: 0;
	}
	.strip .what .line.loud > strong {
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.05em;
		font-weight: 600;
		line-height: 1.15;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.strip .what .sending {
		color: var(--text-muted);
		font-style: normal;
		font-weight: 400;
	}
	.strip .what .line.faint {
		font-size: 0.9em;
		line-height: 1.2;
	}
	.strip .what .line.faint > span {
		overflow: hidden;
		color: var(--text-muted);
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.strip .what .stopped {
		color: var(--tone-bad, var(--text-main));
	}
	.acts {
		flex: none;
		display: flex;
		align-items: center;
		gap: 0.2em;
	}
	/* **the bar's five presses clear the thumb floor** (§6, audit row 15: 2.1em ≈
	   35.7px at 390 was the smallest press in the room) */
	.acts button {
		display: grid;
		place-items: center;
		width: 2.6rem;
		height: 2.6rem;
		padding: 0;
		border: 0;
		border-radius: 50%;
		background: none;
		color: var(--text-main);
		cursor: pointer;
	}
	.acts button:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	.acts button:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.acts button:disabled:hover {
		background: none;
	}
	.acts button:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	/* **the door is the accent's while this hand is on a screen** (the owner,
	   2026-12-03: *make that screen icon button in the player … highlighted in a
	   different colour when attached*) — and, since his second look at it
	   (2026-11-25: *can we make this screen icon … not be a background and instead
	   be a color on the stroke of the icon itself*), the colour is the **mark's**
	   and nothing sits behind it: `--serration` is the same ink the lit sleeve and
	   the corner's own mark wear, so one glyph carries the state. */
	.acts button.attach.on {
		color: var(--serration);
	}
	.acts button.attach.on:hover {
		color: color-mix(in srgb, var(--serration) 80%, var(--text-bright));
	}
	/* **the presentation's one act** (§12.2, §12.10, B3): the `✕` that takes what
	   is up on the screen down wears the pixel-for-pixel grammar of the panel's
	   tail `✕` — `--text-muted` at rest, `--text-bright` on hover/focus,
	   `--tone-bad` at 14 % as its ground — in the acts row's own 2.6rem box, so the
	   press is born at the 44 px floor and no hit area is grown. **It is the row's
	   one destructive act**: the three transports beside it are `--text-main`, and a
	   press that takes a picture down must not read as one that skips a track. */
	.acts .take {
		color: var(--text-muted);
	}
	.acts .take:hover:not(:disabled),
	.acts .take:focus-visible {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--tone-bad, var(--text-main)) 14%, transparent);
	}
	.acts .take:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.acts .take:active:not(:disabled) {
		background: color-mix(in srgb, var(--tone-bad, var(--text-main)) 24%, transparent);
	}
	.acts svg {
		width: 1.05em;
		height: 1.05em;
	}
	.acts .main svg {
		width: 1.3em;
		height: 1.3em;
	}
	/* **The foot is the seek band itself** (the owner, 2026-12-03): the numbers
	   used to own a line under the wave; they are information, not a press, so
	   they ride on the peaks and the bar gives that line back. */
	.foot {
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		padding: 0 1.15em 0.3em;
	}
	/* **The numbers and the room's name ride on the peaks**: absolutely, so they
	   take none of the band's height, at the bottom edge where the wave's floor
	   leaves the quiet. */
	.at,
	.playing {
		position: absolute;
		bottom: 0.15em;
		color: var(--text-muted);
		font-size: 0.72em;
		font-variant-numeric: tabular-nums;
		line-height: 1;
		pointer-events: none;
		/* the peaks pass under the words: a soft ground-coloured halo keeps them
		   readable without a plate of their own */
		text-shadow:
			0 0 5px var(--background),
			0 1px 2px var(--background);
	}
	/* **centred while it is alone, to the right when the room is named** (the
	   owner, 2026-12-03): the same element, two ends of the band, and the move
	   between them is the attach/detach the numbers belong to. `left` and the
	   translate are both percentages, so the slide keeps the numbers' own width
	   and lands flush with the peaks' right end. */
	.at {
		left: 50%;
		transform: translateX(-50%);
		display: flex;
		justify-content: flex-end;
		gap: 0.6em;
		/* **the box is its own width, not the band's left-over**: an absolutely
		   positioned element shrinks to fit what is left of the containing block
		   from `left`, so at `left: 100%` that room is zero and the numbers wrapped
		   into a stack (the owner's screenshot: *they're all bunched up on the
		   right*). `max-content` sizes it once and the translate slides it. */
		width: max-content;
		white-space: nowrap;
		transition:
			left 0.3s ease,
			transform 0.3s ease;
	}
	.at.side {
		left: 100%;
		transform: translateX(-100%);
	}
	.playing {
		left: 0;
		max-width: 45%;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		/* it arrives with the slide, not before it */
		animation: settle 0.3s ease both;
	}
	@keyframes settle {
		from {
			opacity: 0;
		}
	}
	/* **The seek is a finger tall** (the owner, 2026-11-24: *the tappable area of
	   that seeker is too small — only 20px of height*): the whole band is the
	   press — the house's 44 px floor — and the wave is drawn across all of it,
	   so the peaks are the target and the target says so. */
	.progress {
		position: relative;
		display: block;
		box-sizing: border-box;
		width: 100%;
		/* a fixed band, not a minimum: the drawing has its own aspect, so a
		   `min-height` let it grow to 80 px (the owner, 2026-11-24: *make it 40 or
		   so*) — a definite height is what `height: 100%` on the svg resolves
		   against. */
		height: 2.4rem;
		padding-bottom: 0.1em;
	}
	.progress :global(svg) {
		display: block;
		width: 100%;
		height: 100%;
	}

	@media (prefers-reduced-motion: reduce) {
		/* the numbers change ends without travelling, and the room's name lands */
		.at {
			transition: none;
		}
		.playing {
			animation: none;
		}
	}
</style>
