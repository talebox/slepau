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
 * Then, and only at the end, it drops the `lift` into its slot, on its
 * driver's own equation, which is the one moment the eye is reading teeth —
 * and that moment is exact. Deflating along the line of centres with the phase
 * already right only ever *increases* engagement, so the drop cannot clash
 * either. It is how a gear goes on by hand: ride the crests until you find the
 * gap.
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
 * One import site, five rooms:
 *
 *   - `entrance/knobs.js`    — the tuning surface: lift, timing, the drop.
 *   - `entrance/segments.js` — what a piece of a trip *is*: a stretch of
 *     rolling on a straight or an arc, with the turn it owes, and the one
 *     rolling law (`roll_rate`) both shapes share.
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
