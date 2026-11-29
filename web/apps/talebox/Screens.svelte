<script>
	/**
	 * **The screens under *you*** (`docs/vidni.md` §7.1, §7.13, §7.14) — the one
	 * room a hand has, and **where the bar lives**.
	 *
	 * **One list, one card** (`docs/ui/rilti.dedup.md` §3): every screen the page
	 * knows is one keyed item of one `{#each}`, the screen this hand is on first, and
	 * every item is the same `<ScreenRow>` — attaching flips that item's facts
	 * instead of moving it between markup branches, so its wave keeps its element
	 * and its ink is not replayed (the owner, 2026-11-30: *"why is the peaks
	 * re-doing its animation on attach/detach?"*). This hand's own sound is the one
	 * row that is not a screen — no device to key it by, its facts are the element's
	 * — and it is the same card with `shape="sound"`.
	 *
	 * **What stays here**: the facts (the folds), the verbs (the events), the tick,
	 * and which of the room's states a row is in. `docs/vidni.md` §7.14's matrix is
	 * what the folds answer: a film, a bed with or without a list, a still over it, a
	 * screen holding nothing, this hand's own sound, the first echo that has not
	 * landed, a screen that went quiet, another hand's hold, an act in flight.
	 */
	import { onMount } from "svelte";
	// the stores' own read, for the subscriptions below: they run before the update
	// that would refresh this render's derived values (`attached_now` says why)
	import { get } from "svelte/store";
	import ScreenRow from "./ScreenRow.svelte";
	import { peaks_of } from "@stores/peaks";
	import { bar$ as bar } from "@stores/bar";
	import { list_cover_of, list_covers$ } from "@stores/lists";
	import { bar_prev, bar_seek, bar_skip, bar_toggle, cast, claimed$, let_go_here, me, screens$ } from "@stores/screens";
	import { attached$, next as queue_next, queue$, step as queue_step } from "@stores/queue";
	import { screen_door } from "@stores/screen_door";
	import { press_act } from "@stores/press";
	// **this hand's own body** (§7.2): the row the palm draws is the element's, so its
	// facts and its presses are the element's too — never `$bar`'s, which while
	// attached is the *screen's* record (`bar.js:758`)
	import { seek as sound_seek, sound, toggle as sound_toggle } from "@stores/sound";

	import { toggle_card, door$ } from "./cast.js";
	import {
		active_of,
		age_said_of,
		claim_said,
		clock,
		error_said_of,
		held_said_of,
		holds_of,
		home_of,
		LANDING_SAID,
		pending_said,
		poster_of,
		press_of_row,
		QUIET_SAID,
		rest_of,
		rest_cover_of,
		room_pose,
		screen_at,
		transport_of,
		words_of,
	} from "./cue.js";
	import { row_words } from "./screens_list.js";
	// **the row's one shape per caller** (`docs/ui/rilti.dedup.md` §3): every field
	// `ScreenRow` reads is written down by the builder its shape has, so a fact this
	// page forgets is a decision in `rows.js`, never the literal `undefined` on the
	// glass (the owner's `line`, 2026-12-03)
	import { row_of_read, row_of_screen, row_of_sound } from "./rows.js";

	/** **Every screen, or only the ones with something on them** — the corner's
	 *  list against home's (`all` is the launcher's, home passes nothing). */
	export let all = false;

	/** **The page's one hold on a screen** (`@stores/screen_door`): a press that
	 *  attaches claims first, and the release gives the claim back. */
	const hold = screen_door();

	/** one row's words, per device — `{title, by, place, record, kind, duration}` */
	let said = {};
	/** the drawn faces, per record id (`@stores/peaks`, one ask per record) */
	let face = {};
	/** the row each device's words were asked of, so a re-render asks nothing twice */
	const asked = {};
	/** the page's own clock: a row between samples is arithmetic, not a frame */
	let now = Date.now();

	/** the screen this page has claimed the bar for, `""` while it holds none */
	let claimed_for = "";

	onMount(() => {
		const tick = setInterval(() => (now = Date.now()), 1000);
		return () => {
			clearInterval(tick);
			// the claim this page took is the page's to give back (§7.2)
			for (const stop of stop_claim) stop();
			hold.let_go();
		};
	});

	/** **The screen this hand is on** — the bar's own device while the screen's
	 *  reading is in hand, and otherwise the attachment itself (`@stores/queue`):
	 *  a hand that has just attached *is* on that screen before its first echo
	 *  lands (§7.1). */
	$: attached = $bar.remote ? String($bar.device ?? "") : String($attached$ ?? "");
	/** **did the screen go quiet under us** (§7.1, `cue.js::room_pose`)? */
	$: quiet = !!$claimed$ && String($claimed$.device ?? "") === attached && !!$claimed$.quiet;
	/** **the claim about *this* screen** — `claimed$` is one slot for every open
	 *  reading (`@stores/screens`), so a card's other screen is never read as a fact
	 *  about the one this room is on (§7.1, §7.4) */
	$: ours = $claimed$ && String($claimed$.device ?? "") === attached ? $claimed$ : null;
	/** **the head of the room**: `own`, `bar`, `landing` or `quiet` */
	$: pose = room_pose(attached, { echo: $bar.remote, quiet });
	/** the screens this list draws — the box's own list, filtered, never re-sorted
	 *  (the attached screen included: home's filter is *what is on*, and the hand
	 *  is on that screen whether or not it is holding anything) */
	$: rows = ($screens$ ?? []).filter(
		(row) => row?.device && (all || holds_of(row) || String(row.device) === attached),
	);
	/** **one list, the screen this hand is on first** (§3): the row a thumb just
	 *  pressed stays on top, and a device the roster has stopped naming but the hand
	 *  is still on keeps a bare row — the row is the only way off a screen (§7.1). */
	$: drawn = attached
		? [
				rows.find((row) => String(row.device) === attached) ?? { device: attached },
				...rows.filter((row) => String(row.device) !== attached),
			]
		: rows;
	/** **this hand's own body** — and the gate is the element itself, never the pose
	 *  (the owner: *"if the palm is playing a song we shouldn't hide the palm's row
	 *  when attached … it makes the user think that nothing was playing locally"*).
	 *  A *paused* body counts: it is exactly what `detach` hands back, and
	 *  `@stores/bar`'s `palm` says the same fact for the quiet pose. */
	$: held = !!$sound.src;
	/** the one sentence a hand is owed about the screen it is on (§7.4) */
	$: told = claim_said(ours);
	/** **The screen's name — the one it was given, or nothing at all** (`docs/vidni.md`
	 *  §7.13: *a device id is not a name, and small letters are not something the room
	 *  should say*). */
	$: screen_name = String($bar.name || ours?.stage?.name || "");
	/** **the bar's two words for the room's head** — `cue.js::words_of`'s one ladder
	 *  (`docs/ui/rilti.md` §12.1, §12.8): the bar's loud word over the other
	 *  channel's phrase, with the record's own provenance when nothing else is up. */
	$: bar_words = words_of({
		bar: $bar,
		screen: screen_name,
		pose,
		by: $bar.artist,
		place: $bar.place,
	});
	/** **what the bar owes a hand that just pressed something** — the act on its
	 *  way, and why nothing played (§7.2, §7.6) */
	$: bar_aside = [
		error_said_of($bar.error),
		pending_said($bar.pending),
		// **a screen that stopped answering still gets the press** (§7.1): the act
		// goes out, and the row says how old the screen's last word is rather than
		// keeping a dead bar's silence
		age_said_of(ours?.stage, now),
	]
		.filter(Boolean)
		.join(" · ");
	/** the head says what the screen says (the owner, 2026-11-29: *"one says a video
	 *  on the screen (detached), attached says Damage I've done with the artist? I'd
	 *  prefer the unatached's take on it"*) — the roster row's own words, never a
	 *  name the *screen* never learned. The bar's two words are the fallback for the
	 *  beat before the roster names the screen this hand is on. */
	$: ours_row = rows.find((row) => String(row.device) === attached) ?? null;
	/** **the head's one sentence** (`docs/ui/rilti.dedup.md` §3): a screen at its
	 *  gear says where it rests *and* every word the strip used to have room for —
	 *  an act on its way, a refusal, how old a silent screen's last word is; the
	 *  landing and the quiet each say their own. */
	$: head_said =
		pose === "bar"
			? $bar.blank
				? [rest_of($bar.home), bar_aside].filter(Boolean).join(" · ")
				: ""
			: pose === "quiet"
				? QUIET_SAID
				: LANDING_SAID;
	/** **the head's two lines** — the screen's own words, or, at a screen with nothing
	 *  to draw, its name over the one sentence a pose owes (§3): a pose has no facts,
	 *  so its name is the whole of what there is to choose between. */
	$: head_words = {
		...(ours_row ? words_of_row(ours_row) : bar_words),
		...(head_said ? { strong: screen_name, faint: head_said } : null),
	};
	/** the transport's record's face — the pill asked the same record, and the room
	 *  asks it once for every row it draws, the head included */
	$: bar_face = $bar.id ? (face[$bar.id] ?? face_of($bar.id)) : null;
	/** the head's length as the pill folded it: the payload's shape, then the
	 *  element's own */
	$: bar_secs = bar_face?.secs || Number($bar.duration) || 0;
	/** **the bar's clock is the pill's own rule** (§12.8): the head while it plays,
	 *  the total while it does not, `unavailable` for a refusal, and the room's own
	 *  `—:—` for a length nobody knows — the surface's word, never a clock's. */
	$: bar_clock = $bar.refused
		? "unavailable"
		: $bar.playing
			? clock($bar.position)
			: bar_secs > 0
				? clock(bar_secs)
				: "—:—";
	/** the head's floor: the same four facts a detached row hands its face */
	$: bar_wave = $bar.transport
		? { peaks: bar_face?.peaks ?? null, secs: bar_secs, position: $bar.position, playing: $bar.playing }
		: null;
	/** **a screen with nothing to play is no clock** (`cue.js::transport_of`'s gate, §7.3) */
	$: head_clock = $bar.transport ? bar_clock : "";
	/** **the head's next** (§3, §7.9): `bar_skip` is the *next item*, and at the last
	 *  item there is none — a film's next is its own +10 s, which always has somewhere
	 *  to go. A list is not a ring. */
	$: head_skip = $bar.transport && ($bar.film || $bar.index + 1 < $bar.of);
	/** **the head's door, said** (§3, the owner 2026-11-29: *"bring back the screen icon
	 *  / detach action"*): it keeps the screen's name as its word while the row has
	 *  transports to speak for it, and with nothing else to press it says the act
	 *  itself — a screen that went quiet is one press from the music that was always
	 *  this hand's (§7.1). **One word for one act** (§7.13): letting go is `Let go`,
	 *  and the screen's name is said by the strip beside it. */
	$: head_door = $bar.transport
		? "Let go"
		: pose === "quiet" && $bar.palm
			? "Let go and play here"
			: "Let go";
	/** **the palm's face** — `@stores/peaks`'s one ask per record, the same door a
	 *  screen's row asks (`face_of`). */
	$: palm_face = $sound.id ? (face[$sound.id] ?? face_of($sound.id)) : null;
	/** the palm's length, folded as the pill folds it: the payload's shape, then the
	 *  element's own */
	$: palm_secs = palm_face?.secs || Number($sound.duration) || 0;
	/** **the palm's clock is the pill's own rule** (§12.8): the head while it plays,
	 *  the total while it does not, the room's `—:—` for a length nobody knows. */
	$: palm_clock = $sound.playing
		? clock($sound.position)
		: palm_secs > 0
			? clock(palm_secs)
			: "—:—";
	/** **the press fold's state for this element** (`press.js::press_act`):
	 *  `at: "hand"` is the one word that says *this body, not a screen's* — the bar's
	 *  own state reads `at: "screen"` the moment it is a screen's (`press.js:184`),
	 *  which is why the palm's row cannot borrow `bar_toggle`/`bar_seek`. */
	$: palm_state = {
		at: "hand",
		playing: !!$sound.playing,
		position: Number($sound.position) || 0,
		duration: Number($sound.duration) || 0,
	};
	/** **this hand's own row** — the element's facts, not a screen's (§3, 4b): the
	 *  cast door is its one way in, so its wave is a seeker. **It stays drawn while
	 *  attached** and keeps its own clock, so a person never sees a silence that is
	 *  not there; `on:toggle`/`on:prev` act on this element (`palm_press`), and its
	 *  next item is the **queue's** own step, not the attachment's business: the
	 *  glyph is live whenever this hand's queue has somewhere to go
	 *  (`@stores/queue::next`), because a row that greys a control out because a
	 *  hand happened to be on a screen says the person has nowhere to go when they
	 *  do (the owner, 2026-12-03). */
	/** **A next item is this hand's queue's, never the attachment's** — the glyph
	 *  is live while there is somewhere to go, and the press is `@stores/queue::step`,
	 *  which rides to the screen while one is attached (§7.2's rule for a hand's
	 *  music) and steps this element when none is. Attachment decides *where* the
	 *  music goes; it does not decide whether a person has a next track. */
	$: palm_skip = !!($queue$ && queue_next($queue$));
	/** **the palm's faint line is the record's own** — the artist over the album, the
	 *  pair the pill drew under its name, and `""` when neither is known (a row can
	 *  say nothing, it cannot say `undefined`). Without this the palm's row handed
	 *  `ScreenRow` no `line` at all and the span printed the word (the owner,
	 *  2026-12-03). */
	$: palm_line = [$sound.artist, $sound.album].filter(Boolean).join(" · ");
	$: own_row = row_of_sound({
		door: $door$,
		sleeve: poster_of($sound.id, $sound.kind),
		title: $sound.title,
		line: palm_line,
		clock: palm_clock,
		wave: {
			peaks: palm_face?.peaks ?? null,
			secs: palm_secs,
			position: Number($sound.position) || 0,
			playing: !!$sound.playing,
		},
		prev: !!press_act(palm_state, "prev"),
		toggle: !!press_act(palm_state, "toggle"),
		skip: palm_skip,
	});
	$: for (const row of rows) ask(row);
	// **Whoever draws the bar holds the claim** (`docs/vidni.md` §7.2): `attached$`
	// is the attachment — the hand's own state, living as long as the page does —
	// and the claim is only the *reading* of that screen's row. The island that
	// attached (rilti's own door) gives its claim back when it unmounts, and the
	// corner then drew the room as detached while the hand was still on it (the
	// owner, 2026-11-27: *"attaching on the shell going back to rilti and opening
	// the shell's pose again shows it as detached…? huh."*). So the surface that
	// shows the bar asks again: one claim at a time, released when the attachment
	// ends or this page goes away.
	//
	// **As a subscription, not a `$:`** — the claim writes (`hold.take`/`let_go`
	// raise `claimed$` and the bar's `remote`), and every one of those is read
	// *above* this block (`attached`, `quiet`, `ours`, `pose`, the head's words and
	// door). `svelte`'s scheduler sets `$$.dirty = [-1]` on the line after
	// `$$.update()` runs, and `make_dirty` only queues a component whose dirty
	// array is still `[-1]`, so a store written from the update pass is invisible
	// to the component that wrote it: the head's words, `ours` and the head's door
	// lagged one attachment behind and healed only on the claim's one-second
	// repaint. `attached_now` reads the stores themselves — a subscription runs
	// *before* the update that would refresh `$bar`/`$attached$`.
	const attached_now = () => {
		const b = get(bar);
		return b.remote ? String(b.device ?? "") : String(get(attached$) ?? "");
	};
	const hold_claim = () => {
		const here = attached_now();
		if (here && here !== claimed_for) {
			claimed_for = here;
			hold.take(here);
		} else if (!here && claimed_for) {
			claimed_for = "";
			hold.let_go();
		}
	};
	const stop_claim = [bar, attached$].map((one) => one.subscribe(hold_claim));

	/** **A press on the palm's row acts on the palm** — the decisions are the same
	 *  fold (`press.js::press_act`), only the road is this element's
	 *  (`sound.js::toggle`, `:837` `seek`): a cue written from this row would drive
	 *  the *screen* the hand happens to be on, from the row that draws this body. */
	function palm_press(verb, seconds = 0) {
		const act = press_act(palm_state, verb, { seconds });
		if (!act) return Promise.resolve();
		switch (act.do) {
			case "toggle":
				return Promise.resolve(sound_toggle());
			case "seek":
				return Promise.resolve(sound_seek(act.position, true));
			case "start":
				return Promise.resolve(sound_seek(0));
		}
		return Promise.resolve();
	}

	/** Ask one row's owner for its words, once per state it names (`items_of` and
	 *  `facts_of` cache; this guard keeps a one-second tick from asking at all). */
	function ask(row) {
		const key = [
			row.bed?.kind,
			row.bed?.source,
			row.bed?.record,
			row.bed?.index,
			row.show?.kind,
			row.show?.record,
			row.show?.list?.source,
			row.show?.index,
		].join("|");
		if (asked[row.device] === key) return;
		asked[row.device] = key;
		row_words(row).then((words) => {
			if (asked[row.device] !== key) return;
			said = { ...said, [row.device]: words };
			face_of(words.record);
		});
	}

	/** **The face of one record** — `@stores/peaks`'s one ask per record, which the
	 *  detached rows and the head's wave both draw from. Handed back at once when
	 *  the ask has answered, so the folds below reach it without a second ask. */
	function face_of(id) {
		if (id && !face[id])
			peaks_of(id).then((v) => {
				if (v) face = { ...face, [id]: v };
			});
		return face[id] ?? null;
	}

	const name_of = (row) => String(row.name || row.device);
	const word = (row, field) => said[row.device]?.[field] ?? "";
	/** **the name a row may draw** — the one the screen was given, never its device
	 *  id (`docs/vidni.md` §7.13). `name_of` stays the *handle* a press and a reader
	 *  get, an id is fine there and is never drawn. */
	const shown_name_of = (row) => String(row.name || "");
	/** **the row's two words** — `cue.js::words_of`, the one door for the strong line
	 *  and the faint one under it: the row's resolved word over the other channel's
	 *  phrase, who it is by, where in the list, and who else is driving it. The
	 *  screen's name leads the faint line (`docs/ui/rilti.md` §12.8), and this file
	 *  hands the door the facts rather than joining them. */
	const words_of_row = (row) =>
		words_of({
			row,
			// **the record the row resolved** (`screens_list.js:58`, from the list's
			// owner): a bed that names a *list* carries `{kind, source, index}` and no
			// `record` (`slepau/chunk/src/db/cue.rs:339-341`), so a screen playing an
			// album handed the door no record at all and `poster_of` never fired — the
			// row wore no sleeve while the screen itself drew one
			id: word(row, "record"),
			words: {
				title: word(row, "title"),
				by: word(row, "by"),
				place: word(row, "place"),
				kind: word(row, "kind"),
			},
			screen: shown_name_of(row),
			held: held_said_of(row, row.device, me(), now),
		});
	/** **The sleeve a screen rests on** — a record's own rung ([`rest_cover_of`]),
	 *  or the list it rests on (`@stores/lists::list_cover_of`, one ask per list for
	 *  the page's life). `rest_cover_of` answers a list's idle with `""` by
	 *  construction — the wire carries the reference, never its items — so an album
	 *  or a reel at rest drew no picture at all (the owner, 2026-12-03).
	 *
	 *  `covers` is handed in because the fold has to *name* it: a `{@const}` re-runs
	 *  on the names it mentions, and a late answer in the store is what repaints the
	 *  row — a fold that read the cache without naming it would wait for the room's
	 *  one-second clock, and a repaint would be the first thing to ask. */
	const rest_sleeve_of = (row, covers) =>
		rest_cover_of(row.idle) || list_cover_of(home_of(row.idle), covers);
	const peaks_of_row = (row) => face[word(row, "record")]?.peaks ?? null;
	const secs_of_row = (row) =>
		face[word(row, "record")]?.secs || Number(said[row.device]?.duration) || 0;
	/** **is a sound coming out of it** (`cue.js::active_of`) — the wave's `playing` */
	const live_of = (row) => active_of(row);
	/** **the list's length, when the page has read it** — the press fold's `of`, a
	 *  list this page has not resolved names no next item (`press.js::press_act`) */
	const of_of = (row) => Number(said[row.device]?.of) || 0;

	/** **A row's press is the fold's** (`cue.js::press_of_row`, §7.2, §7.3): the
	 *  same four presses the bar makes, at the row's own device and carrying the
	 *  row it was read off — a ←/→ here steps that screen without claiming,
	 *  attaching or moving this hand (the owner, 2026-11-29). */
	function press(row, verb) {
		const act = press_of_row(row, verb, { of: of_of(row) });
		if (!act) return Promise.resolve();
		const send = (name, extra = {}) => cast(row.device, name, { row, ...extra }).catch(() => {});
		switch (act.do) {
			case "toggle":
				return send(act.channel === "film" ? "present_toggle" : active_of(row) ? "pause" : "play");
			case "seek":
				return send("seek", { position: act.position });
			case "step":
				return send("present_step", { position: act.seconds });
			case "skip":
				return send("skip", { index: act.index, of: of_of(row) });
			case "start":
				return send("seek", { position: 0 });
		}
		return Promise.resolve();
	}
