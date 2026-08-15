/**
 * The gear machine, solved (docs/ui/plan.md, "The gears").
 *
 * `Gears.svelte` draws what this returns and owns nothing else. Everything
 * here is geometry, so it is testable — and `gears.test.js` does test it, by
 * turning the paths back into polygons and asserting that no two meshing
 * outlines ever overlap, through a whole animation cycle.
 *
 * Two gears mesh iff they share a *module* (pitch diameter ÷ teeth). We fix
 * the module at 1, which leaves a gear exactly one free parameter — its
 * tooth count. Radii, centres, tooth phases, speeds and rack travel are all
 * solved from that, so growing an island or adding one re-solves the picture
 * instead of breaking it. Units are module units; the caller scales.
 */
import { gear_path, polarToCartesian } from "./utils_svg.js";

export const M = 1; //     module — the one thing every gear must share
export const P = Math.PI * M; // one tooth, along any pitch line
export const ADD = 0.85; // tooth reach above the pitch line
export const DED = 1.05; // …and below it (deeper, so tips clear roots)
export const TOOTH = 0.6; // tooth width at the root, in pitch units
export const BACK = 4; //  backing behind a rack's root line — wide enough to carry a name, like the ring's RIM
export const RIM = 6; //   the ring's rim — wide enough to carry a name
export const PAD = 1.5; // breathing room inside the viewBox
export const STEP = 4; //  teeth travelled per cycle; the loop is seamless
export const SPACE = 0.5; // planet-to-planet gap, as a fraction of radius
export const FOLD = 78; // steepest fold a row will try, in degrees
export const ROWGAP = 1.2; // between stacked rows
export const REACH = 2 * ADD + 0.6; // a hanging row's far tip to the far rack
export const BOTH_BONUS = 0.12; // …worth this much size, see solve_train
const SPANS = 36; //       how finely we search the rack spacing

export const pitch_r = (n) => (M * n) / 2;
const wrap = (x) => x - Math.floor(x);
/** an angle folded into (-π, π] — for "how far apart", not "which way round" */
const wrap_angle = (a) => a - 2 * Math.PI * Math.round(a / (2 * Math.PI));

/**
 * The finish, in both poses: short notches scattered over a band.
 *
 * Scattered, and therefore *seeded* — same machine, same speckle, every time.
 * This file's contract is that the layout is a pure function of its input (see
 * the test of the same name), and a texture that reshuffled itself on every
 * re-solve would be a surface that crawled whenever the window moved. The
 * generator is the plainest LCG there is; nothing here needs randomness to be
 * good, only to be repeatable.
 */
