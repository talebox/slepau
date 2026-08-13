import { test } from "node:test";
import assert from "node:assert";
import {
	solve,
	union_vb,
	with_node,
	with_tier,
	EXAMPLE,
	EXAMPLE_MOBILE,
	TEACH,
	BAND,
	BOX,
} from "./fed_map.js";

/**
 * The one constraint that makes the morph mean anything: **the same doc always
 * draws the same picture, and inserting a node moves the others predictably.**
 * A node that jumps because the renderer reshuffled has told the viewer a lie
 * about a change that did not happen — so it is asserted here rather than
 * hoped for in review.
 */

const box = (l, name) => l.boxes.find((b) => b.name === name);
const dist = (a, b) => Math.hypot(a.at[0] - b.at[0], a.at[1] - b.at[1]);

test("the same doc draws the same picture, twice", () => {
	assert.deepEqual(solve(EXAMPLE), solve(EXAMPLE));
	// …and the input's order is not part of the doc: a map that depended on
	// which way the JSON happened to come out would morph on a refresh.
	const shuffled = { ...EXAMPLE, nodes: [...EXAMPLE.nodes].reverse() };
	assert.deepEqual(solve(shuffled), solve(EXAMPLE));
});

test("boxes ride one ring, households own contiguous arcs of it", () => {
	const l = solve(EXAMPLE);
	const rs = l.boxes.map((b) => Math.hypot(...b.at));
	// Loose only by the rounding the layout does on the way out.
	for (const r of rs) assert.ok(Math.abs(r - rs[0]) < 0.01, `one ring: ${rs}`);

	// Every box belongs to exactly one household, and every household names
	// the boxes drawn inside its region.
	assert.deepEqual(
		l.households.flatMap((h) => h.nodes).sort(),
		l.boxes.map((b) => b.name).sort(),
	);
	// Households in name order, so the picture has a reading order.
	assert.deepEqual(
		l.households.map((h) => h.name),
		[...l.households.map((h) => h.name)].sort(),
	);
});

test("no two boxes overlap, however many there are", () => {
	let doc = EXAMPLE;
	for (let i = 0; i < 9; i++) {
		const l = solve(doc);
		for (const a of l.boxes)
			for (const b of l.boxes)
				if (a.name !== b.name)
					assert.ok(
						dist(a, b) > a.r + b.r,
						`${a.name} and ${b.name} collide at ${l.boxes.length} boxes`,
					);
		doc = with_node(doc, {
			name: `n${i}`,
			tier: "member",
			household: i % 2 ? "home" : `house${i}`,
			weight: (i % 4) + 1,
		});
	}
});

test("inserting a node moves the others predictably", () => {
	const before = solve(EXAMPLE);
	// A fourth box in a *new* household, sorted last: the three already there
	// keep their order and their ring, and give up exactly one slot's worth
	// of angle each. Nothing crosses anything.
	const after = solve(
		with_node(EXAMPLE, {
			name: "zopok",
			tier: "member",
			household: "the workshop",
			weight: 1,
		}),
	);
	assert.equal(after.boxes.length, before.boxes.length + 1);
	assert.deepEqual(
		after.boxes.map((b) => b.name).slice(0, 3),
		before.boxes.map((b) => b.name),
	);
	// The first box stays at the top of the ring — the reading anchor.
	assert.ok(before.boxes[0].deg === -90 && after.boxes[0].deg === -90);
	// Slots stay equal, so a reader can count them.
	const step = (l) => l.boxes[1].deg - l.boxes[0].deg;
	assert.equal(step(before), 120);
	assert.equal(step(after), 90);
});

test("a tier change moves nothing at all", () => {
	// The hand-over ceremony's whole morph: one mark gains a nib. If this
	// moved a box, the picture would be reporting a move that never happened.
	const before = solve(EXAMPLE);
	const after = solve(with_tier(EXAMPLE, "damuh", "root"));
	assert.deepEqual(
		after.boxes.map((b) => b.at),
		before.boxes.map((b) => b.at),
	);
	assert.equal(box(before, "damuh").notch, null, "a member has no pen");
	assert.ok(box(after, "damuh").notch, "and a root does");
	assert.ok(box(after, "lusab").notch, "…without taking anyone else's");
});

test("a mobile box sits outside its household's region, on a tether", () => {
	const l = solve(EXAMPLE_MOBILE);
	const pi = box(l, "gutuk");
	const home = l.households.find((h) => h.name === "home");
	assert.ok(home.nodes.includes("gutuk"), "it is still in its household");

	const ring = Math.hypot(...box(l, "lusab").at);
	assert.ok(
		Math.hypot(...pi.at) > ring + BAND,
		"and drawn past the region's edge — it drives away",
	);
	assert.ok(pi.tether, "with something saying where it belongs");
	assert.equal(
		l.boxes.filter((b) => b.tether).length,
		1,
		"and it is the only one",
	);
});

