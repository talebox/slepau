/**
 * The federation, solved (docs/ui/federation.md, "The one visualization").
 *
 * `FedMap.svelte` draws what this returns and owns nothing else. There is
 * exactly one renderer, because the placement doc *is* the state and an epoch
 * is a transition — so every ceremony's picture is this same map with a
 * different doc in it. Nothing is hardcoded, including the number of boxes.
 *
 * **Layout is a pure function of the doc.** The same doc always draws the
 * same picture, and inserting a node moves the others predictably: households
 * in name order around one ring, boxes in name order within their household's
 * arc, every slot the same width. No force-directed settling, no randomness,
 * no jiggle — a node that moves because the renderer reshuffled has told the
 * viewer a lie about a change that did not happen. That is what makes the
 * morph mean anything, and `fed_map.test.js` holds it to it.
 *
 * Input is doc-shaped: auth's `DocView` (`GET /auth/fed`) verbatim, or one of
 * the fictional docs below. The teaching picture cannot drift from the truth,
 * because it is the truth renderer with made-up input.
 *
 * Units are map units; the caller scales through the viewBox.
 */

/** base box radius — a weight-1 box */
export const BOX = 8;
/** how far a household's region reaches past the ring, either side */
export const BAND = BOX * 1.5;
/** breathing room inside the viewBox */
export const PAD = 3;
/** a box's name */
export const FONT = 4.4;
/** a household's name — "labelled small" */
export const HFONT = 3.8;
/** the gap a mobile box's tether spans, outside its household's region */
export const TETHER = BOX * 0.9;
/** least space between two neighbouring boxes */
export const GAP = BOX * 0.75;

const rad = (deg) => (deg * Math.PI) / 180;
const polar = (r, deg) => [r * Math.cos(rad(deg)), r * Math.sin(rad(deg))];
const fx = (n) => Math.round(n * 1000) / 1000;
/** a name's width, near enough for layout: labels are one short word */
const text_w = (s, font) => Math.max(String(s ?? "").length, 1) * font * 0.58;

/**
 * A box's radius carries its weight — *subtly*, so a size difference reads as
 * "more disk" and never as "more important". A draining box (`0`) keeps its
 * size and loses its fill: it is still holding everything it holds.
 */
export function box_r(node) {
	const w = Math.max(0, Math.min(4, Number(node?.weight ?? 1)));
	return BOX * (w === 0 ? 0.88 : 0.82 + 0.09 * w);
}

/** The tier a mark draws, from whatever the doc happened to say. */
export const tier_of = (node) =>
	node?.tier === "root" || node?.tier === "member" ? node.tier : "blind";

const arc = (r, a0, a1, sweep) => {
	const [x, y] = polar(r, a1);
	const big = Math.abs(a1 - a0) > 180 ? 1 : 0;
	return `A ${fx(r)} ${fx(r)} 0 ${big} ${sweep} ${fx(x)} ${fx(y)}`;
};

const disc = (r) =>
	`M ${fx(-r)} 0 A ${fx(r)} ${fx(r)} 0 1 0 ${fx(r)} 0 ` +
	`A ${fx(r)} ${fx(r)} 0 1 0 ${fx(-r)} 0 Z`;

/**
 * A full annulus — the shape a lone household makes of the whole ring. Two
 * subpaths wound the same way, so `fill-rule: evenodd` punches the hole.
 */
const annulus = (ri, ro) => `${disc(ro)} ${disc(ri)}`;

/** An annular sector: the band between two radii, over one span of angles. */
const sector = (ri, ro, a0, a1) => {
	const [ix, iy] = polar(ri, a0);
	const [ox, oy] = polar(ro, a1);
	return (
		`M ${fx(ix)} ${fx(iy)} ${arc(ri, a0, a1, 1)} ` +
		`L ${fx(ox)} ${fx(oy)} ${arc(ro, a1, a0, 0)} Z`
	);
};

/**
 * A box's name, placed radially outward and anchored so it never crosses the
 * mark it belongs to.
 */
function label(at, deg, r, n) {
	if (n <= 1)
		return { label_at: [0, fx(at[1] + r + FONT * 1.05)], anchor: "middle" };
	const c = Math.cos(rad(deg));
	const up = Math.abs(c) < 0.35;
	const reach = Math.hypot(...at) + r + (up ? FONT * 1.05 : FONT * 0.45);
	return {
		label_at: polar(reach, deg).map(fx),
		anchor: up ? "middle" : c > 0 ? "start" : "end",
	};
}

