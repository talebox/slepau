// scratch benchmark (uncommitted): where the per-gesture cost lives.
import { performance } from "node:perf_hooks";
import { sweep, offer } from "./web/apps/kurji/engine.js";
import { strips_from } from "./web/apps/kurji/rail.js";
import { bar_of } from "./web/apps/kurji/correlation.js";
import { make_filter, near_word, with_near_cut, toggle_filter, empty_membership, filter_key, near_cut } from "./web/apps/kurji/views.js";

const N = Number(process.argv[2] ?? 449);

const facts = new Map();
const ids = [];
for (let i = 0; i < N; i++) {
	const id = `f${String(i).padStart(6, "0")}`;
	ids.push(id);
	facts.set(id, {
		id,
		b3: `b3${i}`,
		name: `IMG_${i}_holiday.jpg`,
		kind: ["image", "video", "document", "audio"][i % 4],
		size: 1000 + i,
		created: 1000 + i,
		taken: { ts: 1000 + i * 60 },
		arrival: { how: i % 3 ? "ingest" : "drop", batch: `b${i % 5}` },
		counted: i % 7 === 0,
	});
}
const marks = new Map();
for (const [kind, word, n] of [["label", "holiday", N], ["label", "work", N / 2], ["person", "anna", N / 3], ["event", "xmas", N / 5], ["shelf", "keep", N / 2]])
	marks.set(`${kind}:${word}`, { kind, word, marks: new Map(ids.slice(0, n).map((id, i) => [id, { s: 1 - i / (n * 2), told: false }])) });
const places = new Map(ids.map((id, i) => [id, { paths: [`hosts/pc${i % 4}/Pictures/${i % 12}`], mtime: 1000 + i }]));

// a near set: one landed answer for the word `holiday`
const near_set = new Map(ids.map((id, i) => [id, 0.55 + (0.44 * (N - i)) / N]));
const snap = { facts, marks, colours: new Map(), places, sets: new Map([[filter_key(near_word("holiday")), near_set]]) };

const q0 = {
	membership: toggle_filter(toggle_filter(empty_membership(), make_filter("kind", "image")), near_word("holiday")),
	q: "",
	clock: "taken",
	order: "newest",
	layout: { shape: "flat", name: "given" },
	now: 900000,
};

const time = (label, fn, n = 30) => {
	fn();
	const t0 = performance.now();
	for (let i = 0; i < n; i++) fn(i);
	const ms = (performance.now() - t0) / n;
	console.log(`${label.padEnd(46)} ${ms.toFixed(2)} ms`);
	return ms;
};

console.log(`\n— N=${N} —`);
const offer_r = offer(snap);
let sw;
time("sweep (cold-ish, same question)", () => { sw = sweep(snap, q0); });
time("sweep (drag: new cut each frame)", (i) => {
	const at = q0.membership.all_of.find((f) => f.type === "near");
	const m = { ...q0.membership, all_of: q0.membership.all_of.map((f) => (f.type === "near" ? with_near_cut(f, 0.1 + (i % 50) / 100) : f)) };
	sweep(snap, { ...q0, membership: m });
});
time("sweep (letter: new tail each frame)", (i) => {
	sweep(snap, { ...q0, q: `guitar${i}`.slice(0, 2 + (i % 4)) });
});
time("strips_from (same sweep + question)", () => { strips_from(sw, offer_r, q0, {}, snap); });
let cut = 0.3;
time("bar_of (drag: new cut each frame)", (i) => {
	cut = 0.1 + ((i % 50) / 100);
	bar_of(near_set, { cut, word: "holiday", name_of: (id) => facts.get(id)?.name });
});
time("bar_of (same cut again)", () => { bar_of(near_set, { cut: 0.3, word: "holiday", name_of: (id) => facts.get(id)?.name }); });
time("offer(snap)", () => { offer(snap); });
