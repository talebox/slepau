/**
 * Which machine to draw, and the one solve behind it.
 *
 * The three solvers each answer a different shape; *choosing* between them is
 * a question with one right answer given a viewport, a box and the caller's
 * wishes, and it was the last piece of geometry left living in
 * `Gears.svelte`. It is here for the same reason as everything else in this
 * folder: the component draws what it is handed and owns nothing else — and
 * a choice that lives in a `.svelte` file is a choice no test can ask about.
 *
 * The order is the whole of it, and it is not arbitrary:
 *
 *   1. **The curve is asked first, and may decline.** It has one rack, one
 *      hand-drawn shape and no search to widen, so "does the chain sit on it"
 *      is answered by the placement itself (see `solve_curve`). A `null` is
 *      the solver's answer and not the caller's wish — and it falls through
 *      to the train exactly as it would have without the knob.
 *   2. **Then the train, narrow.** It is solved from the measured box, which
 *      is why it is asked for one.
 *   3. **Then the ring**, which depends on nothing but the gears themselves.
 *
 * Exactly one of the three is solved per call. The component used to solve
 * the ring *and* the train on every frame of a resize and throw one away.
 */
import { solve_ring } from "./ring.js";
import { solve_train } from "./train.js";
import { solve_curve } from "./curve.js";

/**
 * `lead`'s gear first, the rest in registry order.
 *
 * `solve_curve` seats `apps[0]` on the rack, so the order it is handed is the
 * design: your gear at the head — the seat at the bottom of the rack, the
 * corner a thumb is already in — and the rest climbing away from your hand.
 *
 * Only the curve reorders. The ring and the train keep registry order on
 * purpose: a launcher whose items move is a launcher you can't learn, and the
 * shortcut to the app you're in is that you're already in it. The curve is the
 * exception because its head isn't a position, it is a *seat* — the one gear
 * that meshes the driver — and the nearest thing to hand should be the thing
 * you came from.
 */
export function head_first(apps, lead) {
	const i = lead ? apps.findIndex((a) => a.name === lead) : -1;
	return i > 0 ? [apps[i], ...apps.filter((_, j) => j !== i)] : apps;
}

/**
 * Solve the machine this box, this viewport and these wishes ask for.
 *
 * Returns the solution plus the three things every layout answers in the same
 * units, so the caller can draw the shared parts without knowing which pose it
 * got:
 *
 *   - `pose`  — "ring" | "train" | "curve", the branch that won.
 *   - `sol`   — that solver's whole answer, for the parts that *are* the pose
 *               (the ring's rim, the train's racks, the curve's rail). Also
 *               what the entrance reads its rails off.
 *   - `vb`    — the viewBox, [w, h].
 *   - `gears` — the app gears, placed.
 *   - `runs`  — the driven chains, for `stalled`. The ring has none: its
 *               planets are each inside their driver, so a jam takes nothing
 *               with it.
 */
export function solve_machine(apps, opts = {}) {
	const {
		w = 0,
		h = 0,
		/** "ring" | "train" | "curve" | "curve-inv", or null to ask the viewport */
		layout = null,
		curve = false,
		/** which edge the curve's rack stands on: "right" (the thumb's) or "left".
		 * `layout: "curve-inv"` is the same wish by another name, for a caller that
		 * only has the one string to say it with (the playground's select). */
		curve_side = "right",
		narrow = false,
		lead = null,
		/** the guest door's pose: the train snaps up under the top edge */
		door = false,
		cut = 0.1,
		grain = 100,
		grain_len = 0.18,
		clear = 0.2,
	} = opts;

	// The mirror is not a fourth pose, and that is the point: it is the same
	// solver on the other edge, so every part that draws a curve keeps drawing
	// one and nothing downstream learns a new name (`sol.side` is there for the
	// one caller that has to anchor a column to it).
	const want_curve = layout ? layout === "curve" || layout === "curve-inv" : curve && narrow;
	const side = layout === "curve-inv" ? "left" : curve_side;
	const crv = want_curve
		? solve_curve(head_first(apps, lead), w, h, { grain, grain_len, side })
		: null;
	if (crv)
		return { pose: "curve", sol: crv, vb: crv.vb, gears: crv.gears, runs: crv.runs };

	// a declined curve takes the train, whichever edge it was asked for
	if (layout ? layout !== "ring" : narrow) {
		const train = solve_train(
			apps,
			w,
			h,
			door ? "top" : "center",
			grain,
			grain_len,
			clear
		);
		return {
			pose: "train",
			sol: train,
			vb: train.vb,
			gears: train.gears,
			runs: train.runs,
		};
	}

	const ring = solve_ring(apps, cut, grain, grain_len, clear);
	return {
		pose: "ring",
		sol: ring,
		vb: [ring.size, ring.size],
		gears: ring.planets,
		runs: [],
	};
}
