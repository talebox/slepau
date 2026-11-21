/**
 * The gear machine's vocabulary (docs/ui/plan.md, "The gears").
 *
 * Everything any solver says is said in these terms. Two gears mesh iff they
 * share a *module* (pitch diameter ÷ teeth); we fix the module at 1, which
 * leaves a gear exactly one free parameter — its tooth count. Radii, centres,
 * tooth phases, speeds and rack travel are all solved from that. Units are
 * module units; the caller scales.
 *
 * The mesh itself is three equations, each written once, here:
 *
 *   - `mesh_phase` — two external gears, at any bearing.
 *   - `ring_seat`  — a gear inside an internal ring, at any bearing.
 *   - `rack_seat`  — a gear on a rack, at any travel. A rack is the mesh
 *     equation with N → ∞, and every rack in the machine — the train's two
 *     verticals, the curve's one, the chrome's serration — is the same
 *     equation with a different orientation, so it takes the orientation as
 *     an argument instead of being written four times.
 */
import { gear_path } from "../utils_svg.js";

export const M = 1; //     module — the one thing every gear must share
export const P = Math.PI * M; // one tooth, along any pitch line
export const ADD = 0.85; // tooth reach above the pitch line
export const DED = 1.05; // …and below it (deeper, so tips clear roots)
export const TOOTH = 0.6; // tooth width at the root, in pitch units
/**
 * The air each flank leaves its partner, in module units — **per flank**, so
 * two meshing teeth stand `2·CLEAR` apart at their nearest. It is the number
 * the mesh's safety is stated in, and it is *built into the shape* rather than
 * checked after the fact: `gear()` and `rack_path()` both back their flanks
 * off by it, which leaves the tooth's centre, its slope and every phase
 * equation untouched.
 *
 * Why it has to be a constant at all: a trapezoid tooth is a *chord* of the
 * involute the same module would cut, and a chord of a convex flank lies
 * inside its gear — so the profile did always clear, but only by the chord's
 * own error: measured at 0.04 module units for the registry's tightest pair
 * (two 18t gears), and 0.038 for a 10t on a rack. That is a fortieth of a
 * pitch — under a fifth of a pixel at the settled chrome pitch — and nothing
 * can be asserted about a number that small without a sieve. `CLEAR` puts a
 * real gap under it: 0.05 per flank lifts the measured floor to 0.13, which is
 * 0.6px at the chrome's pitch (a module is 4.8px there) and a 6% narrower
 * tooth — invisible, and `gears.measure.mjs` prints the whole sweep.
 */
export const CLEAR = 0.05;
export const BACK = 4; //  backing behind a rack's root line — wide enough to carry a name, like the ring's RIM
export const RIM = 6; //   the ring's rim — wide enough to carry a name
export const PAD = 1.5; // breathing room inside the viewBox
export const STEP = 4; //  teeth travelled per cycle; the loop is seamless
export const SPACE = 0.5; // planet-to-planet gap, as a fraction of radius
export const ROWGAP = 1.2; // between stacked rows
export const REACH = 2 * ADD + 0.6; // a hanging row's far tip to the far rack
export const BOTH_BONUS = 0.12; // …worth this much size, see solve_train

export const pitch_r = (n) => (M * n) / 2;
export const wrap = (x) => x - Math.floor(x);
/** an angle folded into (-π, π] — for "how far apart", not "which way round" */
export const wrap_angle = (a) => a - 2 * Math.PI * Math.round(a / (2 * Math.PI));
export const clamp = (x) => Math.max(-1, Math.min(1, x));

/** degrees turned per cycle, as css sees them. dir +1 = CCW on screen. */
export const turn = (n, dir) => (-dir * 360 * STEP) / n;
/** label size that fits inside a gear of pitch radius r */
export const fit = (r, s) => Math.min(r * 0.48, (2.4 * r) / Math.max(s.length, 1));
/** the vertical nudge that centres a word on its anchor — an explicit `dy`
 * (~half the cap height), because WebKitGTK resolves `dominant-baseline:
 * central` toward alphabetic when the font lacks a baseline table and the
 * word rides high. Canvas plates (`textBaseline: "middle"`) need nothing. */
