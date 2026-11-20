/**
 * The islands' atoms, solved (docs/ui/plan.md, "The motion layer").
 *
 * Slepau means atoms, and the dots are slepau. chunk's guest door spoke the
 * language first (`chunk/Home.svelte`): seven dots drifting inward to
 * complete an open arc. (The arc itself stayed on the guest door — as a
 * dialect it read too close to auth's ring, so chunk's dialect here is the
 * graph instead.) That is a vocabulary, not a decoration to imitate —
 * so here it is conjugated, the way `--hue-offset` conjugated one palette:
 * **one grammar** (the dot, the `0.1s × i` stagger, the easing family in
 * `web/common/optics/styles/home.scss`, one clock) and **six dialects**, each
 * choreographing the same atoms by its island's noun:
 *
 *   chunk   link up, a graph grows             a thought forming
 *   kurji   settle into a grid                 matter finding its shelf
 *   vreji   moments ping in, the trace         time, recorded — the trace
 *           extends to each                    becomes the sparkline
 *   auth    two sides gather, a ring closes    the handshake
 *   tavla   words gather into a line           a reply forming
 *   rilti   a level meter settles              the shelf, heard
 *
 * One more shared rule, easy to break by accident: **an atom is unseen
 * until its turn**. Every dialect fades its dots in from nothing as their
 * travel begins — a scene at phi = 0 shows no atoms, only whatever stage
 * furniture (an arc, a shelf) the dialect owns. The test holds this for
 * all of them.
 *
 * This file is the solved half — `gears.js`'s split, for the same reason:
 * geometry and scheduling are testable and taste isn't. Every dialect is a
 * pure function of one progress number `phi` (0→1 over the cycle; the
 * caller's clock, nothing here integrates): two calls with the same phi
 * draw the same picture, kurji's scatter included (seeded, not random).
 * `Atoms.svelte` draws what these return and owns nothing else; the numbers
 * in `KNOBS` are the playground's to move (`/play/atoms`) and the
 * component's to ship.
 *
 * A scene is `{ w, h, paths, dots }` in viewBox units — stroked paths
 * first, filled dots on top. A path may carry a dash reveal
 * (`dash`/`dashoff`, against `pathLength=100`); everything else is a number
 * per frame.
 */
import { polarToCartesian } from "./utils_svg.js";

/** The grammar — what every dialect shares, and none may tilt. */
export const GRAMMAR = {
	/** chunk's seven */
	count: 7,
	/** chunk's dot radius, in viewBox units */
	dot_r: 1.5,
	/** per-dot stagger, as a fraction of the cycle — `0.1s × i` at 1s scale */
	stagger: 0.1,
	/** s per cycle — the home.scss easing family lives at 2s */
	duration: 2,
};

/** approximates cubic-bezier(0, .9, .9, 1) — the home.scss family */
export const ease = (t) => t * (2 - t);
export const clamp01 = (t) => Math.max(0, Math.min(1, t));
/** a dot's own progress: the whole cycle compressed so the last one still
 *  arrives at phi = 1, each entrance `stagger` behind the one before */
export const travel = (i, phi, n, stagger) =>
	clamp01(phi * (1 + stagger * n) - stagger * i);

const lerp = (a, b, u) => a + (b - a) * u;
const fract = (x) => x - Math.floor(x);
/** deterministic per-dot noise — kurji's scatter. Seeded so a replay is the
 *  same fall, and a test can hold the picture still. */
const hash = (i, s = 1) => fract(Math.sin((i + 1) * 127.1 * s) * 43758.5453);

const pt = ([x, y]) => `${x.toFixed(2)} ${y.toFixed(2)}`;

/**
 * vreji — each atom is a moment being recorded: it pings in at its slot on
 * the timeline — a blip contracting onto its point — and the trace extends
 * one segment to meet it. No line exists before its data does; when the
 * last moment lands, the polyline *is* the sparkline — point by point the
 * same shape the story's spark takes once real data arrives
 * (`vreji/Story.svelte`). The heights are jagged like real data, and
 * seeded (like kurji's fall) so a replay records the same history.
 *
 * One unit conversion, because this is the one dialect whose viewBox is
 * not 100 wide: its box is the `width` knob (a strip stretches, dots
 * don't), so a grammar-sized dot drawn raw would render `100/width` as
 * big as every other dialect's at the same stage width — vreji's atoms
 * came out 2.4× smaller wherever dialects stood side by side. `s` puts
 * the ink back in grammar units: dots, blips and strokes here are the
 * same size as chunk's when the two svgs stand at the same width.
 */
