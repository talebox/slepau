/**
 * The gear machine, solved (docs/ui/plan.md, "The gears").
 *
 * `Gears.svelte` draws what this returns and owns nothing else. Everything
 * here is geometry, so it is testable — and `gears.test.js` does test it, by
 * turning the paths back into polygons and asserting that no two meshing
 * outlines ever overlap, through a whole animation cycle.
 *
 * One import site, eight rooms:
 *
 *   - `gears/core.js`    — the vocabulary: units, tooth geometry, and the
 *     three mesh equations (gear↔gear, gear↔ring, gear↔rack) every solver
 *     speaks. The chrome's serration and seat live here too.
 *   - `gears/escape.js`  — the disengage: exact clearance along any ray, and
 *     `retract`, the shortest hop that leaves every partner a visible gap.
 *   - `gears/clutch.js`  — …and the disengage in time: how a gear coasts off
 *     the one clock and bites back onto a tooth of it.
 *   - `gears/ring.js`    — the planetary ring, packed: `solve_ring`.
 *   - `gears/train.js`   — the ring unrolled between two racks: `solve_train`.
 *   - `gears/curve.js`   — one rack and a hand-drawn shape: `solve_curve`.
 *   - `gears/finish.js`  — the worked-metal speckle both frames share.
 *   - `gears/machine.js` — *which* of the three, given a viewport and a box:
 *     `solve_machine`. The choice is geometry too, and it used to be the one
 *     piece of it living in the component.
 */
export * from "./gears/core.js";
export * from "./gears/escape.js";
export * from "./gears/clutch.js";
export * from "./gears/ring.js";
export * from "./gears/train.js";
export * from "./gears/curve.js";
export * from "./gears/machine.js";
