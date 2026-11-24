<script>
	/**
	 * **The bar** — the room's one player strip, at both sizes (`docs/rilti.md`
	 * §5). It owns the presses, the sleeve and the album panel; **what it says
	 * about a screen it says through the room's own bar** (`@stores/bar::bar$`
	 * folded by `cue.js::strip_of_bar`), because two derivations of one screen
	 * are two ways to disagree about it — which is exactly what the owner saw:
	 * *"why is the Rilti player still not agreeing with what our player is
	 * showing"*.
	 *
	 * **Three truths, in this order** (§7.2, §7.3), and the first two are the
	 * room's:
	 *
	 * - **a screen's reading** while this hand is attached — its record (a
	 *   film's own clock included: the bed is paused under it), its place, its
	 *   clock, the screen's `landing` (the first echo has not landed) and its
	 *   `quiet` (the screen went under the hand). One fold, `strip_of_bar`, so a
	 *   bare cast's second line, a still over a stopped room, the sleeve, the
	 *   name a landing shows, the sentence a takeover owes and a refusal all read
	 *   the same here as in the corner. A screen that hears nothing has **no
	 *   transport** (`live`): the bar draws its last word, not a live one.
	 * - **the hand's own element** (`@stores/sound`), and only while the queue
	 *   really is what the element holds (`on_queue`): a queue is what this hand
	 *   *loaded*, `$sound.id` is the record the one element is *holding*, and
	 *   they are two the moment something else owns the element.
	 * - **what is rilti's alone**: the queue's track, its album and artist, the
	 *   sleeve the queue lends the screen when the two sessions are the same
	 *   picture, the opened player, and the refusal of this bar's own writes.
	 *
	 * It is the page's own `$queue$`, `$sound` and the room's `$bar`, and its own
	 * `photo` of the door (`@stores/screen_door`): the attach press here and the
	 * corner's pills give back the same claim.
	 */
	import { sound, seek, stop as sound_stop } from "@stores/sound";
	import { as_named, facts_of } from "@stores/facts";
	import {
		bar_prev,
		bar_skip,
		bar_toggle,
		cast as cast_at,
		screens$,
	} from "@stores/screens";
	import {
		attached$,
		begin_at,
		finished,
		item_of,
		next,
		place_of,
		previous,
		queue$,
		step,
		stop,
		track_of,
	} from "@stores/queue";
	import { bar$ as bar } from "@stores/bar";
	import { duration_pretty, time_readout } from "@utils/media";
	import {
		attach_row,
		claim_said,
		LANDING_SAID,
		pending_said,
		QUIET_SAID,
		strip_of_bar,
	} from "../talebox/cue.js";
	import { BACK, CROSS, FORWARD, PAUSE, PLAY, SCREEN, STOP } from "@comps/marks.js";
	import Player from "@comps/Player.svelte";
	import Cover from "./Cover.svelte";

	/** the bar's own height, in px — the corner door (`ScreenDoor`) sits above it */
	export let bar_h = 0;
	/** the page's hold on a screen (`@stores/screen_door`) — the same one the
	 *  corner's pills take, so there is never a second claim */
	export let hold;

	/** **A transport the screen refused**, said here rather than in the page's
	 *  shelf slot: a press that failed is the bar's news, and the tab behind it
	 *  is not what broke. */
	let refused = "";

	/** **The bar, opened** — the player's own panel (`docs/rilti.md` §5), and
	 *  the answer to "what is playing / what is next" without leaving the tab.
	 *  A strip can say the track and its clock; it cannot say the album's other
	 *  eight records, and that is the question a person has while a record plays.
	 *  */
	let open = false;

	$: current = $queue$ ? track_of($queue$) : undefined;

	/** **Is the shell's one element really on the queue's track?** (`@stores/
	 *  sound::id` is the record the one element is *holding*) — the one question
	 *  that is rilti's alone, because a queue is what this hand *loaded* and the
	 *  element may be holding something else (a sound streamed from kurji, a
	 *  voice note in chunk). */
	$: on_queue = !!current && !!$sound.id && current.id === $sound.id;

	/** **The screen's bar is the room's bar** (`@stores/bar::bar$`) — one reading
	 *  of one screen, the same fold the shell's corner draws (`cue.js::strip_of_bar`),
	 *  so this bar cannot say a different song, a different clock, a different
	 *  picture or a different *nothing* than the room it is playing on. The owner:
	 *  *"why is the Rilti player still not agreeing with what our player is
	 *  showing"* — the two bars were two derivations, and each state they spelled
	 *  twice drifted: a bare cast's second line, a still over a stopped room, the
	 *  sleeve, `landing` (a device id where the room said the name), `quiet` (a
	 *  live bar over a dead screen), `taken`, and a refusal only the room drew. */
	/** **The attachment's own pose** (`cue.js::room_pose`): `own` (this hand's
	 *  element), `bar` (the screen's reading), `landing` (a screen picked a beat
	 *  ago whose first echo has not landed) or `quiet` (the screen went quiet under
	 *  the hand). */
	$: pose = $bar.pose;
	/** **The screen's reading**, folded once (`cue.js::strip_of_bar`); `null`
	 *  while the bar is this hand's own sound — there is no screen to describe. */
	$: strip = strip_of_bar($bar);
	/** **The name for a record the row names and does not describe** — a screen's
	 *  film, or the single record a cast pinned: the `stage` row carries the record
	 *  and its kind, never its tags, so its name is the facts door's, one ask per id
	 *  (the owner: *"rilti's player itself goes blank and weird with a strange id"*).
	 *  `@stores/bar` names what its own row carries; this is the one answer a strip
	 *  needs that a fold cannot ask for it. */
	let named_for = "";
	let named = null;
	let remote_named_for = "";
	let remote_named = null;
	$: name_wanted = strip?.id ?? "";
	$: if (name_wanted && name_wanted !== remote_named_for) {
		remote_named_for = name_wanted;
		remote_named = null;
		facts_of(name_wanted).then((f) => {
			if (remote_named_for === name_wanted) remote_named = f?.name ?? null;
		});
	}
	/** …and the element's own record, named the same way when the queue is not it
	 *  (`$sound.title` is the record's own tag, which a streamed sound often has
	 *  not). */
	$: if ($sound.id && $sound.id !== named_for) {
		named_for = $sound.id;
		named = null;
		facts_of($sound.id).then((f) => {
			if (named_for === $sound.id) named = f?.name ?? null;
		});
	}
	/** **The one record the element holds, when the queue is not it** — a sound
	 *  streamed on its own with no album behind it. `undefined` once a body has
	 *  played out (`@stores/queue`'s `finished`): a record at its end is nothing to
	 *  hold, so the bar goes with it. */
	$: streamed =
		$sound.src && !finished($sound)
			? {
					id: $sound.id,
					title: as_named($sound.title, $sound.id) || as_named(named, $sound.id),
				}
			: undefined;
	/** **A screen that hears nothing has no transport to lend** (§7.1): `landing`
	 *  and `quiet` are rows about a screen, and a press at them would be a press
	 *  into the void — the reason rilti used to draw a live bar over a dead
	 *  television and write into it. */
	$: live = pose === "own" || (!!strip && strip.transport);
	/** **What the bar is on** (§7.2, §7.3): the screen's record while a reading
	 *  stands (a film's included — `bar$` gives the film's own clock), the hand's
	 *  queue's track, or the record the one element is holding on its own. A bar
	 *  with nothing on it is nothing to draw; a screen holding nothing is the
	 *  screen's name (`landing`/`quiet`) or where it rests (`blank`). */
	$: on_bar = strip
		? strip.id
			? {
					id: strip.id,
					title: as_named(strip.title, strip.id) || as_named(remote_named, strip.id),
				}
			: { id: "", title: strip.blank ? strip.home_said : strip.name }
		: pose !== "own"
			? { id: "", title: $bar.name }
			: on_queue
				? current
				: streamed;

	/** **The line under the title** — the room's own fold (`strip.over_said`,
	 *  `strip.place`) so the two bars describe one screen one way; this hand's
	 *  queue's name and artist while the bar is its own; and the sentences a
	 *  screen owes: an act in flight or lost, another hand's takeover, a refusal,
	 *  and the age of a screen that stopped answering. */
	$: album_line = strip
		? strip.blank
			? strip.name
			: strip.transport
				? [strip.over_said, strip.artist, strip.place].filter(Boolean).join(" · ")
				: // **a still is words, not a clock** (§7.3): the room's own word for what
					// is up (`strip.still`: *a picture*, *a note*) — never a fourth state word
					strip.still || strip.over_said || strip.home_said
		: pose === "quiet"
			? QUIET_SAID
			: pose === "landing"
				? LANDING_SAID
				: on_queue
					? `${$queue$?.title ?? ""}${$queue$?.artist ? ` · ${$queue$.artist}` : ""}`
					: [$sound.album, $sound.artist].filter(Boolean).join(" · ");
	$: screen_said = claim_said({ quiet: pose === "quiet", taken: $bar.taken, held_by: $bar.held_by });
	$: sending = pending_said($bar.pending);
	$: refused_said = strip?.error_said ?? "";
	/** **the clock the bar draws** — the screen's own sample (a film's included),
	 *  and only where there is a transport (§7.3): a picture over a stopped room
	 *  is words, not seconds. */
	$: shown_at = strip
		? { position: strip.position, duration: strip.duration }
		: pose === "own"
			? { position: $sound.position, duration: $sound.duration }
			: { position: 0, duration: 0 };
	$: played =
		shown_at.duration > 0 ? Math.min(100, (shown_at.position / shown_at.duration) * 100) : 0;
	$: clock = strip ? strip.clock : time_readout($sound.position, $sound.duration);
	$: playing = strip ? strip.playing : $sound.playing;

	/** As the bar's own hooks, in the words it says them: which item of how
	 *  many, in which album (the lane's `data-index`/`data-tracks`). A film is not
	 *  a list's place — the bed is paused under it — so it draws `0`/`""`, as a
	 *  bare record does. */
	$: in_queue = strip
		? $bar.film || !strip.session
			? 0
			: strip.index + 1
		: on_queue
			? $queue$.index + 1
			: 0;
	$: of_queue = strip ? ($bar.film ? 0 : strip.of) : on_queue ? $queue$.tracks.length : 0;
	$: queue_key = strip ? ($bar.film ? "" : strip.session) : on_queue ? $queue$.key : "";
	$: place = strip ? ($bar.film ? "" : strip.place) : on_queue ? place_of($queue$) : "";

	/** **The sleeve is the room's** (§7.13): the same record the bar names — a
	 *  still's own picture while a still is up, a film's poster while one owns the
	 *  screen, the screen's record otherwise. The hand's album sleeve is the one
	 *  exception, and it is not an exception of *what* is named: while the
	 *  screen's session **is** the hand's queue, the queue's one picture for nine
	 *  tracks is the same picture. */
	$: same_session = !!$queue$ && !!strip?.session && strip.session === `${$queue$.kind}:${$queue$.key}`;
	$: cover = strip
		? strip.id
			? same_session
				? ($queue$?.cover ?? null)
				: strip.id
			: ""
		: pose !== "own"
			? ""
			: on_queue
				? ($queue$?.cover ?? null)
				: $sound.id || null;
	$: cover_kind = strip ? strip.kind : on_queue ? "" : $sound.kind;

	/** **The door to the screen that is playing** — the same row home draws under
	 *  *you* (`cue.js::attach_row`), because a person listening on this page is
	 *  the person who wants that sound on the screen. One active screen is one
	 *  press; attached, the same press lets go; more than one is the card's
	 *  question and this bar has no card, so it says nothing rather than
	 *  guessing. Nothing is cast either way — the screen keeps what it was
	 *  playing (§7.2: attaching joins, casting asks). */
	$: door_row = attach_row($screens$ ?? [], $attached$ ?? "");
	function door_press() {
		if (!door_row || door_row.act === "card") return;
		hold.press(door_row.act, door_row.device);
	}

	/** What the ✕ stops: an album or a playlist while the bar is a queue's, and
	 *  one sound when it is a record's — the button says which, to a screen
	 *  reader first. */
	$: stop_label = strip || on_queue ? "Stop the album" : "Stop the sound";

	/** **Next/previous when there is nowhere to go** — the room's own answer, for
	 *  every medium (`cue.js::bar_prev`/`bar_skip`): a **film** steps its own ±10 s,
	 *  bound at its own ends; a **screen's session** steps an item, and its first
	 *  item's "before" is its own `0:00`; a lone record on the screen has no next
	 *  but does have a start. Only this hand's own queue knows an end. */
	$: no_prev = strip
		? $bar.film
			? shown_at.position <= 0
			: false
		: !on_queue || !previous($queue$);
	$: no_next = strip
		? $bar.film
			? shown_at.duration > 0 && shown_at.position >= shown_at.duration
			: !strip.session
		: !on_queue || !next($queue$);

	/** **A transport press goes where the bar's truth is** (§7.2): the room's own
	 *  three presses (`@stores/screens::bar_toggle`/`bar_prev`/`bar_skip`), which
	 *  already decide by medium — a film's own clock, a screen's session, or this
	 *  hand's element — so this bar says no verb of its own and cannot disagree
	 *  with the corner. `remote_act` is only the ✕ (a cast's stop, which is an act
	 *  at the screen and not a local stop). */
	async function remote_act(verb) {
		if (!strip) return;
		refused = "";
		try {
			await cast_at($bar.device, verb);
		} catch (e) {
			refused = e?.message ?? "The box wouldn't take that.";
		}
	}

	/** **The bar's one play/pause**, whatever it is on: a film's own clock, the
	 *  screen's bed while following one, the hand's own element otherwise — and
	 *  nothing at a screen that went quiet (§7.1: `live` is false there). */
	function bar_press() {
		refused = "";
		if (!live) return;
		return bar_toggle();
	}

	/** Next/previous: the room's own two presses for every medium (`bar_prev`/
	 *  `bar_skip`), except this hand's own queue — which is rilti's, and the only
	 *  thing in this bar that is. */
	const go = (by) => {
		if (!live) return;
		if (strip) return by > 0 ? bar_skip() : bar_prev();
		return step(by);
	};

	/** **Stop, whichever thing the bar is on.** The queue's stop writes the `stop`
	 *  fact and puts the album down (`@stores/queue`), and the element then lets
	 *  go of the item (`@stores/sound::stop`) — otherwise the track the album
	 *  left would come straight back as a "record played on its own" and the bar
	 *  would have stopped nothing. A sound streamed on its own has no queue to
	 *  stop, so the element's own stop is the whole of it. */
	function stop_bar() {
		stop();
		sound_stop();
	}

	/** **The panel is the hand's own queue, or it is nothing.** A screen's bar
	 *  opens nothing — its list is the screen's (§7.2), and a mirror of it here
	 *  would be the second player this build refuses — and a record played on its
	 *  own has no queue to lay out. */
	$: own = on_queue && pose === "own";
	$: if (!own) open = false;
	/** The queue's own item, in the family player's shape (`@stores/queue::
	 *  item_of` is the one place a track becomes a URL). */
	$: queue_item = own && current ? item_of($queue$, current) : null;
	const shut = () => (open = false);

	/** **Scrubbing the strip's edge.** The top hairline already *is* the track's
	 *  position, so that is where a hand grabs it — the family pill's own idea
	 *  (`@comps/Waveform`'s wave is a seek surface), at the size a bar has room
	 *  for. Only while the element is this hand's (`own`): a screen's clock is the
	 *  screen's to move (§7.2), and a record played on its own has no queue to be
	 *  a position in. */
	let gripping = null;
	function seek_to(e) {
		const length = Number($sound.duration) || 0;
		if (!(length > 0)) return;
		const box = e.currentTarget.getBoundingClientRect();
		if (!(box.width > 0)) return;
		const at = Math.min(1, Math.max(0, (e.clientX - box.left) / box.width));
		seek(at * length);
	}
	function scrub_down(e) {
		if (!own) return;
		if (e.pointerType === "mouse" && e.button !== 0) return;
		gripping = e.pointerId;
		e.currentTarget.setPointerCapture?.(e.pointerId);
		seek_to(e);
	}
	function scrub_move(e) {
		if (gripping !== e.pointerId) return;
		seek_to(e);
	}
	function scrub_up(e) {
		if (gripping !== e.pointerId) return;
		gripping = null;
		e.currentTarget.releasePointerCapture?.(e.pointerId);
	}