export function vreji(phi, k) {
	const n = Math.max(2, Math.round(k.count));
	const h = 32;
	const w = k.width ?? 240;
	const s = w / 100;
	const amp = Math.min(0.49, Math.max(0, k.amplitude));
	const pad = 6;
	const xs = Array.from(
		{ length: n },
		(_, i) => pad + (i / (n - 1)) * (w - 2 * pad),
	);
	const ys = xs.map((_, i) => h / 2 + (hash(i, 7) - 0.5) * 2 * amp * h);
	const paths = [];
	const dots = [];
	for (let i = 0; i < n; i++) {
		const tr = travel(i, phi, n, k.stagger);
		const t = ease(tr);
		dots.push({
			x: xs[i],
			y: ys[i],
			// the blip: oversized at first contact, contracting onto the record
			r: GRAMMAR.dot_r * s * (1 + k.pulse * (1 - t)),
			o: ease(clamp01(tr / 0.3)),
		});
		// the pen catches up: the segment to this point draws with its travel
		if (i > 0)
			paths.push({
				d:
					`M${xs[i - 1].toFixed(1)} ${ys[i - 1].toFixed(1)}` +
					` L${xs[i].toFixed(1)} ${ys[i].toFixed(1)}`,
				o: 0.6,
				sw: 0.8 * s,
				dash: 100,
				dashoff: 100 * (1 - t),
			});
	}
	return { w, h, paths, dots };
}

/**
 * chunk — links close between atoms and a small graph grows: a thought
 * forming. chunk's nouns are notes and the links between them (a chunk's
 * parents make the well a DAG, not a list), so its dialect is the graph
 * assembling itself: each atom buds off its parent, drifts to its own
 * place, and the link stretches behind it. One atom takes a second parent —
 * the merge that makes it a graph and not a tree.
 *
 * The topology is heap-shaped so it scales with `count` and stays acyclic
 * by construction (a parent's index is always below its child's): node i
 * hangs under `(i-1) >> 1`, and a right child whose parent has a same-layer
 * neighbor links to that neighbor too.
 */
export function chunk(phi, k) {
	const n = Math.max(1, Math.round(k.count));
	const w = 100,
		h = 60;
	const layer = (i) => Math.floor(Math.log2(i + 1));
	const L = layer(n - 1) + 1;
	const rows = [];
	for (let i = 0; i < n; i++) (rows[layer(i)] ??= []).push(i);
	// resting places: layers left → right, a layer's nodes spread on y.
	const rest = [];
	rows.forEach((row, li) => {
		const x = 50 + (L > 1 ? (li / (L - 1) - 0.5) * k.span : 0);
		row.forEach((i, pos) => {
			rest[i] = [x, h / 2 + (pos - (row.length - 1) / 2) * k.spread];
		});
	});
	const edges = [];
	for (let i = 1; i < n; i++) {
		const p = (i - 1) >> 1;
		edges.push([p, i]);
		if (i % 2 === 0 && p + 1 < n && layer(p + 1) === layer(p))
			edges.push([p + 1, i]);
	}
	const cur = [];
	const fade = [];
	const dots = [];
	for (let i = 0; i < n; i++) {
		const t = travel(i, phi, n, k.stagger);
		// the fade leads the drift: a node buds off its parent already moving.
		const o = ease(clamp01(t / k.lead));
		const from = rest[i > 0 ? (i - 1) >> 1 : 0];
		const m = ease(t);
		cur[i] = [lerp(from[0], rest[i][0], m), lerp(from[1], rest[i][1], m)];
		fade[i] = o;
		dots.push({ x: cur[i][0], y: cur[i][1], r: GRAMMAR.dot_r, o });
	}
	// links connect *current* positions — the graph visibly organizes itself.
	const paths = edges.map(([a, b]) => ({
		d: `M${pt(cur[a])} L${pt(cur[b])}`,
		o: 0.7 * Math.min(fade[a], fade[b]),
		sw: 0.5,
	}));
	return { w, h, paths, dots };
}

/**
 * kurji — atoms settle into a grid: matter finding its shelf. Rows of four
 * (the justified grid in its smallest words), each atom its own size
 * (`jitter`) and resting *on* the shelf line whatever that size is —
 * bottom-aligned, like things on a shelf, not points on a lattice. They
 * fall in scattered from above and the shelves draw themselves under the
 * settling.
 */
