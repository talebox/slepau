/**
 * The chrome, solved (docs/ui/chrome.md).
 *
 * `Chrome.svelte` draws what this returns and owns nothing else — the same
 * split `gears.js` and `Gears.svelte` keep, for the same reason: geometry and
 * scheduling are testable and taste isn't.
 *
 * Two halves.
 *
 * **The shape** is one gear riding one horizontal rack, and it is `gears.js`'s
 * — `rack_h` draws the serration, `seat_h` seats the gear on it, and the whole
 * relation between the two is a straight line: one pitch of travel is one
 * tooth of turn, at every x, and one tooth of turn is one pitch of the rack's
 * travel. Rolling without slipping, exactly, with nothing tuned by eye. That
 * is what makes the tick an *integer* thing — turn a whole number of pitches
 * and the teeth end where they started, so the motion is visible during the
 * event and invisible after.
 *
 * **The schedule** is the rest of this file, and it is the part that had to be
 * settled by eye. A visit is a sequence of phases, each with a duration, and
 * inside a phase every value is a pure function of one progress number — which
 * is the whole contract the entrance and the dive inherit (docs/ui/chrome.md,
 * "One clock, and the bug not to re-create"). `advance` moves the phase on by
 * a `dt` the *caller's* rAF loop hands it; there is no timer in here, nothing
 * integrates, and nothing has an epoch of its own. Two visits with the same
 * events draw the same picture.
 *
 * Units are `gears.js`'s module units and the caller scales, except in `KNOBS`,
 * which is in the units a person turning a knob thinks in (pixels, seconds).
 */
import { P, ADD, DED, pitch_r, gear, rack_h, seat_h } from "./gears.js";

/**
 * The knobs, as turned on `/play`. They started as the values docs/ui/chrome.md
 * proposed — a guess with a slider attached — and these are what a person
 * settled on; the shell should end up passing none of them.
 */
export const KNOBS = {
	/** px per tooth. The one scale knob — 8px is about the floor before teeth read as noise. */
	pitch: 15,
	/**
	 * px of the gear showing past the corner at rest. Not a nub tucked against
	 * the serration's end: a gear meshing a rack rides one pitch radius *below*
	 * its pitch line, so what shows is its right edge, half a diameter down.
	 * Turned by eye until that reads as one object with the serration — which it
	 * does, but only once enough of the crescent shows to be plainly a gear.
	 */
	sliver: 40,
	/**
	 * px from the gear's *own* corner to its centre in the visit pose — the
	 * corner its island's registry asks for, which is the left unless an entry
	 * says otherwise. The mesh contact point sits directly above the centre, so
	 * this is *also* how far on-screen the contact is: at 0 it is exactly on the
	 * corner, and below 0 the gear is visibly turning against nothing.
	 */
	depth: 30,
	/** s to roll the whole way in (or out); a shorter trip takes proportionally less */
	roll: 0.2,
	/** s per pitch turned */
	tick: 0.2,
	/** s held at the visit before rolling back out */
	linger: 0.5,
	/** pitches that may pile up into one visit — an autosave burst is one visit */
	cap: 8,
	/** px of daylight under the gear when it is jammed */
	gap: 3,
	/** s to drop out of mesh, and to climb back in */
	sink: 0.22,
	/** teeth per second while catching up on the backlog a jam held */
	whirr: 12,
	/** does another member's save pay a visit too */
	remote: true,
	/** which way this app's gear turns on a tick (+1 / −1) — meshed neighbours alternate */
	dir: 1,
};

/** px → module units, and back */
export const mu = (px, k) => (px * P) / k.pitch;
export const px = (u, k) => (u * k.pitch) / P;

/**
 * The two paths, and where they sit. The serration's *root* line is on the
 * screen's top edge, which puts its pitch line DED below and leaves exactly a
 * tooth showing — the 4–8px hairline that is the whole standing rent.
 */
export function parts(teeth, width_mu) {
	const r = pitch_r(teeth);
	return {
		teeth,
		r,
		tip: r + ADD,
		/** the serration's pitch line, and the gear's centre height */
		y: DED,
		/** how much of the machine is below the top edge at rest */
		h: DED + ADD,
		serration: rack_h(DED, 1, 0, 0, width_mu),
		gear: gear(teeth, seat_h(teeth, 0), [0, 0]),
	};
}

/** where the gear parks: far enough out that only a sliver of it shows */
export const x_rest = (p, k) => mu(k.sliver, k) - p.tip;
/** …and where it comes to. Contact is visible at ≥ 0; the slider knows. */
export const x_visit = (p, k) => mu(k.depth, k);
/**
 * The gear's centre in the caller's units, from the corner its island asked
 * for. `x` is the schedule's own number — its distance from the gear's own
 * corner — and `box` is the surface it rides; the right corner is the mirror
 * of the *placement* and nothing else. Feed the answer to `spin` and the roll
 * turns the way the mirrored travel demands while the tick keeps its sign,
 * which is the whole of "mirroring the pixels is fine, mirroring the rotation
 * is not" (docs/ui/chrome.md, "The anatomy").
 */
