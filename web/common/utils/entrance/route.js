/**
 * The way in, found rather than walked: shortest path over the contact graph,
 * spun by the machine's own phase fields.
 *
 * **The geometry.** Everything the gear can ride is a one-dimensional
 * surface — each seated gear's **crest circle** (centre distance `both radii
 * + lift`) and each rack's **ride line** (`its radius + lift` off the pitch
 * line). For the moving gear's *centre*, these surfaces are also exactly the
 * floors it may not cross, so the graph is exact rather than sampled:
 *
 *   - **nodes** are points, and a point on two surfaces is one node — that
 *     is the transfer, and it costs nothing;
 *   - **spans** are the stretches between neighbouring nodes on one surface.
 *     A span is uniformly clear or uniformly blocked — its status could only
 *     flip where it crosses a floor, and every such crossing *is* a node —
 *     so one midpoint test per span decides it, exactly;
 *   - **doors** are wherever a surface leaves the frame (grown by the gear's
 *     own tip, so it starts hidden): every rail end, and any crest that
 *     pokes out — a gear may enter already riding the machine's edge;
 *   - **homes** are everywhere this gear can be put down: its driver's crest
 *     at the solved bearing (once the driver is seated), and *any rack its
 *     seat meshes* — the seat satisfies that rack's own equation, which is
 *     what the layout used it for. A gear with a rack home needs no driver
 *     on screen at all;
 *   - **drops** are the descent onto the seat: directed edges off the spans
 *     beside a home, and the only way to arrive;
 *   - **lanes** are the wedge seat's last resort. A seat can sit *inside* a
 *     rack's band without meshing it — deeper than pitch, the snake's own
 *     proven arrangement — where no crest walk can end. A hand slides the
 *     gear in along the rack, in the seated pattern, at the seat's own
 *     depth; so does this.
 *
 * **The turn.** Not this file's opinion. Every segment carries the two rates
 * the contact law gives it (`roll.js`) — degrees per unit travelled, and
 * degrees per second from the surface's own motion — and that is all anyone
 * downstream ever needs. There used to be a phase field here, blended by
 * proximity, trying to keep the gear's teeth arranged as its seated self
 * would be; it is gone, and with it the disagreement it existed to smear.
 * A rolling gear that is correctly phased *anywhere* is correctly phased
 * *everywhere*, because that is what rolling means, and the schedule pins
 * the phase true at the seat. So the walk, the descent and the lane are all
 * simply rolling, and nobody downstream knows one from another.
 *
 * The old greedy walk wedged in the train's crevices and called them cages.
 * The search proves a cage instead of assuming one: a null here means there
 * is genuinely no way in, given who is seated — and *who is seated* is the
 * planner's lever (`plan.js`), not this function's problem.
 */
import { TAU, fold, bear, at_b, line_seg, arc_seg, sample } from "./segments.js";
import { rack_vel, rates } from "./roll.js";
import { clear, fits } from "./clearance.js";

const EPS = 1e-6;
const clamp1 = (x) => (x < -1 ? -1 : x > 1 ? 1 : x);
/** bearings where circle `o` meets the line `coord[ax] = val`, if it does */
const cut = (o, ax, val) => {
	const q = ax ? (o.c[1] - val) / o.R : (val - o.c[0]) / o.R;
	if (Math.abs(q) > 1 + 1e-9) return [];
	const w = ax ? Math.asin(clamp1(q)) : Math.acos(clamp1(q));
	return ax ? [w, Math.PI - w] : [w, -w];
};

/**
 * Roll `g` in over `seated` and along `rails`, or null when no way in exists.
 * `pref` biases the doors (the curve hands every gear in up out of the bottom
 * corner — taste, honoured first); every other door stays as fallback.
 */
