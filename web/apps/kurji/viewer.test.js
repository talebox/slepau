import test from "node:test"
import assert from "node:assert"
import { Walker, gather, neighbors_of, off_picture, Kept, used_by_of, with_live } from "./viewer.js"
import { Bucket, is_refusal, paced, wait_ms_of } from "./lanli.js"

const view = { id: "a", name: "a.jpg", meta: { b3: "b3a" } }
const later = (v, ms = 5) => new Promise((yes) => setTimeout(() => yes(v), ms))
const never = () => new Promise(() => {})
const doors = () => ({
	view: (id) => later({ ...view, id }),
	about: (b3) => later({ b3, caption: "a pond", told: [] }),
	spots: () => later({ spots: [{ host: "laptop", dirs: [], entry: "e1" }] }),
	refs: () => later([{ service: "chunk", id: "n1" }, { service: "tavla", id: "x" }]),
	title: (cid) => later(cid === "n1" ? "Summer" : null),
	chat: (cid) => later(cid === "x" ? "a chat" : null),
})

test("the live view is adopted, so a walk's own ask isn't made twice", () => {
	// A subscription says the same record again as a fresh object. The
	// lightbox's refresh reads identity to decide "the record moved", so a
	// bundle that kept the door's object would ask the librarian a second
	// time for the view the gather just got (two identical `/kurji/about`
	// per walk, and half of them 429 on the dev door).
	const b = { id: "a", media: view, look: { b3: "b3a", caption: "a pond" }, spots: [], whole: true }
	const live = { ...view }
	const shown = with_live(b, live)
	assert.equal(shown.media, live) // identity — what `refresh` reads
	assert.equal(shown.look, b.look) // the gathered facts ride along
	assert.equal(shown.id, "a")
	// A view for another item, or none yet, never displaces this one's
	assert.equal(with_live(b, { ...view, id: "b" }).media, b.media)
	assert.equal(with_live(b, undefined).media, b.media)
})

test("the neighbours are the one after, then the one before", () => {
	const list = ["a", "b", "c"]
	assert.deepEqual(neighbors_of(list, "b"), ["c", "a"])
	assert.deepEqual(neighbors_of(list, "a"), ["b"])
	assert.deepEqual(neighbors_of(list, "c"), ["b"])
	assert.deepEqual(neighbors_of(list, "zz"), [])
	assert.deepEqual(neighbors_of(undefined, "a"), [])
})

test("off the picture: the stage's black is the picture element's letterbox", () => {
	// 4:3 in a 1000×750 box: no letterbox at all — only the borders are off
	const box = { x: 0, y: 0, width: 1000, height: 750 }
	assert.equal(off_picture(box, [400, 300], { x: 500, y: 375 }), false)
	assert.equal(off_picture(box, [400, 300], { x: -1, y: 375 }), true)
	assert.equal(off_picture(box, [400, 300], { x: 500, y: 751 }), true)

	// …and the black a viewer reads as the frame belongs to the frame: a wide
	// picture in a squarer box letterboxes top and bottom
	const tall = { x: 0, y: 0, width: 1000, height: 1000 }
	assert.equal(off_picture(tall, [400, 200], { x: 500, y: 20 }), true)
	assert.equal(off_picture(tall, [400, 200], { x: 500, y: 260 }), false)
	// a portrait one letterboxes left and right
	assert.equal(off_picture(tall, [200, 400], { x: 20, y: 500 }), true)
	assert.equal(off_picture(tall, [200, 400], { x: 260, y: 500 }), false)
	// a small picture is scaled up to fit, not left at its own size
	assert.equal(off_picture(tall, [40, 20], { x: 500, y: 600 }), false)
	assert.equal(off_picture(tall, [40, 20], { x: 500, y: 800 }), true)
	// nothing painted yet: nothing is the picture's to swallow
	assert.equal(off_picture(tall, [0, 0], { x: 1, y: 1 }), false)
})

test("the shelf is bounded and a hit stays warm", () => {
	const k = new Kept(2)
	k.set("a", 1)
	k.set("b", 2)
	assert.equal(k.get("a"), 1) // touched: b is the oldest now
	k.set("c", 3)
	assert.equal(k.has("b"), false)
	assert.equal(k.has("a"), true)
	assert.equal(k.has("c"), true)
	assert.equal(k.get("zz"), undefined)
})

test("a whole bundle: the view, the word asked with its hash, spots, used by", async () => {
	const d = doors()
	const asked = []
	d.about = (b3) => (asked.push(b3), later({ b3, caption: "a pond" }))
	const b = await gather("a", d, 500)
	assert.equal(b.whole, true)
	assert.equal(b.media.id, "a")
	assert.deepEqual(asked, ["b3a"])
	assert.equal(b.look.caption, "a pond")
	assert.equal(b.spots.length, 1)
	assert.deepEqual(b.used_by, {
		count: 2,
		shown: [
			{ service: "chunk", id: "n1", room: "n1", kind: "note", path: "/app/edit/n1", title: "Summer" },
			{ service: "tavla", id: "x", room: "x", kind: "chat", path: "/app?c=x", title: "a chat" },
		],
		folded: [],
	})
})

