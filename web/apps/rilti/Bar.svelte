<script>
	/**
	 * **The bar** — the room's one player strip (`docs/ui/rilti.md` §12).
	 *
	 * **One row, and it does not expand.** The sleeve, the name over one faint
	 * line, the two numbers riding the peaks' band, the door to a screen, and the
	 * transport — one glyph per act, every one of them able to act. **The panel the
	 * bar used to open into was retired by the owner** (2026-12-03): it is not a
	 * state this component has, so there is no second surface to keep in step, and
	 * nothing to hide the page's corner door for. A press on the sleeve or the
	 * words goes to the album's own page instead (`on_open`): the row is a row, and
	 * the two doors it can reach (`on_open`, `on_door`) are the page's.
	 *
	 * **This file no longer draws the row** (`docs/ui/rilti.dedup.md` §3, the owner's
	 * *bar too*): the sleeve and its two words, the five presses and the band are
	 * `ScreenRow`'s `bar` shape — a third drawing of the one card is the disease.
	 * What is here is the **fold** (the three truths below, and the bar's own
	 * numbers), the measured wrapper (`.now`, `bind:clientHeight`, `--bar-tint`) and
	 * the **verbs** the row reports (`bar_press`, `go`, `door_press`, `take_down`,
	 * `scrub_seek`/`scrub_end`, `open_press`). The drawing cannot drift from the
	 * room's because there is only one.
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
	 *   picture, and the page's own doors (`on_open`, `on_door`).
	 *
	 * It is the page's own `$queue$`, `$sound` and the room's `$bar`, and its own
	 * `photo` of the door (`@stores/screen_door`): the attach press here and the
	 * corner's pills give back the same claim.
	 */
	import { sound, resume } from "@stores/sound";
	import { facts_of } from "@stores/facts";
	import { peaks_of } from "@stores/peaks";
	import { bar_prev, bar_seek, bar_skip, bar_toggle, cast, let_go_here, screens$ } from "@stores/screens";
	import { bar_state, next_meant, prev_meant } from "@stores/press";
	import {
		attached$,
		item_of,
		next,
		place_of,
		previous,
		queue$,
		step,
		track_of,
		waiting_of,
	} from "@stores/queue";
	import { bar$ as bar, on_bar_of } from "@stores/bar";
	import { POSTER_Q, VIDEO_POSTER_Q, same_cover, time_readout } from "@utils/media";
	import { session_key } from "../talebox/session.js";
	import { chunk_owned } from "../talebox/stage.js";
	import {
		act_channel,
		attach_row,
		claim_said,
		pending_said,
		strip_of_bar,
		words_of,
	} from "../talebox/cue.js";
	/** **the row draws every glyph, both words and the band** — `ScreenRow`'s
	 *  `bar` shape (`docs/ui/rilti.dedup.md` §3, the owner's *bar too*): this file
	 *  keeps the fold and the verbs, and hands over no markup. */
	import ScreenRow from "../talebox/ScreenRow.svelte";
	/** **the strip's shape is assembled, not hand-written** — every field the row
	 *  reads has a builder with an empty word, so a fact this page forgets is a
	 *  decision in `rows.js`, never the literal `undefined` on the glass. */
	import { row_of_bar } from "../talebox/rows.js";

	/** the bar's own height, in px — the corner door (`ScreenDoor`) sits above it */
	export let bar_h = 0;
	/** **the bar is on screen** (§7 C6) — the room's own `on_bar`, bound up to the
	 *  page so the corner's floating pills can stand down: while the bar is up it
	 *  already carries the same door (`.attach` below), and *"when rilti doesn't
	 *  have its player out"* is the owner's condition, not a second rule. */
	export let on_air = false;
	/** **The bar's own door row** (`cue.js::attach_row`), bound up to the page
	 *  (audit row 3). Since the owner's 2026-12-03 word it is drawn for **any**
	 *  screen, playing or not, and its `card` act (more than one screen) is not a
	 *  reason to hide it but the question itself: the press asks the page's
	 *  chooser (`on_door`, `@comps/ScreenDoor`'s list). */
	export let door = null;
	/** **The question handed up** — the page's chooser (`@comps/ScreenDoor`'s
	 *  `ask`) owns the list of screens; the bar has room for one glyph. */
	export let on_door = () => {};
	/** the page's hold on a screen (`@stores/screen_door`) — the same one the
	 *  corner's pills take, so there is never a second claim */
	export let hold;
	/** **A press on the sleeve or the words** — the page's own drill, handed in
	 *  as a callback so this bar never decides where a page goes (the owner,
	 *  2026-11-24: *the album cover/artist name area can become tappable to
	 *  navigate to the album*). `null` where there is nothing to open. */
	export let on_open = null;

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
	/** **the bar's two words** — `cue.js::words_of`'s one ladder, the same one the
	 *  room's head and rows and the sound pill draw, so this player cannot name a
	 *  record another way. The bar hands the door the facts it alone has — the
	 *  hand's own **queue entry** for the record (the page's tag, and the record's
	 *  `album · artist` when nothing else is up), the hand's **element**, and the
	 *  facts door's name for a record neither can name — and never joins or
	 *  orders them itself. */
	$: words = on_bar
		? words_of({
				bar: $bar,
				entry: on_bar.local,
				sound: $sound,
				name: named,
				pose: $bar.pose,
			})
		: { strong: "", faint: "" };
	/** **The title the bar says** — the door's strong word: the page's own tag for
	 *  the record (`on_bar.local.title`), then the room's word, then — only for a
	 *  record the page cannot name — the box's file name (`facts_of`), and the kind
	 *  word for a record nothing can name. **A record id is never a name**
	 *  (`docs/vidni.md` §7.13): the door reads every rung through `as_named`. */
	$: on_name = words.strong;
	/** **A screen that hears nothing has no transport to lend** (§7.1): `landing`
	 *  and `quiet` are rows about a screen, and a press at them would be a press
	 *  into the void — the reason rilti used to draw a live bar over a dead
	 *  television and write into it. */
	$: live = pose === "own" || (!!strip && strip.transport);

	/** **The line under the title** — the door's faint word (§12.1): the other
	 *  channel's phrase while one stands (`a picture over the music`, a film's
	 *  `the music, paused`), and the loud channel's own provenance when nothing
	 *  else is up (`album · artist`) — **shown, not named** (Q10): a still's
	 *  uploaded file name is never drawn, and while it stands the album·artist
	 *  yields to the phrase (the sleeve keeps the fact). The place is not on this
	 *  line (§3.9): `.at` draws it once.
	 *
	 *  **A record queued from another album says that album's name** (§7 C12):
	 *  the queue entry carries its own `artist`/`album` (`menu.js::queued`, the
	 *  track menu's *Play next*), so a hand that put *Venus* after *Night Ferry*
	 *  reads *ARTPOP · Lady Gaga* under it — the album the record is from, never
	 *  the one that ran out. **A screen with no reading is one sentence**
	 *  (`quiet`, `landing`), and the door draws that too: this bar never spells
	 *  `waiting for the screen…` or `The screen went quiet.` itself. */
	$: album_line = words.faint;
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
	 *  is words, not seconds. Both roads floor the second
	 *  (`@utils/media::played_pretty`): the strip's is `cue.js::clock_of`'s, and
	 *  this hand's own is `time_readout`'s, so a bar and a pill never read a
	 *  second apart. */
	$: shown_at = strip
		? { position: strip.position, duration: strip.duration }
		: pose === "own"
			? { position: $sound.position, duration: $sound.duration }
			: { position: 0, duration: 0 };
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
	/** **The room this bar is playing on, said by name** (the owner, 2026-12-03:
	 *  *Playing on <screen name> IF the screen has a name, not an id with small
	 *  letters*). `@stores/bar`'s `attach$` falls back to the device id
	 *  (`row?.name || row?.device`), so the id is filtered out here: a screen
	 *  nobody named gets no sentence rather than a machine word. */
	$: playing_on = (() => {
		const device = String($attached$ ?? "");
		if (!device) return "";
		const named = String(
			($screens$ ?? []).find((one) => String(one?.device) === device)?.name ||
				$bar.name ||
				"",
		);
		return named && named !== device ? `Playing on ${named}` : "";
	})();
	function door_press() {
		if (!door_row) return;
		// **more than one screen is a question, not a silence** (the owner,
		// 2026-12-03: *if there's more than one screen … it should always ask the
		// caster component to see where to attach to*): the page owns that list
		// (`@comps/ScreenDoor`'s `ask`), so the bar hands the question up.
		if (door_row.act === "card") return on_door();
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

	/** **The presentation's one act** (§12.13 Q9, §12.4.2): the `✕` takes what is
	 *  up on the screen down, and it exists only where `strip.faint.act` says a
	 *  dismiss can act (`cue.js::dismissable_of`'s rule) — a pinned picture wears
	 *  no dead press. The title is the fold's (`Take the picture down`), never a
	 *  second wording here. */
	function take_down() {
		if (!strip?.faint?.act || !$bar.device) return;
		cast($bar.device, "dismiss").catch(() => {});
	}

	/** **`own` is the bar's own queue** — a screen's bar is the room's (§7.2), and a
	 *  record played on its own has no queue: the two questions below (the peaks'
	 *  fallback, and which page the sleeve opens) are only answerable while the
	 *  element really is on this hand's queue. */
	$: own = on_queue && pose === "own";
	/** **Is the bar on screen?** The page's corner (`Index.svelte`) asks this —
	 *  one bar, one door: the floating pill is drawn only while the bar is not
	 *  (`§3.9`, §7 C6). */
	$: on_air = !!on_bar;
	/** …and the same reading the corner needs to know whether the door it stands
	 *  in for exists (audit row 3). */
	$: door = door_row;
	/** **The wave follows the bar's record, not this hand's queue** — the bug
	 *  the owner caught on a cast (2026-12-03: *why does our player have no peaks
	 *  when attached and playing a song?*): the ask was `queue_item.id`, and
	 *  while a hand is attached its own queue is **untouched** (`@stores/queue::
	 *  begin_at`: the start is the screen's, not the palm's), so `own` is false
	 *  and the item is `null` — no ask, a hairline. `on_bar.id` is the record the
	 *  room is on (`@stores/bar::on_bar_of`, which is also the bar's
	 *  `data-track`), the bed's own item when the bed is a list (§7.2), so the
	 *  peaks are the song the bar is drawing whether the element is this hand's
	 *  or a screen's. The hand's queue item stays as the fallback for a page that
	 *  has not bound the bar yet. */
	$: queue_item = own && current ? item_of($queue$, current) : null;
	/** **The bar wears the sleeve's own hue** (the owner, 2026-11-24: *make the
	 *  player's background hue a representative colour from the cover, with
	 *  fading*): the cover is drawn into an 8×8 canvas, the opaque pixels are
	 *  averaged, and the average's hue fades down the bar into the page's own
	 *  ground (`--bar-tint` is the hue alone, so the CSS owns the ink and the
	 *  fade). A cover from another origin taints the canvas and a refusal is not
	 *  a failure: no hue, and the bar is the plain ground it always was.
	 *
	 *  **Two bugs, both of which kept this from ever working** (the owner,
	 *  2026-12-03: *fix hue on player background from cover thumb image once and
	 *  for all… its never worked properly*):
	 *
	 *  - the stale guard compared the remembered **id** (`tint_for = cover`) with
	 *    the sampler's **path** (`src`) — they can never be equal, so every
	 *    sample returned before the hue was computed and `--bar-tint` stayed
	 *    empty for the bar's whole life;
	 *  - the hue was the **HSL** angle of the averaged RGB while `--bar-tint` is
	 *    spent as an **OKLCH** hue (`oklch(0.55 0.08 var(--bar-tint) / …)`) —
	 *    different scales (a yellow sleeve's 60° is orange in OKLCH, a warm
	 *    orange's 30° is red), so even a sample that landed would wear the wrong
	 *    colour. The pixels are averaged in **Oklab** now: two chroma vectors,
	 *    their own angle is the number the CSS wants.
	 *
	 *  …and the empty value: `style:--bar-tint={tint}` with a `""` tint defines
	 *  the property as *empty*, and `var(--bar-tint, 250)` then substitutes
	 *  nothing — the whole `background` became invalid at computed-value time
	 *  and the bar lost its ground. The inline is written only when there is a
	 *  hue now (`tint || null`), so the fallback is the fallback.
	 */
	let tint = "";
	/** the sleeve URL the wash was last sampled **for** — a picture's identity, the
	 *  same one `Cover.svelte` draws (`@utils/media::same_cover`) */
	let tint_for = "";
	/** **the URL a sleeve is fetched from** — `Cover.svelte`'s own join, by the raw
	 *  same-origin path: the loopback origin (`media_url`) is another origin, and a
	 *  canvas over it is tainted and can read nothing */
	const tint_url = (id) =>
		!id
			? ""
			: /^([a-z][\w+.-]*:|\/)/i.test(id)
				? id
				: `/kurji/kurji/${id}?${cover_kind === "video" ? VIDEO_POSTER_Q : POSTER_Q}`;
	/** sRGB channel (0–255) → linear light */
	const lin = (v) => {
		const s = v / 255;
		return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
	};
	/** linear sRGB → Oklab's two chroma axes (Ottosson's matrices) */
	function chroma_of(r, g, b) {
		const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
		const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
		const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
		return [
			1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
			0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
		];
	}
	function sample_tint(id) {
		if (!id || typeof document === "undefined") return;
		// `cover` is a **record's id**, not a URL (`Cover.svelte` builds the sleeve
		// from it), so the sampler asks the same door by the same URL
		const src = tint_url(id);
		// the URL this sample is *for*: the stale guard compares like with like
		const want = src;
		const img = new Image();
		img.crossOrigin = "anonymous";
		img.onload = () => {
			try {
				const n = 8;
				const cv = document.createElement("canvas");
				cv.width = n;
				cv.height = n;
				const cx = cv.getContext("2d", { willReadFrequently: true });
				if (!cx) return;
				cx.drawImage(img, 0, 0, n, n);
				const d = cx.getImageData(0, 0, n, n).data;
				let a = 0,
					b = 0,
					seen = 0;
				for (let i = 0; i < d.length; i += 4) {
					if (d[i + 3] < 40) continue;
					const [A, B] = chroma_of(lin(d[i]), lin(d[i + 1]), lin(d[i + 2]));
					a += A;
					b += B;
					seen++;
				}
				if (!seen || tint_for !== want) return;
				a /= seen;
				b /= seen;
				// a grey sleeve has no hue to lend: the bar gives the fallback back
				if (Math.hypot(a, b) < 0.015) {
					tint = "";
					return;
				}
				// **the average's own angle, in OKLCH degrees** — the one number the
				// ink does not own: the CSS decides how much of it the bar wears
				tint = String(Math.round(((Math.atan2(b, a) * 180) / Math.PI + 360) % 360));
			} catch {
				/* a tainted canvas is no tint, not a failure */
				if (tint_for === want) tint = "";
			}
		};
		img.onerror = () => {
			if (tint_for === want) tint = "";
		};
		img.src = src;
	}
	// **a same picture keeps the wash** (the owner, 2026-12-06: *"cover doesn't fade
	// in/out if it's the same cover"*): the hue is a fact about the sleeve, and the
	// URL is the sleeve's identity (`@utils/media::same_cover`). A **different**
	// sleeve is sampled while the old hue is still worn — the `.now` transition fades
	// one into the next — so the bar never snaps through the fallback between two
	// pictures, and a sleeve that lends no hue gives it back where the sample lands.
	$: if (!same_cover(tint_url(cover), tint_for)) {
		tint_for = tint_url(cover);
		if (cover) sample_tint(cover);
		else tint = "";
	}


	/** **The sleeve and the name are a door in both states** — the owner,
	 *  2026-12-03: *detached the album/title is tappable and attached it isn't…
	 *  fix that both should be tappable*. The key is the bar's own: this hand's
	 *  queue while the bar is its, else the room's session — `queue_key` above
	 *  already spells both (`strip.session` is `kind:key`), and `Index.svelte`'s
	 *  `bar_open` is the one reader that turns a key into a page (an album's, or
	 *  a list's own). Where it goes is still the page's call, handed in as
	 *  `on_open`; a record streamed alone and a film have no key, and the box
	 *  stays a `span` there. */
	$: open_at = own ? ($queue$?.key ?? "") : session_open_of(queue_key);
	$: open_say = on_open && open_at
		? `Go to ${
				own
					? $queue$?.title || "the album"
					: session_open_kind(queue_key) === "playlist"
						? "the list"
						: "the album"
			}`
		: "";
	function open_press() {
		if (!open_at) return;
		on_open(open_at);
	}
	/** a session's `kind:key` → the key alone, and its kind: the spelling is
	 *  `apps/talebox/session.js::session_key`'s, never a second one */
	const session_open_of = (session) => {
		const text = String(session ?? "");
		const at = text.indexOf(":");
		return at < 0 ? "" : text.slice(at + 1);
	};
	const session_open_kind = (session) => String(session ?? "").split(":")[0];

	/** **The wave's numbers** — `@stores/peaks` answers one ask per record for the
	 *  whole page session, so the bar and a note's strip cost the same ask. `null`
	 *  is an answer, not a wait: the drawing falls back to a hairline.
	 *
	 *  The clock the wave measures *is* the payload's length when it has one
	 *  (`face.secs`), the element's otherwise — the family pill's own rule — so the
	 *  head and the ends of the wave agree before the element has measured
	 *  anything. */
	let face = null;
	let face_for = "";
	$: {
		const want = on_bar?.id || queue_item?.id || "";
		if (want && want !== face_for) {
			face_for = want;
			// **a `null` here is not a blink**: the drawing holds the face it is on across
			// the gap and morphs to the next payload (`@comps/Waveform`'s `HOLD_MS`)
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

	/** **Scrubbing the strip is a press** (`@stores/press::press_act`'s `seek`, the
	 *  same fold the room's arrows use): this hand's element when the bar is its
	 *  own, **an act at the screen when the bar is the screen's**. The rewrite's
	 *  `own && seek(...)` gate was the bug the owner kept hearing
	 *  (2026-12-03: *that scrubber/peaks in a strip … not moving in subsecond
	 *  increments*): dragging the peaks of a *cast* bar dropped every seek on the
	 *  floor, and the wave only moved when the screen's own echo landed — one
	 *  second at a time. **A drag is not sixty writes**: one act per 90 ms, and the
	 *  last position always lands (the wave says `scrub` false when the finger
	 *  lifts). */
	let scrub_at = 0;
	let scrub_want = null;
	function scrub_seek(seconds) {
		scrub_want = Math.max(0, Number(seconds) || 0);
		// this hand's element is local: every move is free, and the wave must sit
		// under the finger
		if (own) return bar_seek(scrub_want);
		const now = Date.now();
		if (now - scrub_at < 90) return;
		scrub_at = now;
		bar_seek(scrub_want);
	}
	function scrub_end(active) {
		if (active || scrub_want == null) return;
		bar_seek(scrub_want);
		scrub_want = null;
	}

	/** **The sound's failure line, whole** (`docs/ui/rilti.md` §5.3, §7 C18): the
	 *  bar's faint line, in the tone the refusal wears, never a suffix inside the
	 *  album line. */
	const STOPPED_SAID = "The sound stopped — the box isn't answering.";
	/** **The bar's row, folded once** — every fact the drawing needs, in
	 *  `ScreenRow`'s `bar` words, so this page hands over data and never markup.
	 *  Each field is one of the folds above; nothing here decides anything new. */
	$: row = row_of_bar({
		// the one press: where the sleeve and its words go ("" keeps them a span)
		open: open_say,
		sleeve: cover,
		sleeve_kind: cover_kind,
		title: on_name,
		// the two lines: an act on its way on the loud one, one sentence on the faint
		act: loud_said,
		said: line_said,
		tone: line_tone,
		line: album_line,
		stopped: $sound.error ? STOPPED_SAID : "",
		// the door and the five presses
		door: door_say,
		door_on: door_row?.act === "detach",
		prev: live && !no_prev,
		toggle: live,
		skip: live && !no_next,
		// **the two ends say what they do to this medium** (§7.3): a film steps ±10 s,
		// a list steps an item, and the names are the lane's own (never one word for
		// two different presses)
		prev_say: $bar.film ? "Back 10 seconds" : "Previous track",
		skip_say: $bar.film ? "Forward 10 seconds" : "Next track",
		take: strip?.faint?.act ?? "",
		// the band: the wave, the readout riding it, and *Playing on <screen>*
		wave: { peaks: face?.peaks ?? null, secs: wave_secs, position: shown_at.position, playing },
		readout: live && (strip ? strip.transport : true) ? clock : "",
		place,
		say: playing_on,
		own,
	});
</script>

{#if on_bar}
	<!-- The bar's own numbers, as hooks: the pixels lane (`web/e2e/pixels/rilti.mjs`)
	     asserts the bar against the shell's one sound store, and a picture of a bar
	     cannot say which track it is on, where in it the element is, or that
	     `$sound.playing` is true. `data-position`/`data-duration` are the *track's*
	     clock in whole seconds — **floored exactly as the words are**
	     (`@utils/media::played_pretty`), so a hook and the clock it stands under
	     cannot read a second apart — and `data-place` is the album's place
	     (`2 of 9`): two different numbers, the whole of the owner's report.
	     While a cast stands these are the **echo's** numbers, not the element's,
	     and a record played on its own has no queue to number — so
	     `data-index`/`data-tracks` are `0`, `data-album` and `data-place` are
	     `""`, and `data-track` is that record's own id. -->
	<div
		class="now"
		bind:clientHeight={bar_h}
		style:--bar-tint={tint || null}
		data-playing={playing}
		data-track={on_bar.id}
		data-index={in_queue}
		data-tracks={of_queue}
		data-album={queue_key}
		data-position={Math.floor(shown_at.position)}
		data-duration={Math.floor(shown_at.duration)}
		data-place={place}
	>
		<!-- **The row is `ScreenRow`'s** (`docs/ui/rilti.dedup.md` §3; the owner,
		     2026-12-03, on the audit's advice to leave this file alone: *bar too*).
		     What stays here is the bar's own surface: the measured wrapper
		     (`bind:clientHeight`), the sleeve's tint and every `data-*` hook the
		     pixels lane reads. What left is the drawing — the sleeve and its two
		     words, the five presses, the band — because a third drawing of the same
		     card is the disease, not a redesign. The verbs are still this page's
		     (`bar_press`, `go`, `door_press`, `take_down`, `scrub_seek`/`scrub_end`,
		     `open_press`): the row reports, this page decides. -->
		<ScreenRow
			shape="bar"
			row={row}
			on:open={open_press}
			on:door={door_press}
			on:prev={() => go(-1)}
			on:toggle={bar_press}
			on:skip={() => go(1)}
			on:take={take_down}
			on:seek={(e) => scrub_seek(e.detail)}
			on:scrub={(e) => scrub_end(e.detail)}
		/>
	</div>
{/if}

<style>
	/* ── the now bar: the surface, not the row ───────────────────────────── */

	/* It does not float in the column and it does not scroll away: the page
	   scrolls, the strip stays at the island's bottom edge. **It wears the
	   sleeve's own hue** (the owner, 2026-11-24): `--bar-tint` is one number
	   sampled from the cover, spent as a wash that gives the page's own ground
	   back before the words start, so the ink is always the ink.

	   **The drawing is `ScreenRow`'s** (`bar` shape): the band, the presses and the
	   readout are one card's, the same component the room's rows come from. This is
	   only the measured, tinted surface they hang on. */
	/* **the wash fades from one sleeve to the next** (the owner's rule for a track
	   change: a cover that is the same is not a new drawing, and one that is not
	   should cross rather than snap). `--bar-tint` is registered so the browser can
	   interpolate the one number a sleeve lends — `Bar.svelte` writes it inline from
	   the sampler; an engine without `@property` cuts, which is the old behaviour. */
	@property --bar-tint {
		syntax: "<number>";
		inherits: false;
		initial-value: 250;
	}
	.now {
		position: relative;
		display: flex;
		flex: none;
		flex-direction: column;
		box-sizing: border-box;
		padding-bottom: env(safe-area-inset-bottom, 0px);
		transition: --bar-tint 420ms ease;
		background:
			linear-gradient(
				to bottom,
				oklch(0.55 0.08 var(--bar-tint, 250) / 0.55),
				var(--background) 78%
			),
			var(--background);
	}
</style>
