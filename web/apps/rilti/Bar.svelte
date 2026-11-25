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
	import { tick } from "svelte";
	import { sound, resume, seek, stop as sound_stop } from "@stores/sound";
	import { as_named, facts_of } from "@stores/facts";
	import { peaks_of } from "@stores/peaks";
	import { bar_prev, bar_skip, bar_toggle, cast, let_go_here, screens$ } from "@stores/screens";
	import { bar_state, next_meant, prev_meant } from "@stores/press";
	import {
		attached$,
		begin_at,
		drop_after,
		item_of,
		next,
		place_of,
		play_next,
		previous,
		queue$,
		step,
		stop,
		track_of,
		waiting_of,
	} from "@stores/queue";
	import { bar$ as bar, on_bar_of } from "@stores/bar";
	import { duration_pretty, time_readout } from "@utils/media";
	import { session_key } from "../talebox/session.js";
	import { chunk_owned } from "../talebox/stage.js";
	import {
		act_channel,
		attach_row,
		claim_said,
		LANDING_SAID,
		pending_said,
		QUIET_SAID,
		strip_of_bar,
	} from "../talebox/cue.js";
	import { BACK, CROSS, FORWARD, HEARD, PAUSE, PLAY, PLUS, SCREEN, STOP } from "@comps/marks.js";
	import Waveform from "@comps/Waveform.svelte";
	import { queued } from "./menu.js";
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
	/** **The name for a record this page cannot name** — a screen's film, the
	 *  single record a cast pinned, or a record the hand's queue does not hold:
	 *  the `stage` row carries the record and its kind, never its tags, so its name
	 *  is the facts door's, one ask per id (the owner: *"rilti's player itself goes
	 *  blank and weird with a strange id"*). **The box's own word is the fallback
	 *  only**: a record `on_bar.local` names is said with the page's tags, and this
	 *  ask is not even spent. */
	let named_for = "";
	let named = null;
	/** **What the bar is on** (`@stores/bar::on_bar_of`) — the room's record while a
	 *  reading stands, the hand's element's otherwise, and the record's own tags
	 *  when the hand's queue holds its id. One fold, the same one rilti's pages mark
	 *  their rows with, so the bar and a row cannot name two records. */
	$: on_bar = on_bar_of($bar, $queue$, $sound);
	$: name_wanted = !on_bar?.local && on_bar?.id ? on_bar.id : "";
	$: if (name_wanted !== named_for) {
		named_for = name_wanted;
		named = null;
		if (name_wanted)
			facts_of(name_wanted).then((f) => {
				if (named_for === name_wanted) named = f?.name ?? null;
			});
	}
	/** **The title the bar says**: the page's own tag for the record
	 *  (`on_bar.local.title`), then the room's word, then — only for a record the
	 *  page cannot name — the box's file name (`facts_of`). */
	$: on_name = on_bar
		? on_bar.local?.title || on_bar.title || as_named(named, on_bar.id)
		: "";
	/** **A screen that hears nothing has no transport to lend** (§7.1): `landing`
	 *  and `quiet` are rows about a screen, and a press at them would be a press
	 *  into the void — the reason rilti used to draw a live bar over a dead
	 *  television and write into it. */
	$: live = pose === "own" || (!!strip && strip.transport);

	/** **The line under the title** — the faint channel (§12.1): the other
	 *  channel's phrase while one stands (`a picture over the music`), and the
	 *  loud channel's own provenance when nothing else is up (`album · artist`) —
	 *  **shown, not named** (Q10): a still's uploaded file name is never drawn, and
	 *  while it stands the album·artist yields to the phrase (the sleeve keeps the
	 *  fact). The place is not on this line (§3.9): `.at` draws it once.
	 *
	 *  **A record queued from another album says that album's name** (§7 C12):
	 *  the tail's entry carries its own `artist`/`album` (`menu.js::queued`), so
	 *  a hand that put *Venus* after *Night Ferry* reads *ARTPOP · Lady Gaga*
	 *  under it — the album the record is from, never the one that ran out. */
	$: album_line = strip
		? strip.faint?.said ||
			[on_bar?.local?.album, on_bar?.local?.artist || strip.artist]
				.filter(Boolean)
				.join(" · ")
		: pose === "quiet"
			? QUIET_SAID
			: pose === "landing"
				? LANDING_SAID
				: on_bar?.local
					? [on_bar.local.album, on_bar.local.artist].filter(Boolean).join(" · ")
					: [$sound.album, $sound.artist].filter(Boolean).join(" · ");
	$: screen_said = claim_said({ quiet: pose === "quiet", taken: $bar.taken, held_by: $bar.held_by });
	/** **The act on its way** — and **the glyph above it is the same state** (§12.4.9):
	 *  while a press is in flight the strip is drawn from the projected row (the
	 *  wanted state) and this says `sending…`; the moment the deadline calls it lost
	 *  the projection is gone (`@stores/screens` hands `drawn_row` no lost act), so
	 *  the glyph is the state the screen really holds and this says it did not take
	 *  it — never a button wearing the wanted state under a sentence denying it. */
	$: sending = pending_said($bar.pending);
	/** **The sentence sits on the channel whose act it was** (§12.4.9, B7): a
	 *  transport act's sentence on the song's line, the presentation's on the
	 *  faint one — a lost `dismiss` said on the song's line is the same bug in a
	 *  smaller font. */
	$: act_line = act_channel($bar.pending?.verb ?? "");
	$: loud_said = act_line === "loud" ? sending : "";
	$: faint_said = act_line === "faint" ? sending : "";
	$: refused_said = strip?.error_said ?? "";
	/** **The faint line's one sentence** — an act on its way, a lost one, another
	 *  hand's sentence, a refusal — and **the phrase yields to it** (§12.4.9): a
	 *  transient sentence is news, a standing phrase is context, and what the line
	 *  gave up the sleeve still holds. */
	$: line_said = faint_said || screen_said || refused_said;
	$: line_tone = refused_said && line_said === refused_said ? "refused" : "sending";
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

	/** **The sleeve is the presentation's while one stands** (§12.2): a picture's
	 *  own image, a film's poster, a note's blank (chunk's record has no face at
	 *  kurji's door). With nothing presented it is the bed's — and while the
	 *  screen's session **is** the hand's queue, the queue's one picture for nine
	 *  tracks is the same picture, so the hand's own art is drawn rather than
	 *  asking the screen's record for a second copy of it. */
	$: presenting = !!strip?.over;
	$: same_session = !!$queue$ && !!strip?.session && strip.session === session_key($queue$.kind, $queue$.key);
	$: cover = strip
		? presenting
			? chunk_owned(strip.over_kind)
				? null
				: strip.over
			: strip.id
				? same_session
					? ($queue$?.cover ?? null)
					: strip.id
				: ""
		: pose !== "own"
			? ""
			: on_queue
				? ($queue$?.cover ?? null)
				: $sound.id || null;
	$: cover_kind = strip ? (presenting ? strip.over_kind : strip.kind) : on_queue ? "" : $sound.kind;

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
	 *  every medium, and it is the fold's (`@stores/press`, the same one the four
	 *  presses run): a **film** steps its own ±10 s and is bound at its own ends; a
	 *  **screen's session** steps an item, its first item's "before" is its own
	 *  `0:00`, and its last item has no next (a list is not a ring, §7.9); a lone
	 *  record on the screen has no next but does have a start; and a still over a
	 *  stopped room has neither. Only this hand's own queue knows an end, and it is
	 *  rilti's own. */
	$: pressed = bar_state($bar);
	$: no_prev = strip ? !prev_meant(pressed) : !on_queue || !previous($queue$);
	$: no_next = strip ? !next_meant(pressed) : !on_queue || !next($queue$);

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

	/** **The presentation's one act** (§12.13 Q9, §12.4.2): the `✕` takes what is
	 *  up on the screen down, and it exists only where `strip.faint.act` says a
	 *  dismiss can act (`cue.js::dismissable_of`'s rule) — a pinned picture wears
	 *  no dead press. The title is the fold's (`Take the picture down`), never a
	 *  second wording here. */
	function take_down() {
		if (!strip?.faint?.act || !$bar.device) return;
		cast($bar.device, "dismiss").catch(() => {});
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

	/** **The panel's pose, chosen once** (`docs/ui/rilti.md` §11.1): the strip on
	 *  the hand, the dial at the desk. One component, its own two poses, picked at
	 *  mount by the house's own road (`Menu.svelte` reads the pointer the same way)
	 *  — **never re-chosen on resize**, because a panel must not re-pose its face
	 *  under a finger. The layout's own rules follow this flag (`.now.desk`), not a
	 *  second media query, so the markup and the boxes cannot disagree. */
	let desk = typeof window !== "undefined" && !!window.matchMedia?.("(min-width: 40rem)").matches;

	/** **Play next, from the queue's own row** (`docs/ui/rilti.md` §11.2, the only
	 *  new press this slice adds): the same `@stores/queue::queue_after` — through
	 *  `play_next`, the store's own verb — that the track menu's *Play next* calls,
	 *  with the same entry (`menu.js::queued`), so the act has one name and two
	 *  homes. The record appears in *After this* under the queue, where its ✕ is the
	 *  undo. **The row's place, not a new queue**: the album is untouched. */
	function queue_next(track) {
		play_next(queued(track, { title: $queue$?.title, artist: $queue$?.artist }));
	}

	/** **The queue's scroller says so only when it has something to say**
	 *  (§11.3's 1.2em fade). A mask fades the list's last 1.2em whether or not a row
	 *  is under it, and an album whose nine rows fit exactly would wear a dimmed
	 *  ninth row — the very cut this slice removes. So the fade is a class, set from
	 *  the one thing the browser will tell us (`scrollHeight > clientHeight`), and
	 *  re-taken when the panel opens, the queue changes (a row, a tail entry) and the
	 *  window resizes. */
	let list_el = null;
	let more_below = false;
	const measure_more = async () => {
		await tick();
		more_below = !!list_el && list_el.scrollHeight > list_el.clientHeight + 1;
	};
	$: if (open && list_el) {
		$queue$;
		measure_more();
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

<svelte:window
	on:keydown={(e) => e.key === "Escape" && !surface_up() && shut()}
	on:resize={() => open && measure_more()}
/>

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
		class:desk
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
				<strong
					>{on_name}{#if loud_said}<i class="sending"> · {loud_said}</i>{/if}</strong
				>
				<!-- **one line, and every sentence on it is its own channel's** (§12.4.9,
				     B7): a transport's sentence rides the loud line (the name stays), and a
				     sentence about the screen — a `present` on its way, a lost `dismiss`, a
				     takeover (`claim_said`), a refusal (`strip.error_said`) — takes the
				     faint line, where **the phrase yields to it** (the sleeve still holds
				     the picture). A sound that stopped is the loud channel's failure and
				     replaces the line, as it always did (§5.3, C18). -->
				<span>
					{#if $sound.error}
						<!-- **The sound stopped is the whole line** (`docs/ui/rilti.md` §5.3,
						     C18; audit row 11): it used to nest at the end of the album line —
						     a second ellipsis inside an ellipsis, clipped on a phone — and was
						     drawn only for this hand's own queue (`own`), so a record
						     streamed on its own failed silently. It replaces the line now, for
						     every bar, and the ▶ retries the body (`bar_press`). -->
						<span class="stopped">{STOPPED_SAID}</span>
					{:else if line_said}
						<span class={line_tone}>{line_said}</span>
					{:else}
						{album_line}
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
				<!-- **the presentation's one act** (§12.13 Q9): one `✕` at the row's end,
				     44.2 px like every other press, drawn only where `strip.faint.act`
				     says a dismiss can act — a pinned picture wears no dead press (the
				     title is the fold's own: `Take the picture down`). It is not inside
				     `live`: a picture over a stopped bed has nothing to play and still has
				     this one press. -->
				{#if strip?.faint?.act}
					<button
						class="take"
						on:click={take_down}
						aria-label={strip.faint.act}
						title={strip.faint.act}
					>
						<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
							><path d={CROSS} /></svg
						>
					</button>
				{/if}
			</span>
		</div>
		<!-- **The panel's body** — the bar grown upward: the face, then the album's
		     own records and the hand's tail. It is one state of the strip above, not
		     a second surface, and it sits in the page's own flow (the column above
		     shrinks), so there is no shade and no floating sheet. -->
		{#if open && own && queue_item}
			<div class="body">
				<!-- **The face** (`docs/ui/rilti.md` §11.1): the family's one drawing, in
				     its own two poses. **The strip on the hand** — 250×104 of drawing that
				     costs the album no record at all, and a thumb seeks across a rectangle
				     (the gesture the whole world uses). **The dial at the desk** — 319×319
				     in the column that was the dead third, its hollow holding the two
				     clocks and no transport (the head already has one: two play buttons on
				     one surface are the owner's “two transports”). Neither pose overrides
				     the drawing's ink: its colour is its level, in both schemes. -->
				<div class="wave">
					{#if desk}
						<span class="floor">
							<Waveform
								pose="ring"
								peaks={face?.peaks ?? null}
								secs={wave_secs}
								position={shown_at.position}
								playing={playing}
								on:seek={(e) => seek(e.detail)}
							>
								<span slot="centre" class="ends">
									<span class="end here"
										>{duration_pretty(shown_at.position) ?? "0:00"}</span
									>
									<span class="end">{duration_pretty(shown_at.duration) ?? "—:—"}</span>
								</span>
							</Waveform>
						</span>
					{:else}
						<span class="end here">{duration_pretty(shown_at.position) ?? "0:00"}</span>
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
					{/if}
				</div>
				<!-- **What's on** (`docs/ui/rilti.md` §11.3): the queue, and it is the only
				     thing in the panel that scrolls. A row is 44 px at a 46 px pitch, the
				     number becomes a PLAY mark under a mouse, the row that is on wears the
				     plate and the mark, and every row carries the one new press this slice
				     adds — `＋ Play next` (44×44, a sibling of the row's play button, never
				     inside it). Nine records fit whole at a 390 hand; a tenth starts the
				     scroller and the 1.2em fade above its last visible row. -->
				<div class="panel">
					<h2 class="section">What's on</h2>
					<div class="list" class:more={more_below} bind:this={list_el}>
						<ol class="queue" aria-label="The album's records">
							{#each $queue$?.tracks ?? [] as track, i (track.id)}
								<li class:on={i === $queue$.index} class:past={i < $queue$.index}>
									<button
										class="row"
										on:click={() => begin_at($queue$, i)}
										title={`Play from “${track.title}”`}
									>
										<span class="no">
											{#if i === $queue$.index}
												<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
													><path d={HEARD} /></svg
												>
											{:else}
												<!-- **the row says it plays** (§11.3): the order at rest, the
												     PLAY mark under a pointer or the focus — the album page's
												     own swap (`Tracks.svelte`'s `.no`), so a mouse learns on
												     the first row that the row is a press. -->
												<span class="num">{i + 1}</span>
												<svg class="go" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
													><path d={PLAY} /></svg
												>
											{/if}
										</span>
										<span class="title">{track.title}</span>
										<span class="time">{duration_pretty(track.duration) ?? ""}</span>
									</button>
									<button
										class="next"
										on:click={() => queue_next(track)}
										aria-label="Play next"
										title="Play next"
									>
										<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
											><path d={PLUS} /></svg
										>
									</button>
								</li>
							{/each}
						</ol>
					</div>
				</div>
				<!-- **After this** (§11.3): pinned to the panel's bottom, never scrolled
				     away with the queue — the queue is *what is on*, the tail is *what is
				     after*, and the second question is only useful at 0:02 of the last
				     record. It keeps its three-row cap and scrolls inside itself past
				     three, so a five-record tail cannot eat the queue; empty, it says the
				     album's own end, verbatim (the lane's `through` fact). -->
				<div class="after">
					<h2 class="section">After this</h2>
					{#if $queue$.after?.length}
						<!-- **The hand's tail** (§3.9, §4.5, §7 C12): each record the hand put
						     after the album, with the album it came from and a ✕ that drops it.
						     The one the queue is standing on wears the meter's ink, the ones it
						     has left are quiet — the same marks *What's on* uses one column over. -->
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
		/* **The panel's ceiling is the machine's corner, not a percentage**
		   (`docs/ui/rilti.md` §11.3, §11.0's second rule): a panel may not cover the
		   gear whose notch the shell reserves (`--gear-notch-h`, the machine's own
		   number, 99.5 px at 390) plus the house's 12 px of breath. That is 86.6 %
		   of the island at 390 — against the arbitrary 78 % — and it is *why* the
		   album's nine records fit whole. Below that line the panel is as tall as
		   its content, and only its list scrolls. */
		max-height: calc(100% - var(--gear-notch-h, 44px) - var(--notch-clear-gap, 12px));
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
	/* **the presentation's one act** (§12.10, §12.13 Q9): the panel's tail `✕`'s
	   pixel-for-pixel grammar — `--text-muted` at rest, `--text-bright` on
	   hover/focus, `--tone-bad` at 14 % as the ground — in the acts row's own
	   2.6rem box, so the press is born at the 44 px floor and no hit area is
	   grown. Nothing new: the same ink as the ✕ that drops a queued row. */
	.acts .take svg {
		width: 0.95em;
		height: 0.95em;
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
	/* **The face's two poses, one component** (`docs/ui/rilti.md` §11.1). On the
	   hand the strip is a grid of `2.6em | 1fr | 2.6em`: the clock at each end,
	   the drawing between them, 250 px of it at a 390 hand (was 276) and 104 px
	   tall (`6.1em`, was 54.4) — 26 px of width traded for +25 % on the numbers
	   and +73 % of drawing area. The box's stretch is the component's
	   (`preserveAspectRatio="none"`, the stroke exempt): nothing in
	   `@comps/Waveform.svelte` changes to draw 104 px of amplitude. */
	.wave {
		display: grid;
		flex: none;
		grid-template-columns: 2.6em minmax(0, 1fr) 2.6em;
		align-items: center;
		gap: 0.35em;
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		padding: 0.15em 1.15em 0.4em;
	}
	/* **The drawing's box is the drawing's height.** 6.1em = 104 px at a 390
	   hand; the strip's own units are stretched to it, so the wave's amplitude
	   uses the whole box instead of a 54 px band. */
	.floor {
		display: flex;
		height: 6.1em;
		min-width: 0;
	}
	/* **A number a person seeks by is never the quietest ink** (§11.0's first
	   rule, §11.4): both clocks are 0.95em (16.15 px at the hand, was 12.92) in
	   `--text-main` — 11.1:1 light, 11.4:1 dark, against the muted ink's 4.24:1
	   the old `.end` wore. Muted ink is for captions now. */
	.wave .end {
		color: var(--text-main);
		font-size: 0.95em;
		font-variant-numeric: tabular-nums;
		line-height: 1;
		white-space: nowrap;
	}
	/* **the position is the louder of the two** (§11.4's table): 600 at the hand,
	   600 at the desk, the duration 400 under it — the same grammar the bar's own
	   `.at` uses (its clock is the heavier line), one number a person seeks by and
	   one they glance at */
	.wave .end.here {
		font-weight: 600;
	}
	/* the duration hugs the strip's right edge, so the two numbers bracket the
	   drawing rather than floating in their cells */
	.wave > .end:last-of-type {
		justify-self: end;
	}
	/* **The queue** (`docs/ui/rilti.md` §11.3): *What's on*, and it is the panel's
	   only scroller — the head, the face, the section lines and the tail do not
	   move. The scroller is the wrapper, the list inside it is the content: on a
	   hand one column, at a desk two (`columns: 2`, column-major — 1–5 down the
	   left, 6–9 down the right — which is the Playlists tab's own idiom and reads
	   in queue order). DOM order is untouched, so every hook the lane holds
	   (`ol.queue > li`, `.no`, `.title`, `.time`, `li.on`) reads the same list. */
	.panel {
		display: flex;
		flex: 1 1 auto;
		flex-direction: column;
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
	.list {
		flex: 1 1 auto;
		min-height: 0;
		overflow-y: auto;
		overscroll-behavior: contain;
		/* the scroller is thin and the house's own colour, both schemes */
		scrollbar-width: thin;
		scrollbar-color: var(--scrollbar-thumb) transparent;
	}
	/* **A cut that says so** (§11.3): the last 1.2em of the queue fades instead of
	   guillotining a row — **only while there is more to scroll**. The class is
	   `scrollHeight > clientHeight`'s (`measure_more`): an album whose nine rows
	   fit would otherwise wear a dimmed ninth row, which is the same cut in a
	   softer costume. */
	.list.more {
		-webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 1.2em), transparent);
		mask-image: linear-gradient(to bottom, #000 calc(100% - 1.2em), transparent);
	}
	/* **After this** (§11.3): pinned to the panel's bottom, never scrolled away with
	   the queue. The queue is *what is on*, the tail is *what is after*, and the
	   second question is only useful at 0:02 of the last record. */
	.after {
		display: flex;
		flex: none;
		flex-direction: column;
		min-height: 0;
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		padding: 0 0.7em;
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
		/* **three rows, then it scrolls** (§11.3): 3 × the 44 px floor + the 2 px
		   seams. A tail long enough to run past that scrolls inside itself — the
		   face and the strip above stay put, the same discipline the queue keeps. */
		max-height: calc(3 * 2.6rem + 4px);
		overflow-y: auto;
		overscroll-behavior: contain;
		scrollbar-width: thin;
		scrollbar-color: var(--scrollbar-thumb) transparent;
		margin: 0;
		padding: 0;
		list-style: none;
	}
	/* **One line on the hand** (§11.3): `title · album` and the ✕ at the row's
	   right, the row itself 44 px tall (the floor, because the row holds a press).
	   At the desk the same row is two lines (`title` over `album`, the ✕ spanning
	   both), because there the tail has a name's room and a length's. */
	.tail li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto 2.6rem;
		align-items: center;
		gap: 0.45em;
		height: 2.6rem;
		padding: 0 0 0 0.45em;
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
	.tail .drop:hover,
	.tail .drop:focus-visible {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--tone-bad, var(--text-main)) 14%, transparent);
	}
	.tail .drop:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.tail .drop:active {
		background: color-mix(in srgb, var(--tone-bad, var(--text-main)) 24%, transparent);
	}
	/* **What is on**: number, name, length, and the one new press — **44 px rows at
	   a 46 px pitch** (§11.3): a 2 px seam under each row, a 44 px box, radius 8.
	   The row that is on wears the plate; the ones behind it are quiet; the title
	   is `--text-main` because the queue is read, not glanced at. **No hairlines**
	   (the owner: *"no hairlines fighting the panel's edges"*): the list is rows
	   of air, and the playing row's own ink is the one rule on it. */
	.queue {
		margin: 0;
		padding: 0;
		list-style: none;
	}
	.queue li {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 2.6rem;
		align-items: center;
		height: 2.6rem;
		margin-bottom: 2px;
		border-radius: 8px;
	}
	.queue li:last-child {
		margin-bottom: 0;
	}
	.queue .row {
		display: grid;
		grid-template-columns: 1.7em minmax(0, 1fr) auto;
		align-items: center;
		/* the row fills its 44 px box by *stretching* into it, never by a
		   percentage height: a `height: 100%` on a grid item whose row is
		   auto-sized resolves against a box that is still being sized, and
		   Chromium settled on a 50.19 px button in a 44.2 px row — a 6 px
		   overflow that gave the queue a scrollbar and a faded ninth row */
		align-self: stretch;
		gap: 0.7em;
		box-sizing: border-box;
		padding: 0 0.45em;
		border: 0;
		border-radius: 8px;
		background: none;
		color: inherit;
		font: inherit;
		text-align: left;
		cursor: pointer;
	}
	.queue .row:hover {
		background: color-mix(in srgb, var(--text-muted) 9%, transparent);
	}
	.queue .row:active {
		background: color-mix(in srgb, var(--text-muted) 16%, transparent);
	}
	.queue .row:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	/* **The row says it plays** (§11.3): the order at rest, the PLAY mark under a
	   pointer or the focus — `Tracks.svelte`'s own swap, so a mouse learns on the
	   first row that the row is a press. A hand has no hover: there the `:active`
	   plate is the whole row. */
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
	.queue .no .go {
		display: none;
	}
	@media (hover: hover) {
		.queue li:hover .no .num,
		.queue li:focus-within .no .num {
			display: none;
		}
		.queue li:hover .no .go,
		.queue li:focus-within .no .go {
			display: block;
		}
	}
	.queue .title {
		overflow: hidden;
		color: var(--text-main);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.queue .time {
		color: var(--text-muted);
		/* §11.4's table: a row's length is a *fact* about a record you have not
		   reached, 0.82em (13.9 px at the hand) in the muted ink — a caption, never
		   the number you seek by */
		font-size: 0.82em;
		font-variant-numeric: tabular-nums;
	}
	/* **`＋` Play next** (§11.2): the one new press this slice adds — a 2.6rem
	   (44.2 px) square at the row's right end, the `PLUS` mark, muted at rest and
	   bright under a pointer or the focus. It is a **sibling** of the row's play
	   button, never inside it (one focusable control per press): its press puts the
	   record in *After this*, where its ✕ is the undo. Drawn always on a hand
	   (there is no hover) and on hover/focus at a desk, where a mouse makes the
	   row's own press the first one. */
	.queue .next {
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
			background 0.12s ease,
			opacity 0.12s ease;
	}
	.queue .next svg {
		width: 0.95em;
		height: 0.95em;
	}
	@media (hover: hover) {
		.queue .next {
			opacity: 0;
			pointer-events: none;
		}
		.queue li:hover .next,
		.queue li:focus-within .next {
			opacity: 1;
			pointer-events: auto;
		}
	}
	.queue .next:hover,
	.queue .next:focus-visible {
		color: var(--text-bright);
		background: color-mix(in srgb, var(--text-muted) 14%, transparent);
	}
	.queue .next:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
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
	}
	.queue li.past .title {
		color: var(--text-muted);
	}
	/* **The one dark relation the plate owes** (§11.4): `--serration` is
	   `oklch(0.72…)` in dark — louder than light's 0.55 — so 7 % of it over 0.23
	   is invisible and the on-row's plate takes 12 % of its own. Everything else
	   in the panel is a relation the tokens already carry (ground, clocks,
	   captions, scroller, focus), and the drawing's ink stays `currentColor`. */
	@media (prefers-color-scheme: dark) {
		.queue li.on,
		.tail li.on {
			background: color-mix(in srgb, var(--serration) 12%, transparent);
		}
	}
	/* **The desk** (`docs/ui/rilti.md` §11.1–§11.3, `.now.desk`): the face is the
	   dial in the column that was the dead third, and the queue is two columns of
	   435 beside it — the head's two clusters then stand over the body column they
	   belong to (the words over the queue, the place and the acts over the dial).
	   The body is one grid: row 1 = queue + dial, row 2 = the tail, pinned across
	   both. `.now.desk` — not a media query — because the pose is chosen once at
	   mount (`desk`), and a box that re-posed on resize would be a second pose. */
	.now.desk .body {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 319px;
		grid-template-rows: minmax(0, 1fr) auto auto;
		grid-template-areas:
			"panel wave"
			"after after"
			"foot foot";
		box-sizing: border-box;
		width: 100%;
		max-width: 68em;
		margin: 0 auto;
		padding: 0 0.7em;
		column-gap: 2em;
	}
	.now.desk .wave {
		grid-area: wave;
		grid-template-columns: minmax(0, 1fr);
		gap: 0;
		padding: 0;
		max-width: none;
	}
	/* the dial is the column's width and as tall as it is wide: one square, its
	   ring fitted to it by the component (`min(100%, 21rem)` is the shell's; here
	   the column already is square) */
	.now.desk .wave .floor {
		height: auto;
		aspect-ratio: 1;
	}
	/* **the clocks in the dial's hollow** (§11.4): the position at 1.15em
	   (21.85 px) 600 in `--text-bright` — 17.7:1 light, 16.0:1 dark — and the
	   duration at 0.95em (18.05) in `--text-main` (11.1 / 11.4). The head already
	   has a transport; two play buttons on one surface would be the owner's
	   *two transports* wearing a circle. */
	.now.desk .wave .end {
		font-size: 0.95em;
	}
	/* the hollow's two clocks, stacked (`Waveform`'s `centre` slot is one child,
	   so the pair is the child's own grid) */
	.now.desk .wave .ends {
		display: grid;
		justify-items: center;
		gap: 0.3em;
	}
	.now.desk .wave .end.here {
		color: var(--text-bright);
		font-size: 1.15em;
		font-weight: 600;
	}
	.now.desk .panel {
		grid-area: panel;
		padding: 0;
		max-width: none;
		margin: 0;
	}
	.now.desk .after {
		grid-area: after;
		padding: 0;
		max-width: none;
		margin: 0;
	}
	.now.desk .foot {
		grid-area: foot;
		padding: 0.1em 0 0.5em;
		max-width: none;
		margin: 0;
	}
	/* **two columns of 435** (§11.3): column-major (1–5 down the left, 6–9 down
	   the right), the Playlists tab's own idiom, DOM order untouched. The list is
	   the content of the scroller, so a 40-record album still scrolls as a block. */
	.now.desk .queue {
		columns: 2;
		column-gap: 2em;
	}
	.now.desk .queue li {
		break-inside: avoid;
	}
	/* the tail's row has a name's room at the desk: two lines, the ✕ spanning both */
	.now.desk .tail li {
		grid-template-columns: minmax(0, 1fr) 2.6rem;
		grid-template-rows: auto auto;
		align-content: center;
		row-gap: 0;
	}
	.now.desk .tail .title {
		grid-column: 1;
		grid-row: 1;
	}
	.now.desk .tail .over {
		grid-column: 1;
		grid-row: 2;
		max-width: none;
	}
	.now.desk .tail .drop {
		grid-column: 2;
		grid-row: 1 / span 2;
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
