import { test } from "node:test"
import assert from "node:assert/strict"
import {
	FOLD_UNDER,
	MAX_BOXES,
	MAX_DEPTH,
	build_tree,
	identity,
	place_of,
	sample,
	tree_line,
} from "./tree.js"

const m = (id) => ({ id })
/** `[facts, places]` off `<id> -> [path, …]`, in one line — places in the
 * snapshot's own shape, `Map<id, {paths}>` (`snapshot.js`'s
 * `fold_places_page`; the mtime rides the same row and the tree never
 * reads it). */
const page = (spec) => [
	Object.keys(spec).map(m),
	new Map(
		Object.entries(spec)
			.filter(([, v]) => v.length)
			.map(([id, paths]) => [id, { paths, mtime: 1 }]),
	),
]
/** n records, each at the path a function names. */
const spread = (n, at, from = 0) =>
	Object.fromEntries(
		Array.from({ length: n }, (_, i) => [`x${from + i}`, [].concat(at(from + i))]),
	)
const names = (t) => t.boxes.map((b) => b.name)
const box = (t, name) => t.boxes.find((b) => b.name === name)
const build = (spec, opts) => {
	const [medias, places] = page(spec)
	return build_tree(medias, places, { cols: 12, row_px: 40, ...opts })
}

// ── one place, read ──────────────────────────────────────────────────────

test("a place is hosts, the machine, the folders, and the leaf's own name", () => {
	assert.deepEqual(place_of("hosts/desktop/Downloads/a.bin"), {
		machine: "desktop",
		dirs: ["Downloads"],
		folders: ["hosts/desktop/Downloads"],
		name: "a.bin",
	})
	assert.deepEqual(place_of("hosts/laptop/Documents/taxes/b.pdf"), {
		machine: "laptop",
		dirs: ["Documents", "taxes"],
		folders: ["hosts/laptop/Documents", "hosts/laptop/Documents/taxes"],
		name: "b.pdf",
	})
})

// "A record directly under a machine is **also** a loose cell" — there is
// no folder there to be a box.
test("a path that names no folder is no place at all", () => {
	assert.equal(place_of("hosts/laptop/a.bin"), undefined)
	assert.equal(place_of("hosts"), undefined)
	assert.equal(place_of(""), undefined)
	assert.equal(place_of(undefined), undefined)
})

test("a path that isn't under hosts is read, not refused", () => {
	// Dropping a real place would be the one thing a tree may not do.
	assert.deepEqual(place_of("attic/2024/c.png"), {
		machine: undefined,
		dirs: ["attic", "2024"],
		folders: ["attic", "attic/2024"],
		name: "c.png",
	})
})

test("a folder's identity is its own name, lowercased", () => {
	assert.equal(identity("Downloads"), identity("downloads"))
	assert.equal(identity("DCIM"), "dcim")
})

// ── the headline: merge by name, never by path ───────────────────────────

test("three machines' Downloads are one box", () => {
	const t = build({
		...spread(3, (i) => `hosts/desktop/Downloads/a${i}`),
		...spread(3, (i) => `hosts/laptop/downloads/b${i}`, 3),
		...spread(3, (i) => `hosts/phone/DOWNLOADS/c${i}`, 6),
		...spread(6, (i) => `hosts/pc/Music/m${i}`, 9),
	})
	assert.deepEqual(names(t), ["Downloads", "Music"])
	assert.equal(box(t, "Downloads").total, 9)
	assert.equal(t.merged, true, "and it says it merged")
	assert.match(tree_line(t), /the same folder on several machines is one box/)
})

test("a merged box knows every real folder behind it, for one colour ask", () => {
	const t = build({
		...spread(3, (i) => `hosts/desktop/Downloads/a${i}`),
		...spread(3, (i) => `hosts/laptop/downloads/b${i}`, 3),
		...spread(6, (i) => `hosts/pc/Music/m${i}`, 6),
	})
	assert.deepEqual(box(t, "Downloads").places.slice().sort(), [
		"hosts/desktop/Downloads",
		"hosts/laptop/downloads",
	])
	assert.deepEqual(t.folders.slice().sort(), [
		"hosts/desktop/Downloads",
		"hosts/laptop/downloads",
		"hosts/pc/Music",
	])
})

test("the first real spelling wins the label — DCIM is not Dcim", () => {
	const t = build({
		...spread(6, (i) => `hosts/phone/DCIM/a${i}`),
		...spread(2, (i) => `hosts/pc/dcim/b${i}`, 6),
		...spread(6, (i) => `hosts/pc/Music/m${i}`, 8),
	})
	assert.deepEqual(names(t), ["DCIM", "Music"])
})