/**
 * Where the copies of one thing sit *inside* a box: one filled dot each, on
 * their own little ring so two copies never hide behind one dot. One copy
 * fills more of the box than one of four does — the marks stay countable
 * without a legend, and stay visible at phone width.
 */
function dots(r, n) {
	const k = Math.max(0, Math.min(6, Math.round(n)));
	if (k === 0) return { dots: [], dot: 0 };
	if (k === 1) return { dots: [[0, 0]], dot: fx(r * 0.34) };
	return {
		dots: Array.from({ length: k }, (_, i) =>
			polar(r * 0.44, -90 + (i * 360) / k).map(fx),
		),
		dot: fx(r * (k > 3 ? 0.19 : 0.24)),
	};
}

/**
 * The root box's mark: solid, plus a pen notch — a nib touching the circle
 * and pointing away from the ring, so it never writes into the hole the
 * household names live in. The one mark that says "this is where the document
 * gets signed", which is the only thing about root that is not a tier.
 */
const notch = (r, deg) => {
	const turn = rad(deg + 90);
	const pt = ([x, y]) =>
		`${fx(x * Math.cos(turn) - y * Math.sin(turn))} ${fx(
			x * Math.sin(turn) + y * Math.cos(turn),
		)}`;
	return (
		`M ${pt([0.62 * r, -0.62 * r])} L ${pt([1.55 * r, -1.05 * r])} ` +
		`L ${pt([1.05 * r, -1.55 * r])} Z`
	);
};

/**
 * The whole picture, from one doc.
 *
 * `holds` is *"who has a copy of the thing we are talking about"* — a map of
 * node name → how many, or a plain list of names. It is the only input that
 * isn't the doc, because the doc doesn't know where bytes actually landed.
 */
