/**
 * **The hand's hold on a screen** (`docs/vidni.md` §7.2) — one owner of the
 * press that attaches, the press that lets go, and the claim that must be
 * given back with it.
 *
 * Three surfaces draw this door: home's row under *you*, rilti's corner pills
 * and its bar's screen button, and the cast card's picker. All three spelled
 * the same two steps (`claim`, then `attach`) and the same give-back by hand,
 * and the spellings had drifted: `attach` alone is only half of §7.2 on a page
 * that draws a bar, because `claim` is what writes `remote$` off the screen's
 * row — attached without a claim, the page keeps drawing its own paused song
 * and its play button would play *here*, while the row said *On …*. And a page
 * that claimed and never gave the claim back kept writing a bar after it left.
 *
 * **A press asks the box again** (the owner, 2026-11-27): the box pings the
 * `stage` list only when its answer *changes*, so a hand that has been idle can
 * hold a staler list than the room — and a press is the one moment that list is
 * about to matter. `take` re-reads it before claiming **when the press sends
 * nothing** (`cast: false`, the default): a pick with a cast is answered by the
 * write's own notices — the reply carries the row, the roster's notice carries
 * the list and reaches its author (`docs/vidni.md` §7.1) — so asking there is a
 * read of the answer that is already on its way. A pick with no cast has no
 * notice behind it and is the one case the ask is for (the picker opening is
 * the same read: `@stores/screens::refresh_screens`).
 *
 * The whole API is four words: `take(device)` (the press), `let_go()` (the
 * claim given back; the screen keeps playing), `leave()` (both — the bar is the
 * hand's own again) and `press(act, device)` (a door row's one press, in
 * `cue.js::attach_row`'s own vocabulary; `false` for the acts that row says are
 * the card's question). A surface that draws more than one door makes **one**
 * hold and shares it — two holds on one page would claim twice.
 *
 * **A press that arrives with a body playing brings it along** ([`hand_over`],
 * hered so no door has to remember it): attaching pauses the palm (`hand.js::
 * attach`), which is right for a palm moving nothing and wrong for a song a
 * person pressed to move — so the arrival is the one seam that decides, and
 * every door in the tree (the room's row, the panel's picker, the corner door,
 * rilti's bar) presses through it.
 *
 * **A press that brings its own body carries nothing** (`carry: false`): the
 * record the press is about to send is the one the screen gets, so handing the
 * palm's over first is an audible blip at best and, when the write then replaces
 * what the handover put there, a body the palm has already emptied itself of —
 * a song that moved to a screen and was overwritten. The one body that rides
 * rather than replaces is a `present` (§7.2: a show sits over the bed), and it
 * keeps the handover, so a picture sent while the palm was playing brings the
 * music along underneath it.
 */
import { get } from "svelte/store";
import { attach, claim, detach, hand_over, refresh_screens } from "./hand.js";
import { attached$ } from "./queue.js";
import { me } from "./screen.js";

/**
 * **One hold, held by one surface.** The release it keeps is this page's to
 * give back: the attachment itself is the session's (§7.2), and only the claim
 * this door took is the door's to release.
 */
export function screen_door() {
	/** the release of the claim this door holds, `null` until it takes one */
	let release = null;

	/** The claim given back — the screen keeps whatever it was playing. */
	const let_go = () => {
		release?.();
		release = null;
	};

	/** **The press that attaches**: the box asked again (when the press sends
	 *  nothing — `cast`), then claim, then the handover, then attach — never a
	 *  claim left standing behind a new one. **A
	 *  take of the screen this hand is already on is not a press**: a surface that
	 *  mounts with an attachment standing asks again (`Screens.svelte`'s
	 *  `hold_claim`), and running the press again there would pause a palm that
	 *  never left — or, worse, hand its body over to a screen the person did not
	 *  press.
	 *
	 *  **The handover comes before `attach`, and must**: `attach` ends in
	 *  `sound_pause()` (`hand.js`), and a pause is a store write (`sound.js:218`) —
	 *  the reading `hand_over` makes is the state the press was made in, so it has
	 *  to be taken on the near side of it. (In a browser the `pause` *event* is
	 *  queued and the read would survive; in a harness whose element fires it at
	 *  once it would not, and a rule that holds only by accident of one engine's
	 *  queueing is not a rule.)
	 *
	 *  **`carry`** is the press's answer to *does the body go with me?* — `true`
	 *  for a pure destination press (the palm's music moves), `false` for a press
	 *  that brings its own record, which would otherwise be sent one beat after
	 *  the palm's and lose its place (this file's own note above).
	 *
	 *  **`cast`** is the press's answer to *does a write follow?* — `false` for a
	 *  pick that only puts the hand on a screen (nothing is sent, so the roster
	 *  is asked; that is the one refresh it has), `true` when the caller writes
	 *  the record it picked (`ScreensPanel`'s `pick`/`send_current`/`cast_asked`).
	 *  A cast's two notices answer the ask, so there is none.
	 */
	const take = (device, { carry = true, cast = false } = {}) => {
		if (!device) return;
		if (String(get(attached$) ?? "") === String(device)) return;
		let_go();
		if (!cast) refresh_screens();
		release = claim(device);
		if (carry) hand_over(device);
		attach(device);
	};

	/** The claim given back **and** the bar the hand's own again. */
	const leave = () => {
		let_go();
		detach();
	};

	/** A door row's one press (`cue.js::attach_row`): attached, the same row is
	 *  the detach; anything else is the attach. `card`/`null` acts are the
	 *  caller's question and answer `false`. */
	const press = (act, device = "") => {
		if (act === "detach") return leave();
		if (act === "attach") return take(device);
		return false;
	};

	return { take, let_go, leave, press };
}

/**
 * **The screens a corner can list** — the picker's own list (`@stores/screens::
 * screens$`, already inside the box's freshness window) with one addition: the
 * screen this hand is on stays a pill even after its row aged out of the picker
 * (a box that stopped pinging, a screen whose page went quiet). Otherwise a
 * hand that attached and detached a few times could end up with no door at all
 * while the music was still playing (the owner, 2026-11-27). A row with no
 * device is no screen.
 */
export function marks_of(rows, attached = "") {
	// **a hand is never offered itself** (§7.1): the row of the device this page
	// *is* is the palm's own sound, and a press at it would claim itself, attach,
	// pause the palm and sit in `landing` for 45 s. **Not before the boot settles
	// the name** (`@stores/pose::device$` is "" until then): an empty `who`
	// filters nothing, so the list would offer the device this page is — the
	// very press the guard exists to prevent. A corner with no known name has no
	// safe list, and an empty one is the one that waits.
	const who = me();
	if (!who) return [];
	const out = (Array.isArray(rows) ? rows : []).filter(
		(row) => row?.device && String(row.device) !== who,
	);
	const on = String(attached ?? "");
	if (!on || out.some((row) => String(row.device) === on)) return out;
	return [...out, { device: on, name: "" }];
}
