import test from "node:test"
import assert from "node:assert"
import { gather, neighbors_of, Kept, used_by_of, with_live } from "./viewer.js"

const view = { id: "a", name: "a.jpg", meta: { b3: "b3a" } }
const later = (v, ms = 5) => new Promise((yes) => setTimeout(() => yes(v), ms))
const never = () => new Promise(() => {})
const doors = () => ({
	view: (id) => later({ ...view, id }),
	about: (b3) => later({ b3, caption: "a pond", told: [] }),
	spots: () => later({ spots: [{ host: "laptop", dirs: [], entry: "e1" }] }),
	refs: () => later([{ service: "chunk", id: "n1" }, { service: "tavla", id: "x" }]),
	title: (cid) => later(cid === "n1" ? "Summer" : null),
})

test("the live view is adopted, so a walk's own ask isn't made twice", () => {
	// A subscription says the same record again as a fresh object. The
	// lightbox's refresh reads identity to decide "the record moved", so a
	// bundle that kept the door's object would ask the librarian a second
	// time for the view the gather just got (two identical `/lanli/about`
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
	assert.deepEqual(b.used_by, { named: [{ id: "n1", title: "Summer" }], more: 1 })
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

test("used by names what it can and counts the rest", async () => {
	const u = await used_by_of(
		[
			{ service: "chunk", id: "n1" },
			{ service: "chunk", id: "n2" },
			{ service: "chunk", id: "n1" },
		],
		(cid) => (cid === "n1" ? "Summer" : Promise.reject("not yours"))
	)
	assert.deepEqual(u, { named: [{ id: "n1", title: "Summer" }, { id: "n2", title: null }], more: 0 })
})
