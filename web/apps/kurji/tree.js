/**
 * The tree layout (`docs/kurji.md`, item 5) — *where these things live*,
 * built from the snapshot and nothing else.
 *
 * The snapshot's `places` (`GET /kurji/facts/places`, folded by
 * `snapshot.js` into `Map<id, {paths, mtime?}>`) says where every owned
 * record lives, and this turns that into boxes — over the **whole**
 * membership, never a page of it (`docs/room.md` §6; the 96-item cap was
 * §4.1's finding). Pure and DOM-free, because the rules *are* the
 * feature and `rail.js` is this room's precedent for testing them
 * outside a component:
 *
 * - **Folders merge by name, not by path.** Three machines' `Downloads`
 *   are one box. That is the headline: a person has one Downloads, and
 *   the fact that it is stored four times is the tree's job to fold away,
 *   not theirs to read.
 * - **A record lives everywhere it lives.** The same bytes at
 *   `Downloads/a.bin` and `Documents/copy.bin` are one record in two
 *   boxes — the two are different answers to "where is this?" and
 *   dropping one would be the same lie the merge above removes. Within
 *   one box the same record is one cell.
 * - **A corridor is skipped.** A folder holding nothing directly and
 *   forking nowhere is a step on the way, not a place.
 * - **No place, or a place directly under a machine, is a loose cell.**
 * - **A lone top box is lifted and named** — everything on screen is
 *   already inside it, so it says "all of it inside Downloads" instead
 *   of drawing a frame around the whole page.
 * - **A sub-box under a handful of things folds back** into its parent's
 *   loose cells, and **a child that can't fit dissolves** into them
 *   rather than clip: a clipped box is a lie about size.
 * - **Size is share.** A box's side is its share of the whole, in real
 *   grid tracks, so it can never be wider than the grid is.
 *
 * **Paths are output, never input** (item 12): this reads the tree that
 * the answer already has and never asks anyone to type a folder name.
 * And narrowing the question never flattens it — the layout is a
 * presentation over the same membership and the same fence.
 */

/** Deeper than this and a box is only texture, so the chain stops here
 * and everything below lands in the last box that had a name. */
export const MAX_DEPTH = 3
/** How many boxes the top row draws. What doesn't get one still shows —
 * as cells, counted out loud — because a place that vanished would read
 * as a thing that isn't in the view. */
export const MAX_BOXES = 12
/** Fewer things than this and a sub-box isn't worth its frame: it gives
 * them back to whoever holds it. */
export const FOLD_UNDER = 6
/** A box's inner grid, at most, per side. Without a cap the biggest box
 * on the widest screen alone would be thousands of cells. */
export const MAX_ACROSS = 12
/** Narrower than this and a folder's name is litter, not a label —
 * measured in real pixels, never guessed from the track count. */
export const TAG_PX = 84

/**
 * One place path, read. `hosts` is always the first segment, the machine
 * the second, the middle segments the folders and the last the leaf's
 * own name — so `hosts/laptop/Documents/taxes/b.pdf` is two folders deep
 * on `laptop`.
 *
 * `undefined` for a path that names **no folder at all**: a record
 * directly under a machine has nowhere to be but beside the boxes.
 * `folders` is the real path of each level, in step with `dirs`, because
 * a box's colour is asked for by path even though its identity is a
 * name.
 */
export function place_of(path) {
	const segs = String(path ?? "")
		.split("/")
		.filter(Boolean)
	if (segs.length < 2) return undefined
	// The documented shape is `hosts/<machine>/…`; anything else is read
	// as a plain path rather than refused, since dropping a real place
	// would be the one thing a tree may not do.
	const base = segs[0] === "hosts" ? 2 : 0
	const dirs = segs.slice(base, -1)
	if (!dirs.length) return undefined
	return {
		machine: base ? segs[1] : undefined,
		dirs,
		folders: dirs.map((_, i) => segs.slice(0, base + i + 1).join("/")),
		name: segs[segs.length - 1],
	}
}

/** A folder's identity in the tree: its own name, lowercased. Same name,
 * same box — which is how three machines' `Downloads` become one.
 * Meaning is a *filter's* job, never the tree's. */
export const identity = (dir) => String(dir ?? "").toLowerCase()

const node_of = (key, name) => ({
	key,
	name,
	children: new Map(),
	own: [],
	places: new Set(),
})

/** Everything under a box, for when it turns out not to fit. */
const gather = (nd) => nd.own.concat(...nd.kids.map(gather))

/** One cell per record inside one box: the same bytes filed twice under
 * the same name is one thing here, whatever the disk says. */
const uniq = (rows) => {
	const seen = new Set()
	return rows.filter((m) => m && !seen.has(m.id) && seen.add(m.id))
}