export const TEXT_DY = "0.35em";
/** the mean of a chain's seats — the side the rest of the machine is on */
export const centroid = (gs) =>
	gs
		.reduce((s, g) => [s[0] + g.at[0], s[1] + g.at[1]], [0, 0])
		.map((v) => v / Math.max(gs.length, 1));

/**
 * A gear whose teeth *straddle* its pitch circle: root at r∓DED, tip at
 * r±ADD. That is the whole reason teeth interlock instead of colliding — a
 * neighbour's tip lands in this one's root gap, not on its body.
 *
 * `phase` is the tooth-*centre* phase in pitch units; it is the single
 * unknown every meshing equation below solves for. `gear_path` counts its
 * offset from a tooth's leading edge, hence the −half-width below.
 *
 * The tooth is backed off `CLEAR` per flank from the trapezoid that `TOOTH`
 * and `ADD`/`DED` describe: same centre, same lean, `2·CLEAR` of air where it
 * meshes. Nothing downstream reads a tooth's *width* — every seat equation
 * below is about the tooth's centre and the pitch — so the clearance moves no
 * phase, no position and no speed.
 */
export function gear(n, phase, c, internal = false) {
	const s = internal ? -1 : 1;
	const root = pitch_r(n) - s * DED;
	const tip = root + s * (ADD + DED);
	const pitch = (2 * Math.PI) / n;
	// the tooth's width at each end, in radians: `TOOTH`'s, less the clearance
	// (an arc, so the flanks keep the lean `TOOTH` gave them)
	const across = TOOTH * pitch - (2 * CLEAR) / root;
	const edge = TOOTH * pitch * 0.5 - (2 * CLEAR) / tip;
	return gear_path({
		radius: root,
		teeth: n,
		toothHeight: s * (ADD + DED),
		toothWidth: across * root,
		tipWidth: edge,
		// `gear_path` measures its offset in pitch units from a tooth's
		// *leading edge*, which is half a drawn tooth before the centre
		toothOffset: phase - across / (2 * pitch),
		center: c,
	});
}

// ── rails ────────────────────────────────────────────────────────────────────
//
// A rail is a rack's whole identity: `{axis, x, dir}`. `axis` is which
// coordinate its pitch line is a constant of (0 = vertical, 1 = the
// serration's horizontal), `x` that constant, `dir` which way the teeth
// point along the other axis. Tooth centres sit at s = P·(j + q) along the
// free coordinate, `q` being the rack's own phase.

/** which way the free coordinate runs the gear's phase: ±1 */
export const rack_sigma = (rail) => ((rail.axis ?? 0) ? rail.dir : -rail.dir);
/** the contact bearing from a seated gear's centre to the rack, over 2π */
const rack_phi = (rail) => ((rail.axis ?? 0) ? rail.dir / 4 : (rail.dir + 1) / 4);
/** the seat equation differentiated: teeth of phase per unit of travel */
export const rack_k = (rail) => rack_sigma(rail) / P;

/**
 * Where a gear's teeth must sit to mesh a rack it rides at centre `at` — the
 * one rack equation (docs/ui/chrome.md, "The anatomy"). With s the centre's
 * coordinate along the rack, σ the orientation's sign and φ the contact
 * bearing:
 *
 *     p = σ·(s/P − q) + N·φ/2π + ½        (mod 1)
 *
 * The N·φ/2π is where the contact point sits on a gear whose phase is
 * counted from the +x axis; the ½ is the half-pitch stagger that lands a
 * rack tooth in a gear gap. What matters more than either is the *shape*:
 * p is linear in s with slope σ/P, which is rolling without slipping,
 * exactly — one pitch of travel is one tooth of turn, at every s, with
 * nothing tuned by eye. Hold s and turn the gear instead and the same
 * equation runs the other way: one tooth of turn is one pitch of rack
 * travel, which is the tick.
 */