test("a door's silence is a hole, never a rejection", async () => {
	const d = doors()
	d.refs = () => Promise.reject("nope")
	d.about = () => {
		throw new Error("no lanli here")
	}
	d.spots = () => later(undefined)
	const b = await gather("a", d, 500)
	// A refs door answering nonsense is a hole too, not a crash
	const nonsense = doors()
	nonsense.refs = () => later({})
	assert.equal((await gather("a", nonsense, 500)).used_by, undefined)
	assert.equal(b.whole, true)
	assert.equal(b.media.id, "a")
	assert.equal(b.look, undefined)
	assert.deepEqual(b.spots, [])
	assert.equal(b.used_by, undefined)
})

test("past the settle the bundle goes with what it has", async () => {
	const d = doors()
	d.about = never
	const b = await gather("a", d, 40)
	assert.equal(b.whole, false)
	assert.equal(b.media.id, "a")
	assert.equal(b.look, undefined)
	assert.equal(b.spots.length, 1)
})

test("a word about other bytes is not this item's word", async () => {
	const d = doors()
	d.about = () => later({ b3: "someone_else", caption: "wrong" })
	const b = await gather("a", d, 500)
	assert.equal(b.look, undefined)
})

test("used by names what it can and leaves the fold's names for the press", async () => {
	const u = await used_by_of(
		[
			{ service: "chunk", id: "n1" },
			{ service: "chunk", id: "n2" },
			{ service: "chunk", id: "n1" },
			{ service: "tavla", id: "c1" },
			{ service: "tavla", id: "c2" },
			{ service: "chunk", id: "n3" },
		],
		{
			title: (cid) => (cid === "n1" ? "Summer" : Promise.reject("not yours")),
			chat: (cid) => (cid === "c1" ? "A chat" : Promise.reject("not yours")),
		}
	)
	// Four shown with their names — a rejecting door is a `null` name, not a
	// row that never lands; the fifth waits behind the fold, unnamed
	assert.equal(u.count, 5)
	assert.deepEqual(
		u.shown.map((p) => [p.kind, p.id, p.title]),
		[
			["note", "n1", "Summer"],
			["note", "n2", null],
			["chat", "c1", "A chat"],
			["chat", "c2", null],
		]
	)
	assert.deepEqual(
		u.folded.map((p) => [p.kind, p.id]),
		[["note", "n3"]]
	)
})

test("a name door that hangs is a name you can't see, not a row that never lands", async () => {
	const u = await used_by_of([{ service: "tavla", id: "slow" }], { chat: never }, 20)
	assert.deepEqual(u.shown, [
		{ service: "tavla", id: "slow", room: "slow", kind: "chat", path: "/app?c=slow", title: null },
	])
})

/** Every door, counting the asks in order — the request count a walk owes */
const counting = () => {
	const asked = { view: [], about: [], spots: [], refs: [] }
	const doors = {
		view: (id) => (asked.view.push(id), later({ id, name: `${id}.jpg`, meta: { b3: `b3${id}` } })),
		about: (b3) => (asked.about.push(b3), later({ b3, caption: "a pond", told: [] })),
		spots: (id) => (asked.spots.push(id), later({ spots: [] })),
		refs: (id) => (asked.refs.push(id), later([])),
		title: () => later(null),
	}
	return { asked, doors }
}

/** The subscription's own object for an id — a fresh one every time it speaks */
const fresh = (id) => ({ id, name: `${id}.jpg`, meta: { b3: `b3${id}` } })

/** A whole walk over `id`: the stage lands, the subscription speaks */
async function walked(w, id, live = fresh(id)) {
	const p = w.walk(id)
	w.live(live)
	w.land(id)
	await p
	return live
}

test("one walk = one ask per item, prefetch and live refresh included", async () => {
	// The count this test exists for: the walk asked `/kurji/about` twice per
	// item (240 asks, 122 refused, nginx log 2026-09-21), because the
	// subscription's fresh object for the same record read as a change. One
	// gather per item, one ask per door, and a store that re-sets the object
	// the walk's own ask delivered is still not a change.
	const { asked, doors } = counting()
	const w = new Walker(doors, { settle: 500, bucket: new Bucket() })
	w.list = ["a", "b", "c"]

	const live_a = await walked(w, "a")
	assert.equal(w.shown.media, live_a, "the live view was adopted at the turn")
	// SocketDB re-sets the value the walk's own view ask just delivered: the
	// same object, so the guard reads identity and asks nothing
	w.live(live_a)
	// The neighbour ahead was already gathering: joining it asks nothing new
	await w.gather_once("b")
	assert.deepEqual(asked.about, ["b3a", "b3b"], "a's own ask, then the neighbour ahead")

	// The neighbour was gathered ahead: walking onto it asks nothing new for
	// it, and its own live object is adopted too
	await walked(w, "b")
	await w.gather_once("c")
	assert.deepEqual(asked.about, ["b3a", "b3b", "b3c"])
	await walked(w, "c")

	// One ask per item, per door — the walk's whole bill
	assert.deepEqual(asked.about, ["b3a", "b3b", "b3c"])
	assert.deepEqual(asked.view, ["a", "b", "c"])
	assert.deepEqual(asked.spots, ["a", "b", "c"])
	assert.deepEqual(asked.refs, ["a", "b", "c"])
})