/** Evenly spaced samples, so a box's texture shows the whole folder
 * rather than its newest corner. */
export function sample(items, k) {
	if (k <= 0) return []
	if (items.length <= k) return items
	const out = []
	for (let i = 0; i < k; i++) out.push(items[Math.floor((i * items.length) / k)])
	return out
}

/**
 * The tree, laid out.
 *
 * `facts` is the matched facts rows in the sweep's order, `places` the
 * snapshot's own map — **absent entirely means the walk hasn't answered**
 * (the caller shows the flat field instead), and an empty map means
 * nobody named these, which is a real answer and draws a field of loose
 * cells. `cols` and `row_px` are the grid's measured tracks, so a box
 * can never be wider than the screen is.
 *
 * ```
 * {boxes, cells, loose, held, folded, places, inside, merged, folders}
 * ```
 *
 * `cells` is what sits beside the boxes, and the three counts say why
 * each is there: `loose` because nothing named it, `held` because it
 * sits directly in the folder that was lifted away, `folded` because its
 * own folder was too small to draw. Three different facts, so the line
 * under the grid never implies everything beside the boxes arrived by
 * hand.
 */
export function build_tree(facts = [], places = undefined, opts = {}) {
	const {
		cols = 12,
		row_px = 40,
		gap = 3,
		max_depth = MAX_DEPTH,
		max_boxes = MAX_BOXES,
		fold_under = FOLD_UNDER,
	} = opts
	let root = node_of("", "")
	const loose = []
	const spilled = []

	for (const fact of facts) {
		if (!fact?.id) continue
		const paths = places?.get(fact.id)?.paths ?? []
		// Two paths that fold to the same chain of names are one box, so
		// the record is one cell in it — that is the merge, seen from the
		// record's end.
		const chains = new Map()
		for (const path of paths) {
			const place = place_of(path)
			if (!place) continue
			const dirs = place.dirs.slice(0, max_depth)
			const key = dirs.map(identity).join("/")
			const chain = chains.get(key) ?? { dirs, folders: dirs.map(() => new Set()) }
			// One cell, but **every** real folder it merges: a box wears the
			// colour of the folders behind it, and dropping the second
			// machine's path here is what would make three Downloads read as
			// one machine's.
			dirs.forEach((_, i) => chain.folders[i].add(place.folders[i]))
			chains.set(key, chain)
		}
		if (!chains.size) {
			// Dropped in by hand, or sitting at a machine's own root: a real
			// thing that belongs to no folder a person would name.
			loose.push(fact)
			continue
		}
		for (const { dirs, folders } of chains.values()) {
			let node = root
			dirs.forEach((dir, i) => {
				const id = identity(dir)
				if (!node.children.has(id))
					// The first real spelling seen wins the label: `DCIM` stays
					// `DCIM`, and re-casing a lowercased key would invent one.
					node.children.set(id, node_of(`${node.key}/${id}`, dir))
				node = node.children.get(id)
				for (const folder of folders[i]) node.places.add(folder)
			})
			node.own.push(fact)
		}
	}

	// Totals bottom-up: a box's size is everything under it. A record in
	// two folders counts in both, because it is in both.
	const total_of = (nd) => {
		nd.kids = [...nd.children.values()]
		nd.total = nd.own.length + nd.kids.reduce((s, c) => s + total_of(c), 0)
		nd.kids.sort((a, b) => b.total - a.total || a.name.localeCompare(b.name))
		return nd.total
	}
	total_of(root)

	// A folder that holds nothing itself and forks nowhere is a step on
	// the way, not a place — its child takes its slot, all the way down.
	// The names walked past ride along as `via`, so that lifting a lone
	// top box can still say the whole path a person would recognise.
	const skip_corridors = (nd) => {
		nd.kids = nd.kids.map((c) => {
			let k = c
			const via = []
			while (!k.own.length && k.kids.length === 1) {
				via.push(k.name)
				k = k.kids[0]
			}
			k.via = [...(c.via ?? []), ...via]
			skip_corridors(k)
			return k
		})
	}
	skip_corridors(root)

	// One box at the top says nothing — everything on screen is already
	// inside it, and its name is usually the very word that was asked
	// for. Lift it, and name it instead. Repeats, so a folder holding
	// nothing but one folder opens all the way to the first fork.
	const inside = []
	while (root.kids.length === 1 && !root.own.length && !loose.length) {
		root = root.kids[0]
		inside.push(...(root.via ?? []), root.name)
	}
	// What the lifted folder holds directly is *inside it*, not a folder
	// too small to draw — the two are different sentences under the grid.
	const held = new Set(root.own.map((m) => m.id))

	// A folder too small to be worth a box gives its things back to
	// whoever holds it — no boxes of one.
	const fold = (nd) => {
		const keep = []
		for (const c of nd.kids) {
			fold(c)
			if (c.total < fold_under) nd.own = nd.own.concat(gather(c))
			else keep.push(c)
		}
		nd.kids = keep
	}
	fold(root)

	const places_found = root.kids.length
	const boxes = root.kids.slice(0, max_boxes)
	// The tail is *shown*, never dropped: a place that didn't earn a box
	// still holds real things, and they sit beside the boxes with the
	// line under the grid saying so.
	for (const c of root.kids.slice(max_boxes)) spilled.push(...gather(c))

	const whole = Math.max(1, boxes.reduce((s, d) => s + d.total, 0) + root.own.length)
	const cap = Math.max(2, Math.floor(cols / 2))

	const layout_of = (nd, span, px, depth) => {
		nd.span = span
		// A box wants three cells per track, so a little cell is the same
		// size in every box and the whole tree reads as one texture.
		nd.across = Math.max(3, Math.min(MAX_ACROSS, Math.round(span * 3)))
		// A name is shown whole or not at all, measured in real pixels —
		// `L 356` is not a folder name. The count gives way first when the
		// two compete, and past the second level a box is only texture.
		nd.tag = depth <= 2 && px >= TAG_PX
		nd.counted = px >= TAG_PX * 2
		nd.places = [...nd.places]
		nd.depth = depth
		const area = nd.across * nd.across
		let used = 0
		let own = nd.own
		const keep = []
		for (const c of nd.kids) {
			// A folder that *is* almost all of its parent gets to look like
			// it; holding a child to 80% leaves a ring of empty slots around
			// a child that was 96% of the box.
			const side = Math.max(
				2,
				Math.min(
					Math.round(nd.across * 0.8),
					Math.round(nd.across * Math.sqrt(c.total / nd.total)),
				),
			)
			if (used + side * side > area - 2) {
				// It can't fit, so it dissolves into cells rather than clip —
				// a clipped box is a lie about size.
				own = own.concat(gather(c))
				continue
			}
			layout_of(c, side, (px * side) / nd.across, depth + 1)
			used += side * side
			keep.push(c)
		}
		nd.kids = keep
		nd.minis = sample(uniq(own), Math.max(0, area - used))
	}

	for (const d of boxes) {
		const span = Math.max(
			2,
			Math.min(cap, Math.round(cols * 0.9 * Math.sqrt(d.total / whole))),
		)
		layout_of(d, span, span * row_px + (span - 1) * gap, 1)
	}

	const merged = (nd) => nd.places.length > 1 || nd.kids.some(merged)
	const walk = (nd, out) => {
		for (const p of nd.places) out.add(p)
		for (const c of nd.kids) walk(c, out)
		return out
	}
	const folders = new Set()
	for (const d of boxes) walk(d, folders)

	const nameless = new Set(loose.map((m) => m.id))
	const cells = uniq([...root.own, ...loose, ...spilled])
	const n_loose = cells.filter((m) => nameless.has(m.id)).length
	const n_held = cells.filter((m) => !nameless.has(m.id) && held.has(m.id)).length

	return {
		boxes,
		cells,
		loose: n_loose,
		held: n_held,
		folded: cells.length - n_loose - n_held,
		places: places_found,
		inside: inside.join("/"),
		merged: boxes.some(merged),
		folders: [...folders],
	}
}

/**
 * The line under a tree: what it merged, what it lifted, and what it
 * couldn't box. One sentence, or none — a tree that has nothing extra to
 * say says nothing.
 */
export function tree_line(tree) {
	if (!tree) return ""
	const said = []
	if (tree.inside) said.push(`all of it inside ${tree.inside}`)
	if (tree.boxes.length) {
		const n =
			tree.places > tree.boxes.length
				? `${tree.boxes.length} of ${tree.places}`
				: `${tree.boxes.length}`
		said.push(`${n} place${tree.places === 1 ? "" : "s"}`)
	}
	if (tree.merged) said.push("the same folder on several machines is one box")
	if (tree.folded)
		// The cells of the folders that didn't earn a box — the tail past
		// `MAX_BOXES` (the kids are sorted by size, biggest first) and the
		// folders `FOLD_UNDER` dissolved into their holder. "From the smaller
		// folders" said *why* for one of those two cases and guessed for the
		// other (K17).
		said.push(`${tree.folded.toLocaleString()} beside them, from the folders that didn't earn a box`)
	if (tree.loose) said.push(`${tree.loose.toLocaleString()} in no folder at all`)
	return said.join(" · ")
}