export function kurji(phi, k) {
	const n = Math.max(1, Math.round(k.count));
	const w = 100,
		h = 56;
	const counts = [];
	for (let left = n; left > 0; left -= 4) counts.push(Math.min(4, left));
	const m = counts.length;
	const spacing = m > 1 ? Math.min(20, 44 / (m - 1)) : 0;
	const paths = [];
	const dots = [];
	const reveal = 100 * (1 - ease(clamp01((phi - 0.15) / 0.8)));
	let i = 0;
	counts.forEach((cnt, idx) => {
		const row_y = 26 - (spacing * (m - 1)) / 2 + spacing * idx;
		const shelf_y = row_y + 3;
		const x0 = 50 - ((cnt - 1) / 2) * 16;
		paths.push({
			d:
				`M${(x0 - 6).toFixed(1)} ${shelf_y.toFixed(1)}` +
				` L${(x0 + (cnt - 1) * 16 + 6).toFixed(1)} ${shelf_y.toFixed(1)}`,
			o: 0.4,
			sw: 0.6,
			dash: 100,
			dashoff: reveal,
		});
		for (let j = 0; j < cnt; j++, i++) {
			const tr = travel(i, phi, n, k.stagger);
			const t = ease(tr);
			const r = GRAMMAR.dot_r * (1 + (hash(i, 3) - 0.5) * k.jitter);
			const sx = x0 + j * 16;
			const sy = shelf_y - r - 0.6;
			const fx = sx + (hash(i, 1) - 0.5) * k.sway;
			const fy = Math.max(2, sy - k.drop * (0.6 + 0.8 * hash(i, 2)));
			dots.push({
				x: lerp(fx, sx, t),
				y: lerp(fy, sy, t),
				r,
				// unseen until its turn, full well before it lands
				o: ease(clamp01(tr / 0.35)),
			});
		}
	});
	return { w, h, paths, dots };
}

/**
 * auth — the handshake: the parties' atoms arrive from both sides, take
 * their places around an empty middle, and once everyone is present one
 * stroke closes the circle. Nothing is drawn in advance — the ring exists
 * only because the atoms agreed on it. The first atom takes the top; the
 * rest alternate left and right, walking down both flanks, and the last
 * two meet at the bottom — the seam the closing stroke starts from and
 * seals. `meet` splits the cycle: gather before it, close after.
 */
export function auth(phi, k) {
	const n = Math.max(1, Math.round(k.count));
	const w = 100,
		h = 56;
	const c = [50, 28];
	const r = k.ring_r;
	// arrival i → ring slot: top first, then alternating left/right down the
	// flanks — the last arrivals flank the bottom seam.
	const slot = (i) => (i % 2 ? (i + 1) >> 1 : n - (i >> 1)) % n;
	const gather = clamp01(phi / k.meet);
	const dots = [];
	for (let i = 0; i < n; i++) {
		const az = Math.PI / 2 + (2 * Math.PI * slot(i)) / n;
		const [hx, hy] = polarToCartesian(az, r, c);
		const t = travel(i, gather, n, k.stagger);
		const m = ease(t);
		// left-hemisphere atoms come in from the left, right from the right;
		// the top one descends into place.
		const side = hx < c[0] - 1e-6 ? -1 : hx > c[0] + 1e-6 ? 1 : 0;
		dots.push({
			x: hx + side * k.apart * (1 - m),
			y: side === 0 ? hy - k.apart * (1 - m) : hy,
			r: GRAMMAR.dot_r,
			o: ease(clamp01(t / 0.4)),
		});
	}
	const paths = [];
	const link = ease(clamp01((phi - k.meet) / (1 - k.meet)));
	if (link > 0)
		paths.push({
			// the seal: one stroke around, starting at the bottom seam
			d:
				`M${pt(polarToCartesian((3 * Math.PI) / 2, r, c))}` +
				` A${r} ${r} 0 0 0 ${pt(polarToCartesian(Math.PI / 2, r, c))}` +
				` A${r} ${r} 0 0 0 ${pt(polarToCartesian((3 * Math.PI) / 2, r, c))}`,
			o: 0.9,
			sw: 1,
			dash: 100,
			dashoff: 100 * (1 - link),
		});
	return { w, h, paths, dots };
}