export function solve(doc, holds) {
	const nodes = [...(doc?.nodes ?? [])]
		.map((n) => ({ ...n, tier: tier_of(n), household: n.household || "—" }))
		.sort((a, b) =>
			a.household === b.household
				? a.name < b.name
					? -1
					: 1
				: a.household < b.household
					? -1
					: 1,
		);
	const held =
		holds == null
			? {}
			: Array.isArray(holds)
				? Object.fromEntries(holds.map((n) => [n, 1]))
				: holds;

	const n = nodes.length;
	const rs = nodes.map(box_r);
	const rmax = n ? Math.max(...rs) : BOX;

	// The households, in name order, each owning the contiguous run of slots
	// its boxes occupy. Contiguous by construction — the sort put them there.
	const groups = [];
	nodes.forEach((node, i) => {
		const last = groups[groups.length - 1];
		if (last && last.name === node.household) last.to = i;
		else groups.push({ name: node.household, from: i, to: i });
	});

	// One ring, wide enough for two things: neighbouring boxes that clear each
	// other, and household names that fit in the hole without touching. Both
	// are solved rather than tuned, so a fourth household widens the ring
	// instead of overlapping it.
	const slot = n ? 360 / n : 360;
	const mid_of = (g) => -90 + ((g.from + g.to) / 2) * slot;
	const chord = n > 1 ? (2 * rmax + GAP) / (2 * Math.sin(rad(slot / 2))) : 0;
	// Household names sit in the hole, on their own small ring: `lr` is the
	// radius at which two neighbouring names don't run into each other. One
	// household needs no ring at all — its name goes in the middle.
	const lr = groups.reduce((r, g, i) => {
		const next = groups[(i + 1) % groups.length];
		if (next === g) return r;
		const da = (mid_of(next) - mid_of(g) + 360) % 360;
		const want =
			(text_w(g.name, HFONT) + text_w(next.name, HFONT)) / 2 + HFONT;
		return Math.max(r, want / (2 * Math.sin(rad(Math.min(da, 180) / 2))));
	}, 0);
	// …and the ring is then pushed out until the widest of those names clears
	// the boxes, whichever way it happens to point. A name written across a
	// box is a mark nobody can read the tier off.
	const wmax = Math.max(...groups.map((g) => text_w(g.name, HFONT)), 0);
	const R =
		n > 1
			? Math.max(
					chord,
					Math.hypot(lr + wmax / 2, HFONT * 0.7) + rmax + GAP * 0.6,
					rmax * 2.2,
				)
			: 0;
	// A gap between neighbouring regions, so two households read as two
	// places and not one band with names written on it.
	const sgap = Math.min(slot * 0.16, 5);

	const boxes = nodes.map((node, i) => {
		const r = rs[i];
		// The first box sits at the top, and every slot after it turns
		// clockwise: a reader's order, and the one that makes an insertion
		// look like an insertion.
		const deg = -90 + i * slot;
		const ring = n > 1 ? polar(R, deg) : [0, 0];
		// A mobile box sits *outside* its household's region on a dashed
		// tether, because that is what it does: its pins hold copies and none
		// of them count. The slot stays its own, so it moves radially and
		// never sideways.
		const out = n > 1 ? polar(R + BAND + TETHER + r, deg) : [0, r * 2.6];
		const at = node.mobile ? out : ring;
		return {
			...node,
			r: fx(r),
			at: at.map(fx),
			deg,
			notch: node.tier === "root" ? notch(r, deg) : null,
			draining: Number(node.weight ?? 1) === 0,
			tether: node.mobile
				? [...(n > 1 ? polar(R + BAND, deg) : [0, 0]).map(fx), ...at.map(fx)]
				: null,
			...dots(r, held[node.name] ?? 0),
			// Names read *outward*, so the hole stays the households' and a box
			// at the bottom of the ring doesn't write into it. Sideways they
			// start at the box's edge instead of straddling it — a name written
			// across its own mark is a mark nobody can read the tier off.
			...label(at, deg, r, n),
		};
	});

	// A federation of one has no ring to sit on, so its household is a disc
	// behind the one box. The only shape this file special-cases, and it is a
	// real state: every box is this until somebody joins it.
	const lone = rmax * 1.9;
	const households = groups.map((g) => {
		const a0 = -90 + g.from * slot - slot / 2 + sgap / 2;
		const a1 = -90 + g.to * slot + slot / 2 - sgap / 2;
		const mid = mid_of(g);
		const whole = groups.length === 1;
		return {
			name: g.name,
			path:
				n > 1
					? whole
						? annulus(R - BAND, R + BAND)
						: sector(R - BAND, R + BAND, a0, a1)
					: disc(lone),
			// Inside the ring, where nothing else is drawn. Horizontal, always
			// drawn: this has to be readable on a phone with no pointer.
			label_at: n > 1 ? polar(lr, mid).map(fx) : [0, fx(-lone - HFONT * 0.6)],
			nodes: nodes.slice(g.from, g.to + 1).map((v) => v.name),
		};
	});

	// The viewBox is the drawing's own extent, padded — never a fixed frame,
	// or a fourth household would be drawn outside it.
	let [x0, y0, x1, y1] = [-BOX, -BOX, BOX, BOX];
	const grow = (x, y, w, h) => {
		x0 = Math.min(x0, x - w);
		y0 = Math.min(y0, y - h);
		x1 = Math.max(x1, x + w);
		y1 = Math.max(y1, y + h);
	};
	grow(0, 0, n > 1 ? R + BAND : lone, n > 1 ? R + BAND : lone);
	boxes.forEach((b) => {
		const w = text_w(b.name, FONT);
		const mid = b.anchor === "middle";
		grow(b.at[0], b.at[1], b.r * 1.6, b.r * 1.6);
		grow(
			b.label_at[0] + (mid ? 0 : (b.anchor === "start" ? 1 : -1) * (w / 2)),
			b.label_at[1],
			w / 2,
			FONT * 0.8,
		);
	});
	households.forEach((h) =>
		grow(h.label_at[0], h.label_at[1], text_w(h.name, HFONT) / 2, HFONT),
	);

	return {
		boxes,
		households,
		font: FONT,
		hfont: HFONT,
		vb: [fx(x0 - PAD), fx(y0 - PAD), fx(x1 - x0 + 2 * PAD), fx(y1 - y0 + 2 * PAD)],
	};
}

