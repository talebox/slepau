<script>
	/**
	 * **The cast card** (`docs/vidni.md` §7.12, §7.13) — the questions a page's
	 * own press cannot answer: *which* screen, **pin**, **slideshow** (a reel),
	 * **release**, *another screen*, and the bed's transport.
	 *
	 * **It is the machine's corner, not a disc.** The old floating act stood over
	 * every island's own UI — Tavla's send button, chunk's column, kurji's
	 * transport — and asked a second time what a record's own page had already
	 * answered. A page that **is** a record presses for itself now
	 * (`apps/kurji/Inspector.svelte`, `apps/chunk/pages/Edit.svelte`): its button
	 * binds `{record, kind, title}` and hands it in (`./cast.js`), and this card
	 * sends it to the screen the hand was last on — or, with no screen yet, opens
	 * here on the record so the only question left is *which*.
	 *
	 * **Its door is the sound slot.** `@comps/SoundPill` dispatches `open` for a
	 * press anywhere but the wave and the play button, and the shell and home
	 * both hand that to `toggle_card`; a page press with no screen opens it too.
	 * It crops up in `Shell.svelte`'s `.corner-stack`, under the identity card —
	 * the machine's own corner — and nothing floats over an app's islands when it
	 * is down.
	 *
	 * **What it reads, and from where** (§7.13's rule that a surface says a fact
	 * once): the screen's state — which screen, where in it, its clock, playing
	 * or paused, what is over the bed — is `@stores/bar`'s, the same derivation
	 * the slot draws (`strip_of_bar`, `cue.js`). What only this card knows is on
	 * `@stores/screens`' claim: the row it read (`claim.stage`), the act in
	 * flight, and that row again for the one question the bar does not ask — *is
	 * there a presentation a `dismiss` may take down*.
	 *
	 * **The picker is not a directory read.** A screen makes itself pickable by
	 * echoing its `stage` row (`@stores/screens::screens$`, the box's freshness
	 * window). A device left in the list since made a hand is still offered — a
	 * pose replicates to nobody — so the *named device* refuses it and the
	 * sentence says so. A name a hand gave it (§7.4) is what the row says.
	 *
	 * **Pairing is not here** (§7.9): a screen is admitted once, on the family
	 * page (`apps/auth/Federation.svelte`), beside the invite link and the
	 * roster — a one-time act where the one-time things live.
	 */
	import { onDestroy } from "svelte";
	import { sound } from "@stores/sound";
	import { pose$ } from "@stores/pose";
	import { attached$, queue$ } from "@stores/queue";
	import { bar$ as bar } from "@stores/bar";
	import {
		attach,
		cast,
		claimed$,
		detach,
		drop_nomination,
		holders$,
		me,
		nominate,
		nomination$,
		present_step,
		present_toggle,
		refresh_screens,
		screens$,
		take_with_me,
		watch_holders,
	} from "@stores/screens";
	import { cast_of } from "./stage.js";
	import { screen_door } from "@stores/screen_door";
	import { claim_said, control_of, dismissable_of, home_said_of, shown_said, strip_of_bar } from "./cue.js";
	import { session_of } from "./session.js";
	import { ask$, card$, close_card, open_card, toggle_card } from "./cast.js";

	/** The screen this hand most recently cast to. */
	let device = "";
	/** **The card's hold on a screen** (`@stores/screen_door`): a pick claims and
	 *  attaches, and putting the card away gives the claim back — the one owner
	 *  of that pair, shared with home's row and rilti's corner and bar. */
	const hold = screen_door();
	/** The sentence the hand is owed (a refusal, a takeover), and a write's latch. */
	let said = "";
	let busy = false;
	/** **The one-time name prompt** (§7.4's first half): shown when a hand first
	 *  casts at a screen that has no name yet, defaulted to its device id. */
	let naming = false;
	let name_in = "";

	$: hand = $pose$ === "hand";
	$: held = !!$sound.src;
	$: attached = !!device && $attached$ === device;
	// A hand is the only pose with this card; everything it holds goes with it.
	$: if (!hand) close();
	// **A nomination is spent by a press or not at all** (§7.12): a card put
	// away over one is the person having had the choice and not pressing.
	$: if (!$card$ && $nomination$) drop_nomination();
	// **A record a page's own press bound** (`./cast.js`): sent to the screen
	// this hand was last on, or shown here so the one question left is which.
	let seen_ask = null;
	$: if ($ask$ && $ask$ !== seen_ask) {
		seen_ask = $ask$;
		cast_asked($ask$);
	}
	$: nom = $nomination$;
	$: deed = nom
		? nom.session
			? { act: "load", said: "plays the album's pictures, one after another" }
			: cast_of(nom.kind)
		: null;
	// …the record the shell's one element is holding, whose press sends it.
	$: held_deed = cast_of($sound.kind || "audio");
	$: held_line = `Cast: it ${held_deed.said}.`;
	// **Row 2's one record, and its verb** (§7.13, §7.2): the queue's session
	// when the element is carrying the queue's own item, otherwise the record the
	// element holds, in the verb `stage.js::cast_of` says its kind is.
	$: session = $queue$ ? session_of($queue$) : null;
	$: queue_item = session ? session.items[session.index] : null;
	$: in_queue = held && !!queue_item && String($sound.id) === String(queue_item.id);
	$: cast_act = in_queue || (!held && session) ? "play" : held ? held_deed.act : null;
	$: cast_line = held && !in_queue ? held_line : "Cast: it plays the hand's queue on the screen.";
	// **what a pin would pin this screen to** (§7.5): the record a page nominated,
	// else the reel the hand's queue is holding (a photo frame's slideshow), else
	// the record the shell's one element holds — and *the gear* when nothing is
	// held, which is the one-press way back to "no pin".
	$: pin_home = (() => {
		if (nom)
			return nom.session
				? { session: nom.session }
				: { record: nom.record, kind: nom.kind, title: nom.title || nom.record };
		const reel = $queue$?.kind === "reel" ? session_of($queue$) : null;
		if (reel) return { session: reel };
		if ($sound.id)
			return { record: $sound.id, kind: $sound.kind || "", title: $sound.title || $sound.id };
		return "gear";
	})();
	$: pin_words =
		typeof pin_home === "string"
			? "the gear"
			: pin_home.session
				? pin_home.session.title || "the reel"
				: pin_home.title || pin_home.record;
	// **The screen's state is the bar's** (§7.13): the same `@stores/bar` facts
	// the sound slot draws — attached, the screen's row; detached, nothing this
	// card has to say about a bed. The act in flight is the claim's
	// (`@stores/screens`), and the row is read for the one question the bar does
	// not answer: is there a presentation a `dismiss` may take down.
	$: strip = strip_of_bar($bar);
	// **the claim about *this* screen** — `claimed$` is one slot for every open
	// reading (`@stores/screens::claim`), so a room's other screen is never read as
	// a fact about the one this card is showing (§7.1, §7.4)
	$: claim = $claimed$ && String($claimed$.device ?? "") === String(device) ? $claimed$ : null;
	$: dismissable = dismissable_of(claim?.stage);
	// **who holds each screen the picker lists** (§7.4) — each screen's own stage
	// row, read only while the list is open, so a second hand sees `held by <who>`
	// and takes over with one press.
	$: watch_holders($card$ && !device ? $screens$.map((row) => row.device) : []);
	/** **One line of state** (§7.13) — the screen's answer, never a restatement of
	 *  the strip: a takeover, a holder, a screen that went quiet. The fold is
	 *  `cue.js::claim_said`, which the room's own strip reads too (§7.14), so one
	 *  screen cannot be *held by ruben* in the corner and *another hand took it* on
	 *  home. A device that cannot draw what it is told says why in the row's
	 *  `error`, and the strip draws that (`strip.error_said`). */
	$: status = claim_said(claim);
	/** …and the one case the strip cannot say it: a screen picked a moment ago
	 *  whose first echo has not landed yet. */
	$: state = status || (attached && !strip ? `Playing on ${name_in || device}` : "");

	/** **A page's own press** (`./cast.js`) — the screen this hand was last on if
	 *  it has one, else the picker *on the record*, which is the one question a
	 *  press could not answer. A press that sends is a cast, so it **attaches**
	 *  this hand to that screen, exactly as picking one does (§7.2: presenting
	 *  attaches the hand — the strip that says what is up is the bar's). */
	async function cast_asked(want) {
		if (!want) return;
		// **The screen this hand is already on is the answer to "where to?"** (the
		// owner, 2026-11-27: *"i attached but a cast button in kurji still asking
		// where to?"*). A press is a cast at the held screen — claiming it through
		// the page's one hold, exactly as a pick does — and only a hand with no
		// screen asks, because *which* screen is the one question a press could not
		// answer when there are several.
		const target = device || $attached$ || "";
		if (target) {
			hold.take(target);
			const ok = await send_named(want);
			if (ok) drop_nomination();
			return;
		}
		// **the card is opened before the record is named in it**: the card drops a
		// nomination it was put away over (§7.12), so a press that opened it second
		// would be the person having had the choice and not pressing
		open_card();
		nominate(want);
		refresh_screens();
	}

	/** Escape puts the card away too (`Shell.svelte` owns Escape for the launcher
	 *  and the search, so this is its own listener and it only claims the key
	 *  while the card is up and no field has it). */
	function cast_key(e) {
		if (!$card$ || e.key !== "Escape") return;
		const tag = e.target?.tagName?.toLowerCase?.() ?? "";
		if (tag === "input" || tag === "textarea") return;
		e.preventDefault();
		put_away();
	}

	/** The card's own ✕ and the sound slot's second press: put it away, and
	 *  spend a nomination the person did not use. */
	function put_away() {
		said = "";
		close_card();
		drop_nomination();
	}

	/** One write to the chosen screen. A failed write is said, never swallowed.
	 *
	 * **The screen is the same one the hold took**: the card's own pick, else the
	 * screen this hand is attached to (`$attached$`) — the target `cast_asked`
	 * resolved, read the one way here too, so a press while attached writes at the
	 * screen it claimed instead of returning early with nothing sent (the owner,
	 * 2026-11-27: *"the cast button after attaching isn't showing anything on the
	 * screen"*). */
	async function send(verb, extra = {}) {
		const target = device || $attached$ || "";
		if (!target) return false;
		busy = true;
		try {
			await cast(target, verb, extra);
			said = "";
			return true;
		} catch (e) {
			said = e?.message ?? "The box wouldn't take that.";
			return false;
		} finally {
			busy = false;
		}
	}

	/** **Cast one record** — the verb `stage.js::cast_of` says its kind is: a
	 *  `play` for the bed (music takes the music's place, §7.3), a `present` for
	 *  everything the stage draws over it, and a `load` for a session. */
	function send_named(want) {
		if (want.session) return send("load", { session: want.session });
		const act = cast_of(want.kind).act;
		return act === "play"
			? send("play", { record: want.record, kind: want.kind })
			: send("present", { present: want.record, kind: want.kind });
	}

	/** **Send what the hand is holding**: the queue as a session when there is
	 *  one (§7.2), else the single record the bed's own act sent. */
	function send_current() {
		const session = $queue$ ? session_of($queue$) : null;
		if (session) return send("load", { session });
		return send("play", {
			record: $sound.id || "",
			kind: $sound.kind || "audio",
		});
	}

	/** **Cast to a screen, and start watching its row** (asks for a name if nobody
	 *  has named it yet, §7.4).
	 *
	 *  **A pick attaches; it does not send** (the owner: *"the default should be
	 *  attaching NOT sending what's currently playing on the hand there"*). The bar
	 *  becomes the screen's and the screen keeps playing what it was — attaching
	 *  *joins*, and only a **nomination** (a record's own Cast press, `./cast.js`'s
	 *  ask, which is a person naming the thing they want on the screen) or this
	 *  card's own `Cast` press on row 2 (`send_current`) puts something on it. It
	 *  used to also send what the hand held, which made picking a screen a
	 *  takeover of whatever was already playing there.
	 */
	function pick(next, { ask_name = true, stay = false } = {}) {
		const row = $screens$.find((r) => r.device === next);
		const want = nom;
		close();
		device = next;
		name_in = row?.name || next;
		naming = ask_name && (!row?.name || row.name === next);
		// **The card is the confirmation, not the choice** (§7.13): a pick closes
		// the picker, and the cast itself — the bar that now says the screen's
		// name — is what a person sees. Only a question a pick cannot answer by
		// itself re-opens it: a screen that has no name yet (§7.4), and the pin's
		// own press, whose confirmation is the card's `home:` line (a pin is not a
		// cast, §7.5).
		if (naming || stay) open_card();
		// **A cast starts attached** (§7.2): the hand's bar is the screen's from
		// here, and its own element goes quiet. The hold claims first, and asks the
		// box for the picker's list again on the way (`@stores/screen_door`).
		hold.take(next);
		if (want) send_named(want).then((ok) => ok && drop_nomination());
	}
	/** **A screen's own transport, without attaching to it** (the owner: *"say I
	 *  want to pause music playing upstairs without attaching"*): the row's one
	 *  press (`cue.js::control_of`), sent at that device — a film's own toggle, or
	 *  the bed's pause — with the row it was read off, so a pause lands at the
	 *  second that row was at rather than at zero (`@stores/screens::press`).
	 *  Nothing is claimed and nothing is attached: this is the list you can touch.
	 */
	function control_screen(row) {
		const ctl = control_of(row);
		if (!ctl) return;
		busy = true;
		const press = () =>
			ctl.act === "film"
				? cast(row.device, "present_toggle", { row })
				: cast(row.device, "pause", { row });
		return Promise.resolve(press())
			.then(() => (said = ""))
			.catch((e) => (said = e?.message ?? "The box wouldn't take that."))
			.finally(() => (busy = false));
	}

	/**
	 * **Pin this screen to what the hand is holding** (§7.5) — a pin is a hand's
	 * act for the reason a name is: a screen has no input. The press picks the
	 * screen (so the strip and its `home:` line are where the person lands),
	 * writes the `pin` cue, and casts nothing: a pin is what a screen does when
	 * nobody is casting, not a cast. Pinning *the gear* is the way back to no pin.
	 */
	async function pin_screen(next) {
		const home = pin_home;
		// the card stays: its `home:` line is where the press lands (§7.5)
		pick(next, { ask_name: false, stay: true });
		await send("pin", { home });
		drop_nomination();
	}

	/** **Release to its home** (§7.5, §7.6) — whatever is cast comes off and the
	 *  screen lands on its home: the pin, or the gear. */
	function release_home() {
		return send("release");
	}

	/** Back to the list of screens that are up, keeping nothing. */
	function another() {
		hold.leave();
		device = "";
		said = "";
		naming = false;
		refresh_screens();
		open_card();
	}

	/** **C's two acts** (§7.3): show the held record *over* the screen's music — a
	 *  note, a picture or a video — or take down what is up. */
	function present_here() {
		return send("present", { present: $sound.id || "", kind: $sound.kind || "" });
	}
	function dismiss() {
		return send("dismiss", { present: claim?.stage?.show?.record || "" });
	}

	/** **What a picker row says a screen is showing** — `cue.js::shown_said`'s
	 *  three words, off the same derivation home's attach row reads
	 *  (`cue.js::active_of`): the bed alone answered before, so a screen whose
	 *  *film* was playing read `nothing playing` — a film's clock and its sound are
	 *  its own `show` group, and the bed is paused under it (§7.3). */
	const shown = shown_said;

	/** The row's name, or its id — a screen a hand has named is that name. */
	const name_of = (row) => row.name || row.device;

	/** **The transport writes intents** (§7.2): pause when the echo says the
	 *  screen is playing, play (resume) when it says it is paused. */
	function toggle_remote() {
		return send(strip?.playing ? "pause" : "play");
	}

	/** **A film's transport is the film's** (§7.3): while one owns the screen the
	 *  card's row 1 presses the film's own clock as an act at the screen
	 *  (`@stores/screens::present_toggle`/`present_step`), never the bed — the
	 *  bed is paused under a film and its presses cannot act. */
	async function film_toggle() {
		busy = true;
		try {
			await present_toggle(device);
			said = "";
		} catch (e) {
			said = e?.message ?? "The box wouldn't take that.";
		} finally {
			busy = false;
		}
	}

	async function film_step(seconds) {
		busy = true;
		try {
			await present_step(seconds, device);
			said = "";
		} catch (e) {
			said = e?.message ?? "The box wouldn't take that.";
		} finally {
			busy = false;
		}
	}

	/** **Detach and Attach** (§7.2) — one press each: the bar is the hand's own
	 *  again and the screen plays on, or the bar becomes the screen's. */
	function detach_toggle() {
		if (attached) detach();
		else if (device) attach(device);
	}

	/** **A field that exists only to be typed into takes the focus when it opens**
	 *  (§7.13, the owner's report 2026-11-25: *i can't type on the … name input*). */
	function focus_here(node) {
		node.focus();
		node.select?.();
	}

	/** **Take it with me** (§7.2): the hand adopts the session at the echo's
	 *  position and leaves the screen behind. */
	async function take_here() {
		busy = true;
		try {
			await take_with_me();
			close();
		} catch (e) {
			said = e?.message ?? "The music wouldn't come along.";
		} finally {
			busy = false;
		}
	}

	/** Name the screen: the cue is the hand's, the `stage` row's one writer (the
	 *  screen) carries it, and the strip and the picker read it. */
	function save_name() {
		const value = (name_in || "").trim() || device;
		naming = false;
		return send("name", { name: value });
	}

	/** **§7.10's second way out** — a hand asks a screen to become a hand again.
	 *  It is one `pose` cue addressed to that device, and **the device writes
	 *  its own word when it hears it**: the hand only asks. */
	async function ask_pose(target) {
		if (!target) return;
		busy = true;
		try {
			await cast(target, "pose", { pose: "hand" });
			said = "";
		} catch (e) {
			said = e?.message ?? "The box wouldn't take that.";
		} finally {
			busy = false;
		}
	}

	function name_key(e) {
		if (e.key === "Enter") save_name();
	}

	async function stop() {
		await send("stop");
		close();
	}

	/** Let go of everything this card holds — the card being destroyed, or the
	 *  pose leaving. */
	function close() {
		// leaving the screen is letting go of its bar, and of the claim with it
		hold.leave();
		device = "";
		said = "";
		naming = false;
		close_card();
	}

	onDestroy(close);
