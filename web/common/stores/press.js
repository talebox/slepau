/**
 * **The screen's four presses, decided once** (`docs/vidni.md` §7.2, §7.3) —
 * `toggle`, `seek`, `prev`, `skip`, as one pure fold over the state a press is
 * made in. Two roads press them: a **hand's** bar (`./hand.js`'s `bar_toggle`
 * and the three beside it — the pill, the panel, a record's own player) writes
 * a **cue** at the screen, and the **screen's own page**
 * (`./screen.js::screen_press` — the arrows, the ring, a film's strip) presses
 * **locally**. Both ask this file, so the same state can only have one answer.
 *
 * **The bug this exists for** (the owner, 2026-12-02: *"why isn't the behaviour
 * of prev/next in the screen's sound over a picture the same as the pose taking
 * the full screen"*): the bar's ⏮ had no ten-second rule — it always named the
 * item before, at 1:30 into a song as readily as at 0:02 — while the room's ←
 * obeyed the owner's rule (`stage.js::left_of`). One state, two answers,
 * because two functions each decided *where a press goes*.
 *
 * **The rules are the tree's own, not this file's**: the ten seconds are
 * `stage.js::left_of` (`10.0` is `prev`, `10.001` is `start` — pinned at both
 * ends by `stage.test.js`), "is there a next item" is `stage.js::after_of`
 * (a list is not a ring; a pinned one loops, §7.5), and a film's second is
 * `stage.js`'s lifetime table (`exclusive_of`: its unit is a second, not a song).
 * This module only says *which* of the four a state's press is.
 *
 * **The state** is the ten facts the four acts can depend on, and every surface
 * that presses builds it from the truth it already holds:
 *
 *     {
 *       at: "screen" | "hand",  // a screen's press, or this hand's own sound
 *       transport: boolean,     // is there a clock at all (a film's, or a bed with a body)
 *       film: boolean,          // a film owns the screen (`exclusive_of`)
 *       playing: boolean,
 *       position: seconds,
 *       duration: seconds,
 *       list: boolean,          // the bed (or the hand's queue) names a list
 *       of: number,             // how many items this page resolved; 0 = not resolved
 *       index: number,
 *       pin: boolean,           // the list being stepped is the screen's home (§7.5)
 *     }
 *
 * **What a press answers** — `null` (ask for nothing: a control that cannot act
 * is not a press) or one of five decisions:
 *
 *     { do: "toggle", channel: "film" | "bed" | "own" }   play/pause that channel
 *     { do: "seek", channel: "bed" | "own", position }    absolute seconds
 *     { do: "step", seconds }                             a film's ± s, relative
 *     { do: "skip", index }                               a list's item (never a wrap)
 *     { do: "start", channel: "bed" | "own" }             this song's 0:00
 *
 * A caller spells the decision in its own road (a cue, or an element event) and
 * decides nothing; the two spellings live in `./hand.js`'s `bar_act` and
 * `./screen.js::screen_press`, and nowhere else.
 *
 * **A detached hand keeps its own verbs** (it has an element and no screen): its
 * toggle is its element's, its seek is its element's, its ← is its element's
 * start, and its ⏭ asks for nothing — a palm's own sound has no next item.
 */
import { after_of, left_of } from "../../apps/talebox/stage.js"

/** **How far a film's ⏮/⏭ steps**, seconds (§7.3: a film's unit is the second,
 *  and the two buttons beside the dial have always been worth ten of them). It
 *  is deliberately not `stage.js::LEFT_MS`: that is a *song's* rule, and the two
 *  numbers are two decisions that happened to be spelled the same. */
export const STEP_S = 10

