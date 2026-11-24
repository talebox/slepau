<script>
	/**
	 * **The bar** — the room's one player strip, at both sizes (`docs/rilti.md`
	 * §5). It owns everything it says: what is on, the two numbers it says
	 * (`0:07 / 0:44` and `2 of 9`), what is under it, and the five presses —
	 * because a bar that has to be told what it is on is a bar that can be told
	 * wrong. The page mounts it and measures it; nothing else.
	 *
	 * **Three truths, in this order** (§7.2, §7.3):
	 *
	 * - **a film owns the screen, and therefore this bar.** Its clock is the
	 *   row's `show` group, not the bed's — the bed is paused underneath it — so
	 *   what the bar says about *what is playing* reads from `present` while
	 *   this is true, and every transport press is the film's own act
	 *   (`present_toggle` / `present_step`). The owner: *"it should probably be
	 *   able to hand any media not just songs so even a movie can be seeked"*.
	 * - **a screen's echo** while this hand is attached (`@stores/screens::
	 *   remote$`, sampled by the claim): its item, its place, its clock. While
	 *   attached and the echo has not arrived, the bar draws the screen's
	 *   *nothing* (`blank_remote`) — never its own queue pretending to be the
	 *   room.
	 * - **the hand's own element** (`@stores/sound`), and only while the queue
	 *   really is what the element holds (`on_queue`): a queue is what this hand
	 *   *loaded*, `$sound.id` is the record the one element is *holding*, and
	 *   they are two the moment something else owns the element.
	 *
	 * It is the page's own `$queue$`, `$sound` and `$remote$`, and its own
	 * `photo` of the door (`@stores/screen_door`): the attach press here and the
	 * corner's pills give back the same claim.
	 */
	import { sound, stop as sound_stop, toggle } from "@stores/sound";
	import { as_named, facts_of } from "@stores/facts";
	import {
		cast as cast_at,
		present_step,
		present_toggle,
		remote$,
		screens$,
	} from "@stores/screens";
	import {
		attached$,
		finished,
		next,
		place_of,
		previous,
		queue$,
		step,
		stop,
		track_of,
	} from "@stores/queue";
	import { time_readout } from "@utils/media";
	import { attach_row, clock_of, state_said } from "../talebox/cue.js";
	import { exclusive_of } from "../talebox/stage.js";
	import { BACK, FORWARD, PAUSE, PLAY, SCREEN, STOP } from "@comps/marks.js";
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

	$: current = $queue$ ? track_of($queue$) : undefined;

	/** **The screen's bar** (§7.2): the echo the hand follows. While a cast
	 *  stands the bar is the screen's **even before an echo names an item** — so
	 *  a hand that just started another album shows the screen's nothing (or the
	 *  item it is still on) beside its request, never its own queue pretending to
	 *  be the room. */
	$: remote = $remote$ ?? ($attached$ ? blank_remote($attached$) : null);
	/** **A request in flight** (§7.2) — the item this hand asked for and the echo
	 *  has not confirmed; drawn as "sending…" beside the echoed item, which stays
	 *  authoritative until the screen says otherwise. */
	$: pending = remote?.pending ?? null;

	/** What a bar draws while attached and the screen's echo has not arrived yet:
	 *  the screen's *nothing* — its name as the title, no place, no clock — never
	 *  a fallback to the hand's own queue. */
	function blank_remote(device) {
		return {
			device,
			name: device,
			id: "",
			session: "",
			index: 0,
			of: 0,
			position: 0,
			duration: 0,
			playing: false,
			pending: null,
			present: null,
		};
	}

	/** **Is the shell's one element really on the queue's track?** (`@stores/
	 *  sound::id` is the record the one element is *holding* — `@stores/queue`'s
	 *  `item_of` hands it the track's own id). While an album plays through they
	 *  are one fact, and they are two the moment something else owns the
	 *  element: a sound streamed from kurji, a voice note in chunk, a clip from
	 *  anywhere. Every line below is drawn off this question, so the bar can
	 *  never claim a queue that is not playing. */
	$: on_queue = !!current && !!$sound.id && current.id === $sound.id;
	/** The queue's place in the album — `2 of 9`, the *other* number the bar
	 *  says, kept apart from the track's own clock (`@stores/queue`'s
	 *  `place_of`, a projection of `session.js::place_of`) — and `""` when the
	 *  bar is not on a queue's track: a record played on its own has no place in
	 *  an album to claim, and neither has a film (the bed is paused under it, so
	 *  its place would number an album nobody is hearing). */
	$: place = film ? "" : remote ? remote.place : on_queue ? place_of($queue$) : "";

	/** **A film owns the screen** (§7.3): its record, and its own clock. */
	$: film = !!remote?.present && exclusive_of(remote.present.kind);
	$: film_record = film ? String(remote.present.record ?? "") : "";
	/** the film's own second: the row's sample extrapolated by the store already
	 *  (`@stores/bar` does the same arithmetic for the sound slot) */
	$: film_clock = film
		? {
				position: Number(remote.present.position) || 0,
				duration: Number(remote.present.duration) || 0,
				playing: !!remote.present.playing,
			}
		: null;

	/** **The record's own name, when the caller's word is only its id** — the
	 *  element's record. The facts door (`@stores/facts`) answers the stored
	 *  filename; `null` is "no better word yet", never a wait. */
	let named = null;
	/** the id `named` was asked for, so the ask is one per record */
	let named_for = null;
	$: if ($sound.id && $sound.id !== named_for && !as_named($sound.title, $sound.id)) {
		named_for = $sound.id;
		named = null;
		facts_of($sound.id).then((f) => {
			if (named_for === $sound.id) named = f?.name ?? null;
		});
	}
	/** **A *cast* record's own name, asked the same door** — the screen's echo
	 *  carries the record's id and kind and no title (the row's closed shape), so
	 *  the bar asks once per id — never the record's id, never the screen's name
	 *  standing in for a title (the screen's name is *where* it plays,
	 *  `album_line`). While the answer is out the title is empty, which is the
	 *  honest word until the box says one. */
	let remote_named = null;
	let remote_named_for = null;
	/** **Which record the bar needs a name for**: the screen's film while one
	 *  owns it (its row carries the record and its kind, never its tags), else
	 *  the bed's item. One ask per id, one answer — a film's title is kurji's,
	 *  not the bed's. */
	$: name_wanted = film ? film_record : (remote?.id ?? "");
	$: if (name_wanted && name_wanted !== remote_named_for) {
		remote_named_for = name_wanted;
		remote_named = null;
		facts_of(name_wanted).then((f) => {
			if (remote_named_for === name_wanted) remote_named = f?.name ?? null;
		});
	}

	/** **The one record the element holds, when the queue is not it** — a sound
	 *  streamed on its own with no album behind it. `null` once a body has played
	 *  out (`@stores/queue`'s `finished`): a record at its end is nothing to hold,
	 *  so the bar goes with it. */
	$: streamed =
		$sound.src && !finished($sound)
			? { id: $sound.id, title: as_named($sound.title, $sound.id) || as_named(named, $sound.id) }
			: undefined;

	/** What the bar is on: the screen's item, the hand's own queue's track, or
	 *  the record the element is holding on its own. **A screen on a single
	 *  record has an id and no title** (`remote$.id` is the echo's own
	 *  `record`), so the bar asks the facts door for its name and says the
	 *  screen's name only when there is no record at all (a blank screen — a
	 *  machine's name in the strong line over a flat wave was the owner's
	 *  *"rilti's player itself goes blank and weird with a strange id"*). */
	$: on_bar = film
		? { id: film_record, title: as_named(remote_named, film_record) }
		: remote
			? remote.id
				? {
						id: remote.id,
						title: as_named(remote.title, remote.id) || as_named(remote_named, remote.id),
					}
				: { id: "", title: remote.name }
			: on_queue
				? current
				: streamed;

	/** The line under the title. **The screen's name is kept even for a bare
	 *  cast**, and it is the honest word there: the echo carries the record's id
	 *  and kind, not its tags, so an album · artist line would be invented —
	 *  while `name` really does answer *where* the record is playing, which is
	 *  what this line means. A screen holding nothing says one of the card's
	 *  three words instead (`cue.js::state_said`, the one owner of them). */
	$: album_line = film
		? remote.name
		: remote
			? remote.id
				? remote.name
				: state_said(!!remote.playing, Math.max(remote.duration, remote.position))
			: on_queue
				? `${$queue$?.title ?? ""}${$queue$?.artist ? ` · ${$queue$.artist}` : ""}`
				: [$sound.album, $sound.artist].filter(Boolean).join(" · ");

	/** As the bar's own hooks, in the words it says them: which item of how
	 *  many, in which album (the lane's `data-index`/`data-tracks`). `0`/`""` is
	 *  "no queue" — a record played on its own has no place, and `1 of 1` would
	 *  be one invented. A **screen on a single record** has no session at all, so
	 *  it is the same `0`/`""`, even though its echo's `index` is an honest zero
	 *  of nothing. */
	$: in_queue = film
		? 0
		: remote
			? remote.session
				? remote.index + 1
				: 0
			: on_queue
				? $queue$.index + 1
				: 0;
	$: of_queue = film ? 0 : remote ? remote.of : on_queue ? $queue$.tracks.length : 0;
	$: queue_key = film ? "" : remote ? remote.session : on_queue ? $queue$.key : "";
	/** The cover is the hand's queue's, when the screen is on that same session.
	 *  A session is `kind:key` both ends (`@stores/screens` publishes it in the
	 *  one spelling a bar compares). */
	$: local_session = $queue$ ? `${$queue$.kind}:${$queue$.key}` : "";
	/** **Two sources, and they are two because a bar can be on two things.** An
	 *  album's sleeve sits right there in the queue — one picture for nine tracks
	 *  — so while the element holds the queue's track the bar wears that. A
	 *  record played on its own has no queue to borrow one from, so it wears
	 *  **its own**: `$sound.id` at the gallery's poster rung. **And a screen's
	 *  record is the same picture**: while a cast stands and the screen is not on
	 *  the hand's own queue, the echo's `remote.id` is the record the bar wears —
	 *  a cast single record included (the owner's report: *"Rilti's player still
	 *  don't show cover for cast music"*). The queue's sleeve is only the right
	 *  one when there really is a session both ends know — `local_session` alone
	 *  is not enough, because a hand with no queue and a screen with no session
	 *  are both `""`, and `null` is not a picture. */
	$: cover = film
		? film_record || null
		: remote
			? local_session && remote.session === local_session
				? ($queue$?.cover ?? null)
				: remote.id || null
			: on_queue
				? ($queue$?.cover ?? null)
				: $sound.id || null;
	/** …and which rung that record's picture lives at (`@utils/media`'s two keys):
	 *  a video's poster is asked a millisecond in and a sound's is not. A cast
	 *  record's kind is the echo's own (`remote.kind`). */
	$: cover_kind = film ? "video" : remote ? remote.kind || "" : on_queue ? "" : $sound.kind;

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

	/** **The clock is the screen's while following** (§7.2) — never the paused
	 *  element's, which is why a cast hand's bar still moves. */
	$: playing = film ? !!film_clock?.playing : remote ? remote.playing : $sound.playing;
	$: shown_at = film
		? { position: film_clock.position, duration: film_clock.duration }
		: remote
			? { position: remote.position, duration: remote.duration }
			: { position: $sound.position, duration: $sound.duration };
	$: played =
		shown_at.duration > 0 ? Math.min(100, (shown_at.position / shown_at.duration) * 100) : 0;
	/** …and its clock, `0:07 / 0:44` (`clock_of` while a screen's, the house's
	 *  player readout `@utils/media::time_readout` on the hand's own element). */
	$: clock =
		remote || film
			? clock_of(shown_at.position, shown_at.duration)
			: time_readout($sound.position, $sound.duration);

	/** What the ✕ stops: an album or a playlist while the bar is a queue's, and
	 *  one sound when it is a record's — the button says which, to a screen
	 *  reader first. */
	$: stop_label = remote || on_queue ? "Stop the album" : "Stop the sound";

	/** **Next/previous when there is nowhere to go**: a film's own ends, a
	 *  screen's session's ends, the hand's queue's ends. A session has no
	 *  `previous` intent in B, so the back control is disabled while following. */
	$: no_prev = film
		? shown_at.position <= 0
		: remote
			? true
			: !on_queue || !previous($queue$);
	$: no_next = film
		? shown_at.duration > 0 && shown_at.position >= shown_at.duration
		: remote
			? !remote.session || (!!remote.of && remote.index >= remote.of - 1)
			: !on_queue || !next($queue$);

	/** **A transport press goes to the screen while a cast stands** (§7.2): one
	 *  intent, and the echo comes back — the hand's bar is the screen's bar. */
	async function remote_act(verb) {
		if (!remote) return;
		refused = "";
		try {
			await cast_at(remote.device, verb);
		} catch (e) {
			refused = e?.message ?? "The box wouldn't take that.";
		}
	}

	/** **The bar's one play/pause**, whatever it is on: the film's own clock when
	 *  a film owns the screen, the screen's bed while following one, the hand's
	 *  own element otherwise. */
	function bar_press() {
		refused = "";
		if (film)
			return present_toggle(remote.device).catch(
				(e) => (refused = e?.message ?? "The box wouldn't take that."),
			);
		return remote ? remote_act(playing ? "pause" : "play") : toggle();
	}

	/** Next/previous: a film's own ±10 s when one owns the screen (it has no
	 *  list), the screen's session's next item while following one, the hand's
	 *  own queue otherwise. */
	const go = (by) =>
		film
			? present_step(by > 0 ? 10 : -10, remote.device).catch(() => {})
			: remote
				? by > 0
					? remote_act("skip")
					: undefined
				: step(by);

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
</script>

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
		<!-- The strip's own top edge is **this track's** clock: a hairline that fills
		     from the left as the song plays, so where you are in the song is the
		     bar's edge. It used to be the album's place — nine songs' worth of
		     progress instead of one song's, which told a reader nothing they could
		     act on (the owner's report). -->
		<span class="progress" aria-hidden="true"><i style:width={`${played}%`} /></span>
		<div class="strip">
			<Cover src={cover} kind={cover_kind} lazy={false} />
			<span class="what">
				<strong>{on_bar.title}</strong>
				<span
					>{album_line}{#if pending}<span class="sending"
							> · {pending.title ? `sending ${pending.title}…` : "sending…"}</span
						>{/if}{#if refused}<span class="refused"> · {refused}</span>{/if}</span
				>
			</span>
			<!-- **Two numbers, and they are not the same number.** The clock is where
			     the element is in the song (`0:07 / 0:44`); the place is which song of
			     the album (`2 of 9`), quieter and its own line, because a hand looking
			     for "how long is this" and a hand looking for "how far in the album"
			     are asking two questions. -->
			<span class="at">
				<span class="clock">{clock}</span>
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
				<button
					on:click={() => go(-1)}
					disabled={no_prev}
					aria-label={film ? "Back 10 seconds" : "Previous track"}
					title={film ? "Back 10 seconds" : "Previous track"}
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
					aria-label={film ? "Forward 10 seconds" : "Next track"}
					title={film ? "Forward 10 seconds" : "Next track"}
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={FORWARD} /></svg
					>
				</button>
				<button
					on:click={() => (remote ? remote_act("stop") : stop_bar())}
					aria-label={stop_label}
					title={stop_label}
				>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={STOP} /></svg
					>
				</button>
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
		display: grid;
		min-width: 0;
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
</style>