export function route(g, seated, rails, pref, frame, k) {
	const a = g.arrive;
	if (!a || (a.kind !== "pivot" && a.kind !== "slide")) return null;
	if (!rails.length) return null;
	const lift = k.lift;

	const circles = seated.map((o) => ({
		c: o.at,
		R: g.r + o.r + lift,
		mesh: g.r + o.r,
		teeth: o.teeth,
		name: o.name,
		/** the metal itself, because the walk has to know how fast it turns */
		gear: o,
	}));
	const lines = rails.map((rl) => ({
		rail: rl,
		ax: rl.axis,
		tv: 1 - rl.axis,
		/** the centre's coordinate across the rack while riding it */
		ride: rl.x + rl.dir * (g.r + lift),
	}));
	const at_line = (l, t) => (l.ax ? [t, l.ride] : [l.ride, t]);
	/** a centre point is free when it violates no surface's floor; its own
	 *  surface holds it at exactly the floor, which the tolerance forgives */
	const free = (p) =>
		circles.every((o) => Math.hypot(p[0] - o.c[0], p[1] - o.c[1]) >= o.R - EPS) &&
		lines.every((l) => l.rail.dir * (p[l.ax] - l.rail.x) >= g.r + lift - EPS);

	/**
	 * A stretch of surface as a rolling segment, carrying the contact law's
	 * two rates — which is the whole of what it owes anybody downstream.
	 *
	 * The rates are read at the segment's midpoint. On a crest they are
	 * constant along it and that is exact; in a descent the rolling radius
	 * creeps from tip to pitch, and taking the middle of a slice is the
	 * midpoint rule, whose error over slices this short is smaller than the
	 * numbers it is made of.
	 */
	const seg_of = (s, q0, dq, off) => {
		const mid = (off[0] + off[1]) / 2;
		if (!s.rail) {
			// riding the outside of a crest: the surface lies inward along the
			// bearing, and the travel is round it, so both follow from b alone
			const b = q0 + dq / 2;
			const n = [-Math.cos(b), Math.sin(b)];
			const e = Math.sign(dq);
			const v = [-e * Math.sin(b), -e * Math.cos(b)];
			return arc_seg(s.c, s.mesh, q0, dq, off, {
				...rates(g, { gear: s.gear, side: -1 }, mid, v, n, k),
				on: s,
			});
		}
		const v = [0, 0];
		v[s.tv] = Math.sign(dq);
		const n = [0, 0];
		n[s.ax] = -s.rail.dir; // from the gear's centre towards the rack
		const p0 = [0, 0];
		p0[s.ax] = s.rail.x + s.rail.dir * g.r;
		p0[s.tv] = q0;
		return line_seg(p0, v, n, Math.abs(dq), off, {
			...rates(g, { vel: s.rail.vel ?? rack_vel(s.rail, seated, k) }, mid, v, n, k),
			on: s,
		});
	};
	/**
	 * A run of surface cut into slices.
	 *
	 * Two things set how fine. Length, so a long arc is not one straight
	 * thought; and **how much the slice descends**, because the rolling radius
	 * walks from tip to pitch as `off` runs down and each slice holds it at
	 * one value. That is the midpoint rule, whose error is square in the step
	 * — so a step small enough in `off` makes the descent as exact as the
	 * crest, and the descent is the part the eye is actually reading teeth in.
	 */
	const sliced = (s, q0, dq, off0, off1) => {
		const len = Math.abs(dq) * (s.rail ? 1 : s.R);
		const M = Math.max(
			1,
			Math.ceil(len / 1.5),
			Math.ceil(Math.abs(off1 - off0) / (lift / 32))
		);
		const segs = [];
		for (let i = 0; i < M; i++)
			segs.push(
				seg_of(s, q0 + (dq * i) / M, dq / M, [
					off0 + ((off1 - off0) * i) / M,
					off0 + ((off1 - off0) * (i + 1)) / M,
				])
			);
		return segs;
	};
	/**
	 * A candidate descent or lane: it must clear what it is not touching, and
	 * its teeth must fit whatever it *is* down inside. The second only ever
	 * has anything to say where a seat is interleaved with two surfaces at
	 * once — the train's wedge — and there it is the whole question.
	 */
	const guarded = (segs) =>
		clear(segs, g, seated, rails, k) && fits(segs, g, seated, rails, k);

	// ── homes ──
	const homes = [];
	if (a.kind === "pivot") {
		const prev = circles.find((o) => o.name === a.after);
		if (prev) homes.push({ s: prev, q: fold(a.b) });
	}
	for (const l of lines) {
		if (Math.abs(l.rail.dir * (g.at[l.ax] - l.rail.x) - g.r) > EPS) continue;
		homes.push({ s: l, q: g.at[l.tv] });
	}
	if (!homes.length) return null;

	// ── nodes: points, each knowing every surface through it ──
	const nodes = [];
	const marks = new Map([...circles, ...lines].map((s) => [s, []]));
	const mark = (s, q, p) => {
		let n = nodes.find((n) => Math.hypot(n.p[0] - p[0], n.p[1] - p[1]) < EPS);
		if (!n) nodes.push((n = { id: nodes.length, p, on: new Map() }));
		if (!n.on.has(s)) {
			n.on.set(s, q);
			marks.get(s).push(n);
		}
		return n;
	};
	const mark_c = (o, p) => mark(o, fold(bear(p, o.c)), p);
	for (let i = 0; i < circles.length; i++)
		for (let j = i + 1; j < circles.length; j++) {
			const [A, B] = [circles[i], circles[j]];
			const D = Math.hypot(B.c[0] - A.c[0], B.c[1] - A.c[1]);
			// tangency (inner or outer) counts: one shared point is a transfer
			if (D < 1e-9 || D > A.R + B.R + 1e-9 || D < Math.abs(A.R - B.R) - 1e-9)
				continue;
			const bd = bear(B.c, A.c);
			const w = Math.acos(clamp1((A.R * A.R + D * D - B.R * B.R) / (2 * A.R * D)));
			for (const b of [bd + w, bd - w]) mark_c(B, mark_c(A, at_b(A.c, A.R, b)).p);
		}
	for (const o of circles)
		for (const l of lines)
			for (const b of cut(o, l.ax, l.ride)) {
				const p = at_b(o.c, o.R, b);
				mark(o, fold(b), p);
				mark(l, p[l.tv], p);
			}
	for (let i = 0; i < lines.length; i++)
		for (let j = i + 1; j < lines.length; j++) {
			const [A, B] = [lines[i], lines[j]];
			if (A.ax === B.ax) continue;
			const p = [0, 0];
			p[A.ax] = A.ride;
			p[B.ax] = B.ride;
			mark(A, p[A.tv], p);
			mark(B, p[B.tv], p);
		}

	// ── doors: wherever a surface leaves the frame, grown by the gear's tip ──
	const m = g.tip + 1;
	const lo = [-m, -m];
	const hi = [frame[0] + m, frame[1] + m];
	/** which end of the rails' run a door is past, for the layout's taste */
	const tv = lines[0].tv;
	const end = (p) => (p[tv] < -1e-9 ? -1 : p[tv] > frame[tv] + 1e-9 ? 1 : 0);
	const doors = [];
	for (const l of lines)
		for (const t of [lo[l.tv], hi[l.tv]])
			doors.push({ node: mark(l, t, at_line(l, t)), end: end(at_line(l, t)) });
	for (const o of circles)
		for (const ax of [0, 1])
			for (const val of [lo[ax], hi[ax]])
				for (const b of cut(o, ax, val)) {
					const p = at_b(o.c, o.R, b);
					if (p[1 - ax] < lo[1 - ax] - EPS || p[1 - ax] > hi[1 - ax] + EPS) continue;
					doors.push({ node: mark(o, fold(b), p), end: end(p) });
				}
	for (const h of homes)
		h.node = h.s.rail ? mark(h.s, h.q, at_line(h.s, h.q)) : mark(h.s, h.q, at_b(h.s.c, h.s.R, h.q));

	// ── spans: between neighbours on one surface, each decided by its midpoint ──
	const spans = [];
	for (const l of lines) {
		const ms = [...marks.get(l)].sort((x, y) => x.on.get(l) - y.on.get(l));
		for (let i = 0; i + 1 < ms.length; i++) {
			const q0 = ms[i].on.get(l);
			const dq = ms[i + 1].on.get(l) - q0;
			spans.push({ m0: ms[i], m1: ms[i + 1], s: l, q0, dq, len: dq });
		}
	}
	for (const o of circles) {
		const ms = [...marks.get(o)].sort((x, y) => x.on.get(o) - y.on.get(o));
		if (ms.length < 2) continue;
		for (let i = 0; i < ms.length; i++) {
			const m1 = ms[(i + 1) % ms.length];
			const q0 = ms[i].on.get(o);
			const dq = (i + 1 < ms.length ? m1.on.get(o) : m1.on.get(o) + TAU) - q0;
			spans.push({ m0: ms[i], m1, s: o, q0, dq, len: dq * o.R });
		}
	}

	// ── edges: transit at full lift, plus the drops, which are how you land ──
	const V = nodes.length;
	const edges = nodes.map(() => []);
	for (const { m0, m1, s, q0, dq, len } of spans) {
		if (len < 1e-9) continue;
		const mid = sample(seg_of(s, q0, dq, [lift, lift]), 0.5).at;
		if (!free(mid)) continue;
		edges[m0.id].push({ to: m1.id, s, q0, dq, len });
		edges[m1.id].push({ to: m0.id, s, q0: q0 + dq, dq: -dq, len });
	}
	const N = 12;
	homes.forEach((h, hi) => {
		for (const sp of spans) {
			if (sp.s !== h.s || sp.len < 1e-9) continue;
			if (sp.m0 !== h.node && sp.m1 !== h.node) continue;
			// oriented into the home
			const from = sp.m0 === h.node ? sp.m1 : sp.m0;
			const q0 = sp.m0 === h.node ? sp.q0 + sp.dq : sp.q0;
			const dq = sp.m0 === h.node ? -sp.dq : sp.dq;
			// Ride the crest as far as it stays free, then drop. How far to ride
			// is not taste. A descent rolls on the surface it is landing on, so
			// its phase comes out exact against *that* one — and drifts against
			// anything else it is down inside, the further the longer it runs.
			//
			// In the open nothing else is down there and the drop is the full
			// `k.drop` share, which is what keeps a plain landing from snapping.
			// In a **wedge** — the train's own arrangement, where a seat meshes
			// its neighbour *and* sits inside a rack's band — a long descent
			// grinds on the wall it is not landing on. So shorten it until the
			// teeth fit: ride further, drop later, arrive down the last of the
			// line of centres where every field is near enough zero. The metal
			// decides how much of the trip is a descent, which is the same rule
			// as everywhere else here.
			const whole = seg_of(h.s, q0, dq, [lift, lift]);
			let far = 0;
			for (let i = 1; i <= N && free(sample(whole, i / N).at); i++) far = i / N;
			let tail = null;
			let u = Math.min(far, 1 - k.drop);
			for (let i = 0; i <= N; i++) {
				const v = u + ((far - u) * i) / N;
				const t = sliced(h.s, q0 + dq * v, dq * (1 - v), lift, 0);
				if (guarded(t)) {
					[tail, u] = [t, v];
					break;
				}
			}
			if (!tail) continue;
			edges[from.id].push({ to: V + hi, s: h.s, q0, dq: dq * u, len: sp.len, tail });
		}
	});

	// ── lanes: straight in along a rack whose band the seat sits inside ──
	//
	// A lane is the one construct that spends its *whole* length with its teeth
	// down inside somebody — so it is the one place the module's opening line
	// bites: a gear can be phase-exact with one driver at a time. Rolling the
	// lane keeps it true to the rack it rides, and that is the end of what it
	// can be true to. If the corridor is narrow enough that it is *also* down
	// inside the far rack — the pinion between two counter-moving walls — then
	// no arrangement of it satisfies both, and there is no lane, whatever the
	// geometry of the centres says. That refusal is not a failure: it is what
	// sends the planner to lower a wall on last instead (`plan.js`), which is
	// how the real thing is assembled.
	const lanes = [];
	for (const l of lines) {
		const d = l.rail.dir * (g.at[l.ax] - l.rail.x);
		if (d > g.r + lift + EPS) continue; // the seat is out of this band
		const walled = lines.some(
			(o) => o !== l && o.rail.dir * (g.at[o.ax] - o.rail.x) < g.r + lift - EPS
		);
		if (walled) continue;
		for (const e of [-1, 1]) {
			const t0 = e < 0 ? lo[l.tv] : hi[l.tv];
			const dqL = g.at[l.tv] - t0;
			if (Math.abs(dqL) < 1e-9) continue;
			const segs = sliced(l, t0, dqL, d - g.r, d - g.r);
			if (!guarded(segs)) continue;
			lanes.push({ segs, len: Math.abs(dqL), end: e });
		}
	}

	// ── the shortest way from an allowed door down into any home ──
	const hunt = (allowed) => {
		const dist = new Array(V + homes.length).fill(Infinity);
		const back = dist.map(() => null);
		const done = dist.map(() => false);
		for (const d of doors) if (allowed(d.end)) dist[d.node.id] = 0;
		for (;;) {
			let u = -1;
			for (let i = 0; i < V; i++)
				if (!done[i] && dist[i] < (u < 0 ? Infinity : dist[u])) u = i;
			if (u < 0) break;
			done[u] = true;
			for (const e of edges[u])
				if (dist[u] + e.len < dist[e.to] - 1e-12) {
					dist[e.to] = dist[u] + e.len;
					back[e.to] = { from: u, e };
				}
		}
		let best = -1;
		for (let hi = 0; hi < homes.length; hi++)
			if (dist[V + hi] < (best < 0 ? Infinity : dist[V + best])) best = hi;
		if (best < 0 || !isFinite(dist[V + best])) return null;
		const run = [];
		for (let at = V + best; back[at]; at = back[at].from) run.unshift(back[at].e);
		return run;
	};
	/** the path back into sliced segments, walk then descent */
	const assemble = (run) => {
		const stretches = [];
		for (const e of run) {
			const last = stretches[stretches.length - 1];
			if (Math.abs(e.dq) < 1e-9) continue;
			if (last && last.s === e.s && Math.sign(last.dq) === Math.sign(e.dq))
				last.dq += e.dq;
			else stretches.push({ s: e.s, q0: e.q0, dq: e.dq });
		}
		const segs = stretches.flatMap(({ s, q0, dq }) => sliced(s, q0, dq, lift, lift));
		segs.push(...run[run.length - 1].tail);
		return segs;
	};
	/** the crest walk is the move; a lane is the wedge seat's last resort —
	 *  it slides through bands the walk never enters, so it never outranks a
	 *  found walk, only a refusal */
	const pick = (allowed) => {
		const walk = hunt(allowed);
		if (walk) return assemble(walk);
		let lane = null;
		for (const c of lanes)
			if (allowed(c.end) && c.len < (lane ? lane.len : Infinity)) lane = c;
		return lane ? lane.segs : null;
	};
	return (pref ? pick((e) => e === pref) : null) ?? pick(() => true);
}
