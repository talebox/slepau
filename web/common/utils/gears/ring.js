/**
 * The planetary ring: app gears mesh *inside* the talebox ring.
 *
 * The ring is the smallest that seats every planet clear of its neighbours —
 * and *packed*, not merely uniform: each adjacent pair needs its own bearing
 * gap (a function of the two radii and the ring's, in closed form below), so
 * the ring only has to be wide enough for the pairs to *sum* to a turn, not
 * for the worst pair times the count. Equal islands come out evenly spaced,
 * exactly as before; a lopsided machine stops paying for its biggest pair
 * many times over, and draws bigger gears instead.
 */
import { polarToCartesian } from "../utils_svg.js";
import {
	ADD,
	DED,
	RIM,
	PAD,
	SPACE,
	pitch_r,
	clamp,
	wrap_angle,
	turn,
	dress,
	ring_seat,
	gear,
} from "./core.js";
import { retract } from "./escape.js";
import { speckle } from "./finish.js";

/**
 * The least bearing between two adjacent planets a ring of pitch radius R can
 * hold clear: the angle at which the chord between their centres (at radii
 * R−r and R−o) equals the room they need. Law of cosines, run backwards —
 * Infinity when even opposite sides of the ring wouldn't do.
 */
function least_gap(R, r, o) {
	const [A, B] = [R - r, R - o];
	const s = r + o + SPACE * Math.max(r, o);
	if (A <= 0 || B <= 0 || s >= A + B) return Infinity;
	return Math.acos(clamp((A * A + B * B - s * s) / (2 * A * B)));
}

/**
 * The ring, solved: tooth count, and each planet's bearing.
 *
 * The mesh only asks integer questions — a ring is a tooth count — so the
 * answer is the **smallest** feasible integer. Feasibility (the least gaps
 * summing to no more than a full turn) is monotone in the radius, hence in N;
 * a ring narrower than one planet's diameter holds nobody, so the search
 * doubles from there until it fits and then bisects down to the minimum — no
 * guessed floor survives in the answer. The slack an integer buys over the
 * exact radius is dealt back to the gaps in proportion, so bigger pairs get
 * more air.
 *
 * It used to start at `ceil(2·(2·max r + 1.5))` and search only *upward*, on
 * the argument that no smaller ring could hold the planets. That is true of
 * the diameter and false of the pairs: a 20t and a 26t planet pack into 54
 * teeth, and the old floor said 55, so that wall paid a tooth of ring — and
 * every pixel of its gears — for a guess.
 */
export function pack(rs) {
	const n = rs.length;
	const gap_at = (R) => rs.map((r, i) => least_gap(R, r, rs[(i + 1) % n]));
	const feasible = (N) => ring_holds(rs, N);
	// the one machine with no pair to clear: a lone planet wants a ring it fits
	// inside with air, and any count past that is as good as any other
	let N =
		n < 2
			? Math.ceil(2 * (2 * Math.max(...rs, 0) + 1.5))
			: Math.max(1, Math.ceil(4 * Math.max(...rs)));
	if (n > 1) {
		let hi = N;
		while (!feasible(hi)) hi *= 2;
		let lo = 0; // a ring of nothing holds nobody
		while (hi - lo > 1) {
			const m = (lo + hi) >> 1;
			if (feasible(m)) hi = m;
			else lo = m;
		}
		N = hi;
	}

	if (n < 2)
		return { N, bearings: n ? [Math.PI / 2] : [], gaps: n ? [2 * Math.PI] : [] };
	const least = gap_at(N / 2);
	const scale = (2 * Math.PI) / least.reduce((s, d) => s + d, 0);
	const gaps = least.map((d) => d * scale);
	const bearings = [Math.PI / 2]; // from the top, clockwise
	for (let i = 1; i < n; i++) bearings.push(bearings[i - 1] - gaps[i - 1]);
	return { N, bearings, gaps };
}

/** the packed ring's tooth count alone — for anything that needs its scale */
export const ring_teeth = (rs) => pack(rs).N;

/**
 * The packing question, asked directly: **would a ring of `N` teeth hold these
 * planets?** `pack` bisects on it; the tests ask it of `N − 1` to prove that
 * the ring it shipped is the smallest that fits, rather than trusting the
 * search that found it.
 *
 * The one comparison floats cannot hold exactly gets one tolerance: a
 * symmetric machine closes the turn at *exactly* 2π — six equal planets are
 * six acos(½)s — and the sum comes back a few ULPs wide. 1e-9 rad is far above
 * float noise and a millionth of a tooth, so it can only admit rings the
 * mathematics already admits.
 */
