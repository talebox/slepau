/**
 * The entrance, solved (docs/ui/chrome.md, "The entrance — rolling in from the
 * mesh math").
 *
 * A gear that is *moved* to a new position owes rotation; a gear that arrives
 * by **rolling** owes none — it is already turning the right way, at the right
 * speed, at every point of the trip. So the entrance is not an easing curve
 * applied to a position. It is a part being fitted: it comes in on the rack,
 * rolls along the machine that is already there, and drops into its own slot.
 *
 * **Nothing crosses open air.** That is the whole brief and it is also the
 * whole difficulty, because of one fact about gears:
 *
 * > A gear can only be phase-exact with **one** driver at a time.
 *
 * The moment it touches a second thing, its phase is asked to satisfy two
 * equations at once and they disagree. Measured on the real curve layouts, the
 * rack and the head disagree by 0.02 to 0.37 of a tooth at the very point
 * where a gear would hand off from one to the other — arbitrary, no hidden
 * consistency to exploit. A literal rolling walk over the machine therefore
 * crunches teeth at every handoff, by up to half a tooth, which at overlay
 * scale is about ten pixels of one tooth through another.
 *
 * The way out is to notice **what the walk is for**. It is not for meshing; it
 * is for getting there without floating. So the walk happens on the **crests**:
 * tip circle to tip circle, `lift` further out than mesh. There the gear is
 * visibly touching and visibly rolling, it *cannot* overlap anything (tangent
 * tip circles never intersect — the whole path is collision-free by
 * construction, not by luck), and there is no phase to obey, because riding on
 * the crests of a tooth is friction, not engagement.
 *
 * Then, and only at the end, it drops the `lift` into its slot. There is one
 * seam in the whole trip and it is at that instant: out on the crests the
 * tips are what touch, and the moment the teeth interleave the contact
 * becomes the pitch point instead. That is not a simplification to be
 * smoothed away — it is the **engagement**, the instant the teeth take over
 * from the tips, and running a ramp through it would have the gear rolling on
 * its tips while its teeth were already down inside the other's, which is a
 * grind (`roll.js` argues this out).
 *
 * Below the seam the rule is the one every gear pair obeys: the circles that
 * roll on each other are the ones that are **touching**, which partway down a
 * drop are not the nominal pitch circles — those still have `off` of daylight
 * between them — but the *operating* ones, tangent, in the tooth ratio. Get
 * that wrong and every descent turns a few percent too fast and sheds a fifth
 * of a tooth exactly where the teeth have started to interleave. Get it right
 * and the phase comes out right for the same reason it is right everywhere
 * else: a rolling gear correctly phased anywhere is correctly phased
 * everywhere, and the schedule reads backwards from the seat, where it is
 * pinned. It is how a gear goes on by hand: ride the crests until you find
 * the gap.
 *
 * Two consequences worth stating, because both look like bugs and neither is:
 *
 *   - **They all come in from the same end.** Direction used to be forced —
 *     a gear rolling *in mesh* must roll the way it turns, and chain
 *     neighbours turn opposite ways, so half of them would have had to enter
 *     from the far end of the rack. On the crests there is no mesh to obey,
 *     so every gear can come up the same rail from the same side. Half of
 *     them are therefore rolling against their resting direction on the way
 *     in and settle *through* zero as they seat. That is what actually
 *     happens to a part you roll into a running machine, and at these speeds
 *     (the walk is an order of magnitude faster than the machine's own turn)
 *     it reads as arriving and slowing down.
 *   - **Later gears travel further, and the last one climbs the lot.** The
 *     chain climbs away from the rack, so its seats are all up-and-away from
 *     the gear that drives them, and the only end you can climb a ladder from
 *     is the bottom. Each new gear therefore walks the whole flank of what is
 *     already there. That is the layout's fact, not the animation's: the trips
 *     grow because the machine does.
 *
 * One import site, nine rooms:
 *
 *   - `entrance/knobs.js`    — the tuning surface: lift, timing, the dwell.
 *   - `entrance/segments.js` — what a piece of a trip *is*: a stretch of
 *     rolling on a straight or an arc, carrying the two rates the contact
 *     law gives it and nothing else.
 *   - `entrance/roll.js`     — the contact law itself, which is the only
 *     physics in here: the touching point must have one velocity, which
 *     splits into a term proportional to travel and a term proportional to
 *     *time*, because the metal underneath is a running machine. Missing
 *     the second is a skid, and it is the skid this design was rebuilt to
 *     end — invisible against a carrier turning the other way, gross
 *     against one turning the same way. It also decides *which* radii are
 *     rolling, which is the same question asked about geometry rather than
 *     velocity, and has the same answer: whatever is actually in contact.
 *   - `entrance/clearance.js` — may the gear be here, asked once.
 *   - `entrance/route.js`    — the way in, found rather than walked: shortest
 *     path over the exact contact graph of crest circles and ride lines,
 *     from any door (a rail end, or a crest that pokes off the frame) down
 *     a *drop* — the descent onto the seat is an edge of the graph, phased
 *     to whatever it lands on: the driver's crest, or a rack the seat
 *     meshes. The greedy walk this replaced wedged in the train's crevices
 *     and called them cages; the search proves a cage instead of assuming
 *     one.
 *   - `entrance/plan.js`     — the order they come in, chosen rather than
 *     given: a route is relative to who is already there, so the planner
 *     searches assembly orders (the caller's list is taste, honoured where
 *     possible), and may hold one rack back — a corridor exactly one mesh
 *     wide is rigid with both walls up, so the last wall is lowered onto
 *     the gears, which is how the real thing is assembled.
 *   - `entrance/tempo.js`    — how the trip is *spent*, as opposed to where
 *     it goes. Rotation is slaved to travel, so any monotone map from time
 *     to distance is exactly as correct as any other and all the expression
 *     can live here: notably a **dwell**, a tooth of pause at each
 *     engagement, during which the gear does not freeze but stands being
 *     carried by the crest beneath it — which is what a part being fitted
 *     by hand actually does.
 *   - `entrance/release.js`  — when each one is let go. Not a queue: a gear
 *     waits only for the surfaces it will actually lean on, and only until
 *     it reaches them, so several are in the air at once and none of them
 *     ever meet.
 *   - `entrance/schedule.js` — the ring's orbit (its planets are inside their
 *     driver from the first frame; one arc, in mesh, exact), the timeline,
 *     and `pose`/`rack_in` — everything as a pure function of `t`, advanced
 *     by the caller's one rAF loop (docs/ui/chrome.md, "One clock").
 *
 * Only a layout with no rails at all leaves a gear nothing to arrive on; it
 * fades in where it belongs, in its turn, because one that were simply
 * present from the first frame is one the others would roll straight through.
 */
export { KNOBS } from "./entrance/knobs.js";
export { start, advance, done, frame_in, rack_in, pose } from "./entrance/schedule.js";