</script>

<svelte:window on:keydown={(e) => e.key === "Escape" && shut()} />

{#if on_bar}
	<!-- The bar's own numbers, as hooks: the pixels lane (`web/e2e/pixels/rilti.mjs`)
	     asserts the bar against the shell's one sound store, and a picture of a bar
	     cannot say which track it is on, where in it the element is, or that
	     `$sound.playing` is true. `data-position`/`data-duration` are the *track's*
	     clock in whole seconds — rounded exactly as the words are
	     (`@utils/media::duration_pretty`) — and `data-place` is the album's place
	     (`2 of 9`): two different numbers, the whole of the owner's report.
	     While a cast stands these are the **echo's** numbers, not the element's,
	     and a record played on its own has no queue to number — so
	     `data-index`/`data-tracks` are `0`, `data-album` and `data-place` are
	     `""`, and `data-track` is that record's own id. -->
	<div
		class="now"
		bind:clientHeight={bar_h}
		data-playing={playing}
		data-track={on_bar.id}
		data-index={in_queue}
		data-tracks={of_queue}
		data-album={queue_key}
		data-position={Math.round(shown_at.position)}
		data-duration={Math.round(shown_at.duration)}
		data-place={place}
	>
		<!-- **The player, opened** — the strip is what a bar can say; this is the
		     record. The family player (`@comps/Player`, the same one every other screen
		     plays a sound with) is the wave, its seeker and the clock; the cover, the
		     album, the ⏮/⏭ the strip does not have room for, and the album's own
		     records are rilti's, because a queue is the one thing this screen knows
		     that a single sound does not. Every other screen keeps play/pause and a
		     wave; the extra transports are here and nowhere else. -->
		{#if open && own && queue_item}
			<div class="shade" on:click={shut} role="presentation" />
			<section class="sheet" aria-label="What's playing">
				<div class="sheet-in">
					<div class="sheet-head">
						<span class="sheet-art"><Cover src={cover} lazy={false} /></span>
						<span class="sheet-what">
							<strong>{on_bar.title}</strong>
							<span class="sheet-line">{album_line}</span>
							<span class="sheet-facts">{place ? `${place} · ` : ""}{clock}</span>
						</span>
						<button class="shut" on:click={shut} aria-label="Close the player"
							><svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={CROSS} /></svg
							></button
						>
					</div>
					<!-- The family player: one sound, its own face, its own seeker. -->
					<div class="sheet-player">
						<Player
							src={queue_item.src}
							id={queue_item.id}
							kind={queue_item.kind}
							title={queue_item.title}
							artist={$queue$?.artist ?? ""}
							album={$queue$?.title ?? ""}
							pose="strip"
							scale={1.6}
						/>
					</div>
					<!-- …and the transports the queue has and a single sound does not. -->
					<div class="sheet-acts">
						<button
							on:click={() => go(-1)}
							disabled={no_prev}
							aria-label="Previous track"
							title="Previous track"
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={BACK} /></svg
							>
						</button>
						<button
							on:click={() => go(1)}
							disabled={no_next}
							aria-label="Next track"
							title="Next track"
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={FORWARD} /></svg
							>
						</button>
						<button on:click={stop_bar} aria-label="Stop the album" title="Stop the album">
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={STOP} /></svg
							>
						</button>
					</div>
					<!-- **What is next**: the album's own records, the one playing marked,
					     the ones behind it quiet. A tap is the queue moved there — the same
					     album, so the bar keeps saying `3 of 9`. -->
					<ol class="queue" aria-label="The album's records">
						{#each $queue$?.tracks ?? [] as track, i (track.id)}
							<li class:on={i === $queue$.index} class:past={i < $queue$.index}>
								<button
									on:click={() => begin_at($queue$, i)}
									title={`Play from “${track.title}”`}
								>
									<span class="no">{i + 1}</span>
									<span class="title">{track.title}</span>
									<span class="time">{duration_pretty(track.duration) ?? ""}</span>
								</button>
							</li>
						{/each}
					</ol>
				</div>
			</section>
		{/if}
		<!-- The strip's own top edge is **this track's** clock: a hairline that fills
		     from the left as the song plays, so where you are in the song is the
		     bar's edge. It used to be the album's place — nine songs' worth of
		     progress instead of one song's, which told a reader nothing they could
		     act on (the owner's report). -->
		<span
			class="progress"
			class:grip={own}
			aria-hidden="true"
			on:pointerdown={scrub_down}
			on:pointermove={scrub_move}
			on:pointerup={scrub_up}
			on:pointercancel={scrub_up}
			><i style:width={`${played}%`} /></span
		>
		<div class="strip">
			<Cover src={cover} kind={cover_kind} lazy={false} />
			<svelte:element
				this={own ? "button" : "span"}
				class="what"
				class:peek={own}
				role={own ? "button" : undefined}
				on:click={own ? () => (open = !open) : undefined}
				aria-label={own ? (open ? "Close the player" : "Open the player") : undefined}
			>
				<strong>{on_bar.title}</strong>
				<!-- **one line, and every sentence on it is the room's own** (§7.13):
				     the bar's fold (`strip.over_said`, `strip.place`), what a press is
				     owed (`cue.js::pending_said` — including an act the screen never
				     took), the takeover a hand is owed (`claim_said`), and the screen's
				     own refusal (`strip.error_said`). A bar over a screen that hears
				     nothing says its last word and offers no transport (`live`). -->
				<span>
					{album_line}{#if sending}<span class="sending"> · {sending}</span>{/if}{#if screen_said}<span
							class="sending"> · {screen_said}</span
						>{/if}{#if refused_said}<span class="refused"> · {refused_said}</span>{/if}{#if refused}<span
							class="refused"
							> · {refused}</span
						>{/if}
				</span>
			</svelte:element>
			<!-- **Two numbers, and they are not the same number.** The clock is where
			     the element is in the song (`0:07 / 0:44`); the place is which song of
			     the album (`2 of 9`), quieter and its own line, because a hand looking
			     for "how long is this" and a hand looking for "how far in the album"
			     are asking two questions. -->
			<span class="at">
				<!-- **a still is words, not seconds** (§7.3): the clock is drawn only
				     where there is something a playhead could act on — the room's own
				     rule (`bar.js::transport`) -->
				{#if live && (strip ? strip.transport : true)}<span class="clock">{clock}</span>{/if}
				<span class="place">{place}</span>
			</span>
			<span class="acts">
				{#if door_row && door_row.act !== "card"}
					<button
						class="attach"
						on:click={door_press}
						aria-label={door_row.say}
						title={door_row.say}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={SCREEN} /></svg
						>
					</button>
				{/if}
				<!-- **a screen that hears nothing has no transport to lend** (§7.1):
				     `landing` and `quiet` are rows about a screen, and a press at them
				     would be a press into the void. The door above stays — letting go is
				     this hand's own act and needs no wire. -->
				{#if live}
					<button
						on:click={() => go(-1)}
						disabled={no_prev}
						aria-label={$bar.film ? "Back 10 seconds" : "Previous track"}
						title={$bar.film ? "Back 10 seconds" : "Previous track"}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={BACK} /></svg
						>
					</button>
					<button
						class="main"
						on:click={bar_press}
						aria-label={playing ? "Pause" : "Play"}
						title={playing ? "Pause" : "Play"}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={playing ? PAUSE : PLAY} /></svg
						>
					</button>
					<button
						on:click={() => go(1)}
						disabled={no_next}
						aria-label={$bar.film ? "Forward 10 seconds" : "Next track"}
						title={$bar.film ? "Forward 10 seconds" : "Next track"}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={FORWARD} /></svg
						>
					</button>
					<button
						on:click={() => (strip ? remote_act("stop") : stop_bar())}
						aria-label={stop_label}
						title={stop_label}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={STOP} /></svg
						>
					</button>
				{/if}
			</span>
		</div>
	</div>
{/if}

<style>
	/* ── the now bar: the room's one player strip ─────────────────────────── */

	/* It does not float in the column and it does not scroll away: the page
	   scrolls, the strip stays at the island's bottom edge. Its top hairline is
	   **this track's** progress, so the strip's edge is the one place the
	   position in the *song* is drawn; the bottom pays the home indicator
	   (`env(safe-area-inset-bottom)`, the house's bottom discipline — `.doc`'s
	   mirror of the notch's top). */
	.now {
		position: relative;
		flex: none;
		background: var(--background);
		box-shadow: 0 -1px 0 0 var(--border);
	}
	.progress {
		position: absolute;
		inset: 0 0 auto;
		height: 2px;
		background: color-mix(in srgb, var(--border) 80%, transparent);
	}
	/* A hairline is where the position is, not a target — so the *hit* area is
	   grown around it without moving the line (`::before`, invisible), and the
	   cursor says the edge is grabbable. */
	.progress.grip {
		cursor: pointer;
		touch-action: none;
	}
	.progress.grip::before {
		content: "";
		position: absolute;
		inset: -7px 0 -5px;
	}
	.progress i {
		display: block;
		height: 100%;
		background: var(--serration);
		transition: width 0.25s ease;
	}
	.strip {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		grid-template-areas:
			"cover what at"
			"acts acts acts";
		align-items: center;
		gap: 0.5em 0.7em;
		/* the same measure and padding the page's column wears (`Index.svelte`'s
		   `.page`): the strip's facts sit under the column they belong to, while
		   its hairline still runs the screen's whole width */
		max-width: 68em;
		margin: 0 auto;
		padding: 0.5em 1.15em calc(0.5em + env(safe-area-inset-bottom, 0px));
	}
	/* The desk has the room for one row; the hand does not — four thumb-sized
	   transports on their own line is what makes them a target instead of four
	   glyphs in a corner. */
	@media (min-width: 42rem) {
		.strip {
			grid-template-columns: auto minmax(0, 1fr) auto auto;
			grid-template-areas: "cover what at acts";
			padding-inline: 1.15em;
		}
	}
	/* the bar's sleeve is `Cover.svelte`'s box, smaller and on the strip's ground */
	.now :global(.cover) {
		grid-area: cover;
		width: 2.6em;
		border-radius: 6px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.now :global(.blank svg) {
		width: 1.2em;
		height: 1.2em;
	}
	.now .what {
		grid-area: what;
		position: relative;
		display: grid;
		min-width: 0;
	}
	/* **The title area is the door to the player.** A press there opens the panel
	   above the strip and closes it again — a hand that has just found the
	   record's name finds the rest of the album — and it is a button only while
	   there is a queue to lay out (`own`), because a record played on its own has
	   nothing to open. The chevron is drawn in `currentColor` (`@comps/marks.js`
	   has no up-chevron; the corner is the mark). */
	.now button.what {
		padding: 0 0.95em 0 0;
		border: 0;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.now button.what:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
		border-radius: 4px;
	}
	.now .what.peek::after {
		content: "";
		position: absolute;
		right: 0.2em;
		top: 50%;
		width: 0.42em;
		height: 0.42em;
		margin-top: -0.12em;
		border-top: 1.5px solid var(--text-muted);
		border-right: 1.5px solid var(--text-muted);
		transform: rotate(-45deg);
		pointer-events: none;
	}
	.now button.what:hover::after {
		border-color: var(--text-bright);
	}
	.now .what strong {
		overflow: hidden;
		color: var(--text-bright);
		font-size: 0.95em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.now .what span {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **The request, in flight** (§7.2): the echoed item stays the bar's, and the
	   thing the hand just asked for is said here until an echo confirms it. */
	.now .what .sending {
		color: var(--accent, var(--text-main));
		font-style: italic;
	}
	/* …and a press the screen refused: the bar's own news, said where the press
	   was (it used to replace the whole shelf with an error line). */
	.now .what .refused {
		color: var(--tone-bad, var(--text-main));
		font-style: italic;
	}
	.at {
		grid-area: at;
		display: grid;
		gap: 0.05em;
		justify-items: end;
		color: var(--text-muted);
		font-size: 0.78em;
		font-variant-numeric: tabular-nums;
		line-height: 1.25;
		text-align: right;
		white-space: nowrap;
	}
	/* The track's own clock — the bar's live number, so it is the louder of the
	   two. */
	.at .clock {
		color: var(--text-main);
	}
	/* …and the album's or playlist's place, its own quieter line: a second fact,
	   never a second reading of the first (they were `1 / 9` and nothing else). */
	.at .place {
		color: color-mix(in srgb, var(--text-muted) 78%, transparent);
		font-size: 0.9em;
	}
	.acts {
		grid-area: acts;
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.3em;
	}
	@media (min-width: 42rem) {
		.acts {
			justify-content: flex-end;
		}
	}
	/* Quiet at rest, ink under the finger: the transport's own weight is the
	   hand's, never a row of coloured buttons. */
	.acts button {
		display: grid;
		place-items: center;
		width: 2.4em;
		height: 2.4em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease,
			transform 0.12s ease;
	}
	.acts button svg {
		width: 1.4em;
		height: 1.4em;
	}
	.acts button:hover:not(:disabled) {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	.acts button:active:not(:disabled) {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 22%, transparent);
		transform: scale(0.92);
	}
	.acts button:disabled {
		opacity: 0.28;
		cursor: default;
	}
	/* The one control that is always ink: play/pause. */
	.acts .main {
		color: var(--text-main);
	}
	.acts .main svg {
		width: 1.55em;
		height: 1.55em;
	}

	/* ── the player, opened: the strip is a bar, this is the record ──────── */

	/* A shade over the page while the panel is up — a press outside is the way
	   back to what was behind it, which is the one thing every sheet on this
	   machine does. */
	.shade {
		position: fixed;
		inset: 0;
		z-index: 2;
		background: oklch(0 0 0 / 0.4);
	}
	/* The panel sits *above* the strip it belongs to (`bottom: 100%`), so the bar
	   keeps saying what is on while the record opens over the page. It scrolls
	   inside itself and never past the island's edge. */
	.sheet {
		position: absolute;
		inset: auto 0 100% 0;
		z-index: 3;
		display: flex;
		flex-direction: column;
		max-height: min(74vh, 42em);
		overflow: hidden;
		background: var(--background);
		box-shadow:
			0 -1px 0 0 var(--border),
			0 -26px 40px -30px oklch(0 0 0 / 0.6);
	}
	/* `min-height: 0` is what lets the album's list be the part that scrolls
	   while the record above it stays put. */
	.sheet-in {
		display: flex;
		flex: 1;
		flex-direction: column;
		gap: 0.6em;
		min-height: 0;
		max-width: 68em;
		margin: 0 auto;
		padding: 0.9em 1.15em 0;
		width: 100%;
		box-sizing: border-box;
	}
	.sheet-head {
		display: grid;
		grid-template-columns: 3.6em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.8em;
	}
	.sheet-art {
		display: block;
		min-width: 0;
	}
	.sheet .sheet-art :global(.cover) {
		border-radius: 8px;
	}
	.sheet-what {
		display: grid;
		gap: 0.08em;
		min-width: 0;
	}
	.sheet-what strong {
		overflow: hidden;
		color: var(--text-bright);
		font-size: 1.02em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sheet-line,
	.sheet-facts {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sheet-facts {
		color: color-mix(in srgb, var(--text-muted) 80%, transparent);
		font-variant-numeric: tabular-nums;
	}
	.shut {
		display: grid;
		place-items: center;
		width: 2.2em;
		height: 2.2em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.shut svg {
		width: 0.95em;
		height: 0.95em;
	}
	.shut:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	/* The family player (`@comps/Player`'s pill) is the wave and its seeker;
	   the panel only gives it the room a strip has not. */
	.sheet-player {
		display: flex;
		min-width: 0;
	}
	.sheet-player :global(.player) {
		width: 100%;
	}
	/* …and the transports a queue has that one sound does not: ⏮ ⏭ ⏹, in the
	   same weight as the strip's, so a hand that learned the bar reads this. */
	.sheet-acts {
		display: flex;
		align-items: center;
		gap: 0.3em;
	}
	.sheet-acts button {
		display: grid;
		place-items: center;
		width: 2.4em;
		height: 2.4em;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.sheet-acts button svg {
		width: 1.25em;
		height: 1.25em;
	}
	.sheet-acts button:hover:not(:disabled) {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
	.sheet-acts button:disabled {
		opacity: 0.28;
		cursor: default;
	}
	/* **What is next**: number, name, length — the album's own order down the
	   panel, the record on marked and the ones behind it quiet. */
	.queue {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		margin: 0;
		padding: 0 0 calc(0.6em + env(safe-area-inset-bottom, 0px));
		list-style: none;
	}
	.queue li {
		border-top: 1px solid color-mix(in srgb, var(--border) 60%, transparent);
	}
	.queue li:first-child {
		border-top: 0;
	}
	.queue button {
		display: grid;
		grid-template-columns: 1.9em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.7em;
		width: 100%;
		padding: 0.45em 0.3em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.queue button:hover {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.queue .no {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
		text-align: right;
	}
	.queue .title {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.queue .time {
		color: var(--text-muted);
		font-size: 0.8em;
		font-variant-numeric: tabular-nums;
	}
	.queue li.on .title {
		color: var(--text-bright);
		font-weight: 600;
	}
	.queue li.on .no {
		color: var(--serration);
	}
	.queue li.past .title {
		color: var(--text-muted);
	}
</style>
