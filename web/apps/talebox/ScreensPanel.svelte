<script>
	/**
	 * **The screens** (`docs/vidni.md` §7.1–§7.5, §7.13) — **the control for every
	 * screen the box lists, active or inactive**, in two densities and one state.
	 *
	 * This was `Cast.svelte`, the card a hand opened in the machine's corner to
	 * answer *where do I cast to?*. The owner asked for the control, not the
	 * question: the same component is the shell's popup (`mode="popup"`, the
	 * `.corner-stack` card the sound slot opens) **and** an inline panel an
	 * account page can mount with one line — `mode="panel"` — where there is room
	 * for the whole truth per screen and for every press.
	 *
	 * **One state, two densities.** The state is one list: `$screens$` — the
	 * box's freshness window — with the screen this hand is on kept as a row even
	 * after its echo aged out (`docs/vidni.md` §7.1), the row this panel picked
	 * last first. The rows and the presses are the same in both modes; the
	 * density only decides how much is drawn beside each row and how many presses
	 * are folded behind the row's one quiet `More…`:
	 *
	 * - **popup** — the card: a screen holding something is its name, its state,
	 *   its home and who holds it, plus the transport a hand reaches for without
	 *   attaching; the screen this hand is on keeps the strip the bar draws and
	 *   the full control that used to be the card's detail view. Its rare acts
	 *   (`Take it with me`, `Release to its home`, `Detach`) sit behind `More…`
	 *   (§7.13's row 3).
	 * - **panel** — inline: the same rows with the *whole* truth beside each —
	 *   what it is called, what it is showing, its state, its clock, its place,
	 *   what is up over the bed, why nothing played, its home, who holds it, how
	 *   old its last word is — and every press a row has, inline, for every
	 *   screen rather than only for the one this hand is on.
	 *
	 * **Inactive means *up and holding nothing*, and that is said here because
	 * the box has no device directory.** `Chunk::Stages` lists the rows inside
	 * `STAGE_FRESH_MS` only (`slepau/chunk/src/db/cue.rs::Cues::up`),
	 * `stage/{device}` needs the id, and the durable `devices` table of #290 — the
	 * screen's `name` and `idle` — has no socket resource. So a screen that is
	 * *off* has no name this page may draw: the one page-local list
	 * (`apps/auth/roster.js`, this browser's paired screens) is a hand's receipt,
	 * not the box's knowledge, and is not read here. What the panel can draw is
	 * every screen that is up, dimmer when it holds nothing (`cue.js::holds_of`)
	 * — which is the house's own word for idle (`Screens.svelte`).
	 *
	 * **Never an id on the glass** (§7.13): every word a row draws is a fold's —
	 * the record's resolved name (`screens_list.js::row_words`), the state sentence
	 * (`cue_said.js::shown_said`/`present_said_of`), the home
	 * (`cue_said.js::home_said_of`) — and the screen's name is the one a hand gave
	 * it (`row.name`); a device id stays the row's key and its door's
	 * `aria-label`/`title`, and the one prompt's prefill (§7.4: *prefilled with the
	 * device id*). A title equal to the screen's own name or device is not a title
	 * and is not drawn (`@stores/bar`'s loud name falls back to it).
	 *
	 * **Its facts, and where each comes from** (§7.13's one-owner rule): the
	 * roster's row and its resolved words (`screens_list.js::row_words`) for every
	 * screen, `@stores/bar` (`cue.js::strip_of_bar`) for the screen this hand is
	 * on — the same strip the sound slot draws — and `@stores/screens`' claim for
	 * the two questions the bar does not answer: the act in flight
	 * (`claim.pending`) and the session a `Take it with me` would adopt. Who else
	 * holds a screen is `@stores/screens::holders$`, watched for exactly the rows
	 * on screen (`watch_holders`).
	 *
	 * **The mount for the account page** (`apps/auth/Account.svelte`, not this
	 * branch — another one owns that file): a `<section class="strip fc">` of its
	 * own, beside *Screen* (this device's pose) and before *Your system*, with one
	 * line:
	 *
	 *     <ScreensPanel mode="panel" />
	 *
	 * and `import ScreensPanel from "../talebox/ScreensPanel.svelte";`. The
	 * section's `<h2>` is `Screens` — the room's screens, plural, against the
	 * device's own pose above it.
	 */
	import { onDestroy, onMount } from "svelte";
	// the stores' own read, for the subscriptions below: they run before the update
	// that would refresh this render's derived values (`up_now` says why)
	import { get } from "svelte/store";
	import { sound } from "@stores/sound";
	import { pose$ } from "@stores/pose";
	import { attached$, queue$ } from "@stores/queue";
	import { bar$ as bar } from "@stores/bar";
	import {
		cast,
		claimed$,
		detach,
		drop_nomination,
		holders$,
		me,
		nominate,
		nomination$,
		present_step,
		refresh_screens,
		screens$,
		take_with_me,
		watch_holders,
	} from "@stores/screens";
	import { screen_door, marks_of } from "@stores/screen_door";
	import { hand_over } from "@stores/hand";
	import { cast_of } from "./stage.js";
	import {
		active_of,
		age_said_of,
		bed_of,
		claim_said,
		clock,
		control_of,
		dismissable_of,
		error_said_of,
		holds_of,
		home_said_of,
		listed,
		over_said_of,
		present_said_of,
		press_of,
		press_of_row,
		rest_of,
		screen_at,
		shown_said,
		strip_of_bar,
	} from "./cue.js";
	import { row_words } from "./screens_list.js";
	import { session_of } from "./session.js";
	import { ask$, card$, close_card, last_screen$, open_card } from "./cast.js";
	import ScreenRow from "./ScreenRow.svelte";

	/** **How much is drawn beside each row** — `popup` (the card) or `panel`
	 *  (inline). The rows and the presses are the same; only the facts and the
	 *  folding differ. */
	export let mode = "popup";

	/** The screen this panel picked last — the ask's target (`cast_asked`) and
	 *  the row shown first. The *attachment* is `$attached$`, read per row: a
	 *  screen this hand is on is `here` whether or not it was the last pick. */
	let device = "";
	/** **The panel's hold on a screen** (`@stores/screen_door`): a pick claims and
	 *  attaches, and a let-go gives the claim back — the one owner of that pair. */
	const hold = screen_door();
	/** The sentence the hand is owed (a refusal, a takeover), and a write's latch. */
	let said = "";
	let busy = false;
	/** **The one-time name prompt** (§7.4's first half): shown when a hand first
	 *  picks a screen that has no name yet, defaulted to its device id. */
	let naming = false;
	let name_in = "";
	/** the page's own clock: a row between samples is arithmetic, not a frame */
	let now = Date.now();
	let tick = null;
	/** one row's words per device — `row_words` asks a list's owner once */
	let written = {};
	/** the row each device's words were asked of, so a re-render asks nothing twice */
	const asked = {};

	/** the screen this panel's own hold claimed — released when the attachment
	 *  ends by another surface's press (`Screens.svelte`'s rule, §7.2) */
	let claimed_for = "";

	/** the fold `up` states: the panel is always up, the card only as a hand */
	// Declared with its first value so a subscription created below — which runs once
	// at init, *before* the first update pass — reads the real mode instead of
	// `undefined`. `up_now` is exactly what those callbacks ask.
	let popup = mode !== "panel";
	$: popup = mode !== "panel";
	$: hand = $pose$ === "hand";
	$: held = !!$sound.src;
	/** **the screen this hand is on** — the attachment itself, never the last pick */
	$: on = String($attached$ ?? "");
	$: up = !popup || (hand && $card$);
	$: roster = ($screens$ ?? []).filter((row) => row?.device);
	/** **The claim about *this* screen** — `claimed$` is one slot for every open
	 *  reading (`@stores/screens::claim`), so a room's other screen is never read
	 *  as a fact about the one this hand is on (§7.1, §7.4) */
	$: claim = $claimed$ && String($claimed$.device ?? "") === on ? $claimed$ : null;
	/** **is the card drawn right now** — the fold `up` states, asked of the stores
	 *  instead of this render: a subscription runs *before* the update that would
	 *  refresh the derived value, so it must not read `up` itself. */
	const up_now = () => !popup || (get(pose$) === "hand" && get(card$));
	/** **Whoever draws the strip holds the claim** (§7.2): the row this hand is on
	 *  is the bar's, so a drawn panel takes the claim when the attachment lands and
	 *  gives it back when another surface lets go or the panel goes away — the
	 *  same edges `Screens.svelte` keeps.
	 *
	 *  **As a subscription, not a `$:`** (the rule the ask taught this file): these
	 *  are *writes* (`hold.take` claims and attaches), and a store written inside a
	 *  component's own update pass is invisible to that component — `svelte`'s
	 *  `update()` drops the dirty array right after `$$.update()` runs, so `$claimed$`
	 *  raised here died with it and the strip's claim was a cycle stale. */
	const hold_claim = () => {
		const here = String(get(attached$) ?? "");
		if (!up_now()) {
			if (claimed_for) {
				claimed_for = "";
				hold.let_go();
			}
			return;
		}
		if (here && here !== claimed_for) {
			claimed_for = here;
			hold.take(here);
		} else if (!here && claimed_for) {
			claimed_for = "";
			hold.let_go();
		}
	};
	/** the bar's strip — the same derivation the sound slot draws (§7.13) */
	$: strip = strip_of_bar($bar);
	/** **every screen, the one this panel picked first** — the row a thumb just
	 *  pressed stays on top, and the screen this hand is on keeps a row even after
	 *  its echo aged out (the old card's landing/quiet states, §7.1). */
	$: drawn = (() => {
		const rows = roster.slice();
		if (on && !rows.some((row) => String(row.device) === on))
			rows.push({ device: on, ...(claim?.stage ?? {}) });
		// the screen this hand is on leads; else the row this panel picked last
		const first = on || device;
		const at = rows.findIndex((row) => String(row.device) === first);
		return at > 0 ? [rows[at], ...rows.slice(0, at), ...rows.slice(at + 1)] : rows;
	})();
	/** **what every row draws**, folded once per tick: the roster's words, the
	 *  bar's strip for the screen this hand is on, and the sentences no surface
	 *  should spell for itself. `now` is in the statement so the clock and the
	 *  age move; a helper reading it from the closure would freeze them. */
	$: facts = drawn.map((row) =>
		row_facts(row, { now, written, holders: $holders$, on, strip })
	);
	/** **who holds each screen the panel lists** (§7.4) — each screen's own stage
	 *  row, watched for exactly the rows on screen, and released when they go.
	 *  `watch_holders` is an idempotent set-diff (`hand.js`), so asking it on every
	 *  notification below is safe — and it is asked of the stores, never of `drawn`:
	 *  that fold is a render's, and a subscription runs before the render. */
	const watch_drawn = () => {
		if (!up_now()) return watch_holders([]);
		const list = (get(screens$) ?? []).map((row) => row?.device).filter(Boolean);
		const here = String(get(attached$) ?? "");
		// the screen this hand is on keeps a row after its echo aged out (§7.1)
		return watch_holders(here && !list.includes(here) ? [...list, here] : list);
	};
	/** **A screen that stopped being fresh is not a destination** (§7.1): the memory
	 *  a page's cast sends to ([`last_screen$`]) is cleared on the roster's own
	 *  edge, never trusted past it. */
	const forget_sent = () => {
		const was = String(get(last_screen$) ?? "");
		if (!was) return;
		if ((get(screens$) ?? []).some((row) => String(row?.device ?? "") === was)) return;
		last_screen$.set("");
	};
	/** **The claim, the watch and the destination ride one subscription set** — all
	 *  three write stores this panel reads (`hold.take` raises `claimed$` and the
	 *  bar's `remote`; `watch_holders` opens each screen's stage row), and a store
	 *  written from the update pass is invisible to the component that wrote it
	 *  (`hold_claim` above says the whole of why). */
	const react = () => {
		hold_claim();
		watch_drawn();
		forget_sent();
	};
	const stop_react = [attached$, card$, pose$, screens$].map((one) => one.subscribe(react));
	$: for (const row of drawn) ask(row);
	/** **A nomination is spent by a press or not at all** (§7.12): a card put away
	 *  over one is the person having had the choice and not pressing — a write, so
	 *  a subscription (`open_card`/`close_card` are stores this panel reads). */
	const stop_nom = card$.subscribe((open) => {
		if (popup && !open && get(nomination$)) drop_nomination();
	});
	/** **A record a page's own press bound** (`./cast.js`): sent where the room says
	 *  the destination is ([`destined`]), or shown here so the one question left is
	 *  which screen. */
	let seen_ask = null;
	/** **A page's own press is answered from a subscription, never from `$:`**
	 *  (`docs/vidni.md` §7.12). A store written *inside* a reactive statement is
	 *  invisible to the component that wrote it: `svelte`'s `update()` throws its
	 *  dirty array away the line after `$$.update()` runs, and `make_dirty` only
	 *  queues a component whose dirty array is still `[-1]` — so the bit raised by
	 *  the component's own write dies with that array and nothing re-renders. The
	 *  answer to an ask *writes* (`open_card`, the nomination, the claim), and this
	 *  panel reads those same stores, so answering it in a `$:` opened a card
	 *  nothing would draw — the box took the cast, `cast.js`'s own subscriber
	 *  fired, and no card and no picker appeared (the owner, 2026-11-26).
	 *
	 *  `$:` is for deriving values. A side effect belongs where a person caused
	 *  it: here, the ask's own notification, which runs outside the update pass.
	 */
	const stop_ask = ask$.subscribe((want) => {
		if (!want || !popup || want === seen_ask) return;
		seen_ask = want;
		cast_asked(want);
	});
	/** **A hand is the only pose with a card**: everything it holds goes with the
	 *  pose, so a screen pose puts the card away — a write, so a subscription. */
	const stop_pose = pose$.subscribe((word) => {
		if (popup && word !== "hand") put_away();
	});

	// **The hand's own transport state, for the one Cast press** (§7.13's row 2,
	// §7.2): the queue's session when the element is carrying the queue's own
	// item, else the record the element holds, in the verb `cast_of` says its
	// kind is.
	$: nom = $nomination$;
	$: deed = nom
		? nom.session
			? { act: "load", said: "plays the album's pictures, one after another" }
			: cast_of(nom.kind)
		: null;
	$: session = $queue$ ? session_of($queue$) : null;
	$: queue_item = session ? session.items[session.index] : null;
	$: in_queue = held && !!queue_item && String($sound.id) === String(queue_item.id);
	$: cast_act = in_queue || (!held && session) ? "play" : held ? cast_of($sound.kind || "audio").act : null;
	$: cast_line =
		held && !in_queue
			? `Cast: it ${cast_of($sound.kind || "audio").said}.`
			: "Cast: it plays the hand's queue on the screen.";
	/** **One line of state about the screen this hand is on** (§7.13) — a
	 *  takeover, a holder, a screen that went quiet (`cue.js::claim_said`, the
	 *  room's own strip reads it too, §7.14) — and the one case the strip cannot
	 *  say: a screen picked a moment ago whose first echo has not landed. */
	$: status = claim_said(claim) || (on && !strip ? "waiting for the screen…" : "");

	onMount(() => {
		// the row's clock is a sample re-anchored on the page's own tick (§6)
		tick = setInterval(() => (now = Date.now()), 1000);
		return () => clearInterval(tick);
	});

	onDestroy(() => {
		// the ask, the claim and the opens are this component's to stop reading
		stop_ask();
		stop_pose();
		stop_nom();
		for (const stop of stop_react) stop();
		// the claim is this surface's to give back (§7.2); the attachment is the
		// session's. A popup also owns the card it was opened by.
		hold.let_go();
		if (popup) close_card();
	});

	/** **One row's facts**, as the panel draws them — the roster's words, the
	 *  bar's strip where this hand is on the screen, and the one state word, home,
	 *  holder and age every screen is owed. */
	function row_facts(row, { now, written, holders, on, strip }) {
		const here = String(row.device) === String(on);
		const live = here ? strip : null;
		const known = written?.[row.device] ?? {};
		const holder = String(holders?.[row.device] ?? "");
		const press = press_of(row);
		const holds = holds_of(row);
		const at = screen_at(row, now);
		// **does the bed hold a body** — the third input `present_said_of` asks for
		// (§12.4.6): `over the music` is a lie when nothing is under the picture.
		// `holds_of` is the *other* question (is anything on the screen at all).
		const bed = bed_of(row.bed);
		const bed_holds = !!bed.record || listed(bed);
		// **what a pin at this row would write** (§7.5): what the screen is showing now
		const pin = pin_of(row);
		// **never the screen's own handle for a title** (§7.13): `@stores/bar`'s loud
		// name falls back to the screen's device when nothing is playing, so a title
		// equal to the row's name or device is the id trying to get on the glass.
		const live_title = String(live?.title || "");
		const title =
			live_title && live_title !== String(row.device) && live_title !== String(row.name || "")
				? live_title
				: String(known.title || "");
		// **what is up, as the room's row says it** — one phrase, from the same fold
		// the room uses (`cue_read.js::present_said_of`): a picture over the music is
		// one thing, a picture on a screen with nothing under it is another.
		const over = String(live?.over_said || over_said_of(row));
		const show_said = row.show ? present_said_of(row.show, { transport: true, holds: bed_holds }) : "";
		return {
			device: String(row.device),
			row,
			here,
			press,
			film: !!press?.film,
			holds,
			name: String(row.name || ""),
			// **the record's own name** — the resolved title, never the tier's
			// placeholder word (`stage.js::word_of` calls an unread kind *something*,
			// and *something* is not a thing a screen is showing), and never the
			// screen's own device (`@stores/bar` falls back to it)
			title,
			// **the one state word**: the bar's own on the screen this hand is on, the
			// show's phrase when a presentation is the whole of what is up (`a picture
			// on the screen`), else the bed's three words
			state: String(live?.said || (over ? shown_said(row) : show_said || shown_said(row))),
			// **the row's own second, the room's rule** (§7.3, `cue_read.js::screen_at`):
			// a still is words and draws no clock, and a moving row draws the position the
			// page's tick re-anchors — the *pair* is the bar's strip only (`live.clock`),
			// because a row has no room for two numbers and the room's rows never show two
			clock: String(live?.clock || (at == null ? "" : clock(at))),
			place: String(live?.place || known.place || ""),
			over,
			error: String(live?.error_said || error_said_of(row.error)),
			home: String(live?.home_said || home_said_of(row.idle)),
			// **what it rests on, and what a press would make its rest** (§7.5): both
			// are the *screen's* facts — its `idle` said (`rest_of`), and what is cast
			// on it right now as the `idle` a `pin` would write (`pin_of`)
			rest: rest_of(row.idle),
			pin,
			pin_words: pin ? rest_of(pin) : "",
			held: holder && holder !== me() ? `held by ${holder}` : "",
			age: age_said_of(row, now),
		};
	}

	/**
	 * **What a press would make this screen's rest** (§7.5) — **what it is showing
	 * right now**, as the `idle` group's own three shapes: a show's record (a
	 * picture, a note, a film), a show's list (a reel), else the bed's list or its
	 * lone record. `null` when the screen holds nothing: a screen at its rest has
	 * nothing to pin, and *the gear* is a press of its own rather than the answer an
	 * empty hand falls back to.
	 *
	 * **The screen's truth, never the hand's hold** — the owner: *"the pin
	 * specifically doesn't seem like it works at all. All I see is always pin to
	 * gear (even if music is playing or an image is being shown)"*. The pin used to
	 * read `$nomination$`/`$queue$`/`$sound`, and a hand attached to a screen holds
	 * nothing by definition (`hand.js::hand_over` moves its body or `attach` pauses
	 * it), so the press said `Pin to the gear` at every screen in the room.
	 *
	 * **A `home` is never narrowed** (§7.5): a record pins as `{record, kind}`, a
	 * list as its **key** (`{kind, source}` — `reel`, `album`, `playlist`), which is
	 * the same two shapes `home_of` reads back (`cue_read.js:49-55`).
	 */
	function pin_of(row) {
		const show = row.show;
		if (show?.list?.source)
			return { kind: String(show.list.kind || "reel"), source: String(show.list.source) };
		const shown = String(show?.record ?? "");
		if (shown) return { record: shown, kind: String(show.kind ?? "") };
		const bed = bed_of(row.bed);
		if (bed.source) return { kind: String(bed.kind ?? ""), source: String(bed.source) };
		return bed.record ? { record: bed.record, kind: String(bed.kind ?? "") } : null;
	}

	/** Ask one row's owner for its words, once per state it names (`items_of` and
	 *  `facts_of` cache; this guard keeps the one-second tick from asking at all). */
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
			written = { ...written, [row.device]: words };
		});
	}

	/** **The list's length, when the page has read it** — the press fold's `of`, a
	 *  list this page has not resolved names no next item (`press.js::press_act`). */
	const of_of = (row) => Number(written[row.device]?.of) || 0;

	/**
	 * **Where a page's cast goes** (`docs/vidni.md` §7.12) — three answers, in this
	 * order, and only then the question:
	 *
	 * 1. **the hand's own attachment** (`$attached$`): attached, that is the
	 *    destination — the hand is already on that screen, so there is nothing to
	 *    ask.
	 * 2. **one fresh screen**: with exactly one the picker offers, that is where it
	 *    goes — there is nobody to ask.
	 * 3. **the screen this page sent to last** ([`last_screen$`]), and only while it
	 *    is still fresh: the owner's *"next cast asks again … ≥2 available screens
	 *    remember"*.
	 *
	 * **`device` is not one of them** — the panel's own pick is a *view* (the row
	 * it draws first, the name prompt's subject), and a second `ScreensPanel`
	 * mounts on `apps/auth/Account.svelte`, so a page's Cast routed to whatever that
	 * instance last looked at.
	 */
	const destined = () => {
		const here = String(get(attached$) ?? "");
		if (here) return here;
		// `marks_of` is the picker's own list (a hand is never offered itself), and a
		// read inside a subscription must ask the stores (`up_now` says why)
		const marks = marks_of(get(screens$) ?? [], "");
		const one = marks.length === 1 ? String(marks[0]?.device ?? "") : "";
		if (one) return one;
		const was = String(get(last_screen$) ?? "");
		return was && marks.some((row) => String(row?.device) === was) ? was : "";
	};

	/** **Does a press's act ride over the bed, or replace it?** (`stage.js::cast_of`)
	 *  Only a `present` does. A `play`/`load` press brings the very record the
	 *  screen is about to get, so it must not also hand the palm's body over first
	 *  (`@stores/screen_door::take`'s `carry`): the two writes would race, the
	 *  screen would blip the palm's record and then lose it — and the palm, emptied
	 *  by the handover, would have nothing to go back to. A `present` is a gift
	 *  *over* the bed, so the palm's music goes along underneath it (0a). */
	const rides = (kind, session = null) => !session && cast_of(kind).act === "present";

	/** **A page's own press** (`./cast.js`) — answered where the room says, else
	 *  the picker *on the record*, which is the one question a press could not
	 *  answer. A press that sends is a cast, so it **attaches** this hand to that
	 *  screen, exactly as picking one does (§7.2). */
	async function cast_asked(want) {
		if (!want) return;
		const target = destined();
		if (target) {
			hold.take(target, { carry: rides(want.kind, want.session) });
			const ok = await send_named(want, target);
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
	function panel_key(e) {
		if (!popup || !$card$ || e.key !== "Escape") return;
		const tag = e.target?.tagName?.toLowerCase?.() ?? "";
		if (tag === "input" || tag === "textarea") return;
		e.preventDefault();
		put_away();
	}

	/** The card's own ✕ and the sound slot's second press: put it away, and
	 *  spend a nomination the person did not use. */
	function put_away() {
		said = "";
		naming = false;
		close_card();
		drop_nomination();
	}

	async function write(target, verb, extra = {}) {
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
	 *  everything the stage draws over it, and a `load` for a session. **The
	 *  destination is remembered** ([`last_screen$`]): a cast is the page saying
	 *  where it went, which is the only memory a second cast has. */
	function send_named(want, target) {
		last_screen$.set(String(target ?? ""));
		if (want.session) return write(target, "load", { session: want.session });
		const act = cast_of(want.kind).act;
		return act === "play"
			? write(target, "play", { record: want.record, kind: want.kind })
			: write(target, "present", { present: want.record, kind: want.kind });
	}

	/** **The row's door**: a pick claims and attaches, asks the box for its list
	 *  again, and asks for a name if nobody has named it yet (§7.4). The card is
	 *  the confirmation, not the choice (§7.13), so a popup pick puts itself away
	 *  — only a name is a question a pick cannot answer, and that re-opens it. */
	function pick(row) {
		device = row.device;
		// **a pick is a cast's destination too** (the owner's *remember*): the seed,
		// even when nothing is sent — the hand is on that screen, so the next one
		// goes where the person just went
		last_screen$.set(String(row.device));
		said = "";
		name_in = row.name || row.device;
		naming = !row.name || row.name === row.device;
		const want = $nomination$;
		hold.take(row.device, { carry: !want || rides(want.kind, want.session) });
		claimed_for = row.device;
		if (popup) {
			close_card();
			if (naming) open_card();
		}
		if (want) send_named(want, row.device).then((ok) => ok && drop_nomination());
	}

	/** **Detach from a screen** (§7.2) — the row's own door once this hand is on
	 *  it: one owner of the claim and the attachment (`screen_door::leave`). */
	function let_go() {
		claimed_for = "";
		hold.leave();
	}

	/** **A screen's own transport, without attaching to it** (the owner: *"say I
	 *  want to pause music playing upstairs without attaching"*): `cue.js::press_of`
	 *  is the same reading the room's rows and the bar wear, and its word is
	 *  `cue.js::control_of`'s — `Pause` on a screen making a sound, `Play` on one
	 *  that paused mid-song. Nothing is claimed and nothing is attached. */
	function control_screen(row) {
		const press = press_of(row);
		if (!press) return Promise.resolve();
		return write(row.device, press.verb, { row });
	}

	/** **A row's other transport presses** — `cue.js::press_of_row`'s fold, the
	 *  one the room's rows use (§7.2, §7.3): a film's own ±10 s, a bed's next
	 *  item, its start, its pause. Sent at that device with the row it was read
	 *  off, so a second lands where that row stood. */
	function press_row(row, verb) {
		const act = press_of_row(row, verb, { of: of_of(row) });
		if (!act) return Promise.resolve();
		const send = (name, extra = {}) => write(row.device, name, { row, ...extra });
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

	/** **Make what this screen is showing its rest** (§7.5) — a pin is a hand's act
	 *  for the reason a name is: a screen has no input. **The press is the row's own
	 *  word** ([`pin_of`] for what is cast on it, `"gear"` for the gear, which is
	 *  the other, explicit way back to "no pin"), and it works whether or not this
	 *  hand holds anything.
	 *
	 *  **Not a move**: nothing is claimed and nothing attached — pinning is a
	 *  configuration act *at* a screen, the same class as the `present` claim deleted
	 *  in `ea89ee0d`. The panel's own `device` still moves, because a person should
	 *  see the screen they just wrote to. */
	async function pin_screen(row, home) {
		device = row.device;
		if (home) await write(row.device, "pin", { home });
	}

	/** **Release to its home** (§7.5, §7.6) — whatever is cast comes off and the
	 *  screen lands on its home: the pin, or the gear. */
	function release_home(row) {
		return write(row.device, "release");
	}

	/** **C's two acts** (§7.3): show the held record *over* the screen's music — a
	 *  note, a picture or a video — or take down what is up.
	 *
	 *  **A gift, not a move** (the owner, 2026-12-03: *"I play some music locally but
	 *  then I want to cast an image to the screen … the image casts fine but local
	 *  play stops. The user just asked to cast the image, not move the music"*): the
	 *  press claims nothing *here* and writes at that screen. **`present` is a cast
	 *  though, and a cast attaches** (`hand.js:640` — the owner's fork 1: a cast to
	 *  a screen makes it the screen you're on), so what became of the palm's body is
	 *  `hand.js::hand_over`'s or `attach`'s pause — and either way it is a paused
	 *  body with its own row (`Screens.svelte`), never music silenced invisibly.
	 *  **The handover is this press's own** (`hand_over` before the write, §7.2):
	 *  `attach` pauses, and a pause with no second act is the bug this closes. */
	function present_here(row) {
		device = row.device;
		// 0a — **the palm's body goes where the hand goes** (`hand.js::hand_over`):
		// `present` attaches (`hand.js:640`), and `attach` alone only pauses the
		// palm — a picture sent while the palm was playing left silence behind and
		// no row saying where the music went (the owner's original bug). The
		// destination already playing is never stolen from, and a body that is not
		// a bed's is never handed over (§7.2).
		return hand_over(row.device).then(() =>
			write(row.device, "present", { present: $sound.id || "", kind: $sound.kind || "" }),
		);
	}
	function dismiss(row) {
		return write(row.device, "dismiss", { present: row.show?.record || "" });
	}

	/** **Send what the hand is holding**: the queue as a session when there is one
	 *  (§7.2), else the single record the bed's own act sent. **The press brings
	 *  its own body**, so the door carries nothing (`screen_door::take`): the
	 *  handover's `play` would be overwritten by this press's own write. */
	function send_current(row) {
		const session = $queue$ ? session_of($queue$) : null;
		device = row.device;
		hold.take(row.device, { carry: false });
		if (session) return write(row.device, "load", { session });
		return write(row.device, "play", { record: $sound.id || "", kind: $sound.kind || "audio" });
	}

	/** **Stop the bed** (§2's `stop`): the cue that empties the bed — the screen
	 *  goes back to its gear and keeps the hand attached. */
	function stop(row) {
		return write(row.device, "stop");
	}

	/** **A film's transport is the film's** (§7.3): while one owns the screen the
	 *  row presses the film's own clock as an act at the screen — the bed is
	 *  paused under it and its presses cannot act. */
	function film_step(row, seconds) {
		return write(row.device, "present_step", { row, position: seconds });
	}

	/** **A field that exists only to be typed into takes the focus when it opens**
	 *  (§7.13, the owner's report 2026-11-25: *i can't type on the … name input*). */
	function focus_here(node) {
		node.focus();
		node.select?.();
	}

	/** Name the screen: the cue is the hand's, the `stage` row's one writer (the
	 *  screen) carries it, and the strip and the panel read it. */
	function save_name() {
		const value = (name_in || "").trim() || device;
		naming = false;
		return write(device, "name", { name: value });
	}

	function name_key(e) {
		if (e.key === "Enter") save_name();
	}

	/** **Take it with me** (§7.2): the hand adopts the session at the echo's
	 *  position and leaves the screen behind. */
	async function take_here() {
		busy = true;
		try {
			await take_with_me();
			// the session is the palm's now and the screen is not: the claim goes
			// back with the attachment (§7.2)
			claimed_for = "";
			hold.let_go();
			said = "";
		} catch (e) {
			said = e?.message ?? "The music wouldn't come along.";
		} finally {
			busy = false;
		}
	}
</script>

<svelte:window on:keydown={panel_key} />

{#if up}
	<div
		class="panel"
		class:popup
		class:inline={!popup}
		data-screens-panel
		data-screens-mode={mode}
		data-cast-card={popup ? "" : null}
		data-cast-device={device}
		data-cast-attached={!!device && device === on}
		role={popup ? "dialog" : null}
		aria-label="Screens"
	>
		{#if popup}
			<button class="x" data-screens-close title="Close (Esc)" aria-label="Close" on:click={put_away}
				>✕</button
			>
			{#if nom}
				<!-- **The record a page bound, named where the choice is made**
				     (§7.12): what it is, and the one sentence its kind promises. -->
				<p class="line" data-cast-nomination>
					Cast <span class="title" data-cast-nomination-title>{nom.title || nom.record}</span
					>: it {deed.said}.
				</p>
			{/if}
		{/if}
		{#if said}<p class="said" data-screens-said>{said}</p>{/if}
		{#each facts as row (row.device)}
			<!-- **The screen's row** (§7.10): pick it to attach, pause what it is
			     already playing, pin it to what the hand holds, or ask it to become a
			     hand again. *Forget this screen* is the family page's (§7.9). -->
			<div
				class="screen-row"
				class:here={row.here}
				class:idle={!holds_of(row.row)}
				data-cast-screen={row.device}
			>
				{#if row.here}
					<!-- **One line of state** (§7.13): a takeover, a holder, a screen that went
					     quiet, or the beat before its first echo lands — the sentence the bar
					     cannot say, said once. -->
					{#if status}<p class="line" data-cast-status>{status}</p>{/if}
				{/if}
				<!-- **the row's drawing is `ScreenRow`'s** (`docs/ui/rilti.dedup.md` §3, the
				     owner's *"bar too"*): the picker's card and the screen's live echo are its
				     `panel` shape, and every `data-cast-*` hook moved with them. What stays
				     here is the panel's own: the facts column, the name prompt, the presses. -->
				<ScreenRow
					shape="panel"
					row={{
						...row,
						strip,
						pending: claim?.pending ?? null,
						attach: `Attach to ${row.name || row.device}`,
						age: popup ? "" : row.age,
					}}
					on:take={() => pick(row)}
				/>
				{#if !row.here}
					{#if !popup}
						<!-- **the panel's whole truth beside each row** — what it is
						     showing, its clock, its place, what is up over the bed, why
						     nothing played, how old its last word is. A row with nothing
						     to add draws no empty line. -->
						{#if row.title || row.clock || row.place || row.over || row.error || row.age}
							<p class="facts" data-screens-facts>
								{#if row.title}<span class="title" data-screens-title>{row.title}</span>{/if}
								{#if row.clock}<span class="clock" data-screens-clock>{row.clock}</span>{/if}
								{#if row.place}<span class="place" data-screens-place>{row.place}</span>{/if}
								{#if row.over}<span class="over" data-screens-over>{row.over}</span>{/if}
								{#if row.error}<span class="error" data-screens-error>{row.error}</span>{/if}
								{#if row.age}<span class="age" data-screens-age>{row.age}</span>{/if}
							</p>
						{/if}
					{/if}
					{#if row.device === device}
						<!-- **the one sentence the old card's detached state owed** (§7.2):
						     a screen picked a moment ago and let go of. -->
						<p class="line" data-cast-detached data-cast-status
							>Detached — the screen keeps playing.</p
						>
					{/if}
				{/if}
				{#if naming && row.device === device}
					<div class="name-row">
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
				<!-- **the row's transport** (§7.13, §7.3): the same presses a screen's
				     own strip wears. A film's is the film's (±10 s); a still has no
				     transport of its own, so the row keeps its name and loses the
				     glyphs. A screen that went quiet has no transport to lend (§7.1):
				     the sentence above is the whole of what a hand is owed. -->
				{#if !(row.here && claim?.quiet)}
					<div class="acts">
						{#if press_of(row.row)}
							<button
								class="control"
								data-cast-toggle
								data-cast-control={control_of(row.row)?.act ?? ""}
								on:click={() => control_screen(row.row)}
								disabled={busy}>{control_of(row.row)?.say ?? "Play"}</button
							>
						{/if}
						{#if (popup ? row.here : true) && row.press}
							{#if row.film}
								<button
									data-cast-back
									title="10 seconds back"
									on:click={() => film_step(row.row, -10)}
									disabled={busy}>Back</button
								>
								<button
									data-cast-forward
									title="10 seconds on"
									on:click={() => film_step(row.row, 10)}
									disabled={busy}>Forward</button
								>
							{:else}
								<!-- **the next item, and the list's own length with it** (§7.9): a
								     Skip that does not say how long the list is names an index
								     nobody holds at the last item. -->
								<button
									data-cast-skip
									title="Next item"
									on:click={() => press_row(row.row, "skip")}
									disabled={busy}>Skip</button
								>
								<button data-cast-stop title="Stop" on:click={() => stop(row.row)} disabled={busy}
									>Stop</button
								>
							{/if}
						{/if}
					</div>
				{/if}
				<!-- **Row 2 — the one record the hand is holding**, and the one thing
				     that takes down what is up (§7.13). **One act, one word**: the
				     pages say `Cast`, and so does this; `cast_of` still decides the
				     verb the press becomes, and its sentence is the button's title.
				     `Dismiss` joins it only when the echo says there is something to
				     take down. A page's own record is not this row: the page pressed
				     for it. The popup draws this for the screen it is on; the panel,
				     which has the room, draws it for every screen. -->
				{#if (popup ? row.here : true) && !(row.here && claim?.quiet) && (cast_act || dismissable_of(row.row))}
					<div class="acts">
						{#if cast_act === "present"}
							<button data-cast-present title={cast_line} on:click={() => present_here(row.row)} disabled={busy}
								>Cast</button
							>
						{:else if cast_act === "play"}
							<button data-cast-play title={cast_line} on:click={() => send_current(row.row)} disabled={busy}
								>Cast</button
							>
						{/if}
						{#if dismissable_of(row.row)}
							<button
								data-cast-dismiss
								title={row.over || "Take what is up on the screen down"}
								on:click={() => dismiss(row.row)}
								disabled={busy}>Dismiss</button
							>
						{/if}
					</div>
				{/if}
				<!-- **the pin** (§7.5): every row, both densities — the press the old
				     picker's rows wore. **Two honest presses**: one makes what the screen
				     is *showing right now* its rest (drawn only when there is something
				     to pin), the other makes it the gear — a choice of its own, never the
				     silent fallback for an empty hand (drawn only when the screen does
				     not already rest there), and the row says where it rests today.
				     A screen that went quiet hears nothing (§7.1), so its row loses
				     them. **No way out here**: a hand cannot change *another* device's
				     pose (§1, §7.10) — the screen's own hold is its way out. -->
				{#if !(row.here && claim?.quiet)}
					<div class="acts">
						<span class="rest" data-cast-rest={row.rest}>rests on: {row.rest}</span>
						{#if row.pin}
							<button
								class="pin"
								data-cast-pin
								title={`Make ${row.pin_words} this screen's home`}
								on:click={() => pin_screen(row.row, row.pin)}
								disabled={busy}>Pin to {row.pin_words}</button
							>
						{/if}
						{#if row.rest !== "the gear"}
							<button
								class="pin"
								data-cast-pin-gear
								title="Make the gear this screen's home"
								on:click={() => pin_screen(row.row, "gear")}
								disabled={busy}>Pin to the gear</button
							>
						{/if}
					</div>
				{/if}
				{#if popup}
					{#if row.here}
						<!-- **Row 3 — the rare acts, behind one quiet press** (§7.13). -->
						<details class="rare" data-cast-more>
							<summary title="Detach, take it with me, release">More…</summary>
							<div class="acts">
								<button data-cast-detach on:click={let_go} disabled={busy}>Detach</button>
								{#if claim?.session && !claim?.quiet}
									<button data-cast-take on:click={take_here} disabled={busy}
										>Take it with me</button
									>
								{/if}
								{#if holds_of(row.row) && !claim?.quiet}
									<button data-cast-release on:click={() => release_home(row.row)} disabled={busy}>
										Release to its home
									</button>
								{/if}
							</div>
						</details>
					{/if}
				{:else}
					<!-- **the panel has the room**: the rare acts stand beside every row,
					     instead of behind the one quiet press of a card 22rem wide. -->
					<div class="acts rare">
						{#if row.here}
							<button data-cast-detach on:click={let_go} disabled={busy}>Detach</button>
						{/if}
						{#if row.here && claim?.session && !claim?.quiet}
							<button data-cast-take on:click={take_here} disabled={busy}>Take it with me</button>
						{/if}
						{#if holds_of(row.row) && !(row.here && claim?.quiet)}
							<button data-cast-release on:click={() => release_home(row.row)} disabled={busy}>
								Release to its home
							</button>
						{/if}
					</div>
				{/if}
			</div>
		{:else}
			<p class="said" data-screens-none>No screen is up. Turn one on and it will say so here.</p>
		{/each}
	</div>
{/if}

<style>
	/* **The machine's corner** (`Shell.svelte`'s `.corner-stack`): the popup is one
	   more thing hanging under the identity card, at the card's own width — not a
	   disc fixed to the bottom-right of every island. `pointer-events: auto`
	   because `#chrome` (and the stack) is transparent to the pointer by decree,
	   and a press on the card's own padding is the card's. */
	.panel {
		display: flex;
		flex-direction: column;
		gap: 0.4rem;
		min-height: 0;
		pointer-events: auto;
	}
	.popup {
		align-self: flex-end;
		width: min(22rem, 78vw);
		padding: 0.7rem;
		border-radius: 0.8rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: var(--background-body, #fff);
		color: var(--text-main, #111);
		box-shadow: 0 6px 28px rgba(0, 0, 0, 0.22);
		/* the panel's own black on black; the card never inherits a room's ink.
		   `min-height: 0` is what lets it shrink inside `Shell.svelte`'s
		   bottom-budgeted `.corner-stack` and scroll its own rows into reach
		   instead of standing below the fold. */
		max-height: min(70vh, 40rem);
		overflow-y: auto;
	}
	/* **an inline panel is the page's, not a card's**: the account page's own
	   `<section class="strip fc">` draws the surface, so this draws the column. */
	.inline {
		width: 100%;
		gap: 0.55rem;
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

	.line .title {
		font-weight: 600;
	}

	.said {
		margin: 0 0.2rem;
		font-size: 0.82rem;
		opacity: 0.7;
	}

	.name-row {
		display: flex;
		gap: 0.4rem;
		margin: 0 0.2rem;
	}

	.name-row input {
		flex: 1;
		min-width: 0;
		padding: 0.35rem 0.5rem;
		border-radius: 0.4rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.4));
		background: transparent;
		color: inherit;
		font: inherit;
	}

	.name-row button {
		padding: 0.35rem 0.6rem;
		border-radius: 0.4rem;
		border: 1px solid transparent;
		background: rgba(127, 127, 127, 0.12);
		color: inherit;
		font: inherit;
		cursor: pointer;
	}

	/* **A screen's row**: the pick is the row's own width, and the presses sit
	   under it. **The card and the live echo are `ScreenRow`'s** (`panel`), because
	   the row is one component (`docs/ui/rilti.dedup.md` §3); what this wrapper owns
	   is the panel's form column — the presses and the name field under the card. */
	.screen-row {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		min-width: 0;
	}
	.inline .screen-row {
		padding: 0.6rem 0.65rem;
		gap: 0.45rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.25));
		border-radius: 0.55rem;
	}
	/* **a screen holding nothing is dimmer** (§7.5, the owner's *"if inactive just
	   their name/id slightly dimmer"*): it is still a door, and the presses it can
	   take are still drawn. Both densities: the card's rows are the same rows. */
	.screen-row.idle {
		opacity: 0.72;
	}

	/* **a sentence is not the row's headline** — the detached note is a state of the
	   row above it, so it is smaller, quieter and marked with the rule a footnote
	   carries, instead of reading as the card's own paragraph */
	.line[data-cast-detached] {
		margin: 0;
		padding-left: 0.5rem;
		border-left: 2px solid var(--border, rgba(127, 127, 127, 0.3));
		font-size: 0.78rem;
		font-style: italic;
		opacity: 0.7;
	}

	/* **the panel's whole truth beside a row that is not the screen this hand is
	   on** — the same facts the strip carries, off the roster's own row. */
	.facts {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.15rem 0.7rem;
		margin: 0;
		padding: 0 0.1rem;
		font-variant-numeric: tabular-nums;
		font-size: 0.82rem;
		opacity: 0.8;
	}
	.facts .title {
		font-weight: 600;
	}
	.facts .error {
		font-style: italic;
		opacity: 0.95;
	}
	.facts .age {
		font-size: 0.75rem;
		opacity: 0.7;
	}

	.acts {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.35rem;
	}

	/* **Where the screen rests, said beside the press that would change it**
	   (§7.5): the pin read only what the *hand* held, so a person attached to a
	   screen saw `Pin to the gear` at every one of them and no word about what the
	   screen actually rests on. Information, not a press — the house's rule for a
	   line of facts. */
	.rest {
		font-size: 0.72rem;
		opacity: 0.6;
		white-space: nowrap;
	}

	/* **The row's transport, first in the row's own vocabulary** — the same shape
	   as Pin, and before it because it is the one press a person
	   reaches for on a screen that is talking at them. */
	.control,
	.pin,
	.acts button {
		flex: none;
		padding: 0.32rem 0.5rem;
		border-radius: 0.4rem;
		border: 1px solid var(--border, rgba(127, 127, 127, 0.32));
		background: transparent;
		color: inherit;
		font: inherit;
		font-size: 0.76rem;
		opacity: 0.78;
		cursor: pointer;
		white-space: nowrap;
	}
	/* **one press leads** — the transport is what a row that is talking at you is
	   for, so it wears the only ground; `Pin`, `Switch`, `Dismiss` and the rare acts
	   stay quiet outlines around it */
	.control {
		background: rgba(127, 127, 127, 0.14);
		opacity: 0.95;
	}
	.control:hover,
	.control:focus-visible,
	.pin:hover,
	.pin:focus-visible,
	.acts button:hover,
	.acts button:focus-visible {
		background: rgba(127, 127, 127, 0.16);
	}

	/* **The one quiet press** (§7.13): `Detach`, `Take it with me` and `Release
	   to its home` are rare acts, so a card 22rem wide keeps them behind a
	   disclosure that says only `More…` until it is opened. The summary **is** the
	   press, and it is armed by `#chrome`'s own list (`shell.scss` names
	   `summary`). The panel has the room and draws them beside every row. */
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
	/* the rare acts stack rather than share a row: their own words are whole
	   sentences, and a wrapped row of sentences reads as a paragraph of buttons */
	details.rare .acts {
		flex-direction: column;
	}
	details.rare .acts button {
		flex: none;
	}
</style>