</script>

<!-- **the column exists only when something is in it** (the owner, 2026-12-03):
     an empty `div.screens` was a box with its own gap and hairline around nothing,
     on every page a hand opened with no screen for it. What counts as something is
     what is *drawn*: a screen's row, or **this hand's own body** — the palm's row is
     a row of this same list (`{#if held}` below), so a hand playing with no screen
     in the room draws its one row instead of nothing.

     The room (`all`) keeps the box for its one sentence at an empty house (§7.13):
     *no screens yet* is a thing to say. -->
{#if drawn.length || held || all}
<div class="screens" data-screens={rows.length} data-pose={pose} data-attached={attached}>
	<!-- **one list, one call** (`docs/ui/rilti.dedup.md` §3): every screen the page
	     knows is one keyed item of one `{#each}`, the screen this hand is on first,
	     and every item is the same `<ScreenRow>` folded here and drawn there. A keyed
	     item whose key has not changed keeps its component, so attaching flips props
	     and `Waveform` keeps its element. -->
	{#each drawn as row (row.device)}
		{@const here = String(row.device) === attached}
		{@const words = here ? head_words : words_of_row(row)}
		{@const holding = holds_of(row)}
		<!-- **the facts this page owns, named once** — `words_of_row`/`holds_of` fold
		     them (a builder is not a second owner), and the two builders below
		     assemble them into the shape one of two rows draws. `read` and `screen`
		     take the same facts: the shape decides which of them the row is. -->
		{@const facts = {
			device: row.device,
			attach: here ? "" : `Cast to ${name_of(row)}`,
			door: here ? head_door : "",
			words,
			holding,
			name: shown_name_of(row),
			idle: rest_of(row.idle),
			// **a screen at rest wears the picture it rests on** (the owner, 2026-12-03):
			// `words.cover` is what is *showing*, and a screen holding nothing has only
			// its `idle` — the builder takes the fallback, the fold stays here
			rest_cover: rest_sleeve_of(row, $list_covers$),
			clock: here ? head_clock : transport_of(row) ? clock(screen_at(row, now)) : "",
			wave: here
				? bar_wave
				: transport_of(row)
					? {
							peaks: peaks_of_row(row),
							secs: secs_of_row(row),
							position: screen_at(row, now) ?? 0,
							playing: live_of(row),
							// **the peaks without the press**: a screen this hand is not on
							seekable: false,
						}
					: null,
			prev: here ? $bar.transport : !!press_of_row(row, "prev", { of: of_of(row) }),
			toggle: here ? $bar.transport : !!press_of_row(row, "toggle"),
			skip: here ? head_skip : !!press_of_row(row, "skip", { of: of_of(row) }),
		}}
		<!-- **A row that is not this hand's draws the peaks and no scrubber.** A
		     `seek` is the one act a hand cannot write blind (it names a second of a body
		     it is not holding), so `bar_seek` — which is `press.js::bar_state`'s, and
		     reads `at: "screen"` on any attached row — would write at a screen this
		     hand is not on. The row says `seekable: false` instead (`ScreenRow` ▶
		     `Waveform`), which keeps the peaks, the head and the clock (the owner:
		     *"remove the inert scrubber on detached rows but keep the peaks and
		     position of current track on that detached row"*); toggle/prev/skip above
		     do act — they are acts at a screen (§7.2). -->
		<ScreenRow
			shape={here ? "read" : "screen"}
			row={here ? row_of_read(facts) : row_of_screen(facts)}
			on:take={() => hold.take(row.device)}
			on:toggle={() => (here ? bar_toggle() : press(row, "toggle"))}
			on:prev={() => (here ? bar_prev() : press(row, "prev"))}
			on:skip={() => (here ? bar_skip() : press(row, "skip"))}
			on:seek={(e) => bar_seek(e.detail)}
			on:door={() => (pose === "quiet" ? let_go_here() : hold.leave())}
		/>
		{#if here && told && pose !== "quiet"}
			<!-- **the one sentence about the relationship** (§7.4): another hand took
			     it, or one is holding it — never a restatement of the bar. It stands
			     under the row it is about, which is why it rides that screen's item. -->
			<p class="told" data-said={told}>{told}</p>
		{/if}
	{/each}
	{#if all && !rows.length}
		<!-- the corner is the *room*, so an empty one says so; home's list is one
		     strip among many and silence is its way of having nothing -->
		<p class="none">No screens yet.</p>
	{/if}
	<!-- **this hand's own sound is the same card** (§3, 4b), its facts the element's
	     own: no screen, so no `data-screen` — the one row wearing `data-local`. Its
	     cast door is `$door$` (`cue.js::cast_door_of`), and its wave is a seeker
	     because the card has no body door (the owner, 2026-11-30: *"the hand row
	     should have full control over seek"*). **Drawn while attached too**: one
	     sound is one row and the screen's row is the screen's — this one is the body
	     playing *here*, and hiding it made the room say nothing was playing locally.

	     **`many` is the fact this row cannot know**: the palm is what tells the body
	     apart from a screen's row, so it is drawn only when `drawn` has a row to be
	     told apart from (`ScreenRow.svelte:179`, `identity`) — a hand alone in the room wears
	     no mark (the owner, 2026-12-03: *"that icon for the hand should only appear
	     when there's more than 1 row"*). -->
	{#if held}
		<ScreenRow
			shape="sound"
			many={drawn.length > 0}
			row={own_row}
			on:toggle={() => palm_press("toggle")}
			on:prev={() => palm_press("prev")}
			on:skip={() => queue_step(1)}
			on:seek={(e) => palm_press("seek", e.detail)}
			on:door={toggle_card}
		/>
	{/if}
</div>
{/if}

<style>
	/* one column under the identity card: the screen this hand is on (or its own
	   sound), then the screens the room has. **A row's own rules are
	   `ScreenRow.svelte`'s** (§3): the room keeps the column, the one sentence about
	   the relationship, and the empty room's word. */
	.screens {
		display: flex;
		flex-direction: column;
		gap: 0.4em;
		min-width: 0;
		/* **the room ends where the corner ends** (the surface audit, 2026-11-27): a
		   room of five screens is taller than a short window, so the rows scroll and
		   the stack does not grow a second scrollbar */
		min-height: 0;
		overflow-y: auto;
		scrollbar-width: thin;
		/* #chrome is transparent to the pointer and the card opts in: a row is a
		   control's surface, so it opts in the same way (`Shell.svelte`) */
		pointer-events: auto;
	}
	/* the one sentence about the relationship (§7.4) */
	.told {
		margin: 0;
		padding: 0 0.3em;
		font-size: 0.74em;
		line-height: 1.3;
		opacity: 0.7;
	}
	/* the empty room says so — in the corner, where the room is the thing asked
	   for; home is one strip among many and silence is its way of having nothing */
	.none {
		margin: 0;
		padding: 0.4em 0.3em;
		font-size: 0.76em;
		opacity: 0.6;
	}
</style>
