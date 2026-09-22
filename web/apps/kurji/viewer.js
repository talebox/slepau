/**
 * The lightbox's facts, gathered whole. The stage never shows half a
 * frame: it holds the old one until the new is warm, then swaps once. The
 * inspector owes the same — so everything it shows for one item (the
 * view, the librarian's word, where the bytes sit, who uses it) is
 * gathered here into one bundle, and the panel only ever swaps whole.
 * Pure: the doors are handed in, so `node --test` can hold it.
 */
import { used_by_shape } from "./refs.js"

/** How long a gather may take before the panel goes with what it has */
export const SETTLE_MS = 2000
/** Bundles kept on the shelf: the one on show, its neighbours, a few back */
export const KEEP = 12

/** The ids to gather ahead of a walk: the one after, then the one before */
export const neighbors_of = (list = [], id) => {
	const i = list.indexOf(id)
	return i < 0 ? [] : [list[i + 1], list[i - 1]].filter(Boolean)
}

/** A bounded shelf by id: a hit moves to the back, the front falls off */
export class Kept {
	constructor(keep = KEEP) {
		this.keep = keep
		this.map = new Map()
	}
	has(id) {
		return this.map.has(id)
	}
	get(id) {
		const b = this.map.get(id)
		if (b === undefined) return undefined
		this.map.delete(id)
		this.map.set(id, b)
		return b
	}
	set(id, b) {
		this.map.delete(id)
		this.map.set(id, b)
		while (this.map.size > this.keep) this.map.delete(this.map.keys().next().value)
	}
}

/**
 * The bundle for the item on show, with the live view adopted when the
 * subscription has one for that same item.
 *
 * A subscription hands back a fresh object every time it speaks, and its
 * first word for an item is the state the walk's own gather already asked
 * the librarian with (`gather` below — `about` keys on the view's `b3`).
 * The lightbox's live refresh reads identity (`view !== shown.media`), so a
 * bundle left holding the door's object while the store holds another for
 * the same record reads as "the record moved" and asks the librarian a
 * second time for an answer that just arrived: two identical
 * `/lanli/about` per walk, against a door that answers one view per 5 s.
 * Adopting the live object is what makes one walk one ask; a view that
 * arrives *after* this one is a real change and still re-asks.
 */
export const with_live = (bundle, live) =>
	live && live.id === bundle.id ? { ...bundle, media: live } : bundle

/** A door knocked on quietly: a throw or a refusal is `undefined`, never a rejection */
const quiet = (ask) => Promise.resolve().then(ask).catch(() => undefined)

/**
 * The "Used by" line's shape from `refs.js`, with a title per named note
 * through `title(cid)` — `null` when it isn't yours to see.
 */
export async function used_by_of(refs, title) {
	const shape = used_by_shape(refs)
	const named = await Promise.all(
		shape.named.map((cid) => quiet(() => title(cid)).then((t) => ({ id: cid, title: t ?? null })))
	)
	return { named, more: shape.more }
}

/**
 * One item's bundle, through the doors handed in: `view(id)` (the record),
 * `about(b3)` (the librarian's word, asked with the view's hash), `spots(id)`,
 * `refs(id)` and `title(cid)`. A door's silence is a hole in the bundle,
 * never a rejection. Past `settle` the bundle goes with what has answered;
 * `whole` says whether everything did — only a whole bundle is worth a shelf.
 */
export function gather(id, doors, settle = SETTLE_MS) {
	const got = { id, media: undefined, look: undefined, spots: [], used_by: undefined, whole: false }
	const view = quiet(() => doors.view(id)).then((v) => (got.media = v))
	const parts = [
		view,
		view
			.then((v) => v?.meta?.b3 && quiet(() => doors.about(v.meta.b3)))
			.then((look) => {
				if (look && look.b3 === got.media?.meta?.b3) got.look = look
			}),
		quiet(() => doors.spots(id)).then((v) => (got.spots = v?.spots ?? [])),
		quiet(() => doors.refs(id))
			.then((refs) => refs && quiet(() => used_by_of(refs, doors.title)))
			.then((u) => (got.used_by = u || undefined)),
	]
	let timer
	const cap = new Promise((yes) => (timer = setTimeout(yes, settle)))
	const all = Promise.all(parts).then(() => (got.whole = true))
	return Promise.race([all, cap]).then(() => {
		clearTimeout(timer)
		return { ...got }
	})
}
