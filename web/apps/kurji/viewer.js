/**
 * The lightbox's facts, gathered whole. The stage never shows half a
 * frame: it holds the old one until the new is warm, then swaps once. The
 * inspector owes the same — so everything it shows for one item (the
 * view, the librarian's word, where the bytes sit, who uses it) is
 * gathered here into one bundle, and the panel only ever swaps whole.
 * Pure: the doors are handed in, so `node --test` can hold it.
 *
 * `Walker` below is the same purity one level up: the asks a walk makes
 * (which item, which neighbour ahead, what a refusal holds) live here so a
 * count can be asserted; `Details.svelte` keeps the stage.
 */
import { short_name, used_by_shape } from "./refs.js"
import { is_refusal, wait_ms_of } from "./lanli.js"

/** How long a gather may take before the panel goes with what it has */
export const SETTLE_MS = 2000
/** Bundles kept on the shelf: the one on show, its neighbours, a few back */
export const KEEP = 12

/** The ids to gather ahead of a walk: the one after, then the one before */
export const neighbors_of = (list = [], id) => {
	const i = list.indexOf(id)
	return i < 0 ? [] : [list[i + 1], list[i - 1]].filter(Boolean)
}

/**
 * Is a click **off the picture** — on the black the picture sits in?
 *
 * A stage's picture is `object-fit: contain`: the element's box is the whole
 * stage and the picture is painted smaller inside it, so the letterbox — the
 * black around the picture, which an eye reads as the frame — *is* the
 * picture element's own hit area. The frame's click has to ask where the
 * picture really is before it decides, or that black is dead: the one part of
 * a lightbox a person clicks to dismiss it, and the part that cannot say so
 * (the bug reported as "the backdrop does nothing").
 *
 * `box` is the element's border box (`getBoundingClientRect`), `natural` its
 * own pixels, `point` the click in client coordinates. False without natural
 * pixels — nothing is painted yet, so nothing is the picture's to swallow —
 * and false inside the fitted rect, so a click on the picture itself still
 * belongs to the picture.
 */