export const rack_seat = (n, at, rail, q = 0) => {
	const s = at[(rail.axis ?? 0) ? 0 : 1];
	return wrap(rack_sigma(rail) * (s / P - q) + n * rack_phi(rail) + 0.5);
};
/** …and run backwards: the rack phase that meets a gear already wound */
export const rack_q = (n, at, rail, phase) => {
	const s = at[(rail.axis ?? 0) ? 0 : 1];
	return wrap(s / P - rack_sigma(rail) * (phase - n * rack_phi(rail) - 0.5));
};
/** the chrome's serration: a gear on a horizontal rack, teeth downward */
export const seat_h = (n, x, q = 0) => rack_seat(n, [x, 0], { axis: 1, dir: 1 }, q);

/**
 * A rack's outline — a gear of infinite radius. Teeth point along `dir`,
 * centres at s = P·(j + q). Drawn well past [s0, s1] so the travel loop
 * never shows an end. `axis` turns the same path a quarter (the serration's
 * shape, docs/ui/chrome.md, "The anatomy").
 *
 * `bend` is the optional **bent rack**: `bend(s) → dy`, in module units,
 * offsetting the height coordinate at the tooth's own place along the rack
 * (`y` on the serration, the axis the teeth grow on for any rail). Every
 * point gets it, root and tip alike — so the tooth's *height* is untouched and
 * only where it sits moves. Absent, it is the straight rack, byte for byte
 * what this always drew: every existing caller and cell is unaffected.
 * Nothing here decides *how* a rack bends (that is `@utils/serration`'s job);
 * this is only the one place a rack's shape is spelled.
 */
export function rack_path(rail, q, s0, s1, bend) {
	const dir = rail.dir;
	const root = rail.x - dir * DED;
	const tip = rail.x + dir * ADD;
	const back = rail.x - dir * (DED + BACK);
	const w = TOOTH * P;
	const over = (STEP + 2) * P;
	const [a, b] = [s0 - over, s1 + over];
	const pt = (rail.axis ?? 0) ? (s, v) => `${s} ${v}` : (s, v) => `${v} ${s}`;
	const hv = bend ? (s, v) => v + bend(s) : (s, v) => v;
	let d = `M ${pt(a, hv(a, back))} L ${pt(a, hv(a, root))}`;
	for (let j = Math.ceil(a / P - q); P * (j + q) - w / 2 < b; j++) {
		const c = P * (j + q);
		// …each flank backed off `CLEAR`, as a gear's is: the tooth keeps its
		// centre and its lean, so a rack still seats a gear by `rack_seat` alone
		const [l, r] = [c - w / 2 + CLEAR, c + w / 2 - CLEAR];
		const [ql, qr] = [c - w / 4 + CLEAR, c + w / 4 - CLEAR];
		d += ` L ${pt(l, hv(l, root))} L ${pt(ql, hv(ql, tip))}`;
		d += ` L ${pt(qr, hv(qr, tip))} L ${pt(r, hv(r, root))}`;
	}
	return d + ` L ${pt(b, hv(b, root))} L ${pt(b, hv(b, back))} Z`;
}
/** the train's vertical racks */
export const rack = (x, dir, q, y0, y1) => rack_path({ axis: 0, x, dir }, q, y0, y1);
/** the chrome's horizontal serration — `bend` as `rack_path` takes it */
export const rack_h = (y, dir, q, x0, x1, bend) =>
	rack_path({ axis: 1, x: y, dir }, q, x0, x1, bend);

// ── the chain algebra ────────────────────────────────────────────────────────

/**
 * External mesh: neighbours turn opposite ways, and the next phase follows
 * from the bearing β between the two centres:
 *
 *     p₊ = −p − ½ + (N + N₊)·β/2π + N₊/2        (mod 1)
 *
 * That holds at *any* β — which is the whole trick behind every chain here:
 * fix the shape and the phases follow, fix the phases and the shape is free.
 */
export const mesh_phase = (p, n, n2, b) =>
	wrap(-p - 0.5 + ((n + n2) * b) / (2 * Math.PI) + n2 / 2);

/**
 * Internal mesh: ring and gear turn the same way, at N_ring/N_gear. With the
 * ring's phase pinned at 0, a gear at bearing γ must sit at
 *
 *     p = ½ + (N_gear − N_ring)·γ/2π        (mod 1)
 *
 * which lands a ring tooth in a gear gap at every γ, for any tooth counts.
 */
export const ring_seat = (N, n, g) => wrap(0.5 + ((n - N) * g) / (2 * Math.PI));