const seeded = (s) => () => ((s = (s * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
/**
 * One notch: a short segment along `way` — the direction the surface travels
 * — leaned off it by `j`. Along the travel, because that is how a part is
 * worked as it moves; marks square to it would read as knurling, which is a
 * grip, not a finish.
 */
const notch = (p, way, half, j) => {
	const n = [way[1], -way[0]];
	const d = [
		(Math.cos(j) * way[0] + Math.sin(j) * n[0]) * half,
		(Math.cos(j) * way[1] + Math.sin(j) * n[1]) * half,
	];
	return `M ${p[0] - d[0]} ${p[1] - d[1]} L ${p[0] + d[0]} ${p[1] + d[1]} `;
};
/** degrees turned per cycle, as css sees them. dir +1 = CCW on screen. */
const turn = (n, dir) => (-dir * 360 * STEP) / n;
/** label size that fits inside a gear of pitch radius r */
const fit = (r, s) => Math.min(r * 0.48, (2.4 * r) / Math.max(s.length, 1));

/**
 * A gear whose teeth *straddle* its pitch circle: root at r∓DED, tip at
 * r±DED. That is the whole reason teeth interlock instead of colliding — a
 * neighbour's tip lands in this one's root gap, not on its body.
 *
 * `phase` is the tooth-*centre* phase in pitch units; it is the single
 * unknown every meshing equation below solves for. `gear_path` counts its
 * offset from a tooth's leading edge, hence the −TOOTH/2.
 */
export function gear(n, phase, c, internal = false) {
	const s = internal ? -1 : 1;
	const root = pitch_r(n) - s * DED;
	return gear_path({
		radius: root,
		teeth: n,
		toothHeight: s * (ADD + DED),
		toothWidth: (TOOTH * 2 * Math.PI * root) / n,
		toothOffset: phase - TOOTH / 2,
		center: c,
	});
}

/**
 * A vertical rack — a gear of infinite radius. Teeth point along `dir`,
 * centres at y = P·(j + q). Drawn well past [y0, y1] so the travel loop
 * never shows an end.
 */
export function rack(x, dir, q, y0, y1) {
	const root = x - dir * DED;
	const tip = x + dir * ADD;
	const back = x - dir * (DED + BACK);
	const w = TOOTH * P;
	const over = (STEP + 2) * P;
	const [a, b] = [y0 - over, y1 + over];
	let d = `M ${back} ${a} L ${root} ${a}`;
	for (let j = Math.ceil(a / P - q); P * (j + q) - w / 2 < b; j++) {
		const c = P * (j + q);
		d += ` L ${root} ${c - w / 2} L ${tip} ${c - w / 4}`;
		d += ` L ${tip} ${c + w / 4} L ${root} ${c + w / 2}`;
	}
	return d + ` L ${root} ${b} L ${back} ${b} Z`;
}

/**
 * A horizontal rack — the vertical one turned a quarter, and the serration's
 * shape (docs/ui/chrome.md, "The anatomy"). Teeth point along `dir` in y (+1
 * = downwards, which puts the backing above and the gear below), centres at
 * x = P·(j + q). Drawn well past [x0, x1], same as `rack`, so the travel loop
 * never shows an end.
 */
export function rack_h(y, dir, q, x0, x1) {
	const root = y - dir * DED;
	const tip = y + dir * ADD;
	const back = y - dir * (DED + BACK);
	const w = TOOTH * P;
	const over = (STEP + 2) * P;
	const [a, b] = [x0 - over, x1 + over];
	let d = `M ${a} ${back} L ${a} ${root}`;
	for (let j = Math.ceil(a / P - q); P * (j + q) - w / 2 < b; j++) {
		const c = P * (j + q);
		d += ` L ${c - w / 2} ${root} L ${c - w / 4} ${tip}`;
		d += ` L ${c + w / 4} ${tip} L ${c + w / 2} ${root}`;
	}
	return d + ` L ${b} ${root} L ${b} ${back} Z`;
}

/**
 * Where a gear's teeth must sit to mesh a horizontal rack it rides at centre
 * x — the chrome's one equation (docs/ui/chrome.md, "The anatomy"). The rack's
 * pitch line is one pitch radius above the centre, its teeth at x = P·(j + q):
 *
 *     p = x/P − q + N/4 + ½        (mod 1)
 *
 * The N/4 is where the contact point sits on a gear whose phase is counted
 * from the +x axis; the ½ is the half-pitch stagger that lands a rack tooth in
 * a gear gap. What matters more than either is the *shape*: p is linear in x
 * with slope 1/P, which is rolling without slipping, exactly — one pitch of
 * travel is one tooth of turn, at every x, with nothing tuned by eye. Hold x
 * and turn the gear instead and the same equation runs the other way: one
 * tooth of turn is one pitch of rack travel, which is the tick.
 */
export const seat_h = (n, x, q = 0) => wrap(x / P - q + n / 4 + 0.5);

/**
 * How much room a partner leaves a gear of tip radius `tip` standing at `at`:
 * ≥ 0 is clear, < 0 is meshed (or crashed). Three kinds, because the machine
 * has three: an ordinary gear, the ring it sits *inside*, and a rack.
 */
function clearance(at, tip, p) {
	// `axis` is which coordinate the rack's pitch line is a constant of: 0 for
	// the train's vertical racks, 1 for the serration, which is the same rack
	// turned a quarter (see `rack_h`).
	if (p.kind === "rack") return p.dir * (at[p.axis ?? 0] - p.x) - tip - ADD;
	const d = Math.hypot(at[0] - p.c[0], at[1] - p.c[1]);
	return p.internal ? p.tip - d - tip : d - p.tip - tip;
}

/**
 * How wide the gap has to be to *read* as one, and the whole of the disengage's
 * taste: one tooth's reach, which is a little under half a tooth's height. In
 * module units, so it is the same fraction of a tooth at every pitch and there
 * is no pixel knob to drift.
 */
export const GAP = ADD;

/**
 * The smallest step along `u` that leaves every partner `margin` clear, or null
 * if no step does. Scanned, then bisected, rather than bisected outright:
 * clearance is *not* monotone in the distance — a planet leaving its ring
 * inwards clears at 2·ADD and fouls it again on the far side, and a gear
 * stepping off a rack walks into its neighbour — so what we want is the first
 * crossing, and only that one is well defined. Asking for the margin *here*,
 * rather than adding it to the answer afterwards, is the difference: some of
 * these openings are thin, and a distance nudged past one lands back in mesh.
 */
function reach(at, tip, u, ps, margin, far) {
	const gap = (d) =>
		Math.min(...ps.map((p) => clearance([at[0] + u[0] * d, at[1] + u[1] * d], tip, p)));
	const step = far / 192;
	let lo = 0;
	for (let d = step; d <= far; d += step) {
		if (gap(d) < margin) {
			lo = d;
			continue;
		}
		let hi = d;
		for (let i = 0; i < 40; i++) {
			const m = (lo + hi) / 2;
			if (gap(m) >= margin) hi = m;
			else lo = m;
		}
		return hi;
	}
	return null;
}

/**
 * The disengage (docs/ui/chrome.md, "Home is the machine unfolded"): where a
 * gear goes when it drops out of mesh, and how far. Both are geometry, so both
 * are solved here — against the very partners the mesh was solved against —
 * rather than being a hand-picked offset that stops being true the first time
 * an island changes size.
 *
 * The rule is the only one that needs no taste: **the shortest displacement, in
 * any direction, that leaves every partner a visible `GAP` — and it has to be
 * short.** So we sweep the directions rather than guess a few: a gear mid-chain
 * has a partner on each side and leaves sideways, a planet falls into the
 * ring's hole, a gear on a rack steps off it, and none of those three had to be
 * written down.
 *
 * The bound is not decoration. Without it the sweep will happily *pass through*
 * a neighbour and report the clearance on its far side — which is a real gap,
 * three radii away, and reads as the gear having left the building rather than
 * having dropped out of mesh. A disengage is a hop off the bearing, so nothing
 * further than the gear's own tip radius counts as one.
 *
 * `strangers` are the gears this one was never meshed with: they can't say
 * where it goes, but they can veto an escape that would crash into them.
 * `away` breaks the many ties — a chain's two sideways escapes cost exactly
 * the same — towards the side of the line the rest of the machine isn't on.
 *
 * **`d = 0` means pinned**, and it is a real answer, not a failure. A lone gear
 * with a rack on each side has nowhere to go, and a chain hemmed in by both
 * racks has nowhere *short*: sideways is a rack and lengthways is a neighbour.
 * The train is honestly tighter than the ring, and a machine that can't
 * disengage a gear has to say so some other way — which is exactly the question
 * docs/ui/chrome.md leaves to the playground.
 */
export function retract(at, tip, ps, away = at, strangers = []) {
	if (!ps.length) return { u: [0, 1], d: 2 * ADD };
	const TRIES = 96;
	const outs = [];
	for (let i = 0; i < TRIES; i++) {
		const a = (2 * Math.PI * i) / TRIES;
		const u = [Math.cos(a), Math.sin(a)];
		const d = reach(at, tip, u, ps, GAP, tip);
		if (d === null) continue;
		if (strangers.some((g) => clearance([at[0] + u[0] * d, at[1] + u[1] * d], tip, g) < 0))
			continue;
		outs.push({ u, d, free: -((away[0] - at[0]) * u[0] + (away[1] - at[1]) * u[1]) });
	}
	if (!outs.length) return { u: [0, 0], d: 0 };
	const least = Math.min(...outs.map((o) => o.d));
	const { u, d } = outs
		.filter((o) => o.d <= least * 1.02)
		.reduce((a, b) => (b.free > a.free ? b : a));
	return { u, d };
}

/**
 * The smallest ring that still lets every planet clear its neighbours — so
 * adding an island, or growing one, widens the ring instead of overlapping
 * it.
 */
export function ring_teeth(rs) {
	const n = rs.length;
	const clears = (R) =>
		n < 2 ||
		rs.every((r, i) => {
			const o = rs[(i + 1) % n];
			const d = (2 * Math.PI) / n;
			const gap = Math.hypot(R - r - (R - o) * Math.cos(d), (R - o) * Math.sin(d));
			return gap >= r + o + SPACE * Math.max(r, o);
		});
	let N = Math.ceil(2 * (2 * Math.max(...rs) + 1.5));
	while (N < 800 && !clears(N / 2)) N++;
	return N;
}

/**
 * The planetary ring: app gears mesh *inside* the talebox ring.
 *
 * Internal mesh, so ring and planets turn the same way, at N_ring/N_planet.
 * With the ring's phase pinned at 0, a planet at bearing γ must sit at
 *
 *     p = ½ + (N_planet − N_ring)·γ/2π          (mod 1)
 *
 * which lands a ring tooth in a planet gap at every γ, for any tooth counts.
 * Nothing here is tuned by eye.
 *
 * `apps` is [{ name, label, teeth, … }]; every field is carried through.
 * Paths — the ring's and every planet's — are centred on their own origin;
 * `c` and `at` say where they go. Same contract as solve_train, and for the
 * same reason: placement is a transform, so it can be tweened.
 *
 * `grain` scatters short notches across the rim band — a worked surface, in
 * the same units as everything else. `grain_len` is their length as a fraction
 * of the band's width.
 *
 * `cut` is the etch's relief, as a fraction of the rim word's cap height — how
 * far the groove's two walls sit either side of its floor. It is here and not
 * in CSS because it is *geometry*: a `<text>` carrying a `<textPath>` has its
 * own x/y ignored, so each wall needs its own arc. It is a parameter and not a
 * constant because it and the etch's *tones* have to be judged together — loud
 * tones on a hairline offset is the trap that ate an afternoon (see /web/hue).
 */
export function solve_ring(apps, cut = 0.1, grain = 100, grain_len = 0.18, clear = 0.2) {
	// (no `rails`: a planet is inside its driver from the first frame, so there
	// is no outside to be delivered from — see `entrance.js`)
	const rs = apps.map((a) => pitch_r(a.teeth));
	const N = ring_teeth(rs.length ? rs : [pitch_r(26)]);
	const R = pitch_r(N);
	const outer = R + DED + RIM;
	const size = 2 * (outer + PAD);
	const c = [size / 2, size / 2];
	const n = apps.length;

	const planets = apps.map((a, i) => {
		const g = Math.PI / 2 - (2 * Math.PI * i) / n; // from the top, clockwise
		const at = polarToCartesian(g, R - rs[i], c);
		const phase = wrap(0.5 + ((a.teeth - N) * g) / (2 * Math.PI));
		return {
			...a,
			r: rs[i],
			tip: rs[i] + ADD,
			at,
			phase,
			path: gear(a.teeth, phase, [0, 0]),
			turn: turn(a.teeth, 1),
			font: fit(rs[i], a.label ?? a.name ?? ""),
			// How it gets here (docs/ui/chrome.md, "The entrance"): around the
			// ring it will sit in, which is the only path along which its phase is
			// known at every point. The equation above *is* that path — `k` is it,
			// differentiated, and nothing else about the trip has to be authored.
			arrive: {
				kind: "orbit",
				c,
				rad: R - rs[i],
				b: g,
				/** teeth of phase per radian of bearing */
				k: (a.teeth - N) / (2 * Math.PI),
				/** every planet turns the ring's way (internal mesh) */
				dir: 1,
				// No `after` and no `frame`, and both for the same reason: a planet's
				// driver is the *ring*, which is on screen from the first frame and
				// wraps the whole layout. There is nothing to wait for, and no
				// outside to fly in from that isn't through the rim. So they may all
				// come at once, and the stagger is purely for the look of it.
				//
				// Never a whole spacing, though, or a planet sets off from the seat of
				// the one before it and they arrive through each other.
				max: Math.PI / Math.max(n, 1),
			},
		};
	});
	// Where each planet goes if it drops out of mesh: inwards, towards the hole,
	// which is the one place a planetary ring is guaranteed to have room. The
	// solver is told so rather than told the answer (docs/ui/chrome.md).
	const inner = { c, tip: R - ADD, internal: true };
	planets.forEach((p, i) => {
		p.retract = retract(
			p.at,
			p.tip,
			[inner],
			c,
			planets.flatMap((o, j) => (j === i ? [] : [{ c: o.at, tip: o.tip }]))
		);
	});

	// the rim's name arcs, centred top and bottom. Both run left → right
	// across their side of the circle, so both read upright.
	const tr = R + DED + RIM / 2;
	const arc = (a0, a1, sweep, dr = 0) => {
		const r = tr + dr;
		return (
			`M ${polarToCartesian(a0, r, [0, 0]).join(" ")} A ${r} ${r} 0 0 ${sweep} ` +
			polarToCartesian(a1, r, [0, 0]).join(" ")
		);
	};
	// …and the same arcs either side, for the etch's two walls to ride: `hi`
	// under the letters, `lo` over them. Upright at the top means glyphs grow
	// outward, so their underside is inward; at the bottom, the reverse.
	const font = RIM * 0.62;
	const ETCH = font * cut;
	// …and the sub-line rides a hair up from the band's centre — "up" from the
	// letters' own point of view, which at the bottom of the circle is inward.
	// By eye: it sat low against the wordmark opposite it.
	const SUB = RIM * 0.15;

	/**
	 * The rim's finish (see `notch`), one path for the lot of them.
	 *
	 * The two word arcs are kept clear. The rim's words turn with the rim, so
	 * the exclusion is a fixed wedge in the ring's own frame — no texture ever
	 * drifts behind a letter. `clear` is how much of each word arc it takes,
	 * centred on the arc, because the arcs are the only measure of the words
	 * this file has: the glyphs are laid out by the browser, not here.
	 */
	const notches = (() => {
		if (grain <= 0) return "";
		const rand = seeded(20250814);
		const inner = R + DED;
		const band = outer - inner;
		const len = band * grain_len;
		// the word arcs above span 0.76π each, centred on top and bottom
		const keep = Math.max(0, clear) * 0.38 * Math.PI;
		const behind = (a) => {
			if (keep <= 0) return false;
			const d = Math.abs(wrap_angle(a - Math.PI / 2));
			return d < keep || Math.PI - d < keep;
		};
		let d = "";
		for (let i = 0; i < grain; i++) {
			// a notch that lands on a word is re-drawn rather than dropped, so the
			// knob still means "this many marks" once the words have their room
			let a = rand() * 2 * Math.PI;
			for (let t = 0; t < 8 && behind(a); t++) a = rand() * 2 * Math.PI;
			if (behind(a)) continue;
			// inset from both edges: a notch straddling the silhouette reads as a
			// nick in the part, not a mark on it
			const p = polarToCartesian(a, inner + band * (0.1 + 0.8 * rand()), [0, 0]);
			const m = Math.hypot(p[0], p[1]) || 1;
			// the ring travels along its tangent — taken from the point rather than
			// the angle, so this owes nothing to polar conventions
			const way = [-p[1] / m, p[0] / m];
			const j = (rand() - 0.5) * 0.9;
			d += notch(p, way, (len * (0.35 + 0.65 * rand())) / 2, j);
		}
		return d;
	})();

	return {
		size,
		frame: [size, size],
		c,
		teeth: N,
		outer,
		// rim, then the inward teeth — wound the other way, so the middle is a
		// hole and not a disc
		path:
			`M ${-outer} 0 a ${outer} ${outer} 0 1 1 ${2 * outer} 0 ` +
			`a ${outer} ${outer} 0 1 1 ${-2 * outer} 0 z ${gear(N, 0, [0, 0], true)}`,
		turn: turn(N, 1),
		top: arc(Math.PI * 0.88, Math.PI * 0.12, 1),
		bottom: arc(Math.PI * 1.12, Math.PI * 1.88, 0, -SUB),
		top_hi: arc(Math.PI * 0.88, Math.PI * 0.12, 1, -ETCH),
		top_lo: arc(Math.PI * 0.88, Math.PI * 0.12, 1, ETCH),
		bottom_hi: arc(Math.PI * 1.12, Math.PI * 1.88, 0, ETCH - SUB),
		bottom_lo: arc(Math.PI * 1.12, Math.PI * 1.88, 0, -ETCH - SUB),
		font,
		cut,
		grain: notches,
		// what the planets leave free in the middle — the centre label's box
		hole: R - 2 * Math.max(...rs, 0) - ADD,
		planets,
	};
}

/**
 * One row of meshing gears, folded at ±`th`, running towards `out` (+1 = to
 * the right, away from the left rack; −1 = the mirror).
 *
 * External mesh, so neighbours turn opposite ways, and each next gear follows
 * from the bearing β between the two centres:
 *
 *     p₊ = −p − ½ + (N + N₊)·β/2π + N₊/2        (mod 1)
 *
 * That holds at *any* β — which is the whole trick behind `solve_train`. The
 * fold is free, so the same row can lie flat or stack into a column and the
 * teeth stay meshed either way. Positions here are local: gear 0 at the
 * origin. Phases come later, once the row knows where it sits.
 */
function row(items, th, out) {
	const g = items.map((a) => ({
		...a,
		r: pitch_r(a.teeth),
		tip: pitch_r(a.teeth) + ADD,
	}));
	g[0].c = [0, 0];
	for (let i = 1; i < g.length; i++) {
		const d = g[i - 1].r + g[i].r;
		// the first fold goes *down*, so a row reads in order from the top and
		// the stack of rows reads in order too
		const fold = (i % 2 ? -1 : 1) * th;
		const b = out > 0 ? fold : Math.PI - fold; // mirrored for a right-hand row
		g[i].b = b;
		g[i].c = [g[i - 1].c[0] + d * Math.cos(b), g[i - 1].c[1] - d * Math.sin(b)];
	}
	g.out = out;
	return g;
}

/** total centre-to-centre length of a row's links */
const chain_len = (rs) => rs.slice(1).reduce((s, r, i) => s + rs[i] + r, 0);
const clamp = (x) => Math.max(-1, Math.min(1, x));

/** phase and direction, once gear 0's are known */
function wind(g, phase, dir) {
	g[0].phase = wrap(phase);
	g[0].dir = dir;
	for (let i = 1; i < g.length; i++) {
		g[i].dir = -g[i - 1].dir;
		g[i].phase = wrap(
			-g[i - 1].phase -
				0.5 +
				((g[i - 1].teeth + g[i].teeth) * g[i].b) / (2 * Math.PI) +
				g[i].teeth / 2
		);
	}
}

/** does any pair that *isn't* meant to mesh touch? */
function clears(g) {
	for (let i = 0; i < g.length; i++)
		for (let j = i + 2; j < g.length; j++)
			if (Math.hypot(g[j].c[0] - g[i].c[0], g[j].c[1] - g[i].c[1]) < g[i].tip + g[j].tip + 0.3)
				return false;
	return true;
}

/** as even a split as the count allows, in order */
function split(a, k) {
	const out = [];
	for (let i = 0, r = 0; r < k; r++) {
		const m = Math.ceil((a.length - i) / (k - r));
		out.push(a.slice(i, i + m));
		i += m;
	}
	return out;
}

const lo_of = (g) => Math.min(...g.map((x) => x.c[1] - x.tip));
const hi_of = (g) => Math.max(...g.map((x) => x.c[1] + x.tip));

/**
 * Lay the gears out between two racks whose pitch lines are `W` apart.
 * Local frame: the left rack is x = 0, the stack starts at y = 0. Returns
 * null if it can't be made to fit; the search just moves on.
 *
 * Two shapes come out of here, and the split is not aesthetic — it is what
 * the phase equations allow (see solve_train's header):
 *   - `build_rows` — independent rows, for the two cases where they work:
 *     the single flat row, and the column of lone gears each spanning both
 *     racks (the phone layout).
 *   - `build_snake` — everything in between is one serpentine chain, so no
 *     part of the machine is ever disjoint from the rest.
 */
function build(apps, rows, W) {
	return rows === 1 || rows >= apps.length
		? build_rows(apps, rows, W)
		: build_snake(apps, rows, W);
}

function build_rows(apps, rows, W) {
	const gs = [];
	const chunks = split(apps, rows);
	for (let i = 0; i < chunks.length; i++) {
		const c = chunks[i];
		const rs = c.map((a) => pitch_r(a.teeth));
		const sum = chain_len(rs);
		const ends = rs[0] + rs[rs.length - 1];
		// Can this row reach *both* racks? It has one free phase to spend and
		// two racks to satisfy — unless its gear count is odd, when the row's own
		// height takes up the slack (`base`, below). A single row is always fine:
		// nothing else is using the far rack, so its phase is ours to set.
		const both = (rows === 1 || c.length % 2 === 1) && Math.abs(W - ends) <= sum + 1e-9;
		const out = both || i % 2 === 0 ? 1 : -1;
		const want = both ? W : W - REACH; // a hanging row stops just short
		const g = row(c, sum ? Math.acos(clamp((want - ends) / sum)) : 0, out);
		if (!clears(g)) return null;
		g.both = both;
		if (both && rows > 1) {
			// Where this row is allowed to sit. Solving both rack equations at once
			// (with q_left = q_right = 0) leaves
			//     2·y₀/P ≡ N₀/2 + C + 1 − Δ/P   (mod 1)
			// so the row's height is quantised to half a tooth — C is the last
			// gear's phase when the first one's is zero, Δ the row's own rise.
			wind(g, 0, -1);
			g.base =
				(g[0].teeth / 2 +
					g[g.length - 1].phase +
					1 -
					(g[g.length - 1].c[1] - g[0].c[1]) / P) /
				2;
		} else if (!both) {
			const far =
				out > 0
					? rs[0] + Math.max(...g.map((x) => x.c[0] + x.tip))
					: rs[0] - Math.min(...g.map((x) => x.c[0] - x.tip));
			if (far > W - ADD - 0.3) return null; // it would foul the far rack
		}
		gs.push(g);
	}

	let y = 0;
	for (const g of gs) {
		let ry = y - lo_of(g); // gear 0 sits at the row's local origin
		if (g.base !== undefined)
			ry = P * (g.base + Math.ceil((ry / P - g.base) * 2 - 1e-9) / 2);
		g.origin = [g.out > 0 ? g[0].r : W - g[0].r, ry];
		y = ry + hi_of(g) + ROWGAP;
	}
	return {
		kind: "rows",
		gs,
		W,
		w: W + 2 * (DED + BACK) + 2 * PAD,
		cross: y - ROWGAP + 2 * PAD,
		spans: gs.filter((g) => g.both).length,
	};
}

/**
 * One chain, folded into `rows` passes that alternate direction — the ring
 * unrolled *and* still whole. Every gear meshes the next (the fold between
 * passes is just one more link), the head meshes the left rack, and the
 * right rack rides one gear at a right edge.
 *
 * Why a chain is always solvable where separate rows are not: each rack
 * equation eats one free phase, and separate rows share the two racks — so
 * only the first row gets them for free. A single chain brings exactly one
 * free phase and finds *both* rack phases still unclaimed: two equations,
 * three unknowns. No height quantisation, no parity condition.
 *
 * Why the rider must sit at an even chain index: direction alternates along
 * a chain, and a rack can only serve gears turning one way. The head (index
 * 0) takes the left rack, so the right rack's gear must match its parity —
 * which is also exactly what makes the right rack run opposite the left,
 * i.e. what unrolling a ring means. A right edge is the last gear of a
 * left-to-right pass or the first of a right-to-left one; two consecutive
 * edges straddle the parity, so a rider always exists.
 */
function build_snake(apps, rows, W) {
	const chunks = split(apps, rows);
	// the rider: the topmost even-indexed right-edge gear (never the head)
	let rider = -1;
	for (let k = 0, at = 0; k < chunks.length; at += chunks[k++].length) {
		const e = k % 2 === 0 ? at + chunks[k].length - 1 : at;
		if (rider < 0 && e > 0 && e % 2 === 0) rider = e;
	}
	const chain = [];
	for (let k = 0, at = 0; k < chunks.length; at += chunks[k++].length) {
		const c = chunks[k];
		const dirx = k % 2 ? -1 : 1;
		const rs = c.map((a) => pitch_r(a.teeth));
		const sum = chain_len(rs);
		// The pass's start: the head's rack seat, the rider's, or just clear of
		// the near rack. Its far end: the rider's exact seat, else across —
		// stopping REACH short of the far rack, which also lands it right where
		// the next pass has to start.
		const x0 =
			k === 0
				? rs[0]
				: rider === at
					? W - rs[0]
					: dirx > 0
						? rs[0] + REACH
						: W - rs[0] - REACH;
		const last = rs[rs.length - 1];
		const xe =
			rider === at + c.length - 1 && dirx > 0
				? W - last
				: dirx > 0
					? W - last - REACH
					: last + REACH;
		const t = sum ? ((xe - x0) * dirx) / sum : 0;
		if (rider === at + c.length - 1 && Math.abs(t) > 1 + 1e-9) return null; // seat out of reach
		const g = row(c, Math.acos(clamp(t)), dirx);
		// hang the pass off the previous one — the fold is one more mesh, so
		// the link is exactly centre-distance long, like every other
		let y0 = 0;
		if (k) {
			const e = chain[chain.length - 1];
			const d = e.r + g[0].r;
			const dd = d * d - (x0 - e.c[0]) * (x0 - e.c[0]);
			if (dd < 0) return null; // the fold can't reach
			y0 = e.c[1] + Math.sqrt(dd);
			g[0].b = Math.atan2(-(y0 - e.c[1]), x0 - e.c[0]);
		}
		for (const gg of g) gg.c = [gg.c[0] + x0, gg.c[1] + y0];
		chain.push(...g);
	}
	const top = Math.min(...chain.map((g) => g.c[1] - g.tip));
	chain.forEach((g) => (g.c = [g.c[0], g.c[1] - top]));
	if (!clears(chain)) return null;
	// nothing but the head may foul the left rack, nothing but the rider the right
	for (let i = 0; i < chain.length; i++) {
		if (i > 0 && chain[i].c[0] - chain[i].tip < ADD + 0.3) return null;
		if (i !== rider && chain[i].c[0] + chain[i].tip > W - ADD - 0.3) return null;
	}
	chain.origin = [0, 0];
	chain.out = 1;
	chain.both = true;
	chain.rider = rider;
	return {
		kind: "snake",
		gs: [chain],
		W,
		w: W + 2 * (DED + BACK) + 2 * PAD,
		cross: Math.max(...chain.map((g) => g.c[1] + g.tip)) + 2 * PAD,
		spans: 1,
	};
}

// ── the curve ───────────────────────────────────────────────────────────────

/** a cubic, and its length, by the plainest means there is */
const bez = (p, t) => {
	const u = 1 - t;
	const [a, b, c, d] = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
	return [
		a * p[0][0] + b * p[1][0] + c * p[2][0] + d * p[3][0],
		a * p[0][1] + b * p[1][1] + c * p[2][1] + d * p[3][1],
	];
};


/**
 * The next seat along the curve: the first t past `t0` whose point is exactly
 * `d` from `c`. Scanned then bisected, the same shape as `reach` and for the
 * same reason — the chord distance is only reliably monotone until the curve
 * turns back on itself, so what is wanted is the *first* crossing.
 *
 * null means the curve ran out, which is the one honest failure here.
 */
function walk(p, t0, c, d) {
	const far = (t) => Math.hypot(bez(p, t)[0] - c[0], bez(p, t)[1] - c[1]);
	const step = (1 - t0) / 96;
	if (step <= 0) return null;
	for (let t = t0 + step, lo = t0; t <= 1 + 1e-12; t += step) {
		if (far(Math.min(t, 1)) < d) {
			lo = t;
			continue;
		}
		let hi = Math.min(t, 1);
		// 32 halvings of a 1/96 span is ~1e-12 of the curve — the seats are
		// exact to well past what a float viewBox can carry, and this runs
		// inside the frame search, so it is not the place to be generous
		for (let i = 0; i < 32; i++) {
			const m = (lo + hi) / 2;
			if (far(m) >= d) hi = m;
			else lo = m;
		}
		return hi;
	}
	return null;
}

/**
 * The overlay's narrow pose: **one** rack, up the thumb's edge, with the app
 * gears hung off it along a curve (docs/ui/chrome.md, "The overlay").
 *
 * The orientation is the design, not a detail:
 *
 *   - the rack stands **vertical on the right edge**, bottom-right to top-right
 *   - the **head is your gear**, seated on that rack at the **bottom-right** —
 *     the corner a thumb is already in, and the one that leads the entrance
 *   - the curve sweeps from that seat up and across to the **top-left**, and
 *     the rest of the machine lands along it
 *
 * So `apps[0]` is not "the first island", it is *the island you are in* — the
 * caller orders them (`lead`, `Gears.svelte`). Everything downstream of the
 * head is reachable-but-secondary, which is the same ranking the geometry
 * makes: the further up the curve, the further from the hand.
 *
 * Why this layout can take a hand-drawn shape when `solve_train` cannot: a
 * chain's phases all follow from its head's plus the bearing of every link
 * (`wind`), and the links' bearings are exactly what fixing the curve fixes.
 * That leaves **one** free number, the head's own phase — and one driver to
 * spend it on. `solve_train` closes on *two* racks (they are one unrolled rim),
 * so it has a second equation to satisfy and has to buy it with the layout:
 * the rack spacing is searched and the folds come out as an answer. Drop the
 * second rack and the shape goes back to being an *input*. That is the whole
 * trick, and it is why the curve is the overlay's and not home's — one rack is
 * no longer a ring unrolled, it is a rack with a chain on it.
 *
 * What is *not* free is length: a chain is `Σ(rᵢ + rᵢ₊₁)` long, dictated by
 * tooth counts, while the curve is as long as the box. They will not agree, so
 * one of them gives — and it is the **scale**. `fill` is the knob: how much of
 * the curve the chain may eat, stopping short of 1 so the last gear (yours)
 * doesn't run into the far corner. Adding an island makes the gears smaller
 * rather than breaking the layout — the bargain the ring (`ring_teeth` widens)
 * and the train ("the layout that draws the biggest gears") both already make.
 * `max_r` stops one island drawing a dinner plate, and is the only clamp.
 *
 * The frame is found by bisecting on **the walk itself**, and that detail is
 * the one that bit: a link is a *chord*, and `fill` is a share of the
 * *parameter*. Solving the arc length instead looks equivalent and isn't — on a
 * curve bendy enough, the arc can be long enough while the chord between the
 * ends is shorter than a single link, and the chain runs off the end of a curve
 * that measured fine. Asking the question we actually mean ("does this frame
 * seat every gear inside `fill` of the curve?") is monotone in `w`, so it
 * bisects, and it cannot disagree with the placement because it *is* the
 * placement.
 *
 * Returns null when it genuinely doesn't fit — the caller falls back to the
 * train. There is no search to widen, on purpose: one rack, one shape.
 */
export function solve_curve(apps, box_w = 0, box_h = 0, opts = {}) {
	const n = apps.length;
	if (!n) return null;
	const bw = box_w || 390;
	const bh = box_h || 780;
	const {
		/** how much of the curve the chain is allowed to eat */
		fill = 0.94,
		/**
		 * The biggest a gear may be drawn, as a fraction of the box's short side.
		 * A guard for the one-or-two-island case, not a second opinion about
		 * layout: set it low enough to bind in the ordinary case and it silently
		 * takes the wheel — `fill` stops meaning anything and a sixth island
		 * stops making the gears smaller.
		 */
		max_r = 0.28,
		/**
		 * The shape, in fractions of the box's **interior**: bottom-right up to
		 * top-left. The first point is the head's seat on the rack, so only its
		 * *y* is a taste — its x is one pitch radius off the rack's pitch line,
		 * which is geometry.
		 *
		 * The interior, and not the viewBox, because a curve authored edge to edge
		 * hangs half of the first and last gear off the screen: these fractions
		 * place *centres*, and a centre needs a tip radius of room. Inset once,
		 * here, and no shape anybody draws later can overflow.
		 *
		 * The curve **leaves the rack** — out along the bottom before turning up
		 * — rather than climbing its face. That is load-bearing, not styling.
		 * A chain running parallel to a rack is hemmed exactly the way the train's
		 * is: rack on one side, neighbours on the other two, no *short* way out,
		 * and `retract` returns 0 for the gears in the middle of it. Departing
		 * from the rack is what buys the daylight on the outside of the bend, and
		 * with it the disengage — the vocabulary the whole machine says "unsaved"
		 * in.
		 *
		 * So the curve doesn't dissolve the train's finding by being a curve. It
		 * dissolves it by being a shape you get to draw, and then drawing one that
		 * goes somewhere. (The head keeps one foot on the rack whatever you draw,
		 * so it alone can still come back pinned at some sizes.)
		 */
		shape = [
			[null, 0.94],
			[0.5, 1.0],
			[0.1, 0.62],
			[0.06, 0.06],
		],
	} = opts;

	const rs = apps.map((a) => pitch_r(a.teeth));
	const aspect = bh / bw;
	/** the widest tip on the chain — the inset every edge owes */
	const R = Math.max(...rs) + ADD + PAD;
	/** the rack's pitch line, a tooth in from the right edge */
	const rack_x = (w) => w - DED;
	/** …and the head's seat on it: one pitch radius to the teeth's side */
	const seat_x = (w) => rack_x(w) - rs[0];

	const pts = (w) => {
		const h = w * aspect;
		const sx = seat_x(w);
		return shape.map(([fx, fy]) => [
			fx === null ? sx : R + fx * Math.max(0, sx - R),
			R + fy * Math.max(0, h - 2 * R),
		]);
	};

	/**
	 * Seat every gear on the curve this frame draws, or null. Each centre lands
	 * *on* the curve at exactly a link's chord from the last, so the bearing is
	 * whatever the curve says — the only thing `wind` needs.
	 */
	const seat = (w) => {
		const p = pts(w);
		const at = [[seat_x(w), p[0][1]]];
		let t = 0;
		for (let i = 1; i < n; i++) {
			const next = walk(p, t, at[i - 1], rs[i - 1] + rs[i]);
			if (next === null || next > fill) return null;
			t = next;
			at.push(bez(p, t));
		}
		return { p, at };
	};

	// the smallest frame that seats them — monotone, so bisected
	let lo = 2 * R + 1;
	let hi = lo;
	for (let i = 0; i < 48 && !seat(hi); i++) hi *= 1.5;
	if (!seat(hi)) return null; // no frame does; take the train
	for (let i = 0; i < 26; i++) {
		const m = (lo + hi) / 2;
		if (seat(m)) hi = m;
		else lo = m;
	}
	// …and the one clamp: px per module unit is bw/w, so a *smaller* viewBox is
	// a bigger gear. Don't let one island draw a dinner plate.
	const w = Math.max(hi, (Math.max(...rs) * bw) / (max_r * Math.min(bw, bh)));
	const h = w * aspect;
	const solved = seat(w);
	if (!solved) return null;
	const { p } = solved;

	const chain = apps.map((a, i) => ({
		...a,
		r: rs[i],
		tip: rs[i] + ADD,
		at: solved.at[i],
	}));
	for (let i = 1; i < n; i++)
		chain[i].b = Math.atan2(
			-(chain[i].at[1] - chain[i - 1].at[1]),
			chain[i].at[0] - chain[i - 1].at[0]
		);
	// the curvature floor, which is a check and not a search: nothing but
	// neighbours may touch. On a gentle sweep it never binds; on a fold that
	// doubles back it does, and then this isn't the layout.
	const probe = chain.map((g) => ({ ...g, c: g.at }));
	if (!clears(probe)) return null;
	if (chain.some((g) => g.at[0] - g.tip < -PAD)) return null;
	if (chain.some((g) => g.at[1] - g.tip < -PAD || g.at[1] + g.tip > h + PAD))
		return null;

	// One driver, so one free phase, and the rack takes it: q = 0 and the head
	// seats itself. Everything after that is the chain's own recurrence.
	//
	// The right rack's equation, which is `solve_train`'s own:
	//     q = y/P − p − ½    →    p = y/P − q − ½
	const bar = { kind: "rack", axis: 0, x: rack_x(w), dir: -1 };
	wind(chain, chain[0].at[1] / P - 0.5, -1);
	chain.forEach((g) => {
		g.path = gear(g.teeth, g.phase, [0, 0]);
		g.turn = turn(g.teeth, g.dir);
		g.font = fit(g.r, g.label ?? g.name ?? "");
	});
	// …and the slot each of them drops into (docs/ui/chrome.md, "The entrance").
	//
	// This is the *last* thing that happens on the way in, not the whole trip:
	// `entrance.js` rolls a gear down the rack and over whatever is already
	// seated, on the crests, where there is no phase to obey — and then hands it
	// to this, the one equation it has to land on. So what a solver owes the
	// entrance is exactly what it owes the layout: which driver, and where on it.
	//
	// The head's driver is the rack, which is why its arrival reads as the
	// parked gear having come with you: one pitch of travel, one tooth of turn,
	// the same equation the chrome's visit uses.
	chain[0].arrive = {
		kind: "slide",
		at: chain[0].at,
		u: [0, 1],
		/** the right rack's equation, differentiated: p = y/P − q − ½ */
		k: 1 / P,
		dir: chain[0].dir,
		/** far enough to be off the frame whichever way it is sent */
		max: Math.max(chain[0].at[1], h - chain[0].at[1]) + chain[0].tip,
		frame: [w, h],
	};
	for (let i = 1; i < n; i++)
		chain[i].arrive = {
			kind: "pivot",
			c: chain[i - 1].at,
			rad: rs[i - 1] + rs[i],
			b: chain[i].b,
			/** `wind`'s recurrence, differentiated in β */
			k: (chain[i - 1].teeth + chain[i].teeth) / (2 * Math.PI),
			dir: chain[i].dir,
			max: Math.PI / 2,
			// …and it may not roll over a gear that hasn't landed. A chain is
			// *serial*, which is the whole reason it can't share the ring's
			// schedule: there, every planet's driver is on screen from the start.
			after: chain[i - 1].name,
			frame: [w, h],
		};
	// …and where each drops out of mesh. On an open curve there is daylight on
	// the outside of the bend, which is the one thing the train cannot offer —
	// so unlike the train, nothing here comes back pinned.
	const mid = chain
		.reduce((s, g) => [s[0] + g.at[0], s[1] + g.at[1]], [0, 0])
		.map((v) => v / n);
	chain.forEach((g, i) => {
		const nb = [chain[i - 1], chain[i + 1]].filter(Boolean);
		const ps = nb.map((o) => ({ c: o.at, tip: o.tip }));
		if (i === 0) ps.push(bar);
		g.retract = retract(g.at, g.tip, ps, mid, [
			...chain.flatMap((o) => (o === g || nb.includes(o) ? [] : [{ c: o.at, tip: o.tip }])),
			...(i === 0 ? [] : [bar]),
		]);
	});

	return {
		w,
		h,
		vb: [w, h],
		gears: chain,
		// one run, one driver: a jam is a wall and everything past it honestly
		// stops. No `both`, no rider — that whole question was the second rack's.
		runs: [{ anchor: "right", both: false, gears: chain }],
		rack: rack(rack_x(w), -1, 0, 0, h),
		// The one rail anything can be delivered on, and the end it comes from:
		// **up out of the bottom corner**, the same one the parked gear lives in.
		//
		// That direction is the layout's, not a taste. The chain *climbs away*
		// from the rack, so its seats are all up-and-left of the gear that drives
		// them. A gear sent down the rack meets the chain's near flank moving
		// downwards, rolls the wrong way round it, and ends up in the crevice
		// between the chain and the rack with nowhere to go — you cannot climb a
		// ladder by falling past it. Sent up, it rolls up the flank the way the
		// seats go and arrives at every one of them.
		rails: [{ axis: 0, x: rack_x(w), dir: -1 }],
		frame: [w, h],
		entry: { w: -1 },
		// the rack runs against the gear it drives, at the teeth's own speed
		rack_slide: -P * STEP * chain[0].dir,
		// the shape it walked, for the playground to draw and nobody else
		path: `M ${p[0][0]} ${p[0][1]} C ${p[1][0]} ${p[1][1]} ${p[2][0]} ${p[2][1]} ${p[3][0]} ${p[3][1]}`,
	};
}

/**
 * The ring unrolled: two vertical racks, with the app gears in rows between
 * them. **The left rack runs up and the right one runs down** — which is not a
 * choice, it is what unrolling a ring means. A turning ring's left and right
 * inner edges travel opposite ways, and the gears between them say the same:
 * a pinion driven by one rack drives the other backwards.
 *
 * A rack is the mesh equation with N → ∞. For a gear against the left rack,
 * and one against the right:
 *
 *     q_left  = y/P + p − N/2 − ½          p = q_left  − y/P + N/2 + ½
 *     q_right = y/P − p − ½                p = y/P − q_right − ½
 *
 * Either alone is solvable at *any* height, because a chain's first gear has
 * a free phase to spend on it. Who gets to span both racks comes down to
 * counting unknowns:
 *
 *   - **one chain** (a lone flat row, or the serpentine) — always. It brings
 *     one free phase and finds both rack phases unclaimed: two equations,
 *     three unknowns.
 *   - **stacked lone gears** (the phone column) — the racks' phases are spent
 *     after the first, so each further gear pays with the only coin left, its
 *     height: solving both equations at once quantises it to half a tooth,
 *         2·y₀/P ≡ N₀/2 + C + 1 − Δ/P   (mod 1),
 *     which is solvable exactly because a lone gear is an *odd* chain. Even
 *     chains cancel the phase out of the pair and can't pay at all — which is
 *     why the in-between layouts are one serpentine, not stacked rows.
 *
 * The rack spacing is the one thing searched (with the row count); each
 * pass's fold then follows from how far it has to reach, so there is no
 * second knob. We keep what draws the biggest gears in the box we were
 * handed, with a small bonus for layouts that close on both racks — a
 * machine shut on both sides reads as one machine, and that is worth a
 * little size.
 *
 * Every gear's `path` is emitted centred on its own origin, and `at` says
 * where it goes — placement is a transform, not baked coordinates, so
 * layouts can be tweened (docs/ui/plan.md, "The gears": the morph).
 */
export function solve_train(
	apps,
	box_w = 0,
	box_h = 0,
	align = "center",
	grain = 100,
	grain_len = 0.18,
	clear = 0.2
) {
	const n = apps.length;
	const edge = DED + BACK;
	if (!n)
		return {
			w: 10,
			h: 10,
			vb: [10, 10],
			rows: 0,
			gears: [],
			runs: [],
			left: "",
			right: "",
			left_slide: 0,
			right_slide: 0,
			rim: { x: [0, 0], font: 1, D: 1, grain: ["", ""] },
		};
	const bw = box_w || 400;
	const bh = box_h || 700;

	// Rack spacings worth trying: a sweep, plus the exact widths at which a
	// lone gear touches both racks (2r — the phone layout lives on these).
	const rs = apps.map((a) => pitch_r(a.teeth));
	const lo = 2 * Math.min(...rs);
	const hi = 2 * rs.reduce((s, r) => s + r, 0);
	const widths = [
		...rs.map((r) => 2 * r),
		...Array.from({ length: SPANS + 1 }, (_, k) => lo + ((hi - lo) * k) / SPANS),
	];

	// Fewest rows and narrowest spacing first, and improvements must be strict,
	// so the calmest of equally good layouts wins.
	let best;
	for (let rows = 1; rows <= n; rows++)
		for (const W of widths) {
			const t = build(apps, rows, W);
			if (!t) continue;
			const s = Math.min(bw / t.w, bh / t.cross);
			const score = s * (1 + (BOTH_BONUS * t.spans) / rows);
			if (!best || score > best.score + 1e-9) best = { s, score, t, rows };
		}

	const { gs, W, w, kind } = best.t;
	// the racks want the whole box, so the viewBox takes the box's shape
	const h = Math.max(best.t.cross, (w * bh) / bw);
	const dx = PAD + edge;
	// The stack sits centred, or — `align: "top"` — snapped up under the box's
	// top edge, the guest door's pose. Either way the shift is nudged to a
	// half-tooth: the grid the column's heights were solved on, so moving the
	// whole machine can't shake a gear off its height.
	const dy =
		(align === "top"
			? Math.round((2 * PAD) / P)
			: Math.round((h - (best.t.cross - 2 * PAD)) / P)) *
		(P / 2);

	// One chain gets the free start — both racks take what they are given.
	// The column's gears spend theirs paying q_left = 0 (or q_right = 0), the
	// heights having settled the far equation already.
	const free = kind === "snake" || best.rows === 1;
	const gears = [];
	for (const g of gs) {
		g.forEach((k) => {
			k.at = [k.c[0] + g.origin[0] + dx, k.c[1] + g.origin[1] + dy];
		});
		const a = g[0];
		if (free) wind(g, 0, -1);
		else if (g.out > 0) wind(g, a.teeth / 2 + 0.5 - a.at[1] / P, -1);
		else wind(g, a.at[1] / P - 0.5, -1);

		g.forEach((k) => {
			k.path = gear(k.teeth, k.phase, [0, 0]);
			k.turn = turn(k.teeth, k.dir);
			k.font = fit(k.r, k.label ?? k.name ?? "");
			gears.push(k);
		});
	}

	// …and where each one goes if it drops out of mesh. The chain names its own
	// partners; a gear that rides a rack answers to that too, and every gear it
	// was never meshed with gets a veto on the escape (docs/ui/chrome.md, "Home
	// is the machine unfolded"). Unlike the ring's planets there is no hole to
	// fall into here, so most of these leave sideways, off the line of the
	// chain — which is what "breaks the chain" has to look like.
	const racks = {
		left: { kind: "rack", x: dx, dir: 1 },
		right: { kind: "rack", x: W + dx, dir: -1 },
	};
	const mid = gears
		.reduce((s, k) => [s[0] + k.at[0], s[1] + k.at[1]], [0, 0])
		.map((v) => v / gears.length);
	for (const g of gs) {
		const ride = g.rider ?? g.length - 1;
		g.forEach((k, i) => {
			// `at`, never `c`: a gear's own `c` is where it sits inside its run.
			const nb = [g[i - 1], g[i + 1]].filter(Boolean);
			const ps = nb.map((o) => ({ c: o.at, tip: o.tip }));
			if (i === 0) ps.push(g.out > 0 ? racks.left : racks.right);
			if (g.both && i === ride) ps.push(racks.right);
			// a rack this gear doesn't ride still gets a veto: in a stacked
			// layout the far one is close enough to be walked into
			k.retract = retract(k.at, k.tip, ps, mid, [
				...gears.flatMap((o) =>
					o === k || nb.includes(o) ? [] : [{ c: o.at, tip: o.tip }]
				),
				...[racks.left, racks.right].filter((r) => !ps.includes(r)),
			]);
		});
	}

	// …and the slot each of them drops into (docs/ui/chrome.md, "The entrance").
	// Same two kinds as the curve's, because a run *is* a chain: its head lands
	// on the rack that drives it, everything after it on the gear before it, and
	// `entrance.js` gets them there. The far rack is the one thing this can't
	// honour on the way in — a spanning run meshes it at the rider, who hasn't
	// arrived yet — and it costs nothing, since the debt is zero by the time
	// anyone is seated.
	//
	// Home doesn't play this: an entrance is triggered by intent, never by a
	// solve. It is here because the train is one of the poses the overlay can
	// fall back to, and because `/play` compares the three.
	for (const g of gs) {
		g[0].arrive = {
			kind: "slide",
			at: g[0].at,
			u: [0, 1],
			// the head's own rack equation, differentiated. The two racks face each
			// other, so their gears' phases run against y opposite ways.
			k: (g.out > 0 ? -1 : 1) / P,
			dir: g[0].dir,
			/** far enough to be off the frame whichever way it is sent */
			max: Math.max(g[0].at[1], h - g[0].at[1]) + g[0].tip,
			frame: [w, h],
		};
		for (let i = 1; i < g.length; i++)
			g[i].arrive = {
				kind: "pivot",
				c: g[i - 1].at,
				rad: g[i - 1].r + g[i].r,
				b: g[i].b,
				k: (g[i - 1].teeth + g[i].teeth) / (2 * Math.PI),
				dir: g[i].dir,
				max: Math.PI / 2,
				after: g[i - 1].name,
				frame: [w, h],
			};
	}

	// The unrolled rim: font, wrap period, and the finish on the racks' backs.
	//
	// The notches ride the *words'* conveyor and not the rack. Both travel at
	// the teeth's speed, so nothing drifts either way — but each pattern is only
	// seamless across the loop it repeats on, and the rack's is a few pitches
	// while the word's is D. A texture has to come back around on the same beat
	// as the thing it keeps clear of, or the gap it left would land somewhere
	// else every loop.
	const rim_font = BACK * 0.55;
	const D = h + rim_font * 14;
	const rack_grain = (x0, seed) => {
		if (grain <= 0) return "";
		const rand = seeded(seed);
		// the ring's own density, per unit of band — unrolling the machine
		// shouldn't change how finely its metal is worked
		const tr = pitch_r(ring_teeth(rs)) + DED + RIM / 2;
		const count = Math.round((grain / (2 * Math.PI * tr * RIM)) * D * BACK);
		const len = BACK * grain_len;
		const mid = h / 2; // the word's own place in the period
		// what a ten-glyph rim word takes at this cap height, plus the air `clear`
		// buys it — the same knob the ring's arcs spend
		const keep = rim_font * 6 * (0.5 + Math.max(0, clear));
		let d = "";
		for (let i = 0; i < count; i++) {
			let y = mid + (rand() - 0.5) * D;
			for (let t = 0; t < 8 && Math.abs(y - mid) < keep; t++)
				y = mid + (rand() - 0.5) * D;
			if (Math.abs(y - mid) < keep) continue;
			// inset from both edges of the backing, as on the rim
			const x = x0 + BACK * (0.1 + 0.8 * rand());
			const j = (rand() - 0.5) * 0.9;
			d += notch([x, y], [0, 1], (len * (0.35 + 0.65 * rand())) / 2, j);
		}
		return d;
	};

	const one = gs[0];
	// the gear the right rack rides: the chain's appointed rider, a lone
	// row's tail, or — in the column — whichever spanning gear it drives.
	// Every candidate agrees; that is the point.
	const rider =
		kind === "snake"
			? one[one.rider]
			: best.rows === 1
				? one[one.length - 1]
				: gs.flatMap((g) => (g.both ? [g[g.length - 1]] : g.out < 0 ? [g[0]] : []))[0];
	return {
		w,
		h,
		vb: [w, h],
		rows: best.rows,
		gears,
		runs: gs.map((g) => ({
			anchor: g.out > 0 ? "left" : "right",
			both: !!g.both,
			rider: g.rider,
			gears: g,
		})),
		left: rack(
			dx,
			1,
			wrap(one[0].at[1] / P + one[0].phase - one[0].teeth / 2 - 0.5),
			0,
			h
		),
		right: rack(W + dx, -1, free ? wrap(rider.at[1] / P - rider.phase - 0.5) : 0, 0, h),
		// travel per cycle, +y down. A rack runs opposite the gear it rides on,
		// so these come out of the gears rather than being decided here.
		left_slide: P * STEP * one[0].dir,
		right_slide: -P * STEP * rider.dir,
		// both rails deliver, from either end: a train's runs face both ways, so
		// there is no one side of it to come in on and no reason to invent one.
		// The entrance takes whichever gets each gear there in the shortest roll.
		rails: [
			{ axis: 0, x: dx, dir: 1 },
			{ axis: 0, x: W + dx, dir: -1 },
		],
		frame: [w, h],
		// the unrolled rim: the ring's name rides inside the racks' backs,
		// the way it rides the ring's rim band
		rim: {
			x: [PAD + BACK / 2, w - PAD - BACK / 2],
			font: rim_font,
			D,
			// one period each, the component tiles them; different seeds, or the
			// two backs would come out mirrored
			grain: [rack_grain(PAD, 20250814), rack_grain(w - PAD - BACK, 611)],
		},
	};
}
