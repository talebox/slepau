/**
 * The federation, solved (docs/ui/plan.md, "The one visualization").
 *
 * `FedMap.svelte` draws what this returns and owns nothing else. There is
 * exactly one renderer, because the record *is* the state and an epoch
 * is a transition — so every ceremony's picture is this same map with a
 * different doc in it. Nothing is hardcoded, including the number of boxes.
 *
 * **The picture is a street.** Households in name order, left to right, each
 * a rounded plot; boxes in name order inside their plot, standing on one
 * ground line. Every slot is the same width, so a reader can count them and
 * an insertion is an insertion: the boxes after it slide right by exactly
 * one slot, and nobody before it moves at all. No force-directed settling,
 * no randomness, no jiggle — a node that moves because the renderer
 * reshuffled has told the viewer a lie about a change that did not happen.
 * That is what makes the morph mean anything, and `fed_map.test.js` holds
 * it to it.
 *
 * Input is doc-shaped: auth's `DocView` (`GET /auth/fed`) verbatim, or one of
 * the fictional docs below. The teaching picture cannot drift from the truth,
 * because it is the truth renderer with made-up input.
 *
 * Units are map units; the caller scales through the viewBox.
 */

// The hash itself lives in one place (`identity.js::fnv1a`/`hue_of`): a
// household on this map, a person's disc and a message's bubble read the same
// function. Re-exported from here because that is where this map's own
// readers — `fed_map.test.js`, `apps/auth/Federation.svelte` — import it from.
import { hue_of } from "./identity.js";

export { hue_of };

/** base box radius — a weight-1 box */
export const BOX = 8;
/** breathing room inside the viewBox */
export const PAD = 3;
/** a box's name */
export const FONT = 4.4;
/** a household's name — "labelled small" */
export const HFONT = 3.8;
/** the hover a mobile box keeps above its household's plot */
export const TETHER = BOX * 0.9;
/** least space between two neighbouring boxes */
export const GAP = BOX * 0.75;
/** the gap between two plots, so two households read as two places */
export const SGAP = GAP;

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

/**
 * The root box's mark: a little pen, tip resting on the rim at one o'clock,
 * barrel leaning up and away at 45° — the pen that signs the document,
 * sitting on the box that holds it. Drawn as one silhouette: tip, nib
 * shoulders, barrel. The only thing about root that is not a tier.
 */
const notch = (r) => {
	const s = Math.SQRT1_2;
	// a point `a` along the pen's axis, offset `o` to its side
	const P = (a, o) => `${fx((a + o) * s)} ${fx((o - a) * s)}`;
	const tip = 0.95 * r;
	const neck = tip + 0.42 * r;
	const end = tip + 0.9 * r;
	const w = 0.17 * r;
	return (
		`M ${P(tip, 0)} L ${P(neck, -w)} L ${P(end, -w)} ` +
		`L ${P(end, w)} L ${P(neck, w)} Z`
	);
};

/**
 * Where the copies of one thing sit *inside* a box: one filled dot each, on
 * an arc in the lower half — the window owns the top. One copy fills more of
 * the box than one of four does, so the marks stay countable without a
 * legend, and stay visible at phone width.
 *
 * Zero is not nothing: `holds[name] = 0` says a copy *should* be here and
 * isn't, and that absence is drawn — a dashed, empty socket.
 */
function dots(r, n) {
	if (n == null) return { dots: [], dot: 0, socket: null };
	const k = Math.max(0, Math.min(6, Math.round(n)));
	if (k === 0) return { dots: [], dot: fx(r * 0.3), socket: [0, fx(r * 0.46)] };
	if (k === 1)
		return { dots: [[0, fx(r * 0.46)]], dot: fx(r * 0.34), socket: null };
	const rho = k > 3 ? 0.56 : 0.5;
	const size = k > 3 ? 0.15 : 0.26;
	const span = Math.min((k > 3 ? 34 : 68) * (k - 1), 170);
	const a0 = 90 - span / 2;
	return {
		dots: Array.from({ length: k }, (_, i) =>
			polar(r * rho, a0 + (i * span) / (k - 1)).map(fx),
		),
		dot: fx(r * size),
		socket: null,
	};
}