// The same bytes in two *different* folders are two answers to "where is
// this?", and dropping one would be the lie the merge above removes.
test("a record in two folders is a cell in both, and one cell in each", () => {
	const t = build_tree(
		[m("z")],
		new Map([["z", { paths: ["hosts/a/Downloads/f", "hosts/b/Downloads/f", "hosts/b/Documents/f"] }]]),
		{ cols: 12, row_px: 40, fold_under: 1 },
	)
	assert.deepEqual(names(t).slice().sort(), ["Documents", "Downloads"])
	assert.equal(box(t, "Downloads").total, 1, "two machines, one cell")
	assert.equal(box(t, "Downloads").minis.length, 1)
	assert.deepEqual(box(t, "Downloads").places.slice().sort(), [
		"hosts/a/Downloads",
		"hosts/b/Downloads",
	])
})

// ── loose cells ──────────────────────────────────────────────────────────

test("no place, or a place directly under a machine, is a loose cell", () => {
	const t = build({
		...spread(8, (i) => `hosts/pc/Photos/a${i}`),
		dropped: [],
		at_root: ["hosts/pc/loose.bin"],
	})
	assert.deepEqual(names(t), ["Photos"])
	assert.deepEqual(
		t.cells.map((c) => c.id),
		["dropped", "at_root"],
	)
	assert.equal(t.loose, 2)
	assert.equal(t.folded, 0)
})

// "Hasn't answered" is not "nothing named it": a snapshot whose places
// walk never landed draws every record as a loose cell rather than
// pretending (the caller shows the flat field before it gets here).
test("a field the walk hasn't answered for is all loose cells", () => {
	const t = build_tree([m("a"), m("b")], undefined, { cols: 12, row_px: 40 })
	assert.deepEqual(names(t), [])
	assert.equal(t.cells.length, 2)
	assert.equal(t.loose, 2)
	assert.equal(tree_line(t), "2 in no folder at all")
})

// ── corridors, lifts and folds ───────────────────────────────────────────

test("a folder that holds nothing and forks nowhere is skipped", () => {
	const t = build({
		...spread(8, (i) => `hosts/pc/one/two/a${i}`),
		...spread(8, (i) => `hosts/pc/other/b${i}`, 8),
	})
	assert.deepEqual(names(t).slice().sort(), ["other", "two"])
	assert.deepEqual(box(t, "two").places, ["hosts/pc/one/two"], "the real path is kept")
})

test("a lone top box is lifted away and named, all the way to the first fork", () => {
	const t = build(spread(10, (i) => `hosts/pc/Pictures/2024/Trip/f${i}.jpg`))
	assert.equal(t.inside, "Pictures/2024/Trip")
	assert.deepEqual(names(t), [], "nothing left to draw a frame around")
	assert.equal(t.cells.length, 10)
	assert.equal(t.held, 10, "inside the lifted folder, not from a small one")
	assert.equal(t.folded, 0)
	assert.equal(tree_line(t), "all of it inside Pictures/2024/Trip")
})

test("a lone top box is not lifted while something sits beside it", () => {
	const t = build({
		...spread(8, (i) => `hosts/pc/Photos/a${i}`),
		dropped: [],
	})
	assert.equal(t.inside, "")
	assert.deepEqual(names(t), ["Photos"])
})

test("a sub-box under a handful folds back into its parent's loose cells", () => {
	const t = build({
		...spread(10, (i) => `hosts/pc/Work/a${i}`),
		...spread(FOLD_UNDER - 1, (i) => `hosts/pc/Work/tiny/b${i}`, 10),
		...spread(6, (i) => `hosts/pc/Music/m${i}`, 20),
	})
	assert.deepEqual(names(t), ["Work", "Music"])
	assert.deepEqual(box(t, "Work").kids, [], "no box of one")
	assert.equal(box(t, "Work").total, 10 + FOLD_UNDER - 1, "but its size still holds them")
})