export function off_picture(box, natural, point) {
	const [w, h] = natural
	if (!w || !h) return false
	const k = Math.min(box.width / w, box.height / h)
	const fw = w * k
	const fh = h * k
	const x = point.x - (box.x + (box.width - fw) / 2)
	const y = point.y - (box.y + (box.height - fh) / 2)
	return x < 0 || y < 0 || x > fw || y > fh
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
 * `/kurji/about` per walk, against a door that answers one view per 5 s.
 * Adopting the live object is what makes one walk one ask; a view that
 * arrives *after* this one is a real change and still re-asks.
 */
export const with_live = (bundle, live) =>
	live && live.id === bundle.id ? { ...bundle, media: live } : bundle

/** A door knocked on quietly: a throw or a refusal is `undefined`, never a rejection */
const quiet = (ask) => Promise.resolve().then(ask).catch(() => undefined)

/** How long one name may take before the row calls it one you can't see */
export const NAME_WAIT_MS = 1500

/**
 * The "Used by" row's shape from `refs.js`, with a name per shown place
 * through the doors — a note's `title(cid)`, a chat's `chat(cid)`, `null`
 * where the door refuses or the service has no name to ask for. The places
 * past the fold keep an empty `title`: the panel asks for those names when
 * the fold opens (`place_name` below), so a record used in fifty chats is
 * four socket asks, not fifty.
 */
export async function used_by_of(refs, doors, wait = NAME_WAIT_MS) {
	const shape = used_by_shape(refs)
	const shown = await Promise.all(
		shape.shown.map((p) =>
			place_name(doors, p, wait).then((title) => ({ ...p, title }))
		)
	)
	return { ...shape, shown }
}

/**
 * One place's name, through the doors — the same question `used_by_of` asks
 * for the shown four, and the one the fold asks for the rest. `null` when
 * the door refuses, the service has no name door, or the wait runs out: the
 * row still gets its door and an honest label, never silence.
 */
export function place_name(doors, place, wait = NAME_WAIT_MS) {
	const ask = place.kind === "note" ? doors.title : place.kind === "chat" ? doors.chat : null
	if (!ask) return Promise.resolve(null)
	return new Promise((yes) => {
		const timer = setTimeout(() => yes(null), wait)
		quiet(() => ask(place.room)).then((name) => {
			clearTimeout(timer)
			yes(short_name(name))
		})
	})
}

/**
 * One item's bundle, through the doors handed in: `view(id)` (the record),
 * `about(b3)` (the librarian's word, asked with the view's hash), `spots(id)`,
 * `refs(id)`, and the two name doors a "Used by" row asks — `title(cid)`
 * for a note, `chat(cid)` for a chat. A door's silence is a hole in the
 * bundle, never a rejection — except the librarian's own "not now" (`lanli.js`'s
 * `is_refusal`), which is kept as `refused` (ms of the wait it named) so the
 * panel can say the word is missing *because it was refused*, never as an
 * empty hole. Past `settle` the bundle goes with what has answered;
 * `whole` says whether everything did — only a whole bundle is worth a shelf.
 */
export function gather(id, doors, settle = SETTLE_MS) {
	const got = {
		id,
		media: undefined,
		look: undefined,
		spots: [],
		used_by: undefined,
		refused: 0,
		whole: false,
	}
	const view = quiet(() => doors.view(id)).then((v) => (got.media = v))
	const about = (b3) =>
		Promise.resolve()
			.then(() => doors.about(b3))
			.catch((e) => {
				if (is_refusal(e)) got.refused = wait_ms_of(e)
				return undefined
			})
	const parts = [
		view,
		view
			.then((v) => v?.meta?.b3 && about(v.meta.b3))
			.then((look) => {
				if (look && look.b3 === got.media?.meta?.b3) got.look = look
			}),
		quiet(() => doors.spots(id)).then((v) => (got.spots = v?.spots ?? [])),
		quiet(() => doors.refs(id))
			.then((refs) => refs && quiet(() => used_by_of(refs, doors)))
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

/**
 * The walk, whole: which item the lightbox wants, the one gather in flight
 * per item, the shelf, the turn that adopts the live view, the neighbours
 * gathered ahead — and the pacing that keeps asking into a bucket the
 * librarian just refused.
 *
 * `Details.svelte` owns the stage — the frame, its landing, the hold — and
 * hands this the doors and the subscription's view. Everything about
 * *asking* lives here, so `node --test` can count the asks one walk makes
 * (`viewer.test.js`): two identical `/kurji/about` per walk is what turned a
 * few presses of → into 240 asks and 122 refusals (nginx log, 2026-09-21),
 * and a count is the only test that catches that class.
 */
export class Walker {
	constructor(doors, { settle = SETTLE_MS, kept = new Kept(), bucket, changed = () => {} } = {}) {
		this.doors = doors
		this.settle = settle
		this.kept = kept
		/** The shared door bucket (`lanli.js`) — closed, nothing is prefetched */
		this.bucket = bucket
		/** The component's mirror of `shown` (`Details.svelte`); the class says
		 *  when it moved, since Svelte cannot see inside. Tests pass nothing. */
		this.changed = changed
		/** One gather per id at a time: a walk onto a neighbour still being
		 *  gathered joins it instead of asking everything twice */
		this.gathering = new Map()
		/** The ids the room shows, in order — a walk's neighbours come from here */
		this.list = []
		this.wanted = undefined // the item the lightbox wants
		this.landed = undefined // the item the stage has landed
		this.live_view = undefined // the subscription's view for `wanted`
		this.bundle = undefined // gathered for `wanted`, waiting on the stage
		this.shown = undefined // the bundle on show, live view adopted
		this.relook_n = 0
	}
	/** May the librarian be asked right now? (no bucket = no pacing) */
	open() {
		return !this.bucket || this.bucket.open()
	}
	/**
	 * The lightbox wants `id` now: the shelf if it has it, else one gather
	 * (every ask deduped), then the turn once the stage has landed there.
	 */
	async walk(id) {
		this.wanted = id
		this.bundle = undefined
		if (!id) {
			this.shown = undefined
			return this.changed()
		}
		const hit = this.kept.get(id)
		if (hit) {
			this.bundle = hit
			return this.turn()
		}
		const b = await this.gather_once(id)
		// A walk that moved on, or nothing answered (the caller's hold closes)
		if (b.id !== this.wanted || !b.media) return this.changed()
		this.bundle = b
		this.turn()
	}
	/** The stage landed on `id`: turn if the facts and the frame are both in */
	land(id) {
		this.landed = id
		this.turn()
	}
	turn() {
		if (!this.bundle || this.bundle.id !== this.wanted || this.landed !== this.wanted) return
		// The subscription's view of this item is the state the walk's own
		// gather just asked the librarian with — a fresh object, not a change.
		// `live` below reads identity, so adopting the live view here is what
		// keeps one walk to one `/kurji/about`; the door answers one view per
		// 5 s, and a second identical ask per walk is how a few presses of →
		// became 429s (nginx log, 2026-09-21: 240 asks, 122 refused).
		this.shown = with_live(this.bundle, this.live_view)
		this.ahead()
		this.changed()
	}
	/**
	 * The subscription spoke: a fresh *object* for the item on show is a
	 * refresh — adopt it, and ask the librarian again so a told word lands
	 * without a reload. The same object arriving again (SocketDB re-sets the
	 * value the walk's own ask just delivered) is not news and asks nothing.
	 */
	live(v) {
		this.live_view = v
		if (!v || !this.shown || v.id !== this.shown.id || v === this.shown.media) return
		this.shown = { ...this.shown, media: v }
		if (this.shown.whole) this.kept.set(this.shown.id, this.shown)
		this.relook()
		this.changed()
	}
	/**
	 * The neighbours, gathered ahead of the walk. While the librarian is
	 * refusing, none: a prefetch is a guess at what you'll want next, and the
	 * first thing to give a bucket back is the ask nobody made you make.
	 */
	ahead() {
		if (!this.open()) return
		for (const n of neighbors_of(this.list, this.wanted))
			if (!this.kept.has(n)) this.gather_once(n)
	}
	/** One gather per id at a time — see `gathering` above */
	gather_once(id) {
		let g = this.gathering.get(id)
		if (!g) {
			g = gather(id, this.doors, this.settle).then((b) => {
				this.gathering.delete(id)
				if (b.whole && b.media) this.kept.set(id, b)
				return b
			})
			this.gathering.set(id, g)
		}
		return g
	}
	/**
	 * Ask the librarian again about the item on show — a told word lands
	 * without a reload. While its door is refusing, nothing goes out: the
	 * wait the server named is the wait, and the panel says so while it
	 * holds (`Inspector.svelte`'s retry is this call).
	 */
	relook() {
		const b3 = this.shown?.media?.meta?.b3
		const sid = this.shown?.id
		if (!b3 || !this.open()) return Promise.resolve()
		const n = ++this.relook_n
		return this.doors.about(b3).then(
			(look) => {
				if (n !== this.relook_n || this.shown?.id !== sid) return this.changed()
				this.shown = { ...this.shown, look: look?.b3 === b3 ? look : undefined, refused: 0 }
				if (this.shown.whole) this.kept.set(sid, this.shown)
				this.changed()
			},
			(e) => {
				if (n !== this.relook_n || this.shown?.id !== sid) return this.changed()
				if (is_refusal(e)) this.shown = { ...this.shown, refused: wait_ms_of(e) }
				this.changed()
			}
		)
	}
}
