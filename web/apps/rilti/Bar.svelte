<script>
	/**
	 * **The bar** — the room's one player strip, and the panel it opens into
	 * (`docs/rilti.md` §5). The owner's rule for both, and the whole of the
	 * redesign: *"the sheet **is** the bar, expanded."*
	 *
	 * **One row, at both sizes.** Collapsed, the strip is the sleeve, the name over
	 * one faint line, the clock and the place as one quiet column, the door to a
	 * screen, and the transport — one glyph per act, every one of them able to act.
	 * Opened, **that same row is the panel's head**: the sleeve, the name, the
	 * column and the transport are not drawn a second time, and the wave and the
	 * album's own records hang under it. The panel this replaces drew every one of
	 * those things twice (the owner, 2026-11-28, looking at it: *"that last design
	 * agent implemented this ugliness (shake my head)"*) — two players, two
	 * transports, the name three times, the clock and the place twice, a dead band,
	 * and the corner's fixed door pill floating over the album's last row.
	 *
	 * So `open` is **one state of one element**, never a second surface to keep in
	 * step. It swaps two things inside the row and adds the body:
	 *
	 *   - the column trades its clock for the place: the wave's two ends carry the
	 *     clock while the panel is up (`0:01 … 2:38`), so each of the two numbers is
	 *     drawn exactly once in either state (`docs/rilti.md` §5, the owner's *"the
	 *     clock and the place are drawn twice"*);
	 *   - the transport loses the door glyph, which the sheet says in words at its
	 *     foot (`▭ jokik_tajas`) — where the corner's pill used to float, and the
	 *     pill itself is hidden while the panel is up (`Index.svelte` binds `open`
	 *     for exactly that: a fixed pill over a list must not be reachable again);
	 *   - the body is the wave (the peaks seeker, `@comps/Waveform` at `strip`
	 *     pose — the same drawing a note or a chat draws, and the sheet's own seek)
	 *     and then the album's records: number, name, length, the one playing
	 *     marked.
	 *
	 * **Three truths, in this order** (§7.2, §7.3), and the first two are the
	 * room's:
	 *
	 * - **a screen's reading** while this hand is attached — its record (a film's
	 *   own clock included: the bed is paused under it), its place, its clock, the
	 *   screen's `landing` (the first echo has not landed) and its `quiet` (the
	 *   screen went under the hand). One fold, `strip_of_bar`, so a bare cast's
	 *   second line, a still over a stopped room, the sleeve, the name a landing
	 *   shows, the sentence a takeover owes and a refusal all read the same here as
	 *   in the corner. A screen that hears nothing has **no transport** (`live`):
	 *   the bar draws its last word, not a live one.
	 * - **the hand's own element** (`@stores/sound`), and only while the queue
	 *   really is what the element holds (`on_queue`): a queue is what this hand
	 *   *loaded*, `$sound.id` is the record the one element is *holding*, and they
	 *   are two the moment something else owns the element.
	 * - **what is rilti's alone**: the queue's track, its album and artist, the
	 *   sleeve the queue lends the screen when the two sessions are the same
	 *   picture, the opened panel, and its own list.
	 *
	 * It is the page's own `$queue$`, `$sound` and the room's `$bar`, and its own
	 * `photo` of the door (`@stores/screen_door`): the attach press here and the
	 * corner's pills give back the same claim.
	 */
	import { sound, resume, seek, stop as sound_stop } from "@stores/sound";
	import { as_named, facts_of } from "@stores/facts";
	import { peaks_of } from "@stores/peaks";
	import { bar_prev, bar_skip, bar_toggle, let_go_here, screens$ } from "@stores/screens";
	import {
		attached$,
		begin_at,
		drop_after,
		finished,
		item_of,
		next,
		place_of,
		previous,
		queue$,
		step,
		stop,
		track_of,
		waiting_of,
	} from "@stores/queue";
	import { bar$ as bar } from "@stores/bar";
	import { duration_pretty, time_readout } from "@utils/media";
	import { session_key } from "../talebox/session.js";
	import {
		attach_row,
		claim_said,
		LANDING_SAID,
		pending_said,
		QUIET_SAID,
		strip_of_bar,
	} from "../talebox/cue.js";
	import { BACK, CROSS, FORWARD, HEARD, PAUSE, PLAY, SCREEN, STOP } from "@comps/marks.js";
	import Waveform from "@comps/Waveform.svelte";
	import Cover from "./Cover.svelte";

	/** the bar's own height, in px — the corner door (`ScreenDoor`) sits above it */
	export let bar_h = 0;
	/** **the panel is up.** Bound by the page (`Index.svelte`), which draws the
	 *  corner door only while it is down: the pill is `position: fixed`, and a fixed
	 *  thing over a list is a pill over a row nobody can press (the owner's report,
	 *  the 2026-11-28 screenshot). The sheet names the screen itself instead. */
	export let open = false;
	/** **the bar is on screen** (§7 C6) — the room's own `on_bar`, bound up to the
	 *  page so the corner's floating pills can stand down: while the bar is up it
	 *  already carries the same door (`.attach` below), and *"when rilti doesn't
	 *  have its player out"* is the owner's condition, not a second rule. */
	export let on_air = false;
	/** **The bar's own door row** (`cue.js::attach_row`), bound up to the page
	 *  (audit row 3): the bar draws `.attach` only when exactly one screen is
	 *  *active*, so a passive screen — or two playing ones, the card's question —
	 *  has no door here at all. The page keeps the corner's pill while this is
	 *  `null` or `act: "card"`; the bar's own screen list is a later slice. */
	export let door = null;
	/** the page's hold on a screen (`@stores/screen_door`) — the same one the
	 *  corner's pills take, so there is never a second claim */
	export let hold;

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
	 *  and the age of a screen that stopped answering.
	 *
	 *  **A record queued from another album says that album's name** (§7 C12):
	 *  the tail's entry carries its own `artist`/`album` (`menu.js::queued`), so
	 *  a hand that put *Venus* after *Night Ferry* reads *ARTPOP · Lady Gaga*
	 *  under it — the album the record is from, never the one that ran out. An
	 *  album's own track carries neither and is the queue's, as it always was. */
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
					? [
							current?.album ?? $queue$?.title,
							current?.artist ?? $queue$?.artist,
						]
							.filter(Boolean)
							.join(" · ")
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
			? Math.min($queue$.index, $queue$.tracks.length - 1) + 1
			: 0;
	$: of_queue = strip ? ($bar.film ? 0 : strip.of) : on_queue ? $queue$.tracks.length : 0;
	$: queue_key = strip ? ($bar.film ? "" : strip.session) : on_queue ? $queue$.key : "";
	/** **The place is the album's** (§3.9, §7 C12): while the queue stands in the
	 *  hand's tail, `place_of` clamps to the album's last place and the tail is
	 *  said as `+ 2` — the records that *wait*, never a second album's numbering. */
	$: waiting = on_queue && !strip ? waiting_of($queue$) : 0;
	$: place = strip
		? $bar.film
			? ""
			: strip.place
		: on_queue
			? `${place_of($queue$)}${waiting ? ` + ${waiting}` : ""}`
			: "";
	/** Where the queue stands in the hand's tail, or `null` while it is on the
	 *  album — the panel's own mark (§3.9: *After this*'s rows are the queue's). */
	$: tail_at =
		$queue$?.after?.length && $queue$.index >= $queue$.tracks.length
			? $queue$.index - $queue$.tracks.length
			: null;

	/** **The sleeve is the room's** (§7.13): the same record the bar names — a
	 *  still's own picture while a still is up, a film's poster while one owns the
	 *  screen, the screen's record otherwise. The hand's album sleeve is the one
	 *  exception, and it is not an exception of *what* is named: while the
	 *  screen's session **is** the hand's queue, the queue's one picture for nine
	 *  tracks is the same picture. */
	$: same_session = !!$queue$ && !!strip?.session && strip.session === session_key($queue$.kind, $queue$.key);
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
	/** What the sheet's own door says: **the screen's name**, never its device
	 *  id (§7.13) — the collapsed bar has room for one glyph, and a glyph cannot
	 *  name a room. */
	$: door_name = door_row
		? String(
				($screens$ ?? []).find((one) => String(one?.device) === door_row.device)?.name ||
					$bar.name ||
					door_row.device,
			)
		: "";
	function door_press() {
		if (!door_row || door_row.act === "card") return;
		// **a quiet screen is one press from the music that was always this hand's**
		// (§7.1): `attach` paused the palm's element, so the room's let-go at a dead
		// screen is *let go and play here* — one act, not two. The same press here,
		// or a hand that let go on this bar would have to find the music again.
		if (door_row.act === "detach" && pose === "quiet" && $bar.palm) {
			hold.leave();
			let_go_here();
			return;
		}
		hold.press(door_row.act, door_row.device);
	}
	/** What the door says to a screen reader — the room's own two words (§7.1):
	 *  a detach, or the let-go that also hands the music back. */
	$: door_say =
		door_row?.act === "detach" && pose === "quiet" && $bar.palm
			? "Let go and play here"
			: String(door_row?.say ?? "");

	/** What the ■ stops: an album or a playlist while the bar is a queue's, and
	 *  one sound when it is a record's — the button says which, to a screen
	 *  reader first. **A screen's ■ is gone** (§7.3): a screen keeps playing when
	 *  this hand lets go, so the screen's row ends with the let-go, exactly as the
	 *  room's own bar does. */
	$: stop_label = on_queue ? "Stop the album" : "Stop the sound";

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
	 *  with the corner. */
	/** **The bar's one play/pause**, whatever it is on: a film's own clock, the
	 *  screen's bed while following one, the hand's own element otherwise — and
	 *  nothing at a screen that went quiet (§7.1: `live` is false there). */
	function bar_press() {
		if (!live) return;
		// **The sound's own failure line is a retry** (`docs/ui/rilti.md` §5.3, §7
		// C18): a body the box would not answer leaves `$sound.error` set, and the
		// ▶ at that line asks again (`resume` re-points the element first) — the
		// alternative is a transport that looks alive and does nothing.
		if ($sound.error) return resume();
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
	/** **Is the bar on screen?** The page's corner (`Index.svelte`) asks this —
	 *  one bar, one door: the floating pill is drawn only while the bar is not
	 *  (`§3.9`, §7 C6). */
	$: on_air = !!on_bar;
	/** …and the same reading the corner needs to know whether the door it stands
	 *  in for exists (audit row 3). */
	$: door = door_row;
	/** The queue's own item, in the family player's shape (`@stores/queue::
	 *  item_of` is the one place a track becomes a URL). */
	$: queue_item = own && current ? item_of($queue$, current) : null;
	/** **The wave's numbers** — `@stores/peaks` answers one ask per record for the
	 *  whole page session, so the panel and a note's strip cost the same ask. `null`
	 *  is an answer, not a wait: the drawing falls back to a hairline and the panel
	 *  still seeks (§7.3).
	 *
	 *  The clock the wave measures *is* the payload's length when it has one
	 *  (`face.secs`), the element's otherwise — the family pill's own rule — so the
	 *  head and the ends of the wave agree before the element has measured
	 *  anything. */
	let face = null;
	let face_for = "";
	$: {
		const want = queue_item?.id ?? "";
		if (want && want !== face_for) {
			face_for = want;
			face = null;
			peaks_of(want).then((v) => {
				if (face_for === want) face = v;
			});
		} else if (!want && face_for) {
			face_for = "";
			face = null;
		}
	}
	$: wave_secs = face?.secs > 0 ? face.secs : shown_at.duration;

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

	const shut = () => (open = false);
	/** **One Escape closes one level** (`docs/ui/chrome.md` §The ladder, `[spec]`
	 *  §2.3): with a surface above the panel — a row's `⋯`, the delete's confirm —
	 *  the surface is the top-most thing and its own press closes it. The bar
	 *  used to close the panel in the same breath, two rungs of the ladder on one
	 *  press (audit row 8). */
	const surface_up = () =>
		typeof document !== "undefined" && !!document.querySelector(".surface, .modal");
	/** **The sound's failure line, whole** (`docs/ui/rilti.md` §5.3, §7 C18): the
	 *  bar's faint line, in the tone the refusal wears, never a suffix inside the
	 *  album line. */
	const STOPPED_SAID = "The sound stopped — the box isn't answering.";
</script>

<svelte:window on:keydown={(e) => e.key === "Escape" && !surface_up() && shut()} />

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
		     act on (the owner's report). **It is the panel's top edge too**: the
		     panel is this bar grown upward, so its edge keeps meaning the same
		     thing. -->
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
		<!-- **The strip** — the whole of the collapsed bar, and the panel's head when
		     it is open. Written once, here, because a head drawn twice is exactly what
		     the owner had to look at. -->
		<div class="strip">
			<Cover src={cover} kind={cover_kind} lazy={false} />
			<svelte:element
				this={own ? "button" : "span"}
				class="what"
				class:peek={own}
				class:up={own && open}
				role={own ? "button" : undefined}
				on:click={own ? () => (open = !open) : undefined}
				aria-label={own ? (open ? "Close the player" : "Open the player") : undefined}
				aria-expanded={own ? open : undefined}
				aria-live="polite"
			>
				<strong>{on_bar.title}</strong>
				<!-- **one line, and every sentence on it is the room's own** (§7.13):
				     the bar's fold (`strip.over_said`, `strip.place`), what a press is
				     owed (`cue.js::pending_said` — including an act the screen never
				     took), the takeover a hand is owed (`claim_said`), and the screen's
				     own refusal (`strip.error_said`). A bar over a screen that hears
				     nothing says its last word and offers no transport (`live`). -->
				<span>
					{#if $sound.error}
						<!-- **The sound stopped is the whole line** (`docs/ui/rilti.md` §5.3,
						     C18; audit row 11): it used to nest at the end of the album line —
						     a second ellipsis inside an ellipsis, clipped on a phone — and was
						     drawn only for this hand's own queue (`own`), so a record
						     streamed on its own failed silently. It replaces the line now, for
						     every bar, and the ▶ retries the body (`bar_press`). -->
						<span class="stopped">{STOPPED_SAID}</span>
					{:else}
						<span>
							{album_line}{#if sending}<span class="sending"> · {sending}</span>{/if}{#if screen_said}<span
									class="sending"> · {screen_said}</span
								>{/if}{#if refused_said}<span class="refused"> · {refused_said}</span>{/if}
						</span>
					{/if}
			</svelte:element>
			<!-- **Two numbers, and they are not the same number.** The clock is where
			     the element is in the song (`0:07 / 0:44`); the place is which song of
			     the album (`2 of 9`), quieter and its own line, because a hand looking
			     for "how long is this" and a hand looking for "how far in the album"
			     are asking two questions.

			     **One drawing each, at both sizes.** Open, the wave's two ends carry the
			     clock (`0:01 … 2:38`) and this column keeps the place, so the panel does
			     not say a number twice (the owner: *"the clock and the place are drawn
			     twice"*). -->
			<span class="at">
				{#if !open && live && (strip ? strip.transport : true)}<span class="clock">{clock}</span>{/if}
				<span class="place">{place}</span>
			</span>
			<span class="acts">
				<!-- **the door to a screen**: one glyph while the bar is collapsed, and
				     the sheet's own named line (`▭ <screen>`) while it is open — never
				     both, so one act is drawn once. -->
				{#if door_row && door_row.act !== "card" && !open}
					<button
						class="attach"
						on:click={door_press}
						aria-label={door_say}
						title={door_say}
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
					<!-- **The hand's own album, and only its own** (§7.3): ■ is a queue's
					     stop. A screen keeps playing when this hand lets go, so a screen's
					     row ends with the let-go and grows no dead stop. -->
					{#if !strip}
						<button on:click={stop_bar} aria-label={stop_label} title={stop_label}>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={STOP} /></svg
							>
						</button>
					{/if}
				{/if}
			</span>
		</div>
		<!-- **The panel's body** — the bar grown upward: the wave, then the album's
		     own records. It is one state of the strip above, not a second surface,
		     and it sits in the page's own flow (the column above shrinks), so there
		     is no shade and no floating sheet. -->
		{#if open && own && queue_item}
			<div class="body">
				<!-- **The sound's face, and its own seeker** — the family's drawing
				     (`@comps/Waveform`), not a player: the head already says what this is
				     and the transport is in the strip, so the wave is only the shape and
				     the seconds, with the clock at its two ends. -->
				<div class="wave">
					<span class="end">{duration_pretty(shown_at.position) ?? "0:00"}</span>
					<span class="floor">
						<Waveform
							pose="strip"
							peaks={face?.peaks ?? null}
							secs={wave_secs}
							position={shown_at.position}
							playing={playing}
							on:seek={(e) => seek(e.detail)}
						/>
					</span>
					<span class="end">{duration_pretty(shown_at.duration) ?? "—:—"}</span>
				</div>
				<!-- **What is next, and what is after it** (`docs/ui/rilti.md` §3.9, §7
				     C7/C12): two sections with their own lines, because *what happens next* is
				     the one question a listening person has at 0:02 of the last track —
				     and today the answer was a strip that vanished (F5). The records sit
				     on the left, *After this* on the right at a desk and under them on a
				     hand. The after-list is `@stores/queue`'s `after` — the records a hand
				     put there, each with a ✕ — and when nothing is queued the section says
				     the album's own end, which is the fact the lane's `through` checkpoint
				     pins. **Nothing is ever queued by itself**: an album with no tail ends
				     where it ends. -->
				<div class="panel">
					<div class="half on">
						<h2 class="section">What's on</h2>
						<ol class="queue" aria-label="The album's records">
							{#each $queue$?.tracks ?? [] as track, i (track.id)}
								<li class:on={i === $queue$.index} class:past={i < $queue$.index}>
									<button
										on:click={() => begin_at($queue$, i)}
										title={`Play from “${track.title}”`}
									>
										<span class="no">
											{#if i === $queue$.index}
												<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
													><path d={HEARD} /></svg
												>
											{:else}
												{i + 1}
											{/if}
										</span>
										<span class="title">{track.title}</span>
										<span class="time">{duration_pretty(track.duration) ?? ""}</span>
									</button>
								</li>
							{/each}
						</ol>
					</div>
					<div class="half off">
						<h2 class="section">After this</h2>
						{#if $queue$.after?.length}
							<!-- **The hand's tail** (§3.9, §4.5, §7 C12): each record the hand put
							     after the album, with the album it came from and a ✕ that drops it.
							     The one the queue is standing on wears the meter's ink, the ones it
							     has left are quiet — the same marks *What's on* uses one half over. -->
							<ul class="tail" aria-label="Queued after the album">
								{#each $queue$.after as one, i (one.id + ":" + i)}
									<li class:on={i === tail_at} class:past={tail_at !== null && i < tail_at}>
										<span class="title">{one.title}</span>
										<span class="over">{one.album}</span>
										<!-- **the row's place, not the record's id** (§4.5): *Play next* does not
										     dedupe, so the same record can stand twice in the tail — the ✕ drops the
										     row it belongs to, never the first copy of its id (which may be the one
										     playing). -->
										<button
											class="drop"
											on:click={() => drop_after(i)}
											aria-label={`Drop “${one.title}”`}
											title={`Drop “${one.title}”`}
										>
											<svg
												viewBox="0 0 16 16"
												fill="currentColor"
												aria-hidden="true"><path d={CROSS} /></svg
											>
										</button>
									</li>
								{/each}
							</ul>
						{:else}
							<p class="nothing">Then it ends — the album runs out.</p>
						{/if}
					</div>
				</div>
				<!-- **The corner's door, said in words where it used to float.** The pill
				     is hidden while the panel is up (a fixed thing over a list is a row
				     nobody can press); the panel owes the same press, and a name a hand
				     gave the screen — which a glyph cannot say. -->
				{#if door_row && door_row.act !== "card"}
					<div class="foot">
						<button
							class="toward"
							on:click={door_press}
							aria-label={door_say}
							title={door_say}
						>
							<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
								><path d={SCREEN} /></svg
							>
							<span>{door_name}</span>
						</button>
					</div>
				{/if}
			</div>
		{/if}
	</div>
{/if}

<style>
	/* ── the now bar: the room's one player strip ─────────────────────────── */

	/* It does not float in the column and it does not scroll away: the page
	   scrolls, the strip stays at the island's bottom edge. Its top hairline is
	   **this track's** progress, so the strip's edge is the one place the
	   position in the *song* is drawn; the bottom pays the home indicator
	   (`env(safe-area-inset-bottom)`, the house's bottom discipline — `.doc`'s
	   mirror of the notch's top).

	   **The panel is this box, taller.** `open` adds the body under the strip and
	   the box grows upward — the column above it gives way, the page keeps
	   scrolling, and there is nothing floating over anything. */
	.now {
		position: relative;
		display: flex;
		flex: none;
		flex-direction: column;
		box-sizing: border-box;
		max-height: min(78%, 44em);
		padding-bottom: env(safe-area-inset-bottom, 0px);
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
	/* The row the owner approved in the room (`Screens.svelte`'s bar, the pill's
	   `bar` pose): a real sleeve, the title over one faint line, the reading as a
	   quiet column on the right, one glyph per act. The hand has no room for one
	   row, so the transport takes its own under the words; the desk has. */
	.strip {
		display: grid;
		flex: none;
		grid-template-columns: auto minmax(0, 1fr) auto;
		grid-template-areas:
			"cover what at"
			"acts acts acts";
		align-items: center;
		gap: 0.4em 0.75em;
		/* the same measure and padding the page's column wears (`Index.svelte`'s
		   `.page`): the strip's facts sit under the column they belong to, while
		   its hairline still runs the screen's whole width */
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		padding: 0.55em 1.15em;
	}
	@media (min-width: 40rem) {
		.strip {
			grid-template-columns: auto minmax(0, 1fr) auto auto;
			grid-template-areas: "cover what at acts";
		}
	}
	/* the bar's sleeve is `Cover.svelte`'s box, smaller and on the strip's ground.
	   **It has a size of its own** (2.35em): an `<img>` with none is drawn at the
	   picture's pixels, which is a bar eaten by its sleeve. */
	.now :global(.cover) {
		grid-area: cover;
		width: 2.35em;
		border-radius: 6px;
		background: var(--background-alt);
		box-shadow: inset 0 0 0 1px var(--border);
	}
	.now :global(.blank svg) {
		width: 1.15em;
		height: 1.15em;
	}
	.now .what {
		grid-area: what;
		position: relative;
		display: grid;
		gap: 0.08em;
		min-width: 0;
	}
	/* **The title area is the door to the panel.** A press there opens the panel
	   and closes it again — a hand that has just found the record's name finds the
	   rest of the album — and it is a button only while there is a queue to lay
	   out (`own`), because a record played on its own has nothing to open and a
	   screen's row is the screen's. The chevron is drawn (`@comps/marks.js` has no
	   chevron; the corner is the mark) and it turns over when the panel is up, so
	   the same press reads the same way both times. */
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
		right: 0.25em;
		top: 50%;
		width: 0.42em;
		height: 0.42em;
		margin-top: -0.32em;
		border-top: 1.5px solid var(--text-muted);
		border-right: 1.5px solid var(--text-muted);
		/* `┐` turned −45° is `^`: the panel is above, and it is where this goes */
		transform: rotate(-45deg);
		transition: transform 0.16s ease;
		pointer-events: none;
	}
	/* open, the same corner points down: the press puts it back */
	.now .what.peek.up::after {
		transform: rotate(135deg);
		margin-top: -0.1em;
	}
	.now button.what:hover::after {
		border-color: var(--text-bright);
	}
	.now .what strong {
		overflow: hidden;
		color: var(--text-bright);
		font-size: 0.95em;
		font-weight: 600;
		line-height: 1.25;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.now .what span {
		overflow: hidden;
		color: var(--text-muted);
		font-size: 0.82em;
		line-height: 1.25;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	/* **The request, in flight** (§7.2): the echoed item stays the bar's, and the
	   thing the hand just asked for is said here until an echo confirms it. */
	.now .what .sending {
		color: var(--accent, var(--text-main));
		font-style: italic;
	}
	/* …and a press the screen refused: the screen's own sentence (§7.6), said
	   where the press was (it used to replace the whole shelf with an error line). */
	.now .what .refused {
		color: var(--tone-bad, var(--text-main));
		font-style: italic;
	}
	/* **The sound stopped** (`docs/ui/rilti.md` §5.3, §7 C18): the box is not
	   answering the body, and silence is not an answer — the bar's faint line
	   says it in `--tone-bad`, and the ▶ is the retry (`bar_press`). */
	.now .what .stopped {
		color: var(--tone-bad, var(--text-main));
	}
	.at {
		grid-area: at;
		display: grid;
		gap: 0.05em;
		justify-items: end;
		color: var(--text-muted);
		/* **The bar's two numbers were its smallest type** (F15): `.at` was 0.78em
		   (13.26px) while the title was 0.95em (16.15px), and the number a hand
		   checks was the quietest word in the player. It is 0.86em now, and the
		   clock inside it 1.14em of that (≈16.7px at 390) — the second-loudest
		   word after the title (`docs/ui/rilti.md` §3.9, §9's first small change).
		   The lane's `.at .clock` / `.at .place` hooks are its own (§9). */
		font-size: 0.86em;
		font-variant-numeric: tabular-nums;
		line-height: 1.25;
		text-align: right;
		white-space: nowrap;
	}
	/* The track's own clock — the bar's live number, so it is the louder of the
	   two, in the brightest ink. */
	.at .clock {
		font-size: 1.14em;
		color: var(--text-bright);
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
		gap: 0.15em;
	}
	@media (min-width: 40rem) {
		.acts {
			justify-content: flex-end;
		}
	}
	/* Quiet at rest, ink under the finger: the transport's own weight is the
	   hand's, never a row of coloured buttons. One box for every glyph, and a
	   glyph at the room's size rather than four tiles competing with the sleeve
	   (the owner: *"one glyph per act"*). */
	.acts button {
		display: grid;
		place-items: center;
		/* **the bar's five acts are 44px** (`docs/ui/rilti.md` §6, §7 C16; audit row
		   15): 2.1em was ≈35.7px at 390 — the smallest press in the room was the
		   one a thumb needs most. The number is in rem so it is the floor at both
		   sizes (2.6rem ≈ 44px at 390, ≈49px at 1600), never a size in a font. */
		width: 2.6rem;
		height: 2.6rem;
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
		width: 1.2em;
		height: 1.2em;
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
		width: 1.4em;
		height: 1.4em;
	}

	/* ── the panel's body: the wave, then the album ───────────────────────── */

	/* It scrolls only where it has to: the wave is the record's face and stays
	   put, the album is the list and it is the part that scrolls. `min-height: 0`
	   is what lets that happen inside a flex column. */
	.body {
		display: flex;
		flex: 1 1 auto;
		flex-direction: column;
		min-height: 0;
		animation: unfold 160ms cubic-bezier(0.2, 0.7, 0.2, 1) both;
	}
	/* A panel that arrives from nothing is a door slamming: the body rises into
	   its own box, one gesture, and reduced motion is told to do nothing. */
	@keyframes unfold {
		from {
			opacity: 0;
			transform: translateY(0.4em);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.body {
			animation: none;
		}
	}
	.wave {
		display: grid;
		flex: none;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.7em;
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		padding: 0.15em 1.15em 0.4em;
	}
	/* **The wave's thickness is the panel's own measure** (`3.2em`): a seeker at
	   strip size (`SoundPill`'s 1.1em floor) is a line a hand cannot aim at, and
	   a tile's height would make the panel a picture with a list under it. This
	   is the size at which the shape reads and the finger still lands. */
	.floor {
		display: flex;
		height: 3.2em;
		min-width: 0;
	}
	.wave .end {
		color: var(--text-muted);
		font-size: 0.76em;
		font-variant-numeric: tabular-nums;
		line-height: 1;
	}
	/* **The panel's two sections** (`docs/ui/rilti.md` §3.9, §7 C7): *What's on*
	   is the album's own order down the left, *After this* the right third at a
	   desk and the line under it on a hand. One column on the phone, two at
	   `40rem`; both are the queue's own facts, never a second copy of the strip
	   above. */
	.panel {
		display: grid;
		flex: 1 1 auto;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: minmax(0, 1fr) auto;
		min-height: 0;
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		/* the row's own padding plus this makes **one left edge** with the sleeve
		   above it (`1.15em`, the strip's padding): a list that starts a hair right
		   of the head it belongs to is the sort of thing the eye catches and cannot
		   name */
		padding: 0 0.7em;
	}
	@media (min-width: 40rem) {
		.panel {
			grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
			grid-template-rows: minmax(0, 1fr);
			column-gap: 1.4em;
		}
	}
	.half {
		display: flex;
		flex-direction: column;
		min-height: 0;
	}
	.half.on {
		flex: 1 1 auto;
	}
	/* **a section line, not a label** (§3.9): 0.82em, muted, 600 — a reading
	   aid said once each, and the only place these two words appear. */
	.section {
		flex: none;
		margin: 0;
		padding: 0.4em 0.45em 0.2em;
		color: var(--text-muted);
		font-size: 0.82em;
		font-weight: 600;
		line-height: 1.2;
	}
	.nothing {
		margin: 0;
		padding: 0.2em 0.45em 0.5em;
		color: var(--text-muted);
		font-size: 0.86em;
		line-height: 1.3;
	}
	/* **The hand's tail** (§3.9, §4.5, §7 C12): one row per queued record — its
	   name, the album it came from, and a 44×44 ✕ at the row's end. The row the
	   queue is standing on wears the bright ink; the ones it has left are quiet.
	   No hairlines, the same as *What's on*: a rule between two halves of air is
	   the panel's edges fighting themselves. */
	.tail {
		flex: none;
		/* a tail long enough to run past the panel scrolls inside it — the wave and
		   the strip above stay put, the same discipline `What's on` keeps */
		max-height: 40vh;
		overflow-y: auto;
		overscroll-behavior: contain;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.tail li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto 2.6rem;
		align-items: center;
		gap: 0.45em;
		padding: 0.15em 0 0.15em 0.45em;
		font-size: 0.9em;
	}
	.tail .title {
		overflow: hidden;
		color: var(--text-main);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.tail .over {
		overflow: hidden;
		max-width: 10em;
		color: var(--text-muted);
		font-size: 0.86em;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.tail li.on .title {
		color: var(--text-bright);
	}
	.tail li.on {
		border-radius: 8px;
		background: color-mix(in srgb, var(--serration) 7%, transparent);
	}
	.tail li.past .title,
	.tail li.past .over {
		color: var(--text-muted);
	}
	.tail .drop {
		display: grid;
		place-items: center;
		box-sizing: border-box;
		width: 2.6rem;
		height: 2.6rem;
		padding: 0;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.tail .drop svg {
		width: 0.85em;
		height: 0.85em;
	}
	.tail .drop:hover {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--tone-bad, var(--text-main)) 14%, transparent);
	}
	.tail .drop:active {
		background: color-mix(in srgb, var(--tone-bad, var(--text-main)) 24%, transparent);
	}
	/* **What is next**: number, name, length — the album's own order down the
	   panel, the row that is on marked, the ones behind it quiet. **No hairlines**
	   (the owner: *"no hairlines fighting the panel's edges"*): the list is rows
	   of air, and the playing row's own ink is the one rule on it. The first row
	   sits flush under the wave — no band between the transport and the list. */
	.queue {
		flex: 1 1 auto;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.queue button {
		display: grid;
		grid-template-columns: 1.7em minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.7em;
		width: 100%;
		padding: 0.5em 0.45em;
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
	.queue button:active {
		background: color-mix(in srgb, var(--text-muted) 16%, transparent);
	}
	.queue .no {
		display: grid;
		place-items: center;
		color: var(--text-muted);
		font-size: 0.82em;
		font-variant-numeric: tabular-nums;
	}
	.queue .no svg {
		width: 0.95em;
		height: 0.95em;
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
	/* the row that is on: the meter in the accent where its number was
	   (`Tracks.svelte`'s mark, one page, one convention), its title in the ink */
	.queue li.on .no {
		color: var(--serration);
	}
	.queue li.on .title {
		color: var(--text-bright);
		font-weight: 600;
	}
	.queue li.on {
		background: color-mix(in srgb, var(--serration) 7%, transparent);
		border-radius: 8px;
	}
	.queue li.past .title {
		color: var(--text-muted);
	}
	/* **The door, at the foot of the sheet** — where the corner's floating pill
	   used to be, and part of the panel rather than over it. Wide and quiet: a
	   screen's name is a word, and the glyph is the mark the corner wears. */
	.foot {
		display: flex;
		flex: none;
		justify-content: flex-end;
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		padding: 0.1em 1.15em 0.5em;
	}
	.toward {
		display: inline-flex;
		align-items: center;
		gap: 0.45em;
		max-width: 100%;
		padding: 0.3em 0.6em;
		border: 0;
		border-radius: 999px;
		background: none;
		color: var(--text-muted);
		font: inherit;
		font-size: 0.82em;
		line-height: 1.1;
		cursor: pointer;
		transition:
			color 0.12s ease,
			background 0.12s ease;
	}
	.toward svg {
		width: 1em;
		height: 1em;
		flex: none;
	}
	.toward span {
		overflow: hidden;
		color: var(--text-main);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.toward:hover,
	.toward:focus-visible {
		background: color-mix(in srgb, var(--text-muted) 12%, transparent);
	}
</style>