</script>

<svelte:window on:keydown={cast_key} />

{#if hand && $card$}
	<div
		class="cast picker"
		data-cast-card
		data-cast-device={device}
		data-cast-attached={attached}
		role="dialog"
		aria-label="Cast"
	>
		<button class="x" data-cast-close title="Close (Esc)" aria-label="Close" on:click={put_away}
			>✕</button
		>
		{#if device}
			<!-- **Three rows, one true thing each** (§7.13): the bed's transport, the
			     one record the hand holds (or the `Dismiss` that takes what is up
			     down), and the rare acts behind one quiet press. -->
			{#if attached}
				{#if state}<p class="line" data-cast-status>{state}</p>{/if}
				<!-- the screen's own row, read off the bar the slot draws (§7.13) -->
				{#if strip}
					<p
						class="strip"
						data-cast-strip
						data-cast-index={claim?.stage?.bed ? claim.stage.bed.index + 1 : ""}
						data-cast-session={claim?.stage?.bed?.source ?? ""}
						data-cast-over={$bar.present?.record ?? ""}
						data-cast-home={strip.home_said}
						data-cast-pending={claim?.pending?.verb ?? ""}
						data-cast-pending-title={claim?.pending?.title ?? ""}
					>
						<!-- **two rows, one fact each** (§12.8, B6): the loud channel's line
						     — the screen's name, its clock and its place, off the same fold
						     the bar draws — then the faint line: the screen's state word and
						     the other channel's phrase (`playing · a picture over the
						     music`). Five facts in one wrapped paragraph were unreadable at
						     374 px. Every `data-cast-*` hook keeps its span and its name. -->
						<span class="row">
							<span class="who" data-cast-name>{strip.name}</span>
							<span class="clock" data-cast-clock>{strip.clock}</span>
							{#if strip.place}<span class="place" data-cast-place>{strip.place}</span>{/if}
						</span>
						<span class="row">
							<span class="what" data-cast-what>{strip.said}</span>
							{#if strip.over_said}
								<!-- **what is up over the bed, off the echo** (§7.3, §7.12) -->
								<span class="over" data-cast-over-said>{strip.over_said}</span>
							{/if}
							{#if strip.error_said}
								<!-- **why nothing played** (§7.6): the echo's `error` -->
								<span class="error" data-cast-error-said>{strip.error_said}</span>
							{/if}
							<!-- **where a released screen lands** (§7.5): the echo's own `home` -->
							<span class="home" data-cast-home-said>{strip.home_said}</span>
							{#if strip.title}<span class="title" data-cast-title>{strip.title}</span>{/if}
							{#if claim?.pending}
								<span class="sending" data-cast-sending
									>{claim.pending.title
										? `sending ${claim.pending.title}…`
										: "sending…"}</span
								>
							{/if}
						</span>
					</p>
				{/if}
				{#if naming}
					<div class="name">
						<input
							data-cast-name-input
							bind:value={name_in}
							on:keydown={name_key}
							use:focus_here
							aria-label="Name this screen"
							placeholder="Name this screen"
						/>
						<button data-cast-name-save on:click={save_name}>Name</button>
					</div>
				{/if}
				{#if said}<p class="said">{said}</p>{/if}
				<!-- **Row 1 — the top channel's transport** (§7.13, §7.3): the same
				     three presses a screen's own strip wears. A film's is the film's
				     (±10 s, its own clock); a still has no transport of its own, so the
				     row stays the bed's, which the music under it is still playing. -->
				<!-- **a screen that went quiet has no transport to lend** (§7.13): the
				     sentence above is the whole of what a hand is owed. -->
				{#if !claim?.quiet}
					{#if $bar.film}
						<div class="acts">
							<button data-cast-toggle on:click={film_toggle} disabled={busy}>
								{strip?.playing ? "Pause" : "Play"}
							</button>
							<button
								data-cast-back
								title="10 seconds back"
								on:click={() => film_step(-10)}
								disabled={busy}>Back</button
							>
							<button
								data-cast-forward
								title="10 seconds on"
								on:click={() => film_step(10)}
								disabled={busy}>Forward</button
							>
						</div>
					{:else}
						<div class="acts">
							<button data-cast-toggle on:click={toggle_remote} disabled={busy}>
								{strip?.playing ? "Pause" : "Play"}
							</button>
							<!-- **the next item, and the list's own length with it** (§7.9): the card
							     wears the same bar as the room, so it knows `$bar.of` — a Skip that
							     does not say how long the list is names an index nobody holds at the
							     last item, and the room blanks where a track was playing. -->
							<button
								data-cast-skip
								title="Next item"
								on:click={() => send("skip", { of: $bar.of })}
								disabled={busy}>Skip</button
							>
							<button on:click={stop} disabled={busy}>Stop</button>
						</div>
					{/if}
				{/if}
			{:else}
				<!-- detached: the card is the same three rows without the bed's — the
				     screen keeps playing, and the way back is one press (§7.2) -->
				<p class="line" data-cast-status data-cast-detached
					>{status || "Detached — the screen keeps playing."}</p
				>
				{#if said}<p class="said">{said}</p>{/if}
			{/if}
			<!-- **Row 2 — the one record the hand is holding**, and the one thing that
			     takes down what is up (§7.13). **One act, one word**: the pages say
			     `Cast` (`kurji/Inspector`, `chunk/pages/Edit`), and so does this;
			     `cast_of` still decides the verb the press becomes, and its sentence
			     is the button's title. `Dismiss` joins it only when the echo says
			     there is something to take down. A page's own record is not this row:
			     the page pressed for it. -->
			{#if (cast_act || dismissable) && !claim?.quiet}
				<div class="acts">
					{#if cast_act === "present"}
						<button data-cast-present title={cast_line} on:click={present_here} disabled={busy}
							>Cast</button
						>
					{:else if cast_act === "play"}
						<button data-cast-play title={cast_line} on:click={send_current} disabled={busy}
							>Cast</button
						>
					{/if}
					{#if dismissable}
						<button
							data-cast-dismiss
							title={strip?.over_said || "Take what is up on the screen down"}
							on:click={dismiss}
							disabled={busy}>Dismiss</button
						>
					{/if}
				</div>
			{/if}
			<!-- **Row 3 — the rare acts, behind one quiet press** (§7.13). -->
			<details class="rare" data-cast-more>
				<summary title="Detach, take it with me, release, another screen">More…</summary>
				<div class="acts">
					<button data-cast-detach on:click={detach_toggle} disabled={busy}
						>{attached ? "Detach" : "Attach"}</button
					>
					<!-- **A press that cannot act does not exist** (§7.13): what it would
					     take is the screen's session, so with no session there is no button
					     at all — a disabled one says nothing. A screen that went quiet
					     (`claim.quiet`) hears nothing either: taking its session or releasing
					     it would be a press into the void (§7.1). -->
					{#if claim?.session && !claim?.quiet}
						<button data-cast-take on:click={take_here} disabled={busy}>Take it with me</button>
					{/if}
					<!-- **Release to its home** (§7.5): the cast comes off and the screen
					     lands on the pin a hand set, or on the gear -->
					{#if !claim?.quiet}
						<button data-cast-release on:click={release_home} disabled={busy}>
							Release to its home
						</button>
					{/if}
					<button class="another" on:click={another}>Another screen…</button>
				</div>
			</details>
		{:else}
			{#if nom}
				<!-- **The record a page bound, named where the choice is made**
				     (§7.12): what it is, and the one sentence its kind promises —
				     `cast_of`'s, the same words the page's own button wears. -->
				<p class="line" data-cast-nomination>
					Cast <span class="title" data-cast-nomination-title>{nom.title || nom.record}</span
					>: it {deed.said}.
				</p>
			{:else}
				<p class="line">Cast on the screen…</p>
			{/if}
			{#if said}<p class="said">{said}</p>{/if}
			{#each $screens$ as row (row.device)}
				<!-- **The screen's row** (§7.10): pick it to attach to it, pause what it is
				     already playing, pin it to what the hand holds, or ask it to become a hand
				     again. *Forget this screen* is the family page's (§7.9). -->
				<div class="screen-row" data-cast-screen={row.device}>
					<button class="screen" on:click={() => pick(row.device)}>
						<span class="name">{name_of(row)}</span>
						<span class="what">{shown(row)}</span>
						<!-- **the screen's home** (§7.5) and **who holds it** (§7.4) -->
						<span class="home" data-cast-row-home>{home_said_of(row.idle)}</span>
						{#if $holders$[row.device] && $holders$[row.device] !== me()}
							<span class="held" data-cast-held>held by {$holders$[row.device]}</span>
						{/if}
					</button>
					<div class="row-acts">
						<!-- **A screen that is playing can be paused from here, without
						     attaching to it** (the owner: *"say I want to pause music playing
						     upstairs without attaching"*). `cue.js::control_of` decides: only an
						     active screen has a transport — nothing audible is nothing to
						     control — and the press is sent at that device, which is why the
						     hand's own bar stays its own. -->
						{#if control_of(row)}
							<button
								class="control"
								data-cast-control={control_of(row).act}
								title={`${control_of(row).say} ${name_of(row)} without attaching`}
								on:click={() => control_screen(row)}
								disabled={busy}>{control_of(row).say}</button
							>
						{/if}
						<!-- **Two honest words** (§7.5): with nothing held the press un-pins
						     the screen to its gear, and it says so — the old `Pin` could mean
						     either. -->
						<button
							class="pin"
							data-cast-pin
							title={`Pin this screen to ${pin_words}`}
							on:click={() => pin_screen(row.device)}
							disabled={busy}>Pin to {pin_words}</button
						>
						<button
							class="pose"
							data-cast-pose
							title="Make this screen a hand again"
							on:click={() => ask_pose(row.device)}
							disabled={busy}>Switch to hand</button
						>
					</div>
				</div>
			{:else}
				<p class="said">No screen is up. Turn one on and it will say so here.</p>
			{/each}
		{/if}
	</div>
{/if}

<style>
	/* **The machine's corner** (`Shell.svelte`'s `.corner-stack`): the card is one
	   more thing hanging under the identity card, at the card's own width — not a
	   disc fixed to the bottom-right of every island. `pointer-events: auto`
	   because `#chrome` (and the stack) is transparent to the pointer by decree,
	   and a press on the card's own padding is the card's. */
	.picker {
		pointer-events: auto;
		align-self: flex-end;
		width: min(22rem, 78vw);
		padding: 0.7rem;
		border-radius: 0.8rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		box-shadow: 0 6px 28px rgba(0, 0, 0, 0.22);
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		/* the panel's own black on black; the card never inherits a room's ink.
		   `min-height: 0` is what lets it shrink inside `Shell.svelte`'s
		   bottom-budgeted `.corner-stack` and scroll its own `More…` row into
		   reach instead of standing below the fold. */
		max-height: min(70vh, 40rem);
		min-height: 0;
		overflow-y: auto;
	}

	/* The card's one way out by pointer — small, quiet, and the same press Escape
	   makes. A card with no visible close is a card a person can only leave by a
	   key some hands do not have. */
	.x {
		align-self: flex-end;
		margin: -0.3rem -0.2rem -0.1rem 0;
		padding: 0 0.3rem;
		border: none;
		background: none;
		color: inherit;
		font: inherit;
		line-height: 1;
		opacity: 0.55;
		cursor: pointer;
	}
	.x:hover,
	.x:focus-visible {
		opacity: 1;
	}

	.line {
		margin: 0 0.2rem 0.2rem;
		font-size: 0.88rem;
		opacity: 0.85;
	}

	/* The screen's live echo — legible, not a debug line: the name on one line
	   (a screen has almost no input, so a hand may name it, §7.4), the session's
	   place and the item's title, and the clock and state under it. Tabular
	   figures so the moving seconds do not jitter. */
	.strip {
		margin: 0 0.2rem 0.35rem;
		display: grid;
		gap: 0.15rem 0.6rem;
		font-variant-numeric: tabular-nums;
	}

	/* **two rows** (§12.8, B6): the loud channel (the screen's name, the clock, the
	   place) over the faint one (the state word and the phrase). A row wraps
	   inside itself rather than turning five facts into a paragraph. */
	.strip .row {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.15rem 0.6rem;
		min-width: 0;
	}

	.strip .who {
		font-size: 0.95rem;
		font-weight: 600;
	}

	.strip .place,
	.strip .title {
		font-size: 0.85rem;
		opacity: 0.8;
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

	/* **what is up over the bed** (§7.3, §7.12) — the echo's `present`, as one
	   phrase: `a picture over the music`. */
	.strip .over {
		font-size: 0.82rem;
		opacity: 0.85;
	}

	/* **why nothing played** (§7.6) — the echo's `error`, beside `over_said`. */
	.strip .error {
		font-size: 0.82rem;
		opacity: 0.95;
		font-style: italic;
	}

	.line .title {
		font-weight: 600;
	}

	.said {
		margin: 0 0.2rem;
		font-size: 0.82rem;
		opacity: 0.7;
	}

	.name {
		display: flex;
		gap: 0.4rem;
		margin: 0 0.2rem;
	}

	.name input {
		flex: 1;
		min-width: 0;
		padding: 0.35rem 0.5rem;
		border-radius: 0.4rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: transparent;
		color: inherit;
		font: inherit;
	}

	.name button {
		padding: 0.35rem 0.6rem;
		border-radius: 0.4rem;
		border: 1px solid transparent;
		background: rgba(127, 127, 127, 0.12);
		color: inherit;
		font: inherit;
		cursor: pointer;
	}

	/* **A screen's row**: the pick is the row's own width, and §7.10's way out
	   (and D's **Pin**) are quiet presses beside it. */
	.screen-row {
		display: flex;
		align-items: flex-start;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.screen-row .screen {
		flex: 1 1 100%;
		min-width: 0;
		overflow-wrap: anywhere;
	}

	.row-acts {
		display: flex;
		justify-content: flex-end;
		gap: 0.4rem;
		width: 100%;
	}

	/* **The row's transport, first in the row's own vocabulary** — the same
	   shape as Pin/Switch to hand, and before them because it is the one press a
	   person reaches for on a screen that is talking at them. */
	.control,
	.pin,
	.pose {
		flex: none;
		padding: 0.55rem 0.7rem;
		border-radius: 0.5rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: transparent;
		color: inherit;
		font: inherit;
		font-size: 0.78rem;
		opacity: 0.85;
		cursor: pointer;
		white-space: nowrap;
	}

	.control:hover,
	.control:focus-visible,
	.pin:hover,
	.pin:focus-visible,
	.pose:hover,
	.pose:focus-visible {
		background: rgba(127, 127, 127, 0.16);
	}

	.screen {
		flex-wrap: wrap;
	}

	.screen .home,
	.screen .held {
		font-size: 0.75rem;
		font-variant-numeric: tabular-nums;
		opacity: 0.6;
	}

	.strip .home {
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

	/* **The one quiet press** (§7.13): `Detach`, `Take it with me`, `Release to
	   its home` and `Another screen…` are rare acts, so they live behind a
	   disclosure that says only `More…` until it is opened. The summary **is** the
	   press, and it is armed by `#chrome`'s own list (`shell.scss` names
	   `summary`). */
	.rare {
		margin: 0;
		width: 100%;
	}

	.rare summary {
		list-style: none;
		width: auto;
		padding: 0.35rem 0.2rem;
		border-radius: 0.4rem;
		font-size: 0.78rem;
		line-height: 1;
		text-align: right;
		opacity: 0.6;
		cursor: pointer;
		user-select: none;
	}

	.rare summary::-webkit-details-marker {
		display: none;
	}

	.rare summary:hover,
	.rare summary:focus-visible,
	.rare[open] summary {
		opacity: 1;
		background: rgba(127, 127, 127, 0.14);
	}

	.rare[open] summary {
		margin-bottom: 0.4rem;
	}

	/* the four rare acts stack rather than share a row: their own words are whole
	   sentences, and a wrapped row of sentences reads as a paragraph of buttons */
	.rare .acts {
		flex-direction: column;
	}

	.rare .acts button {
		flex: none;
	}

	.acts button {
		flex: 1;
		justify-content: center;
	}
</style>