test("a refusal is a fact on the bundle; a door that never answered is a hole", async () => {
	const refused = Object.assign(new String("429 slow down"), {
		status: 429,
		headers: new Headers({ "retry-after": "5" }),
	})
	const d = doors()
	d.about = () => Promise.reject(refused)
	const b = await gather("a", d, 500)
	// The panel can say the word is missing because it was refused — not show
	// an empty hole, and not the line for a box with no librarian at all
	assert.equal(b.refused, 5000)
	assert.equal(b.look, undefined)
	assert.equal(b.whole, true)
	// A door that never answered is silence, and silence is not a refusal
	const hole = doors()
	hole.about = () => Promise.reject("Couldn't reach /kurji/about: gone")
	assert.equal((await gather("a", hole, 500)).refused, 0)
})

test("while the librarian is refusing: no prefetch, no re-ask", async () => {
	let t = 0
	const bucket = new Bucket(() => t)
	const { asked, doors } = counting()
	let refusing = 1
	// The component wires the librarian's door through the shared bucket
	// (`Details.svelte`, `lanli.js`); the test wires it the same way
	const refusal = Object.assign(new String("429 slow down"), {
		status: 429,
		headers: new Headers({ "retry-after": "5" }),
	})
	doors.about = paced(bucket, (b3) => {
		asked.about.push(b3)
		if (refusing-- > 0) return Promise.reject(refusal)
		return later({ b3, caption: "a pond" })
	})
	const w = new Walker(doors, { settle: 500, bucket })
	w.list = ["a", "b", "c"]

	await walked(w, "a")
	// The refusal is on the bundle (`refused`, the wait the server named),
	// and nothing ahead was fetched: no view, no spots, no refs for `b`
	assert.equal(w.shown.refused, 5000)
	assert.equal(bucket.open(), false)
	assert.deepEqual(asked.about, ["b3a"])
	assert.deepEqual(asked.view, ["a"])
	assert.deepEqual(asked.spots, ["a"])
	assert.deepEqual(asked.refs, ["a"])

	// A walk onto `b` asks its own non-lanli doors — the picture still turns —
	// but the librarian is not asked into the bucket it just emptied
	await walked(w, "b")
	assert.deepEqual(asked.view, ["a", "b"])
	assert.deepEqual(asked.about, ["b3a"])
	// The inspector's retry (`relook`) asks nothing while the door holds
	await w.relook()
	assert.deepEqual(asked.about, ["b3a"])

	// …and the wait is the server's own: a guess would ask too early
	t += 4999
	await w.relook()
	assert.deepEqual(asked.about, ["b3a"])
	t += 1
	await w.relook()
	assert.deepEqual(asked.about, ["b3a", "b3b"])
	assert.equal(w.shown.refused, 0, "the retry that lands clears the refusal")
	assert.equal(w.shown.look.caption, "a pond")
})

test("a refused re-ask is recorded on the shown bundle, and the next one clears it", async () => {
	let t = 0
	const bucket = new Bucket(() => t)
	const { doors } = counting()
	const asked = []
	let refuse = false
	doors.about = paced(bucket, (b3) => {
		asked.push(b3)
		if (refuse)
			return Promise.reject(
				Object.assign(new String("429 slow down"), {
					status: 429,
					headers: new Headers({ "retry-after": "5" }),
				})
			)
		return later({ b3, caption: "a pond" })
	})
	const w = new Walker(doors, { settle: 500, bucket })
	w.list = ["a"]

	await walked(w, "a")
	assert.equal(w.shown.refused, 0)
	assert.equal(w.shown.look.caption, "a pond")

	// A told word's re-ask (`relook`) lands in a refusing bucket: the panel
	// keeps the wait as a fact, never an empty change
	refuse = true
	await w.relook()
	assert.deepEqual(asked, ["b3a", "b3a"])
	assert.equal(w.shown.refused, 5000)
	assert.equal(bucket.open(), false)

	// The hint runs out and the door answers: the line clears with the word
	refuse = false
	t += 5000
	await w.relook()
	assert.deepEqual(asked, ["b3a", "b3a", "b3a"])
	assert.equal(w.shown.refused, 0)
	assert.equal(w.shown.look.caption, "a pond")
})