/** The viewBox that holds every one of these layouts — what a morph needs. */
export function union_vb(...vbs) {
	const box = vbs.filter(Boolean);
	if (!box.length) return [0, 0, 1, 1];
	const x0 = Math.min(...box.map((v) => v[0]));
	const y0 = Math.min(...box.map((v) => v[1]));
	const x1 = Math.max(...box.map((v) => v[0] + v[2]));
	const y1 = Math.max(...box.map((v) => v[1] + v[3]));
	return [fx(x0), fx(y0), fx(x1 - x0), fx(y1 - y0)];
}

// ── the "after", computed here ──────────────────────────────────────────
//
// Every ceremony's preview is a doc, so it can be drawn. Where the server
// answers with a plan (`flip`, `handover`), these apply *that* answer rather
// than guessing at it; where the whole change is in front of the admin
// already (a join's grant, a node's pins), the after is honest client-side.

const bump = (doc, nodes) => ({ ...doc, nodes });

/** A join, approved: `doc` → `doc + this node`. */
export const with_node = (doc, node) =>
	bump(doc, [...(doc?.nodes ?? []), { weight: 1, pins: [], ...node }]);

/** A hand-over: who may sign changes, and nothing else does. */
export const with_tier = (doc, name, tier) =>
	bump(
		doc,
		(doc?.nodes ?? []).map((n) => (n.name === name ? { ...n, tier } : n)),
	);

/** Pins, saved: one node's marks change, in place. */
export const with_pins = (doc, name, pins) =>
	bump(
		doc,
		(doc?.nodes ?? []).map((n) => (n.name === name ? { ...n, pins } : n)),
	);

/** A pen moved: the dataset's owner line, as the flip's plan reports it. */
export const with_owner = (doc, dataset, owner) => ({
	...doc,
	datasets: [
		...(doc?.datasets ?? []).filter((d) => d.dataset !== dataset),
		{ dataset, owner, default_owner: dataset.split("/")[0] },
	],
});

// ── the fictional family ────────────────────────────────────────────────

/**
 * *Home, the shed, the cousin's.* The example every teaching screen draws —
 * the smallest family that has something to say: two households of your own
 * so a fire is survivable, and a blind holder somewhere else entirely, which
 * is the argument this project has and the one hardest to say in words.
 *
 * Shaped exactly like `GET /auth/fed`, because it goes through the same
 * renderer. If this drifts from the truth the map breaks, loudly.
 */
export const EXAMPLE = {
	federated: true,
	epoch: 4,
	copies: 3,
	spread: "households",
	nodes: [
		{
			name: "lusab",
			tier: "root",
			household: "home",
			weight: 2,
			mobile: false,
			serves: true,
			is_me: true,
			addrs: [],
			pins: [],
		},
		{
			name: "damuh",
			tier: "member",
			household: "the shed",
			weight: 1,
			mobile: false,
			serves: true,
			is_me: false,
			addrs: [],
			pins: [],
		},
		{
			name: "tuvok",
			tier: "blind",
			household: "the cousin's",
			weight: 1,
			mobile: false,
			serves: false,
			is_me: false,
			addrs: [],
			pins: [],
		},
	],
	datasets: [],
};

/** The same family with a Pi in a rucksack — what "mobile" looks like. */
export const EXAMPLE_MOBILE = with_node(EXAMPLE, {
	name: "gutuk",
	tier: "member",
	household: "home",
	weight: 1,
	mobile: true,
	serves: true,
	is_me: false,
	addrs: [],
	pins: [{ dataset: "lusab/media", closure: true, complete: true }],
});

/**
 * **The teaching loop**, as data (docs/ui/federation.md). Three states of one
 * fictional photo: placed, at risk, safe again. It teaches copies, spread,
 * households and why a blind holder is useful, all at once — and it is the
 * same morph mechanism every ceremony uses, driven by fictional input, so it
 * is not a special case.
 *
 * The doc never changes across the three: only where the copies are. A box
 * going dark is the absence of a dot and the tone, said in the sentence —
 * never a seventh mark.
 */
export const TEACH = [
	{
		holds: { lusab: 1, damuh: 1 },
		tone: "ok",
		say: "A photo lands. Sealed, then kept in two houses.",
	},
	{
		holds: { lusab: 1 },
		tone: "bad",
		say: "The shed's box goes dark. One copy, one household — not safe.",
	},
	{
		holds: { lusab: 1, tuvok: 1 },
		tone: "ok",
		say: "A third copy lands at the cousin's, which holds it and cannot read it.",
	},
];