test("weight is radius, and a draining box says so", () => {
	const l = solve(
		with_node(EXAMPLE, {
			name: "zopok",
			tier: "member",
			household: "home",
			weight: 0,
		}),
	);
	assert.ok(
		box(l, "lusab").r > box(l, "damuh").r,
		"twice the disk, a little bigger",
	);
	assert.ok(box(l, "lusab").r < box(l, "damuh").r * 1.3, "…subtly");
	assert.ok(box(l, "zopok").draining, "and 0 is drawn, not hidden");
});

test("every label is drawn, and none of them cross a mark", () => {
	// Labels are always drawn, never hover-only — this has to work on a phone.
	// So they have to be *placed*, and the two ways they collide are the two
	// this asserts: a box's own name across its own mark, and a household's
	// name across somebody's box.
	const wide = ["the workshop", "the flat", "home", "the cousin's", "the shed"];
	let doc = EXAMPLE;
	for (let i = 0; i < wide.length; i++) {
		doc = with_node(doc, {
			name: `n${"abcdefg"[i]}ok`,
			tier: "member",
			household: wide[i],
			weight: (i % 5) + 1,
		});
		const l = solve(doc);
		const w = (s, f) => s.length * f * 0.58;

		for (const b of l.boxes) {
			assert.ok(b.name && b.anchor, `${b.name} has a label`);
			// The near edge of the text, whichever way it is anchored.
			const near =
				b.anchor === "middle"
					? b.label_at
					: [
							b.label_at[0] +
								(b.anchor === "start" ? 0.15 : -0.15) * w(b.name, l.font),
							b.label_at[1],
						];
			assert.ok(
				Math.hypot(near[0] - b.at[0], near[1] - b.at[1]) > b.r,
				`${b.name}'s name is written across its own mark`,
			);
		}
		for (const h of l.households) {
			const half = w(h.name, l.hfont) / 2;
			for (const b of l.boxes)
				assert.ok(
					Math.hypot(
						Math.max(Math.abs(h.label_at[0] - b.at[0]) - half, 0),
						Math.max(Math.abs(h.label_at[1] - b.at[1]) - l.hfont * 0.7, 0),
					) > b.r,
					`"${h.name}" is written across ${b.name} at ${l.boxes.length} boxes`,
				);
		}
	}
});

test("a federation of one is a picture, not an empty frame", () => {
	const alone = { nodes: [EXAMPLE.nodes[0]] };
	const l = solve(alone);
	assert.deepEqual(l.boxes[0].at, [0, 0]);
	assert.equal(l.households.length, 1);
	assert.ok(l.households[0].path.length > 0, "its household is still drawn");
	assert.ok(l.vb[2] > BOX && l.vb[3] > BOX);
});

test("copies are dots inside the boxes that hold them", () => {
	for (const frame of TEACH) {
		const l = solve(EXAMPLE, frame.holds);
		const held = l.boxes.filter((b) => b.dots.length).map((b) => b.name);
		assert.deepEqual(held.sort(), Object.keys(frame.holds).sort());
		// Every dot is inside its box, or it is not a copy that box holds.
		for (const b of l.boxes)
			for (const d of b.dots) assert.ok(Math.hypot(...d) + b.dot < b.r);
	}
	// The teaching loop never changes the doc, only where the copies are —
	// so the boxes hold still and the eye follows the thing that moved.
	const layouts = TEACH.map((f) => solve(EXAMPLE, f.holds));
	for (const l of layouts)
		assert.deepEqual(
			l.boxes.map((b) => b.at),
			layouts[0].boxes.map((b) => b.at),
		);
});

test("one frame holds both epochs of a morph", () => {
	const a = solve(EXAMPLE);
	const b = solve(
		with_node(EXAMPLE, { name: "zopok", tier: "blind", household: "far" }),
	);
	const [x, y, w, h] = union_vb(a.vb, b.vb);
	for (const v of [a.vb, b.vb]) {
		assert.ok(v[0] >= x - 1e-6 && v[1] >= y - 1e-6);
		assert.ok(v[0] + v[2] <= x + w + 1e-6 && v[1] + v[3] <= y + h + 1e-6);
	}
});

test("the fictional family is shaped exactly like the real one", () => {
	// It goes through the same renderer, so a field the real doc grows and
	// the example doesn't is a teaching picture that has quietly drifted.
	for (const n of EXAMPLE.nodes)
		assert.deepEqual(
			Object.keys(n).sort(),
			[
				"addrs",
				"household",
				"is_me",
				"mobile",
				"name",
				"pins",
				"serves",
				"tier",
				"weight",
			],
			`${n.name} is not DocView-shaped`,
		);
});
