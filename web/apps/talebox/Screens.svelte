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
	 *   (`screens_list.js::press_of`), sent at that device with the row it was
	 *   read off, so it neither claims nor attaches. **Everything else on the row
	 *   is the door**: pressing the row attaches to it (`screen_door::take` —
	 *   claim, then attach), which is the press a person makes by aiming at the
	 *   screen rather than at its button.
	 * - **a screen holding nothing** is its name and where it rests, dimmer, and
	 *   the whole line is the same door.
	 * - **this device's own sound** is a row of its own, the plain pill, and it is
	 *   there **only while this hand is detached**.
	 * - **the screen this hand is on** draws the bar **upgraded**: prev,
	 *   play/pause, next, the seek — and, on the strip that says *which screen*,
	 *   **the let-go**. While it stands, the hand's own sound has no row at all:
	 *   one sound is one row, and the bar is the screen's (§7.2).
	 *
	 * **The room was re-drawn, state by state** (2026-11-28). The owner, with home
	 * on a 580 px card: *"now look how ugly the row is in home… the wave eats most
	 * of the width, the sleeve is a thumbnail-sized dot, the words are ellipsised to
	 * uselessness, and the screen name reads as a stray tag."* So:
	 *
	 * - **a row is two lines and a floor**: the sleeve, then *what* (strong) over
	 *   *where in it* (faint), with the clock and the screen's name in a small
	 *   column at the end and the one glyph past them; the wave is the row's floor,
	 *   the full width, where the eye already reads *how far in*. No element on the
	 *   row is allowed to eat another's width: the words are the elastic part.
	 * - **the screen's name is a label, not a tag** (`▭ Kitchen`): the family's
	 *   screen mark and the name at the row's right end, at the same size and place
	 *   on every kind of row — a live one, the attached bar, this hand's own.
	 * - **attaching is one object**: the bar and the strip under it are one card —
	 *   the screen plays in the bar, and the strip *is* the screen it plays on, with
	 *   the let-go at its right end (the owner's own sketch: *"move it to another
	 *   row at the bottom with corners on bottom sides that still feels like part of
	 *   the control row… to give the idea that we're attached to another device"*).
	 *   The hand's own sound wears the same shape with `this hand` on its strip, so
	 *   the two rows read as one object with two owners.
	 * - **a detached row is a press, and says so**: the attach mark is drawn faintly
	 *   behind the card's ink (`.hint`, the door's own layer, at the row's top centre
	 *   with its arrow facing up) so the whole row reads as the press it is — the
	 *   owner, 2026-11-28: *"can we add (tastefully) a low opacity attach icon behind
	 *   a detached screen to show that tapping anywhere in it will attach"* — and the
	 *   let-go's target is grown with a `::after` rather than with the strip's height
	 *   (*"make this let go button less hard to tap without making the row
	 *   bigger"*).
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
	 * its own `at`, so the clock here is `cue.js::row_at` on this page's
	 * one-second tick, never a stream. The *words* are the list owner's —
	 * `screens_list.js::row_words` asks `items_of`/`facts_of`, once each.
	 */
	import { onMount } from "svelte";
	import Waveform from "@comps/Waveform.svelte";
	import SoundPill from "@comps/SoundPill.svelte";
	import { peaks_of } from "@stores/peaks";
	import { bar$ as bar } from "@stores/bar";
	import { bar_prev, bar_seek, bar_skip, bar_toggle, cast, claimed$, let_go_here, me, screens$ } from "@stores/screens";
	import { attached$ } from "@stores/queue";
	import { screen_door } from "@stores/screen_door";
	import { duration_pretty } from "@utils/media";
	import { SCREEN } from "@comps/marks.js";

	/** **The attach mark** — the let-go drawn the other way round: the let-go is a
	 *  screen with an arrow *leaving* it, this is the same screen with the arrow
	 *  going *in* — and, since the owner's second look (2026-11-28), standing at the
	 *  row's top centre with the arrow facing **up**, so the mark reads as the card's
	 *  own edge taking the press. It is the door's own hint (a detached row is one
	 *  press), drawn here beside its twin rather than in `marks.js`, which holds the
	 *  marks more than one surface says. */
	const ATTACH = "M4.1 1.6h7.8v7.1H4.1zM8 14.3v-5.6M5.4 10.8 8 8.2l2.6 2.6";
	import { toggle_card, door$ } from "./cast.js";
	import {
		active_of,
		age_said_of,
		channel_of,
		claim_said,
		error_said_of,
		held_said_of,
		holds_of,
		LANDING_SAID,
		over_said_of,
		pending_said,
		poster_of,
		press_of,
		QUIET_SAID,
		rest_of,
		room_pose,
		row_at,
		title_of,
		transport_of,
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
	$: others = rows.filter((row) => String(row.device) !== attached);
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
	/** **the bar's own second line** — the loud channel's facts first, the other
	 *  channel last (§12.8, B5): its artist, its place, then the faint channel's
	 *  phrase (`a picture over the music`), all from the one fold. `present_said_of`
	 *  is the card's own fold (`strip_of_bar`), so the room and the card cannot
	 *  describe one screen two ways — and the presentation's file name never rides
	 *  here, because `$bar.title`/`$bar.id` are the **transport's** record now. */
	$: bar_sub = [$bar.artist, $bar.place, $bar.faint?.said].filter(Boolean).join(" · ");
	/** **A bar with nothing to press says what kind of thing is up** — the pill's
	 *  own bare branch draws one word, so what it is handed is the **loud line**
	 *  there (`a picture on the screen`, a reel's `Hall`), and the two-line pair
	 *  while a transport can act (§12.8: which line each surface has room for). */
	$: bar_said = $bar.transport ? bar_sub : $bar.loud?.name || bar_sub;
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
			const id = words.record;
			if (id && !face[id])
				peaks_of(id).then((v) => {
					if (v) face = { ...face, [id]: v };
				});
		});
	}

	const name_of = (row) => String(row.name || row.device);
	const word = (row, field) => said[row.device]?.[field] ?? "";
	/** **the row's strong word** — what is on it, or what kind of thing it is where
	 *  a name would say nothing (`cue.js::title_of`) */
	const title_of_row = (row) => title_of(row, word(row, "title"));
	/** **the row's faint line** — what is up over the sound, who it is by, where in
	 *  the list, and whether another hand is driving the screen. The order is the
	 *  order a person asks: *what is happening*, then *what is it*, then *who* */
	const line_of = (row) =>
		[over_said_of(row), word(row, "by"), word(row, "place"), held_said_of(row, row.device, me(), now)]
			.filter(Boolean)
			.join(" · ");
	/** **the name a row may draw** — the one the screen was given, never its device
	 *  id (`docs/vidni.md` §7.13, the same rule `screen_name` keeps for the bar): a
	 *  row with no name leads with the fold's facts alone. `name_of` stays the
	 *  *handle* a press and a reader get, an id is fine there and is never drawn. */
	const shown_name_of = (row) => String(row.name || "");
	/** **the row's faint line, led by the screen's name** — the attached card's own
	 *  order (`[screen_name, bar_said]`, `docs/ui/rilti.md` §12.8): one object, one
	 *  order, so letting go does not read as a second component appearing (the owner,
	 *  2026-11-25: *i'm getting a jump of another component appearing when detaching
	 *  as if they actually weren't the same component*). The name is the fact the
	 *  row is about; the rest of the line is the fold's. */
	const line_with_name = (row) => [shown_name_of(row), line_of(row)].filter(Boolean).join(" · ");
	/** **what kind of thing it is** — the whole of a still's row (`cue.js::title_of`),
	 *  and the one word a screen with nothing to play owes the person looking */
	/** **the sleeve**: kurji's own rung per kind, never a name (`cue.js::poster_of`) */
	const pic_of = (row) => poster_of(word(row, "record"), word(row, "kind"));
	/** **the row's clock** — and only where there is a transport: a still has no
	 *  seconds, so its row draws none rather than a `0:00` that reads as a track */
	/* **the row's own clock is the page's tick** (§7.1) — and the tick has to be
	 *  *said* in the expression that draws it: a helper that reads `now` from the
	 *  closure is invisible to the compiler's dependency analysis, so the row stood
	 *  still while an attached bar (republished by the claim every second) moved
	 *  (the owner, 2026-11-28: *"the clock for detached screens isn't updating
	 *  opportunistically like an attached one"*). So `now` is a parameter here and
	 *  the markup passes it, which is what makes the row a sample rather than a
	 *  once-rendered number. */
	/** **The row's clock is the page's, and its anchor is an instant on it.** A
	 *  row's sample is `{position, playing, sampled_at}`, and the second is
	 *  extrapolated from **an age turned into an instant** (`cue.js::row_at`,
	 *  `docs/vidni.md` §6), never from the device's own stamp subtracted from this
	 *  page's clock: a screen whose clock is a minute off still counts the seconds
	 *  it has played, so the strip drawn from this (`@comps/Waveform`'s drawing
	 *  clock) is smooth *and* true. One arithmetic, shared with the claimed bar
	 *  (`@stores/screens::claim`). */
	const at_of = (row, now) => (transport_of(row) ? row_at(channel_of(row), row, now) : 0);
	const clock_of = (row, now) => duration_pretty(Math.floor(at_of(row, now))) ?? "0:00";
	const peaks_of_row = (row) => face[word(row, "record")]?.peaks ?? null;
	const secs_of_row = (row) =>
		face[word(row, "record")]?.secs || Number(said[row.device]?.duration) || 0;
	/** **is a sound coming out of it** (`cue.js::active_of`) — the row's own `live` */
	const live_of = (row) => active_of(row);

	/** **The row's own glyph** — the screen's transport, never a cast. */
	function press(row) {
		const want = press_of(row);
		if (!want) return undefined;
		return cast(row.device, want.verb, { row }).catch(() => {});
	}