export const ring_holds = (rs, N) =>
	rs.length < 2 ||
	rs
		.map((r, i) => least_gap(N / 2, r, rs[(i + 1) % rs.length]))
		.reduce((s, d) => s + d, 0) <=
		2 * Math.PI + 1e-9;

/**
 * `apps` is [{ name, label, teeth, … }]; every field is carried through.
 * Paths — the ring's and every planet's — are centred on their own origin;
 * `c` and `at` say where they go. Same contract as solve_train, and for the
 * same reason: placement is a transform, so it can be tweened.
 *
 * `grain` scatters short notches across the rim band — a worked surface, in
 * the same units as everything else. `grain_len` is their length as a
 * fraction of the band's width.
 *
 * `cut` is the etch's relief, as a fraction of the rim word's cap height —
 * how far the groove's two walls sit either side of its floor. It is here
 * and not in CSS because it is *geometry*: a `<text>` carrying a `<textPath>`
 * has its own x/y ignored, so each wall needs its own arc. It is a parameter
 * and not a constant because it and the etch's *tones* have to be judged
 * together — loud tones on a hairline offset is the trap that ate an
 * afternoon (see /web/hue).
 */
export function solve_ring(apps, cut = 0.1, grain = 100, grain_len = 0.18, clear = 0.2) {
	// (no `rails`: a planet is inside its driver from the first frame, so there
	// is no outside to be delivered from — see `entrance.js`)
	const rs = apps.map((a) => pitch_r(a.teeth));
	const { N, bearings, gaps } = pack(rs.length ? rs : [pitch_r(26)]);
	const R = pitch_r(N);
	const outer = R + DED + RIM;
	const size = 2 * (outer + PAD);
	const c = [size / 2, size / 2];
	const n = apps.length;

	const planets = apps.map((a, i) => {
		const g = bearings[i];
		const p = {
			...a,
			r: rs[i],
			tip: rs[i] + ADD,
			at: polarToCartesian(g, R - rs[i], c),
			phase: ring_seat(N, a.teeth, g),
			/** every planet turns the ring's way (internal mesh) */
			dir: 1,
			// How it gets here (docs/ui/chrome.md, "The entrance"): around the
			// ring it will sit in, which is the only path along which its phase is
			// known at every point. `ring_seat` *is* that path — `k` is it,
			// differentiated, and nothing else about the trip has to be authored.
			arrive: {
				kind: "orbit",
				c,
				rad: R - rs[i],
				b: g,
				/** teeth of phase per radian of bearing */
				k: (a.teeth - N) / (2 * Math.PI),
				dir: 1,
				// No `after` and no `frame`, and both for the same reason: a planet's
				// driver is the *ring*, which is on screen from the first frame and
				// wraps the whole layout. There is nothing to wait for, and no
				// outside to fly in from that isn't through the rim. So they may all
				// come at once, and the stagger is purely for the look of it.
				//
				// Never a whole spacing, though, or a planet sets off from the seat
				// of the one before it and they arrive through each other. The swing
				// is towards the previous seat, so that is the gap that binds.
				max: gaps[(i - 1 + n) % n] / 2,
			},
		};
		return dress(p);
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

	// The rim's finish. The two word arcs are kept clear: the rim's words turn
	// with the rim, so the exclusion is a fixed wedge in the ring's own frame —
	// no texture ever drifts behind a letter. `clear` is how much of each word
	// arc it takes, centred on the arc, because the arcs are the only measure
	// of the words this file has: the glyphs are laid out by the browser.
	const inner_r = R + DED;
	const band = outer - inner_r;
	// the word arcs above span 0.76π each, centred on top and bottom
	const keep = Math.max(0, clear) * 0.38 * Math.PI;
	const behind = (a) => {
		if (keep <= 0) return false;
		const d = Math.abs(wrap_angle(a - Math.PI / 2));
		return d < keep || Math.PI - d < keep;
	};
	const notches = speckle(20250814, grain, band * grain_len, (rand) => {
		let a = rand() * 2 * Math.PI;
		for (let t = 0; t < 8 && behind(a); t++) a = rand() * 2 * Math.PI;
		if (behind(a)) return null;
		// inset from both edges: a notch straddling the silhouette reads as a
		// nick in the part, not a mark on it
		const p = polarToCartesian(a, inner_r + band * (0.1 + 0.8 * rand()), [0, 0]);
		const m = Math.hypot(p[0], p[1]) || 1;
		// the ring travels along its tangent — taken from the point rather than
		// the angle, so this owes nothing to polar conventions
		return [p, [-p[1] / m, p[0] / m]];
	});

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