/**
 * tavla — words gather into a line: a reply forming. tavla's noun is the
 * message, so its dialect is a sentence assembling itself: each atom
 * drifts down from wherever the thought was (seeded, like kurji's fall)
 * and settles into its slot on the baseline, left to right. The gaps are
 * uneven like word lengths (`jitter`), and the last atom pulses like a
 * caret while the reply is still forming — the blink fades out as phi
 * reaches 1, so the settled pose is a finished line, steady.
 */
export function tavla(phi, k) {
	const n = Math.max(1, Math.round(k.count));
	const w = 100,
		h = 24;
	const pad = 8;
	// resting slots: left to right on the baseline, gaps uneven like words.
	const gaps = Array.from(
		{ length: n - 1 },
		(_, i) => 1 + (hash(i, 5) - 0.5) * k.jitter,
	);
	const span = gaps.reduce((a, b) => a + b, 0) || 1;
	const xs = [pad];
	for (const g of gaps) xs.push(xs[xs.length - 1] + (g / span) * (w - 2 * pad));
	const y = h / 2;
	const dots = [];
	for (let i = 0; i < n; i++) {
		const tr = travel(i, phi, n, k.stagger);
		const t = ease(tr);
		const fx = xs[i] + (hash(i, 1) - 0.5) * k.sway;
		const fy = y - k.drop * (0.4 + 0.6 * hash(i, 2));
		// the caret: the newest word blinks while the reply is still forming,
		// and steadies exactly as it completes (the 1 − phi fades it out).
		const blink =
			i === n - 1
				? k.pulse * (1 - phi) * 0.5 * (1 + Math.sin(6 * Math.PI * phi - Math.PI / 2))
				: 0;
		dots.push({
			x: lerp(fx, xs[i], t),
			y: lerp(fy, y, t),
			r: GRAMMAR.dot_r * (1 + blink),
			// unseen until its turn
			o: ease(clamp01(tr / 0.3)),
		});
	}
	return { w, h, paths: [], dots };
}

/**
 * rilti — a level meter settles: the atoms are bars of sound, each rising
 * from the floor to its own height and holding, so the settled pose is the
 * cover of what is being heard. The heights are seeded like kurji's fall, so
 * a replay draws the same meter, and the newest atom pulses while the track
 * is still going — the pulse fades exactly as phi reaches 1, so the finished
 * pose is a track played through and the meter still.
 */
export function rilti(phi, k) {
	const n = Math.max(1, Math.round(k.count));
	const w = 100,
		h = 24;
	const pad = 8;
	const step = (w - 2 * pad) / Math.max(1, n - 1);
	const dots = [];
	for (let i = 0; i < n; i++) {
		const tr = travel(i, phi, n, k.stagger);
		const t = ease(tr);
		// the floor is the axis; a bar's peak is its own level, never the same
		const y = lerp(h - 2, 2 + (1 - hash(i, 3)) * (h / 2 - 2), t);
		dots.push({
			x: pad + i * step,
			y,
			// the newest bar pulses while the track is still going
			r: GRAMMAR.dot_r * (1 + (i === n - 1 ? k.pulse * (1 - phi) : 0)),
			// unseen until its turn
			o: ease(clamp01(tr / 0.3)),
		});
	}
	return { w, h, paths: [], dots };
}

/**
 * The knobs, per dialect — the playground's to move (`/play/atoms`), this
 * file's to ship. The grammar rows (`count`, `stagger`, `duration`) are
 * GRAMMAR's values repeated on purpose: a dialect that tilts one has left
 * the language, and the test says so.
 */
export const KNOBS = {
	chunk: { count: 7, stagger: 0.1, duration: 2, span: 76, spread: 14, lead: 0.4 },
	kurji: { count: 7, stagger: 0.1, duration: 2, drop: 16, sway: 30, jitter: 0.5 },
	vreji: { count: 7, stagger: 0.1, duration: 2, amplitude: 1 / 3, width: 240, pulse: 2.5 },
	auth: { count: 7, stagger: 0.1, duration: 2, ring_r: 13, apart: 26, meet: 0.75 },
	tavla: { count: 7, stagger: 0.1, duration: 2, drop: 10, sway: 24, jitter: 0.5, pulse: 1.2 },
	rilti: { count: 7, stagger: 0.1, duration: 2, pulse: 1.2 },
};

/** The dialects, in the order the playground shows them. */
export const DIALECTS = { chunk, kurji, vreji, auth, tavla, rilti };