/**
 * The whole picture, from one doc.
 *
 * `holds` is *"who has a copy of the thing we are talking about"* — a map of
 * node name → how many (0 = should, doesn't — drawn as a socket), or a plain
 * list of names. It is the only input that isn't the doc, because the doc
 * doesn't know where bytes actually landed.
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

	// Every slot the same width: wide enough for the fattest box *and* the
	// longest name, so neighbouring boxes clear each other and two labels can
	// never touch. Countable, and an insertion moves its neighbours by
	// exactly this much.
	const wname = n ? Math.max(...nodes.map((b) => text_w(b.name, FONT))) : 0;
	const slot = Math.max(2 * rmax + GAP, wname + GAP * 0.75);

	// The street's bones. Ground at y = 0; boxes stand on it, bottoms
	// aligned, so weight reads as height. The headspace above the tallest
	// box belongs to the household's name.
	const head = HFONT * 2.2;
	const top = -(2 * rmax + head);
	const sill = GAP * 0.8;

	// Plots left to right, packed on one line, first plot at x = 0 — the
	// reading anchor. Appending a household moves nobody. A plot is as wide
	// as its boxes or its own name, whichever asks for more — a name wider
	// than the house it names still gets a house that fits it.
	let cursor = 0;
	const plots = groups.map((g) => {
		const run = (g.to - g.from + 1) * slot;
		const w = Math.max(run, text_w(g.name, HFONT) + GAP);
		const p = { ...g, x: cursor, w, pad: (w - run) / 2 };
		cursor += w + SGAP;
		return p;
	});
	const street = Math.max(cursor - SGAP, 0);

	const boxes = nodes.map((node, i) => {
		const p = plots.find((q) => q.from <= i && i <= q.to);
		const r = rs[i];
		const cx = p.x + p.pad + (i - p.from + 0.5) * slot;
		// A mobile box hovers above its plot on a dashed tether, because that
		// is what it does: its copies can drive away, and none of them count.
		// The slot stays its own, so it moves straight up and never sideways.
		const yc = node.mobile ? top - TETHER - r : -r;
		return {
			...node,
			r: fx(r),
			at: [fx(cx), fx(yc)],
			notch: node.tier === "root" ? notch(r) : null,
			draining: Number(node.weight ?? 1) === 0,
			tether: node.mobile
				? [fx(cx), fx(top), fx(cx), fx(top - TETHER)]
				: null,
			...dots(r, held[node.name]),
			// Names sit under the ground line — a mobile box's above it, since
			// it isn't standing on anything. Always drawn, always horizontal:
			// phones have no pointer.
			label_at: node.mobile
				? [fx(cx), fx(yc - r - FONT * 0.8)]
				: [fx(cx), fx(FONT * 1.15)],
			anchor: "middle",
		};
	});

	const households = plots.map((p) => ({
		name: p.name,
		// A household's hue is **identity, never state** — the tones don't
		// rotate; this only tints the plot, the same wheel the discs spin.
		hue: hue_of(p.name),
		rect: [fx(p.x), fx(top), fx(p.w), fx(sill - top)],
		// In the headspace, centered on the plot: over its boxes, under
		// nothing. Horizontal, always drawn.
		label_at: [fx(p.x + p.w / 2), fx(top + HFONT * 1.2)],
		nodes: nodes.slice(p.from, p.to + 1).map((v) => v.name),
	}));

	// The ground everything stands on, reaching a little past both ends of
	// the street so the first and last box aren't standing on its edge.
	const ground = n ? [fx(-GAP * 0.4), fx(street + GAP * 0.4)] : null;

	// The viewBox is the drawing's own extent, padded — never a fixed frame,
	// or a fourth household would be drawn outside it.
	let [x0, y0, x1, y1] = n
		? [-GAP * 0.4, top, street + GAP * 0.4, sill]
		: [-BOX, -BOX, BOX, BOX];
	const grow = (x, y, w, h) => {
		x0 = Math.min(x0, x - w);
		y0 = Math.min(y0, y - h);
		x1 = Math.max(x1, x + w);
		y1 = Math.max(y1, y + h);
	};
	boxes.forEach((b) => {
		const reach = b.r * (b.notch ? 1.95 : 1.2);
		grow(b.at[0], b.at[1], reach, reach);
		grow(b.label_at[0], b.label_at[1], text_w(b.name, FONT) / 2, FONT * 0.8);
	});
	households.forEach((h) =>
		grow(h.label_at[0], h.label_at[1], text_w(h.name, HFONT) / 2, HFONT),
	);

	return {
		boxes,
		households,
		ground,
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
 * *Home, and the cousin's.* The example every teaching screen draws — the
 * smallest family that has something to say: two boxes under your own roof,
 * so copies alone look safe and aren't, and a blind holder under a different
 * one, which is the argument this project has and the one hardest to say in
 * words.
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
			household: "home",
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
 * **The teaching loop**, as data (docs/ui/plan.md). Three states of one
 * fictional photo: placed, at risk, safe again. It teaches copies, spread,
 * households and why a blind holder is useful, all at once — and it is the
 * same morph mechanism every ceremony uses, driven by fictional input, so it
 * is not a special case.
 *
 * The doc never changes across the three: only where the copies are. A box
 * going dark is its dot becoming a socket, plus the tone, plus one sentence
 * — never a seventh mark.
 */
export const TEACH = [
	{
		holds: { lusab: 1, damuh: 1, tuvok: 1 },
		tone: "ok",
		say: "A photo lands. Sealed, then kept on all three boxes.",
	},
	{
		holds: { lusab: 1, damuh: 1, tuvok: 0 },
		tone: "bad",
		say: "The cousin's box goes dark. Two copies left, one roof — not safe.",
	},
	{
		holds: { lusab: 1, damuh: 1, tuvok: 1 },
		tone: "ok",
		say: "It comes back, catches up, and the family breathes again.",
	},
];