/** The decision a state's press is, or `null` when it asks for nothing. */
export function press_act(state, verb, { seconds = 0 } = {}) {
	const s = state ?? {}
	const hand = String(s.at ?? "screen") === "hand"
	const film = !hand && !!s.film
	const transport = hand || !!s.transport
	const position = Math.max(0, Number(s.position) || 0)
	const duration = Math.max(0, Number(s.duration) || 0)
	switch (String(verb)) {
		// **the channel's own clock, one press** — a film's toggle is the film's
		// (§7.3: the bed is paused under it and its `play` cannot act there)
		case "toggle":
			if (!transport) return null
			return { do: "toggle", channel: hand ? "own" : film ? "film" : "bed" }
		// **a seek is absolute on a bed and relative on a film**: the bed's clock is
		// a second anyone can name, a film's step is the film's own ± s (§7.3)
		case "seek": {
			if (!transport) return null
			const target = Math.max(0, Number(seconds) || 0)
			if (hand) return { do: "seek", channel: "own", position: target }
			if (film) return { do: "step", seconds: target - position }
			return { do: "seek", channel: "bed", position: target }
		}
		// **the owner's rule** (2026-11-25: *"left goes to beginning of song except
		// in first 10s in which case it goes to the previous song"*): mid-song the
		// press restarts *this* song, inside its first ten seconds it steps to the
		// item before — and a list's first item's "before" is its own `0:00`
		// (`prev_of`'s rule, never a wrap). A film's ← is its own −10 s.
		case "prev": {
			if (!transport) return null
			if (hand) return { do: "start", channel: "own" }
			if (film) return position <= 0 ? null : { do: "step", seconds: -STEP_S }
			if (left_of(position) === "start") return { do: "start", channel: "bed" }
			const at = Math.trunc(Number(s.index) || 0)
			if (at <= 0) return { do: "start", channel: "bed" }
			return { do: "skip", index: at - 1 }
		}
		// **right is the session's next item** — and the only question is whether
		// one exists: `after_of` answers it (a list's last item is the end of the
		// list; a *pinned* list's last item is followed by its first, §7.5). A bed
		// with **no list** has no next item, and the one thing left to mean is the
		// ten seconds the screen's own transport has always named (docs §7.3) —
		// the bar does not *draw* that press for a lone record (`next_meant`), but
		// the act the state asks for is the same one the room's arrow makes.
		case "skip": {
			if (!transport) return null
			if (hand) return null
			if (film) return duration > 0 && position >= duration ? null : { do: "step", seconds: STEP_S }
			if (!s.list) return { do: "seek", channel: "bed", position: position + STEP_S }
			const of = Math.max(0, Math.trunc(Number(s.of) || 0))
			// **a list this page has not resolved names no next item**: the press asks
			// for nothing rather than name an index nobody holds (§7.9's own reason for
			// refusing a step past the end — a room that blanks is worse than a press
			// that waits for the list)
			if (!of) return null
			const at = after_of({ items: new Array(of), index: s.index }, { pin: !!s.pin })
			return at == null ? null : { do: "skip", index: at }
		}
		default:
			return null
	}
}

/**
 * **Is the bar's ⏮ a press?** — the control is drawn only where the press is
 * made (`@comps/SoundPill`'s `prev`, rilti's `no_prev`). A still over a stopped
 * room has no transport, so its ⏮ was a button that asked for nothing.
 */
export const prev_meant = (state) => !!press_act(state, "prev")

/**
 * **Is the bar's ⏭ a *next item*?** — a list's item, or a film's own +10 s; not
 * a lone record's seconds, which is what `press_act` answers there but what no
 * bar draws (`docs/vidni.md` §7.13's table: *a lone record … no next*). So the
 * drawn control and the act disagree only where the drawing is the narrower
 * fact, and it is said here rather than in three surfaces.
 */
export const next_meant = (state) => {
	const act = press_act(state, "skip")
	return !!act && act.do !== "seek"
}

/**
 * **The bar's state, as `@stores/bar::bar$` holds it** — the hand's reading of
 * the screen (`remote`), or its own element. `list` is *a list this page has
 * resolved*: the bar's `of` is only known once the hand has read the list (`2
 * of 9`), which is `session`'s own word (§7.2's one spelling of `kind:key`).
 * **A pinned list is never the bar's** — a pin empties the bed, so the bar names
 * no list to step and no index to step it at; the screen's own page is the one
 * that knows its home (`pin`).
 */
export const bar_state = (bar = {}) => ({
	at: String(bar.pose ?? "own") === "own" ? "hand" : "screen",
	transport: !!bar.transport,
	film: !!bar.film,
	playing: !!bar.playing,
	position: Number(bar.position) || 0,
	duration: Number(bar.duration) || 0,
	list: !!bar.session,
	of: Number(bar.of) || 0,
	index: Number(bar.index) || 0,
	pin: false,
})