test("a top folder too small for a box gives its things to the cells beside", () => {
	const t = build({
		...spread(10, (i) => `hosts/pc/Work/a${i}`),
		...spread(6, (i) => `hosts/pc/Music/m${i}`, 10),
		...spread(2, (i) => `hosts/pc/Odds/b${i}`, 20),
	})
	assert.deepEqual(names(t), ["Work", "Music"])
	assert.equal(t.cells.length, 2)
	assert.equal(t.folded, 2)
	assert.equal(t.loose, 0, "these have a folder — they just didn't earn a box")
	// The same sentence for the smaller reason: under `FOLD_UNDER`, the folder
	// gives its things to the cells beside it.
	assert.match(tree_line(t), /from the folders that didn't earn a box/)
})

// ── the caps ─────────────────────────────────────────────────────────────

test("the chain stops at the depth cap and the deepest box keeps the rest", () => {
	const t = build(spread(8, (i) => `hosts/pc/a/b/c/d/e/f${i}`))
	// a and b are corridors, c is the depth cap — everything under it
	// lands in c, which is then the lone top box and gets lifted.
	assert.equal(t.inside, "a/b/c")
	assert.equal(t.cells.length, 8)
	assert.ok(MAX_DEPTH === 3)
})

test("past the box cap a place still shows, counted out loud", () => {
	const t = build(spread(40, (i) => `hosts/pc/dir${i % 20}/f${i}`), {
		cols: 16,
		fold_under: 1,
	})
	assert.equal(t.boxes.length, MAX_BOXES)
	assert.equal(t.places, 20)
	assert.equal(t.cells.length, 40 - MAX_BOXES * 2, "the tail is drawn, never dropped")
	assert.match(tree_line(t), /12 of 20 places/)
	// The sentence names what put them there, not a comparison that only the
	// tail can make: past the cap, the folders didn't earn a box (K17).
	assert.match(
		tree_line(t),
		new RegExp(
			`${t.folded.toLocaleString()} beside them, from the folders that didn't earn a box`,
		),
	)
})

// ── the layout ───────────────────────────────────────────────────────────

test("a box's side is its share, and never wider than the grid", () => {
	const t = build(
		{
			...spread(60, (i) => `hosts/pc/Big/a${i}`),
			...spread(10, (i) => `hosts/pc/Small/b${i}`, 60),
		},
		{ cols: 12 },
	)
	const big = box(t, "Big")
	const small = box(t, "Small")
	assert.ok(big.span > small.span, "share, not alphabet")
	for (const b of t.boxes) {
		assert.ok(b.span >= 2 && b.span <= 6, `${b.name} fits the grid: ${b.span}`)
		assert.ok(b.across >= 3 && b.across <= 12)
	}
})

test("a name is drawn only where one fits, and the count gives way first", () => {
	const wide = build(
		{
			...spread(40, (i) => `hosts/pc/Big/a${i}`),
			...spread(8, (i) => `hosts/pc/Little/b${i}`, 40),
		},
		{ cols: 20, row_px: 60 },
	)
	assert.equal(box(wide, "Big").tag, true)
	const tiny = build(
		{
			...spread(40, (i) => `hosts/pc/Big/a${i}`),
			...spread(8, (i) => `hosts/pc/Little/b${i}`, 40),
		},
		{ cols: 6, row_px: 12 },
	)
	assert.equal(box(tiny, "Little").tag, false, "no room for a word — so no word")
	assert.equal(box(tiny, "Little").counted, false)
})

// A clipped box is a lie about size, so one that cannot fit gives its
// things to the cells of whoever holds it.
test("a child that cannot fit dissolves rather than clip", () => {
	const kids = {}
	for (let k = 0; k < 14; k++) Object.assign(kids, spread(8, (i) => `hosts/pc/Top/k${k}/f${i}`, k * 8))
	const t = build(kids, { cols: 8, row_px: 30 })
	const top = t.boxes[0] ?? { kids: [], minis: [] }
	const area = (top.across ?? 0) ** 2
	const used = top.kids.reduce((s, c) => s + c.span * c.span, 0)
	assert.ok(used <= area, "everything drawn fits inside the box that draws it")
	assert.ok(top.kids.length < 14, "and what didn't fit is not drawn as a frame")
})

// The layout is a presentation over the same membership and the same
// fence: asking a narrower question must not turn the tree into a list.
test("narrowing never flattens it", () => {
	const whole = build({
		...spread(9, (i) => `hosts/pc/Work/a${i}`),
		...spread(9, (i) => `hosts/pc/Play/b${i}`, 9),
	})
	const [medias, places] = page({
		...spread(9, (i) => `hosts/pc/Work/a${i}`),
		...spread(9, (i) => `hosts/pc/Play/b${i}`, 9),
	})
	// half the page gone, the same shape
	const narrow = build_tree(medias.filter((_, i) => i % 2 === 0), places, {
		cols: 12,
		row_px: 40,
		fold_under: 1,
	})
	assert.deepEqual(names(whole).slice().sort(), ["Play", "Work"])
	assert.deepEqual(names(narrow).slice().sort(), ["Play", "Work"])
})

// ── the sampler ──────────────────────────────────────────────────────────

test("a box's texture is the whole folder, not its newest corner", () => {
	const items = Array.from({ length: 10 }, (_, i) => i)
	assert.deepEqual(sample(items, 5), [0, 2, 4, 6, 8])
	assert.deepEqual(sample(items, 20), items, "fewer than the room is all of them")
	assert.deepEqual(sample(items, 0), [])
})

// ── the line ─────────────────────────────────────────────────────────────

test("a tree with nothing extra to say says nothing", () => {
	const t = build(spread(20, (i) => `hosts/pc/dir${i % 2}/f${i}`))
	assert.equal(t.merged, false)
	assert.equal(tree_line(t), "2 places")
	assert.equal(tree_line(undefined), "")
})