export const seat = (x, box, corner) => (corner === "right" ? box - x : x);
/** how far it drops out of mesh: past the teeth, plus the daylight you see */
export const x_drop = (k) => 2 * ADD + mu(k.gap, k);

// ── the schedule ──

/**
 * Phases. `rest` and `stuck` are the two that wait; everything else is on its
 * way somewhere. The gear's presence is the signal, so `rest` is the only one
 * where there is effectively nothing on screen.
 */
export const REST = "rest";

export const start = () => ({
	at: REST,
	/** seconds into the phase */
	t: 0,
	/** how long this phase lasts (0 = it waits) */
	dur: 0,
	/** the gear's centre, in module units */
	x: null,
	/** where the current roll began */
	x0: null,
	/** teeth turned by ticks, all-time and signed — the roll's turn is x/P */
	turns: 0,
	/** …and where the current turn started, and is going */
	turn0: 0,
	turn1: 0,
	/** pitches still owed. Capped in a visit; uncapped behind a jam — that is the backlog. */
	owed: 0,
	/** is something broken */
	stuck: false,
	/** 0 → 1, out of mesh */
	sunk: 0,
	sunk0: 0,
});

/** smooth both ends — the roll, which starts and stops against nothing */
const glide = (u) => u * u * (3 - 2 * u);
/**
 * Only the far end — the turn, which begins at the speed the roll arrived at
 * and settles. That continuity is why there is no separate ease to author: the
 * gear ratio already said how fast it was going.
 */
const settle = (u) => 1 - (1 - u) * (1 - u);
const lerp = (a, b, u) => a + (b - a) * u;

/** a save landed — one pitch, or several. Coalesced: a burst is one visit. */
export function tick(s, k, n = 1) {
	// behind a jam nothing is capped: what piles up is the backlog the whirr
	// pays off when it clears
	const owed = s.owed + n;
	return { ...s, owed: s.stuck ? owed : Math.min(owed, k.cap) };
}
/** an action failed, or was resolved */
export const jam = (s) => ({ ...s, stuck: true });
export const unjam = (s) => ({ ...s, stuck: false });

/** how long a roll between two points takes: the full trip's time, pro rata */
const roll_dur = (from, to, p, k) => {
	const full = Math.abs(x_visit(p, k) - x_rest(p, k)) || 1;
	return k.roll * Math.min(1, Math.abs(to - from) / full);
};

function enter(s, at, p, k) {
	const n = { ...s, at, t: 0, x0: s.x, turn0: s.turns, sunk0: s.sunk };
	switch (at) {
		case "in":
			return { ...n, dur: roll_dur(s.x, x_visit(p, k), p, k) };
		case "out":
			return { ...n, dur: roll_dur(s.x, x_rest(p, k), p, k) };
		case "turn": {
			// the whole batch as one motion — three pitches are not three times
			// the wait, or a burst would outlast the burst
			const n_ = Math.min(s.owed, k.cap);
			return {
				...n,
				owed: s.owed - n_,
				turn1: s.turns + k.dir * n_,
				dur: k.tick * Math.sqrt(n_),
			};
		}
		case "whirr":
			// the backlog, at a flat speed — this one is meant to be seen as work
			return {
				...n,
				owed: 0,
				turn1: s.turns + k.dir * s.owed,
				dur: Math.abs(s.owed) / k.whirr,
			};
		case "sink":
		case "lift":
			return { ...n, dur: k.sink };
		case "hold":
			return { ...n, dur: k.linger };
		default:
			return { ...n, dur: 0 };
	}
}

/**
 * One frame. `dt` is the caller's — the one rAF loop's — and nothing else in
 * here knows what time it is.
 *
 * Reduced motion walks the same path with the *travelling* phases at zero
 * duration: the gear cuts between the sliver and the half-gear, waits out the
 * linger where it can be seen, and cuts back — docs/ui/chrome.md's crossfade,
 * and the jam is already static. One code path, so there is no second one to
 * disagree with this.
 */
const MOVING = new Set(["in", "out", "turn", "whirr", "sink", "lift"]);

export function advance(s, dt, p, k, reduce = false) {
	if (s.x === null) s = { ...s, x: x_rest(p, k), x0: x_rest(p, k) };
	let n = { ...s, t: s.t + dt };
	for (let guard = 0; guard < 8; guard++) {
		const done = n.dur <= 0 ? true : n.t >= n.dur;
		// null is "stay", and it is not the same as being sent here again: a turn
		// that ends with pitches still owed starts another turn, and reading that
		// as "no change" is how the gear once span for ever
		const next = step(n, done, p, k);
		if (next === null) break;
		const over = n.dur > 0 ? n.t - n.dur : 0;
		// a phase that ran out lands; one that was *interrupted* freezes where the
		// eye last saw it
		n = enter(done ? land(n, p, k) : freeze(n, p, k), next, p, k);
		n.t = Math.max(0, over);
		if (reduce && MOVING.has(next)) n.dur = 0;
		else if (n.dur > 0 && n.t < n.dur) break;
	}
	if (n.dur > 0 && n.t >= n.dur) n = land(n, p, k);
	return n.at === REST ? { ...n, t: 0 } : n;
}

