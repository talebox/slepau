<script>
	/**
	 * **The screens under *you*** (`docs/vidni.md` §7.1, §7.13, §7.14) — the one
	 * room a hand has, and **where the bar lives**.
	 *
	 * The owner's shape (2026-11-27), and every line of it is a rule here:
	 *
	 * - **a screen with something on it** draws *what* it is playing — its peaks,
	 *   its title, who it is by and where in the list — and **one pressable
	 *   control**: play/pause. That glyph is the screen's own transport
	 *   (`cue.js::press_of`), sent at that device with the row it was
	 *   read off, so it neither claims nor attaches. **Everything else on the row
	 *   is the door**: pressing the row attaches to it (`screen_door::take` —
	 *   claim, then attach), which is the press a person makes by aiming at the
	 *   screen rather than at its button. **A row's ←/→ are the same fold as the
	 *   bar's** (`cue.js::press_of_row`): a screen on a list steps it without
	 *   attaching (the owner, 2026-11-29: *"…even while detached don't make them
	 *   disabled… let me activate them"*).
	 * - **a screen holding nothing** is its name and where it rests, dimmer, and
	 *   the whole line is the same door.
	 * - **this device's own sound** is a row of its own — the same card with the
	 *   cast door on it — and it is there **only while this hand is detached**.
	 * - **the screen this hand is on** wears that same row with the screen mark,
	 *   the bar **upgraded**: prev, play/pause, next, the seek — and **the let-go**
	 *   as the row's last glyph. While it stands, the hand's own sound has no row
	 *   at all: one sound is one row, and the row is the screen's (§7.2).
	 *
	 * **The row's own drawing is `ScreenRow.svelte`'s** (`docs/ui/rilti.dedup.md` §3):
	 * a card like every surface it stands among — the sleeve, two lines and the wave
	 * as the floor, the words the elastic part, the screen mark in the accent on the
	 * row the hand is on, and a detached card's faint hint on the door's layer (the
	 * owner, 2026-11-28: *"can we add (tastefully) a low opacity attach icon behind a
	 * detached screen to show that tapping anywhere in it will attach"*). **A
	 * screen at its gear, the landing and the quiet are the same card with one
	 * sentence**, never a second box under the bar.
	 *
	 * **Every state says itself** (`cue.js::room_pose`, `docs/vidni.md` §7.14): the
	 * attached bar (a film, a bed with or without a list, a still over it), the
	 * screen holding nothing (the let-go only), the hand's own sound, **the first
	 * echo that has not landed** (`waiting for the screen…` — never a fall back to
	 * the palm's own song), **a screen that went quiet** or **was taken by another
	 * hand** (`cue.js::claim_said`), and **an act in flight** (`sending…`,
	 * `cue.js::pending_said`). A state that only exists in a doc comment is the
	 * failure these rows are tested against (`screens.test.js`).
	 *
	 * **How many rows**: `all` is the launcher's corner (every screen the box
	 * lists, a screen at its gear included — that is the one you switch on), and
	 * home takes the ones with something on them (the owner: *"For Home we show
	 * only active screens"*) **plus the screen this hand is on**, which home's list
	 * would otherwise drop the moment it went quiet under the hand. Both mounts are
	 * the same component, so there is one answer to *what is on the room*.
	 *
	 * **A row is a sample** (§7.1): the `stage` row says where the element was at
	 * its own `at`, so the clock here is `cue.js::screen_at` on this page's
	 * one-second tick, never a stream. The *words* are the list owner's —
	 * `screens_list.js::row_words` asks `items_of`/`facts_of`, once each.
	 *
	 * **Every row is one component** (`docs/ui/rilti.dedup.md` §3, `ScreenRow.svelte`):
	 * this file folds every fact a row draws and the rows ask no store, so the head,
	 * the poses, the detached screens and this hand's own sound are one markup —
	 * the paragraphs above about a row's shape and its press are that component's
	 * now. **And one list**: every screen the page knows is one keyed item of the
	 * room's one `{#each}` (the attached one first), so attaching flips that item's
	 * props instead of moving it between markup branches — the wave keeps its
	 * element and its ink is not replayed. This hand's own sound is the one row that
	 * is not a screen: no device to key it by, its facts are the element's own
	 * (`$bar.cover`, `$bar.under`), and it is the row a later fold may outro (§3: no
	 * `out:` inside a keyed `{#each}`, ever). **What stays here**: the facts (the
	 * folds), the verbs (the events), the tick, and **which of the five states a row
	 * is in**.
	 */
	import { onMount } from "svelte";
	import ScreenRow from "./ScreenRow.svelte";
	import { peaks_of } from "@stores/peaks";
	import { bar$ as bar } from "@stores/bar";
	import { bar_prev, bar_seek, bar_skip, bar_toggle, cast, claimed$, let_go_here, me, screens$ } from "@stores/screens";
	import { attached$ } from "@stores/queue";
	import { screen_door } from "@stores/screen_door";

	import { toggle_card, door$ } from "./cast.js";
	import {
		active_of,
		age_said_of,
		claim_said,
		clock,
		error_said_of,
		held_said_of,
		holds_of,
		LANDING_SAID,
		pending_said,
		poster_of,
		press_of_row,
		QUIET_SAID,
		rest_of,
		room_pose,
		screen_at,
		transport_of,
		words_of,
	} from "./cue.js";
	import { row_words } from "./screens_list.js";

	/** **Every screen, or only the ones with something on them** — the corner's
	 *  list against home's. */
	export let all = false;

	/** **The page's one hold on a screen** (`@stores/screen_door`): a press that
	 *  attaches claims first, and the let-go gives the claim back. */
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
			hold.let_go();
		};
	});

	/** **The screen this hand is on** — the bar's own device while the screen's
	 *  reading is in hand, and otherwise the attachment itself (`@stores/queue`):
	 *  a hand that has just attached *is* on that screen before its first echo
	 *  lands, and drawing it as detached was the row that showed the palm's own
	 *  last song under a screen it had just been sent to. */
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
	/** **one list, the screen this hand is on first** (`docs/ui/rilti.dedup.md` §3):
	 *  the row a thumb just pressed stays on top, and a device the roster has stopped
	 *  naming but the hand is still on keeps a bare row — the row is the only way off
	 *  a screen (§7.1). The remount this order removes is the markup comment's, below. */
	$: drawn = attached
		? [
				rows.find((row) => String(row.device) === attached) ?? { device: attached },
				...rows.filter((row) => String(row.device) !== attached),
			]
		: rows;
	/** **this hand's own sound** — and only while it is detached (§7.2) */
	$: held = pose === "own" && !!$bar.src;
	/** the one sentence a hand is owed about the screen it is on (§7.4) */
	$: told = claim_said(ours);
	/** **The screen's name — the one it was given, or nothing at all** (`docs/vidni.md`
	 *  §7.13, rilti's bar's own rule: *a device id is not a name, and small letters
	 *  are not something the room should say*). It used to fall back to the device id,
	 *  which is how this card came to print `nunup_batum` where a person expected a
	 *  room's name. */
	$: screen_name = String($bar.name || ours?.stage?.name || "");
	/** …and the handle a press and a reader get: a name, else the device that has
	 *  none **said**, never drawn — an accessible name needs a subject even where the
	 *  glass has no word for it. */
	$: on_name = screen_name || String(ours?.stage?.device || attached);
	/** **the bar's two words for the room's head** — `cue.js::words_of`'s one
	 *  ladder (`docs/ui/rilti.md` §12.1, §12.8): the bar's loud word over the
	 *  other channel's phrase, with the record's own provenance when nothing else
	 *  is up (`$bar.faint.said` and `$bar.artist`/`$bar.place` are the facts this
	 *  layout draws on the line — the bar's own `.at .place` is rilti's, not the
	 *  room's). **A bar with nothing to press says what kind of thing is up**:
	 *  the loud line, which for a still is its phrase and for a reel its item's
	 *  name — the door folds that branch too, so the head cannot spell it again. */
	$: bar_words = words_of({
		bar: $bar,
		screen: screen_name,
		pose,
		by: $bar.artist,
		place: $bar.place,
	});
	/** **what the bar owes a hand that just pressed something** — the act on its
	 *  way, and why nothing played (§7.2, §7.6), in the strip that has room for a
	 *  sentence */
	$: bar_aside = [
		error_said_of($bar.error),
		pending_said($bar.pending),
		// **a screen that stopped answering still gets the press** (§7.1): the act
		// goes out, and the strip says how old the screen's last word is rather
		// than keeping a dead bar's silence
		age_said_of(ours?.stage, now),
	]
		.filter(Boolean)
		.join(" · ");

	/** **the head's faint line** (§12.8): the screen's name leads, then the fold's
	 *  own facts — the same order a detached row's line keeps, so letting go does not
	 *  read as a second component appearing (the owner, 2026-11-25). The words are
	 *  `cue.js::words_of`'s; the head only says which facts it has (`$bar.artist`
	 *  and `$bar.place` are on this line because this layout has no `.at` place). */
	$: head_words = ours_row ? words_of_row(ours_row) : bar_words;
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
	/** **the head's three words and its next, gated on the reading having a
	 *  transport** (§3): a screen with nothing to play is one sentence (`head_said`),
	 *  and its line is the door's `faint` — no clock and no glyphs. They are said
	 *  once here because the room's one list hands every row
	 *  `here ? <the reading> : <the roster's>`, and these are the reading's half. */
	/** **the head says what the screen says** (the owner, 2026-11-29: *"one says a video
	 *  on the screen (detached), attached says Damage I've done with the artist? I'd
	 *  prefer the unatached's take on it"*) — a row is the screen's own words whether
	 *  the hand is on it or not (`title_of_row`/`line_with_name`, the same two folds
	 *  the roster's rows use), so a name the *screen* never learned is never invented
	 *  on the glass. The reading's richer title is only the fallback for the beat
	 *  before the roster has named the screen this hand is on. */
	$: ours_row = rows.find((row) => String(row.device) === attached) ?? null;
	$: head_title = head_words.strong;
	$: head_line = head_words.faint;
	$: head_clock = $bar.transport ? bar_clock : "";
	$: head_skip = $bar.transport && ($bar.film || $bar.index + 1 < $bar.of);
	/** **the head's one sentence** (`docs/ui/rilti.dedup.md` §3, `ScreenRow`): a
	 *  screen at its gear says where it rests *and* every word the bar's strip used
	 *  to have room for — an act on its way, a refusal, how old a silent screen's
	 *  last word is; the landing and the quiet each say their own one sentence. */
	$: head_said =
		pose === "bar"
			? $bar.blank
				? [rest_of($bar.home), bar_aside].filter(Boolean).join(" · ")
				: ""
			: pose === "quiet"
				? QUIET_SAID
				: LANDING_SAID;
	/** **the head's door, said** (§3, the owner 2026-11-29: *"bring back the screen icon /
	 *  detach action to the left of the controls"*) — the screen mark left of ⏮ is the
	 *  release: it keeps the screen's name as its word while the row has transports to
	 *  speak for it, and with nothing else to press it says the act itself — a screen
	 *  that went quiet is one press from the music that was always this hand's (§7.1). */
	$: head_door = $bar.transport
		? `Detach from ${on_name}`
		: pose === "quiet" && $bar.palm
			? "Let go and play here"
			: "Let go";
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
	$: if (attached && attached !== claimed_for) {
		claimed_for = attached;
		hold.take(attached);
	} else if (!attached && claimed_for) {
		claimed_for = "";
		hold.let_go();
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
	 *  the ask has answered, so the reactive heads below reach it without a second
	 *  ask (the pill asked the same record the same way). */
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
	 * id (`docs/vidni.md` §7.13, the same rule `screen_name` keeps for the bar): a
	 * row with no name leads with the fold's facts alone. `name_of` stays the
	 * *handle* a press and a reader get, an id is fine there and is never drawn. */
	const shown_name_of = (row) => String(row.name || "");
	/** **the row's two words** — `cue.js::words_of`, the one door for the strong
	 *  line and the faint one under it: the row's resolved word over the other
	 *  channel's phrase, who it is by, where in the list, and who else is driving
	 *  it. The screen's name leads the faint line (`docs/ui/rilti.md` §12.8), and
	 *  a row that holds nothing has no facts to draw (its sentence slot does).
	 *  **What is happening, then what is it, then who** is the door's order now —
	 *  this file hands it the facts and never joins them. */
	const words_of_row = (row) =>
		words_of({
			row,
			words: {
				title: word(row, "title"),
				by: word(row, "by"),
				place: word(row, "place"),
				kind: word(row, "kind"),
			},
			screen: shown_name_of(row),
			held: held_said_of(row, row.device, me(), now),
		});
	/** **the row's strong word** — the record's own name, or the kind where a name
	 *  would say nothing (the door's first rung) */
	const title_of_row = (row) => words_of_row(row).strong;
	/* **an id is a handle, never glass** (`docs/vidni.md` §7.13) — so the row is handed
	 * the name only where a hand gave one, and the device id stays where it belongs:
	 * the attach door's label and the `{#each}` key. */
	/** **the row's faint line, led by the screen's name** — the attached card's own
	 *  order (`[screen_name, …]`, `docs/ui/rilti.md` §12.8): one object, one order,
	 *  so letting go does not read as a second component appearing (the owner,
	 *  2026-11-25: *i'm getting a jump of another component appearing when detaching
	 *  as if they actually weren't the same component*). The name is the fact the
	 *  row is about; the rest of the line is the door's (`words_of`'s `faint`). */
	const line_with_name = (row) => words_of_row(row).faint;
	/** **the sleeve**: kurji's own rung per kind, never a name (`cue.js::poster_of`) */
	/** **the sleeve is the row's, attached or not** (the owner, 2026-11-29: *"detached
	 *  and attached rows have different answer for what the cover should be"*) — one
	 *  expression, and it is the words door's answer, because the screen this hand is
	 *  on *is* a row in the same list. The picture leads (`words_of`'s `cover`): a
	 *  picture over music wears the picture, the owner's *"for the picture its correct
	 *  for the cover to show the picture"*. `pic_of` was the second answer. */
	const pic_of = (row) => words_of_row(row).cover;
	/** **The row's clock is `cue.js::screen_at`'s** — the one gate for *a still is
	 *  words, not a clock* (§7.3) — and `now` has to be **said in the expression
	 *  that draws it**: a helper reading `now` from the closure is invisible to the
	 *  compiler's dependency analysis, so the row stood still while the attached bar
	 *  (republished by the claim every second) moved (the owner, 2026-11-28: *"the
	 *  clock for detached screens isn't updating opportunistically like an attached
	 *  one"*). */
	const peaks_of_row = (row) => face[word(row, "record")]?.peaks ?? null;
	const secs_of_row = (row) =>
		face[word(row, "record")]?.secs || Number(said[row.device]?.duration) || 0;
	/** **is a sound coming out of it** (`cue.js::active_of`) — the row's own `live` */
	const live_of = (row) => active_of(row);
	/** **the list's length, when the page has read it** — the press fold's `of`, a
	 *  list this page has not resolved names no next item (`press.js::press_act`) */
	const of_of = (row) => Number(said[row.device]?.of) || 0;

	/** **A row's press is the fold's** (`cue.js::press_of_row`, §7.2, §7.3): the
	 *  same four presses the bar makes, at the row's own device and carrying the
	 *  row it was read off — a ←/→ here steps that screen without claiming,
	 *  attaching or moving this hand (the owner, 2026-11-29). This spells the
	 *  fold's decision into the one send road a screen this hand is not attached to
	 *  has (`@stores/screens::cast`). */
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

<div class="screens" data-screens={rows.length} data-pose={pose} data-attached={attached}>
	<!-- **one list, one call** (`docs/ui/rilti.dedup.md` §3): every screen the page
	     knows is one keyed item of one `{#each}` — the screen this hand is on first —
	     and every item is the same `<ScreenRow>`. `here` is the whole of the head (the
	     screen mark in the accent, the let-go as the row's last glyph, no attach door,
	     the reading's facts instead of the roster's) and `said` is its pose's one
	     sentence, so no screen is drawn twice and **no screen changes identity when it
	     attaches**. That was the owner's *"why is the peaks re-doing its animation on
	     attach/detach?"*: the head and the roster were two markup branches, a screen
	     crossing them was destroyed and re-created, and its wave's intro ink replayed.
	     A keyed item whose key has not changed keeps its component — attaching flips
	     props, and `Waveform` keeps its element. -->
	{#each drawn as row (row.device)}
		{@const here = String(row.device) === attached}
		<!-- **the detached half's floor** (§7.3): the face, the length and the second
		     this page reads off its own tick — or none while the row is words. The head's
		     is the reading's (`bar_wave`), and the row owns no clock. -->
		{@const floor = transport_of(row)
			? {
					peaks: peaks_of_row(row),
					secs: secs_of_row(row),
					position: screen_at(row, now) ?? 0,
					playing: live_of(row),
				}
			: null}
		<ScreenRow
			device={row.device}
			name={here ? screen_name : shown_name_of(row)}
			{here}
			quiet={here ? (pose === "bar" ? null : pose === "quiet" ? "1" : "") : null}
			said={here ? head_said : holds_of(row) ? "" : rest_of(row.idle)}
			sleeve={pic_of(row)}
			title={here ? head_title : title_of_row(row)}
			line={here ? head_line : line_with_name(row)}
			clock={here ? head_clock : transport_of(row) ? clock(screen_at(row, now)) : ""}
			wave={here ? bar_wave : floor}
			attach={here ? "" : `Attach to ${name_of(row)}`}
			prev={here ? $bar.transport : !!press_of_row(row, "prev", { of: of_of(row) })}
			toggle={here ? $bar.transport : !!press_of_row(row, "toggle")}
			skip={here ? head_skip : !!press_of_row(row, "skip", { of: of_of(row) })}
			cast={here && !head_said ? head_door : ""}
			let_go={here && head_said ? head_door : ""}
			on:take={() => !here && hold.take(row.device)}
			on:toggle={() => (here ? bar_toggle() : press(row, "toggle"))}
			on:prev={() => (here ? bar_prev() : press(row, "prev"))}
			on:skip={() => (here ? bar_skip() : press(row, "skip"))}
			on:seek={(e) => here && bar_seek(e.detail)}
			on:cast={() => (pose === "quiet" ? let_go_here() : hold.leave())}
			on:leave={() => (pose === "quiet" ? let_go_here() : hold.leave())}
		/>
		{#if here && told && pose !== "quiet"}
			<!-- **the one sentence about the relationship** (§7.4): another hand took
			     it, or one is holding it. Never a restatement of the bar — the bar says
			     what is playing, this says who else is in the room — and it stands under
			     the row it is about, which is why it rides that screen's item. -->
			<p class="told" data-said={told}>{told}</p>
		{/if}
	{/each}
	{#if all && !rows.length}
		<!-- the corner is the *room*, so an empty one says so; home's list is one
		     strip among many and silence is its way of having nothing -->
		<p class="none">No screens yet.</p>
	{/if}
	{#if held}
		<!-- **this hand's own sound is the same row** (`docs/ui/rilti.dedup.md`
		     §3, 4b): the facts shape with no screen (`device=""`), so it is the one
		     row wearing `data-local` and no `data-screen`. Its **cast door** is
		     `$door$` — the glyph left of the transports, as rilti's player has it
		     (the owner, 2026-12-03: *remove the row that says this hand + cast button
		     and instead put the cast button on the left side of the controls*) — and it
		     is the card's **only** way in: this row has no body door, so its wave is a
		     seeker and a hand scrubs its own sound where it always could (the owner,
		     2026-11-30: *"the hand row should have full control over seek"*). **No
		     download chip**: the pill owned the bytes and the row draws no `src` (§3).
		     Attached, one sound is one row and the row is the screen's (§7.2). -->
		<ScreenRow
			device=""
			sleeve={$bar.cover}
			title={$bar.under}
			clock={bar_clock}
			wave={bar_wave}
			toggle={true}
			prev={true}
			cast={$door$}
			on:toggle={bar_toggle}
			on:seek={(e) => bar_seek(e.detail)}
			on:prev={bar_prev}
			on:cast={toggle_card}
		/>
	{/if}
</div>

<style>
	/* one column under the identity card: the screen this hand is on (or its own
	   sound), then the screens the room has. A row is a card like every surface it
	   stands among — `--background` and a hairline, an 8px corner — because the
	   room hangs off the identity card and reads as the same family of objects.
	   **A row's own rules are `ScreenRow.svelte`'s** (4b, `docs/ui/rilti.dedup.md`
	   §3): the room keeps the column, the one sentence about the relationship, and
	   the empty room's word — every card, every strip-word and every glyph a row
	   draws is that component's now, so the two can never drift. */
	.screens {
		display: flex;
		flex-direction: column;
		gap: 0.4em;
		min-width: 0;
		/* **the room ends where the corner ends** (the surface audit, 2026-11-27):
		   the launcher's stack is a fixed column with a real bottom edge, and a room
		   of five screens is taller than a short window. The rows scroll; the stack
		   does not grow a second scrollbar. */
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