</script>

<div class="screens" data-screens={rows.length} data-pose={pose} data-attached={attached}>
	{#if pose === "bar"}
		<!-- **the bar is the screen's** (§7.2): prev, play/pause, next (a film's
		     next is its own +10 s), the seek — and, on the strip, the let-go. It is
		     first, so attaching does not move the row a thumb just pressed to the
		     bottom of a list.

		     **A screen holding nothing lends nothing** (`bar.js::blank`, the owner:
		     *"it says its in the gear and after attaching it still lets me seek?"*):
		     the bar's line is where it rests and nothing else, and the one control
		     the pair keeps is the let-go — no wave to seek, no transport to press at
		     a screen with nothing to play. **A screen playing a track of a cast
		     album is not that screen**: its bed names a list, so `blank` is false
		     and the pill draws — the item's words while the owner is read
		     (`reading the list…`, or the refusal when it cannot be), the item
		     itself once it lands. A surface never decides which of the three it is;
		     `$bar` says it. -->
		<div class="screen bar" data-screen={attached} data-attached="1" data-blank={$bar.blank ? "1" : ""}>
			<div class="top">
				{#if $bar.blank}
					<span class="nothing">
						<strong>{rest_of($bar.home)}</strong>
					</span>
				{:else}
					<!-- **a next is drawn only where there is a next** (§7.9): a list is not
					     a ring, and at its last item the arrow was a press that asked for
					     nothing. A film's next is its own +10 s, which always has somewhere
					     to go.

					     **The let-go rides the pill's own door**, left of ⏮ — the same glyph,
					     the same place and the same one press rilti's bar wears (the owner,
					     2026-11-25: *put the name and action of letting go as an icon to the
					     left of the prev button like we did in rilti's player*), and the
					     fact it acts on — **whose screen this is** — is the pill's faint
					     line. What left with it: the second row under the card (the name and
					     the word *Let go* on a line of their own), which made the attached
					     card two objects where the detached one is one. A screen with
					     **nothing to play** keeps that row: there is no pill to carry a
					     door, and the release is the only control the row has. -->
					<!-- **The screen's name leads the faint line**, then the fold's own
					     facts (artist, place, the other channel's phrase). It leads because the
					     line ellipsises on a narrow bar, and the name is the fact a person is
					     looking for — the artist is on the sleeve's own record. **A screen with
					     no name gets no word here** (`screen_name`, rilti's bar's own rule): a
					     device id is the press's handle, never the glass's. -->
					<SoundPill
						bar
						cover={$bar.cover}
						src={$bar.src}
						id={$bar.id}
						under={$bar.title}
						playing={$bar.playing}
						position={$bar.position}
						length={$bar.duration}
						said={[screen_name, bar_said].filter(Boolean).join(" · ")}
						transport={$bar.transport}
						prev={true}
						skip={$bar.film || $bar.index + 1 < $bar.of}
						cast={`Detach from ${on_name}`}
						cast_on={true}
						on:cast={hold.leave}
						on:toggle={bar_toggle}
						on:seek={(e) => bar_seek(e.detail)}
						on:prev={bar_prev}
						on:skip={bar_skip}
					/>
				{/if}
			</div>
			<!-- **which screen this bar is** — the strip fused under it, and the
			     let-go at its right end, where a thumb releases a thing it holds.
			     The strip is the *screen's*, so it is also where a sentence about
			     the screen goes: an act on its way, or why nothing played. **Only a
			     screen with nothing to play draws one**: a reading's door rides the
			     pill (`SoundPill`'s `cast`, left of ⏮) and its name is the pill's faint
			     line, so the attached card is one object like the detached one. -->
			{#if $bar.blank}
			<div class="strip">
				<!-- **the glyph and the name it was given**: a screen with none draws
				     the mark alone — the handle is the title's (`on_name`), never a word
				     on the glass (`docs/vidni.md` §7.13, rilti's bar's own rule). -->
				<span class="where" title={on_name}>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={SCREEN} /></svg
					>
					<span>{screen_name}</span>
				</span>
				{#if bar_aside}
					<span class="aside" title={bar_aside}>{bar_aside}</span>
				{/if}
				<button
					class="strip-go detach"
					type="button"
					on:click={() => hold.leave()}
					aria-label={`Detach from ${on_name}`}
					title={`Detach from ${on_name}`}
				>
					<!-- **the let-go, drawn**: a screen with an arrow leaving it — the
					     family's mark in `currentColor` (`docs/ui/chrome.md`: a glyph
					     belongs to the reader's font, so every mark is drawn) — and the
					     word, because a bare glyph at the end of a strip is a guess -->
					<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"
						aria-hidden="true">
						<path d="M1.6 4.1h7.1v7.8H1.6z" />
						<path d="M7.4 8h6.9" />
						<path d="M11.6 5.3 14.4 8l-2.8 2.7" />
					</svg>
					<span>Let go</span>
				</button>
			</div>
			{/if}
		</div>
	{:else if pose === "landing" || pose === "quiet"}
		<!-- **the two attachments with no reading to draw** (§7.2, §7.1): an echo
		     that has not landed yet, and a screen that went quiet under the hand.
		     Both are the screen's name, one sentence, and the let-go — and neither is
		     ever the palm's own song, which is what the room drew here before. -->
		<div class="screen bar" data-screen={attached} data-attached="1" data-quiet={pose === "quiet" ? "1" : ""}>
			<div class="top">
				<span class="nothing">
					<strong>{pose === "quiet" ? QUIET_SAID : LANDING_SAID}</strong>
				</span>
			</div>
			<div class="strip">
				<span class="where" title={on_name}>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={SCREEN} /></svg
					>
					<span>{screen_name}</span>
				</span>
				<button
					class="strip-go detach"
					type="button"
					on:click={() => (pose === "quiet" ? let_go_here() : hold.leave())}
					aria-label={pose === "quiet" && $bar.palm
						? "Let go and play here"
						: `Detach from ${on_name}`}
					title={pose === "quiet" && $bar.palm ? "Let go and play here" : `Detach from ${on_name}`}
				>
					<svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"
						aria-hidden="true">
						<path d="M1.6 4.1h7.1v7.8H1.6z" />
						<path d="M7.4 8h6.9" />
						<path d="M11.6 5.3 14.4 8l-2.8 2.7" />
					</svg>
					<!-- **a screen that went quiet is one press from the music that was
					     always this hand's** (§7.1): letting go and playing here is one act,
					     not two — `attach` paused the palm's element and only the let-go that
					     follows can resume it -->
					<span>{pose === "quiet" && $bar.palm ? "Let go and play here" : "Let go"}</span>
				</button>
			</div>
		</div>
	{/if}
	{#if told && pose !== "quiet"}
		<!-- **the one sentence about the relationship** (§7.4): another hand took
		     it, or one is holding it. Never a restatement of the bar — the bar says
		     what is playing, this says who else is in the room. -->
		<p class="told" data-said={told}>{told}</p>
	{/if}
	{#each others as row (row.device)}
		{#if holds_of(row)}
			<div
				class="screen live"
				class:paused={!live_of(row)}
				data-screen={row.device}
				data-live={live_of(row) ? "1" : ""}
			>
				<!-- **the row is the door**: aiming at the screen attaches. A sibling
				     under everything this row draws, exactly as the pill's own door is,
				     so the wave, the words and the clock are all the same press — and
				     its accessible name is where *Attach to Local* is said: a screen
				     whose row already draws every fact it has wears no second mark, and
				     the low-opacity hint that used to sit behind the ink read as **another
				     component appearing** the moment a screen was let go (the owner,
				     2026-11-25). -->
				<button
					class="door"
					type="button"
					on:click={() => hold.take(row.device)}
					aria-label={`Attach to ${name_of(row)}`}
					title={`Attach to ${name_of(row)}`}
				/>
				<div class="top">
					<!-- **the sleeve first** (the owner: *"can't we just pull the
					     cover/image whatever from kurji and reserve a bit of space on the
					     left to actually show that instead of this long ugly name?"*) -->
					{#if pic_of(row)}
						<span class="pic" aria-hidden="true"
							><img src={pic_of(row)} alt="" loading="lazy" /></span
						>
					{/if}
					<span class="what">
					<strong title={title_of_row(row)}>{title_of_row(row)}</strong>
					<span title={line_with_name(row)}>{line_with_name(row)}</span>
				</span>
				<!-- **the row's reading**, at its right end: the clock alone — whose
				     screen this is has joined the faint line with the words (`line_with_name`),
				     where the attached card says it too -->
				<span class="say">
					{#if transport_of(row)}
						<span class="clock">{clock_of(row, now)}</span>
					{/if}
				</span>
					<!-- **the one control** (the owner): a press here is that screen's
					     transport and nothing is claimed or attached. It exists only
					     where it can act (`cue.js::press_of`) — a screen showing a
					     photograph over a stopped room gets none. -->
					{#if press_of(row)}
						<button
							class="go"
							type="button"
							on:click={() => press(row)}
							aria-label={live_of(row) ? "Pause" : "Play"}
							title={live_of(row) ? "Pause" : "Play"}
						>
							{#if live_of(row)}<span class="pause" aria-hidden="true"></span>{:else}
								<span class="play" aria-hidden="true"></span>{/if}
						</button>
					{/if}
				</div>
				<!-- **the wave is the row's floor**: a seeker only where there is
				     something to seek (`cue.js::transport_of`) — a picture over a
				     stopped room is words, and its row says what kind of thing it is
				     (the owner: *"the seeker is still visible even for an unsekable
				     media kind? … does the screen state not say what kind of media it
				     has?"*, 2026-11-27).

				     **The face arrives as ink and is let go as a cut** — the one host
				     in the family that does not play the outro (`@utils/dip`'s own
				     roster: `SoundPill`, `Player`, `VidniTransport` all do). This row is
				     a **keyed `{#each}` item**, and Svelte 4 removes such an item with
				     `outro_and_destroy_block`: the item's DOM stays in the flow until
				     every pending outro inside it ends. `DIP_MS` is 170 ms — **ten
				     frames of a row that no longer exists**, still 86 px tall, under
				     the bar that replaced it. The camera that found it (the owner's
				     17.78 s of home, `#268`): the attach at 6.567 s put every strip
				     below the room **122 px** below where it stood, and let it **93 px**
				     back up at 6.750 s; the wave is the only thing the outro draws, and
				     the row's ink is at full strength in the frames it fades over. A
				     room's row leaving is a *cut*, like the bar's (`{#if}`, which Svelte
				     removes at once) — `apps/talebox/screens.test.js` holds it. -->
				{#if transport_of(row)}
					<span class="wave" aria-hidden="true">
						<Waveform
							pose="strip"
							peaks={peaks_of_row(row)}
							secs={secs_of_row(row)}
							position={at_of(row, now)}
							playing={live_of(row)}
						/>
					</span>
				{/if}
			</div>
		{:else}
			<!-- **a screen holding nothing** is which screen it is and where it
			     rests (§7.5), dimmer, and the whole line is the door: the name leads
			     because the name is the whole of what there is to choose between,
			     and the rest is the quiet tail (the owner: *"this row of screen
			     seems… invisible with just an id and no background?"*) -->
			<button
				class="screen idle"
				type="button"
				data-screen={row.device}
				on:click={() => hold.take(row.device)}
				aria-label={`Attach to ${name_of(row)}`}
				title={`Attach to ${name_of(row)}`}
			>
				<!-- the same door, the same hint (`hint`'s rule: the mark bled off the
				     card's edge, under the ink) -->
				<svg
					class="hint"
					viewBox="0 0 16 16"
					fill="none"
					stroke="currentColor"
					stroke-width="1.4"
					aria-hidden="true"><path d={ATTACH} /></svg
				>
				<span class="where lead" title={name_of(row)}>
					<svg viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"
						><path d={SCREEN} /></svg
					>
					<span>{name_of(row)}</span>
				</span>
				<span class="rest" title={rest_of(row.idle)}>{rest_of(row.idle)}</span>
			</button>
		{/if}
	{/each}
	{#if all && !rows.length}
		<!-- the corner is the *room*, so an empty one says so; home's list is one
		     strip among many and silence is its way of having nothing -->
		<p class="none">No screens yet.</p>
	{/if}
	{#if held}
		<!-- **this device's own sound**, detached — the same object the attached
		     screen wears, with `this hand` on its strip instead of a screen's name.
		     Attached, one sound is one row and the bar is the screen's. The strip's one
		     press is the cast card's door (`toggle_card`), **said in a word** because a
		     row in the room must say what it can do; the pill's own body is that same
		     door, which is the family's rule for every band it stands in
		     (`SoundPill`), so a hand that presses the sound out of habit still lands on
		     the card. -->
		<div class="screen bar own" data-local="1">
			<div class="top">
				<SoundPill
					bar
					cover={$bar.cover}
					src={$bar.src}
					id={$bar.id}
					under={$bar.under}
					playing={$bar.playing}
					position={$bar.position}
					length={$bar.duration}
					refused={$bar.refused}
					prev={true}
					cast={$door$}
					open={$door$}
					on:toggle={bar_toggle}
					on:seek={(e) => bar_seek(e.detail)}
					on:prev={bar_prev}
					on:cast={toggle_card}
					on:open={toggle_card}
				/>
			</div>
		</div>
	{/if}
</div>

<style>
	/* one column under the identity card: the screen this hand is on (or its own
	   sound), then the screens the room has. A row is a card like every surface it
	   stands among — `--background` and a hairline, an 8px corner — because the
	   room hangs off the identity card and reads as the same family of objects. */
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
	/* the bar *is* the row's shape: no second box around the pill, and it wears the
	   row's own surface rather than a raised one (owner, 2026-11-02: a box inside a
	   box) */
	.screen.bar .top {
		padding: 0;
		/* the bar's presses are the pill's (its wave and its glyphs), and the bar is
		   not a door: a hand already on the screen has answered *where to?* */
		pointer-events: auto;
	}
	.screen.bar .top :global(.pill) {
		--pill-fill: none;
		--pill-radius: 0;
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
	/* **the door says it is one** (the owner, 2026-11-28: *"can we add (tastefully)
	   a low opacity attach icon behind a detached screen to show that tapping
	   anywhere in it will attach"*, then *"make that icon be at the top center with
	   the arrow facing up"*): the attach mark, at the card's top centre and far
	   under the ink — a row is a press before it is a list of facts. On the door's
	   own layer, so it is under everything the row draws and is never a control:
	   `pointer-events: none`, and no state of it is a door. */
	/* everything the row draws is ink over the door and falls through to it */
	.wave,
	.what,
	.say {
		position: relative;
		z-index: 1;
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
	   a paused screen is owed a play button, not a name) */
	.screen.paused .wave {
		opacity: 0.45;
	}
	/* the row's one control, above the door — the pill's own bare glyph */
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
	/* **an attached screen is one object**: the bar on top, and the screen's own
	   strip fused to it — square where it meets the bar, rounded on its bottom
	   corners, so the pair reads as *this bar belongs to that screen* (the
	   owner's sketch). The strip is `--background-alt`: the bar is the surface and
	   the strip is what the surface is *on*. */
	.strip {
		display: flex;
		align-items: center;
		gap: 0.45em;
		min-width: 0;
		padding: 0.2em 0.45em;
		border-top: 1px solid var(--border);
		background: var(--background-alt);
	}
	.strip .where {
		flex: 0 1 auto;
		max-width: 60%;
		opacity: 0.85;
	}
	/* the sentence the screen owes the hand: an act on its way, or a refusal */
	.aside {
		min-width: 0;
		font-size: 0.72em;
		opacity: 0.75;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	/* **the strip's one press**, at its right end where a thumb's release is: the
	   let-go for a screen (`.detach`), the cast card for this hand's own sound
	   (`.cast`). Both are a drawn mark and a word — a bare glyph at the end of a
	   strip is a guess, and the owner's report was a row that did not say what it
	   could do. */
	.strip-go {
		position: relative;
		z-index: 2;
		flex: 0 0 auto;
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: 0.3em;
		padding: 0.15em 0.3em;
		border: 0;
		border-radius: 0.4em;
		background: none;
		color: inherit;
		font: inherit;
		font-size: 0.74em;
		opacity: 0.8;
		cursor: pointer;
	}
	/* **the let-go's thumb, not the row's height** (the owner, 2026-11-28: *"make
	   this let go button less hard to tap without making the row bigger"*): the
	   visible box does not move or grow — the press grows around it with a
	   pseudo-element, up through the strip's padding to the seam (where the bar's
	   wave has already ended, so no seek is taken) and left over the strip's quiet
	   end, where nothing else is pressable. Same row, same line, a thumb's target
	   instead of a glyph's. */
	.strip-go::after {
		content: "";
		position: absolute;
		inset: -0.7em -0.45em -0.1em -1.1em;
	}
	.strip-go svg {
		flex: 0 0 auto;
		width: 1.05em;
		height: 1.05em;
		/* the mark takes its ink from the button, never a colour of its own */
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.strip-go span {
		white-space: nowrap;
	}
	.strip-go:hover,
	.strip-go:focus-visible {
		opacity: 1;
		background: color-mix(in srgb, var(--text-main) 8%, transparent);
	}
	.strip-go:focus-visible {
		outline: 2px solid currentColor;
		outline-offset: 1px;
	}
	/* **a bar holding nothing** (a screen at its gear) says the one thing it has
	   left: where it rests. No clock, no wave, no transport — a control that
	   cannot act is not a control. */
	.screen .nothing {
		display: flex;
		align-items: center;
		min-height: 44px;
		padding: 0.3em 0.45em;
		font-size: 0.82em;
		opacity: 0.7;
	}
	.screen.bar .nothing {
		padding: 0.65em 0.6em;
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
	.play {
		width: 0;
		height: 0;
		border-left: 0.6em solid currentColor;
		border-top: 0.38em solid transparent;
		border-bottom: 0.38em solid transparent;
		margin-left: 0.14em;
	}
	.pause {
		width: 0.52em;
		height: 0.68em;
		border-left: 0.19em solid currentColor;
		border-right: 0.19em solid currentColor;
	}
	/* **a screen holding nothing** is a row of its own: the name leading (it is the
	   whole of what there is to choose between), where it rests as the tail — and
	   *still a row*, because a door nobody can see is the one thing a door may not
	   be (the owner: *"this row of screen seems… invisible with just an id and no
	   background?"*). The surface is the row's and only the ink is quiet: a dimmed
	   *fill* is what made a quiet screen look like a faded box. */
	.screen.idle {
		flex-direction: row;
		align-items: center;
		gap: 0.5em;
		min-height: 44px;
		padding: 0.35em 0.5em;
		font: inherit;
		text-align: left;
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
	.screen.idle .where.lead {
		flex: 1 1 auto;
		font-size: 0.82em;
		opacity: 0.95;
	}
	/* where it rests is the tail, and the tail is what gives way */
	.screen.idle .rest {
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
</style>