/** where the current phase leaves things, once its time is up */
function land(s, p, k) {
	switch (s.at) {
		case "in":
			return { ...s, x: x_visit(p, k) };
		case "out":
			return { ...s, x: x_rest(p, k) };
		case "turn":
		case "whirr":
			return { ...s, turns: s.turn1 };
		case "sink":
			return { ...s, sunk: 1 };
		case "lift":
			return { ...s, sunk: 0 };
		default:
			return s;
	}
}

/**
 * …and where an interrupted one leaves them: exactly where it had got to.
 *
 * News mid-exit turns the gear around from wherever it is, and that only works
 * if "wherever it is" survives the transition — `land`ing an unfinished roll
 * puts the gear home at the sliver first, so the visit it was interrupted by
 * begins with a jump to the parked pose and a fresh roll in from there. What
 * you want to see is the roll slowing, stopping, and coming back.
 */
function freeze(s, p, k) {
	const now = pose(s, p, k);
	return { ...s, x: now.x, turns: now.turns, sunk: now.sunk };
}

/** the one transition table. `null` means stay where you are. */
function step(s, done, p, k) {
	switch (s.at) {
		case REST:
			return s.owed > 0 || s.stuck ? "in" : null;
		case "in":
			return !done ? null : s.stuck ? "sink" : "turn";
		case "turn":
			return !done ? null : s.stuck ? "sink" : s.owed > 0 ? "turn" : "hold";
		case "hold":
			// a save during the beat turns it again where it stands, rather than
			// sending it home to come straight back
			if (s.stuck) return "sink";
			if (s.owed > 0) return "turn";
			return done ? "out" : null;
		case "sink":
			return done ? "stuck" : null;
		case "stuck":
			return s.stuck ? null : "lift";
		case "lift":
			// re-engaged: whirr through whatever piled up, then leave
			return !done ? null : s.owed > 0 ? "whirr" : "out";
		case "whirr":
			return !done ? null : s.stuck ? "sink" : "hold";
		case "out":
			// news mid-exit turns it around from wherever it got to — no cuckoo
			// clock, and no waiting for the door to shut first
			if (s.owed > 0 || s.stuck) return "in";
			return done ? REST : null;
		default:
			return REST;
	}
}

/**
 * What to draw, as a pure function of the phase and how far into it we are.
 * Everything the component needs and nothing it has to work out:
 *
 *   `x`      the gear's centre along the serration, module units
 *   `turns`  teeth turned by ticks — the rack's travel is minus this, in pitches
 *   `sunk`   0…1 out of mesh
 *   `busy`   is any of it worth painting
 */
export function pose(s, p, k) {
	const u = s.dur > 0 ? Math.min(1, s.t / s.dur) : 1;
	const x =
		s.at === "in" || s.at === "out"
			? lerp(s.x0, s.at === "in" ? x_visit(p, k) : x_rest(p, k), glide(u))
			: s.x;
	const turns =
		s.at === "turn"
			? lerp(s.turn0, s.turn1, settle(u))
			: s.at === "whirr"
				? lerp(s.turn0, s.turn1, u) // flat out; a whirr that eased wouldn't read as one
				: s.turns;
	const sunk =
		s.at === "sink" ? glide(u) : s.at === "lift" ? 1 - glide(u) : s.sunk;
	return {
		x: x ?? x_rest(p, k),
		turns,
		sunk,
		busy: s.at !== REST,
		stuck: s.at === "stuck" || s.at === "sink",
	};
}

/** the gear's own rotation, in degrees: what it rolled plus what it ticked.
 *  `x` is the gear's seat in the caller's *absolute* units — not its distance
 *  from its corner, which is the schedule's own number (`seat` is the one
 *  conversion) — because that is the form the no-slip law takes: the roll's
 *  turn follows the position, whichever corner the gear is parked in, and the
 *  tick (`turns`) keeps its sign wherever it stands. Mirrored pixels, never a
 *  mirrored turn (docs/ui/chrome.md, "The anatomy"). */
export const spin = (p, x, turns) => (-(x / P + turns) * 360) / p.teeth;
/**
 * …and the serration's, in module units. A tick is one pitch, the other way —
 * wrapped to one pitch, because a rack is periodic and a session's worth of
 * saves would otherwise slide it into the next county. The wrap is invisible by
 * construction: it happens at whole teeth, where the picture repeats.
 */
export const travel = (turns) => -(turns - Math.floor(turns)) * P;
