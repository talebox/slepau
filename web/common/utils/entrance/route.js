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
 * **The spin.** A gear rolling over a *running* machine cannot take its turn
 * from static rolling — the thing under it is moving, and against a
 * predecessor turning the same way the mismatch reads as a skid. Instead,
 * every surface carries the machine's own **phase field**: the extra spin,
 * anchored to zero at the seat, that keeps this gear's teeth arranged
 * against that surface exactly as its seated self is, wherever it stands —
 * well-defined because the whole layout is one chain locked at one module.
 * The trip's spin at any point is the **proximity blend** of the fields:
 * whatever the gear is touching or inside dominates; anything it is merely
 * *approaching* fades in over the last `near` units of gap, so its teeth
 * line up before they can touch. The fields disagree away from the seat
 * (measured 0.02–0.37 tooth) and the blend absorbs that in the open, where
 * teeth touch nothing and spin is friction's to give — the leeway a hand
 * takes, and nobody downstream knows a drop from a walk from a lane.
 *
 * The old greedy walk wedged in the train's crevices and called them cages.
 * The search proves a cage instead of assuming one: a null here means there
 * is genuinely no way in, given who is seated — and *who is seated* is the
 * planner's lever (`plan.js`), not this function's problem.
 */
import { rack_k, TOOTH, ADD, DED } from "../gears.js";
import { TAU, fold, bear, at_b, line_seg, arc_seg, sample } from "./segments.js";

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

	// ── the phase fields: the machine's own arrangement, anchored at the seat ──
	//
	// `pen` is signed depth past the crest kiss (positive = tip circles
	// interleaved); `E` the extra spin (deg) that keeps the gear true to this
	// surface at p, zero at the seat. All fields agree at the seat — one
	// locked chain — which is what lets the landing owe nothing to anyone.
	const fields = [...circles, ...lines].map((s) => {
		if (s.rail) {
			const kq = rack_k(s.rail);
			return {
				s,
				pen: (p) => g.r + lift - s.rail.dir * (p[s.ax] - s.rail.x),
				seat_pen: g.r + lift - s.rail.dir * (g.at[s.ax] - s.rail.x),
				E: (p) => -kq * (p[s.tv] - g.at[s.tv]) * (360 / g.teeth),
			};
		}
		const ko = (s.teeth + g.teeth) / TAU;
		const b0 = bear(g.at, s.c);
		return {
			s,
			pen: (p) => s.R - Math.hypot(p[0] - s.c[0], p[1] - s.c[1]),
			seat_pen: s.R - Math.hypot(g.at[0] - s.c[0], g.at[1] - s.c[1]),
			E: (p) => -ko * fold(bear(p, s.c) - b0) * (360 / g.teeth),
		};
	});
	/**
	 * The blended extra spin at `p`. The weights are the mechanism: on
	 * approach (gap < `near`) a surface fades in from nothing, so teeth line
	 * up *before* they can meet; once interleaved (`pen` > 0) its weight grows
	 * steeply with depth, because two disagreeing bands can't be averaged —
	 * whoever actually holds the teeth wins, and the fields only all agree at
	 * the seat, which is where a deep-in-two-bands gear is allowed to be.
	 */
	const weigh = (pen) =>
		pen <= 0 ? Math.max(0, 1 + pen / k.near) : 1 + (49 * pen) / lift;
	const field = (p) => {
		let sw = 0;
		let se = 0;
		for (const f of fields) {
			const w = weigh(f.pen(p));
			sw += w;
			se += w * f.E(p);
		}
		return sw > 1e-9 ? se / sw : 0;
	};
	/**
	 * May the gear actually *be* here, teeth and all? Interleave is allowed
	 * no deeper into anyone than the seat itself goes (everything shown is an
	 * arrangement the seated machine exhibits, moved along a surface), and
	 * off-phase by at most what the teeth themselves forgive. That is not a
	 * guess: the teeth are trapezoids, `TOOTH·P` wide at the root and half
	 * that at the tip, so two of them interleaved `pen` deep leave, per side,
	 *
	 *     slack(pen) = ½·(1 − TOOTH − TOOTH·pen / 2(ADD+DED))   teeth
	 *
	 * (the flanks' widths sum independently of where the planes cross — the x
	 * cancels). Tips are pointy: at a graze ±0.2 of a tooth passes; at full
	 * mesh ±0.07. Nine tenths of it, for the corners the linear flank ignores;
	 * the polygon oracle referees the same truth in the tests.
	 */
	const slack = (pen) =>
		0.45 * (1 - TOOTH - (TOOTH * pen) / (2 * (ADD + DED)));
	const held = (p) => {
		const e = field(p);
		for (const f of fields) {
			const d = f.pen(p);
			if (d <= 1e-9) continue;
			if (d > Math.max(f.seat_pen, 0) + 1e-3) return false;
			if (Math.abs(e - f.E(p)) * (g.teeth / 360) > slack(d)) return false;
		}
		return true;
	};
	/** a stretch of surface as a bare rolling segment; the spin comes later,
	 *  from the field, which is the whole point */
	const seg_of = (s, q0, dq, off) => {
		if (!s.rail) return arc_seg(s.c, s.mesh, q0, dq, off, 0);
		const v = [0, 0];
		v[s.tv] = Math.sign(dq);
		const n = [0, 0];
		n[s.ax] = -s.rail.dir; // from the gear's centre towards the rack
		const p0 = [0, 0];
		p0[s.ax] = s.rail.x + s.rail.dir * g.r;
		p0[s.tv] = q0;
		return line_seg(p0, v, n, Math.abs(dq), off, 0);
	};
	/** a run of surface cut into ~unit slices, so the field can bend in it */
	const sliced = (s, q0, dq, off0, off1) => {
		const len = Math.abs(dq) * (s.rail ? 1 : s.R);
		const M = Math.max(1, Math.ceil(len / 1.5));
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
	/** every station of a list of segments passes `held` — midpoints too, the
	 *  fields bend fast enough near a seat to matter between the slices */
	const guarded = (segs) =>
		segs.every((s) => held(sample(s, 0).at) && held(sample(s, 0.5).at)) &&
		held(sample(segs[segs.length - 1], 1).at);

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
			// ride the crest as far as it stays free — the steeper the descent,
			// the less phase there is left to place — but never past the drop
			// share, which is what keeps a plain landing from snapping
			const whole = seg_of(h.s, q0, dq, [lift, lift]);
			let u = 0;
			for (let i = 1; i <= N && free(sample(whole, i / N).at); i++) u = i / N;
			u = Math.min(u, 1 - k.drop);
			const tail = sliced(h.s, q0 + dq * u, dq * (1 - u), lift, 0);
			if (!guarded(tail)) continue;
			edges[from.id].push({ to: V + hi, s: h.s, q0, dq: dq * u, len: sp.len, tail });
		}
	});

	// ── lanes: straight in along a rack whose band the seat sits inside ──
	const lanes = [];
	for (const l of lines) {
		const d = l.rail.dir * (g.at[l.ax] - l.rail.x);
		if (d > g.r + lift + EPS) continue; // the seat is out of this band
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
	const segs = (pref ? pick((e) => e === pref) : null) ?? pick(() => true);
	if (!segs) return null;

	// ── the spin, in one pass: the field, read along the whole trip ──
	let prev = field(sample(segs[0], 0).at);
	for (const s of segs) {
		const next = field(sample(s, 1).at);
		s.spin = next - prev;
		prev = next;
	}
	return segs;
}