/** phase and direction down a chain, once gear 0's are known */
export function wind(g, phase, dir) {
	g[0].phase = wrap(phase);
	g[0].dir = dir;
	for (let i = 1; i < g.length; i++) {
		g[i].dir = -g[i - 1].dir;
		g[i].phase = mesh_phase(g[i - 1].phase, g[i - 1].teeth, g[i].teeth, g[i].b);
	}
}

/** total centre-to-centre length of a chain's links */
export const chain_len = (rs) => rs.slice(1).reduce((s, r, i) => s + rs[i] + r, 0);

/** does any pair that *isn't* meant to mesh touch? */
export function clears(g) {
	for (let i = 0; i < g.length; i++)
		for (let j = i + 2; j < g.length; j++)
			if (
				Math.hypot(g[j].c[0] - g[i].c[0], g[j].c[1] - g[i].c[1]) <
				g[i].tip + g[j].tip + 0.3
			)
				return false;
	return true;
}

/** a solved gear's drawables: its path (centred on its own origin), speed
 * and label size. Placement stays a transform, so layouts can be tweened. */
export function dress(g) {
	g.path = gear(g.teeth, g.phase, [0, 0]);
	g.turn = turn(g.teeth, g.dir);
	g.font = fit(g.r, g.label ?? g.name ?? "");
	return g;
}

/**
 * The slot each gear of a chain drops into (docs/ui/chrome.md, "The
 * entrance"). This is the *last* thing that happens on the way in, not the
 * whole trip: `entrance.js` rolls a gear down the rack and over whatever is
 * already seated, on the crests, where there is no phase to obey — and then
 * hands it to this, the one equation it has to land on. So what a solver
 * owes the entrance is exactly what it owes the layout: which driver, and
 * where on it.
 *
 * The head lands on the rack that drives it — its `k` is the rack equation
 * differentiated, so its arrival reads as the parked gear having come with
 * you: one pitch of travel, one tooth of turn, the same equation the
 * chrome's visit uses. Everything after the head lands on the gear before
 * it, `k` being `mesh_phase` differentiated in β — and it may not roll over
 * a gear that hasn't landed (`after`): a chain is *serial*.
 */
export function arrive_chain(chain, rail, frame) {
	const head = chain[0];
	head.arrive = {
		kind: "slide",
		at: head.at,
		u: [0, 1],
		k: rack_k(rail),
		dir: head.dir,
		/** far enough to be off the frame whichever way it is sent */
		max: Math.max(head.at[1], frame[1] - head.at[1]) + head.tip,
		frame,
	};
	for (let i = 1; i < chain.length; i++)
		chain[i].arrive = {
			kind: "pivot",
			c: chain[i - 1].at,
			rad: chain[i - 1].r + chain[i].r,
			b: chain[i].b,
			k: (chain[i - 1].teeth + chain[i].teeth) / (2 * Math.PI),
			dir: chain[i].dir,
			max: Math.PI / 2,
			after: chain[i - 1].name,
			frame,
		};
}

/**
 * Who stops, once something has jammed — the component's question, answered
 * where it is testable.
 *
 * The ring drives its planets one by one, so a planet that leaves takes
 * nothing with it (no runs, nothing added). A run is a chain with a driver
 * at its head and — when it spans — another at its appointed rider, so a
 * break does not simply orphan everything past it: each side keeps whichever
 * driver it can still reach, and only a stretch cut off from *every* driver
 * stops. A jam is a wall; the racks themselves never stop, because nothing
 * in the machine drives them. The rim does.
 */
export function stalled(runs, jams) {
	const out = new Set(jams);
	if (!jams.length) return out;
	const jam = new Set(jams);
	for (const run of runs) {
		const n = run.gears.length;
		const driven = [0, ...(run.both ? [run.rider ?? n - 1] : [])];
		const live = new Set();
		for (const d of driven)
			for (const step of [1, -1])
				for (let i = d; i >= 0 && i < n; i += step) {
					if (jam.has(run.gears[i].name)) break;
					live.add(i);
				}
		run.gears.forEach((g, i) => live.has(i) || out.add(g.name));
	}
	return out;
}
