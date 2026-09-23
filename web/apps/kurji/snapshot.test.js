import { test } from "node:test"
import assert from "node:assert/strict"
import {
	ask_sets,
	cached,
	fold_arriving,
	fold_facts_page,
	fold_marks,
	fold_places_page,
	invalidate,
	need_sets,
	PULL_DEADLINE_MS,
	prime,
	pull_open,
	pull_expired,
	pull_state,
	refresh_marks,
	walk_places,
} from "./snapshot.js"
import { sweep } from "./engine.js"
import { empty_membership, filter_key, make_filter, debounce_trailing, near_word, with_near_cut } from "./views.js"
import { Bucket, is_refusal, lanli, paced, wait_ms_of } from "./lanli.js"

// The folds are the testable half of the doors (`albums.js`'s precedent:
// pure shapes under `node --test`, the fetch shells stay thin) — nothing
// in this file touches the network.

const empty = () => ({
	facts: new Map(),
	marks: new Map(),
	colours: new Map(),
	places: null,
	sets: new Map(),
})
const M = (over) => ({ ...empty_membership(), ...over })
const Q = (over = {}) => ({ membership: empty_membership(), q: "", clock: "taken", ...over })

// ── the facts pages ────────────────────────────────────────────────────────

test("a facts page folds in keyed by id, in the door's own order", () => {
	const before = empty()
	const one = fold_facts_page(before, [
		{ id: "babab", name: "a.jpg", kind: "image", created: 1 },
		{ id: "dabab", name: "b.jpg", kind: "image", created: 2 },
	])
	const two = fold_facts_page(one, [{ id: "fabab", name: "c.mp4", kind: "video", created: 3 }])
	assert.deepEqual([...two.facts.keys()], ["babab", "dabab", "fabab"])
	assert.equal(two.facts.get("dabab").name, "b.jpg")
	assert.equal(before.facts.size, 0, "the caller's snap is untouched")
	assert.notEqual(two, one, "a page is a new snap — reactivity keys off identity")
	assert.equal(two.places, null, "places stay unanswered until their own door")
})

test("marks fold word-major, keyed kind:word, told a plain flag", () => {
	const snap = fold_marks(empty(), {
		words: [
			{ word: "dog", kind: "label", marks: [["babab", 1, true], ["dabab", 0.66]] },
			{ word: "anna", kind: "person", marks: [["babab", 1, true]] },
		],
		colours: [["babab", "k7", 0.82]],
	})
	const dog = snap.marks.get("label:dog")
	assert.deepEqual([dog.kind, dog.word], ["label", "dog"])
	assert.deepEqual(dog.marks.get("babab"), { s: 1, told: true })
	assert.deepEqual(dog.marks.get("dabab"), { s: 0.66, told: false })
	assert.ok(snap.marks.has("person:anna"))
	assert.deepEqual(snap.colours.get("babab"), { anchor: "k7", purity: 0.82 })
})

test("a marks body that never came leaves the vocabulary empty, never broken", () => {
	const snap = fold_marks(empty(), null)
	assert.equal(snap.marks.size, 0)
	assert.equal(snap.colours.size, 0)
})

test("the first places page turns null into a Map; later pages fold in", () => {
	const one = fold_places_page(empty(), [
		{ id: "babab", paths: ["hosts/anna/Pictures"], mtime: 11 },
	])
	assert.deepEqual(one.places.get("babab"), { paths: ["hosts/anna/Pictures"], mtime: 11 })
	const two = fold_places_page(one, [{ id: "dabab", paths: ["hosts/bob/videos"] }])
	assert.equal(two.places.size, 2)
	assert.equal(two.places.get("dabab").mtime, undefined, "mtime is optional on the wire")
	assert.equal(one.places.size, 1, "immutable-ish: the earlier snap keeps its page")
})

test("the arriving count folds off the first page, and later pages leave it alone", () => {
	const one = fold_arriving(empty(), { rows: [], more: true, arriving: 7 })
	assert.equal(one.arriving, 7)
	const two = fold_arriving(one, { rows: [], more: false })
	assert.equal(two.arriving, 7, "the box counts once, on page one")
	assert.equal(two, one, "nothing counted, nothing new — reactivity keys off identity")
	assert.equal(fold_arriving(one, { arriving: 0 }).arriving, 0, "nobody left crossing is a count")
})

test("a box that never counts what's still crossing leaves the snap alone", () => {
	const snap = empty()
	assert.equal(fold_arriving(snap, { rows: [], more: false }), snap)
	assert.equal(fold_arriving(snap, null), snap)
	assert.equal(snap.arriving, undefined, "no number is not zero — the box never said")
})

// ── the pull's own state (K2) ─────────────────────────────────────────────
//
// One hung `GET /kurji/facts/mine` used to be a wordless spinner for the
// session: `snap$` stayed null, `pulling` latched shut, and no later ping
// or post-write pull could land. The rules below are the pure half of the
// fix (`docs/ui/audit_kurji.md` §3, K2); `store.js` is their thin shell.

test("a landed snap beats an error: the partial library is never covered by a notice", () => {
	assert.equal(pull_state({ snap: {}, started: 1, err: "429 slow down" }), "ready")
	assert.equal(pull_state({ snap: null, started: 1, err: "" }), "loading")
	assert.equal(
		pull_state({ snap: null, started: null, err: "Couldn't load the library." }),
		"failed",
	)
	assert.equal(pull_state({ snap: null, started: null, err: "" }), "idle", "nobody looked yet")
	assert.equal(pull_state({}), "idle")
})

test("a failed pull does not latch the door, and neither does one that never settles", () => {
	assert.equal(pull_open(null, 1000), true, "nothing out, nothing holding the door")
	assert.equal(pull_open(1000, 1000), false, "a pull that just went out holds it")
	assert.equal(pull_open(1000, 1000 + PULL_DEADLINE_MS - 1), false, "still inside its patience")
	assert.equal(
		pull_open(1000, 1000 + PULL_DEADLINE_MS),
		true,
		"past the deadline the room stops waiting — a drop may pull again",
	)
	assert.equal(pull_expired(null, 10 ** 9), false, "nothing in flight never expires")
})

// ── the places walk ───────────────────────────────────────────────────────

/** A canned places door: these pages in order, and the `after` each was
 * asked with. A walk that runs past them fails the test loudly instead of
 * spinning — every test here is also a termination test. */
const door = (pages) => {
	const asked = []
	const get_page = async (after) => {
		asked.push(after)
		const page = pages[asked.length - 1]
		assert.ok(page, `the walk asked for page ${asked.length} of ${pages.length} — it never stopped`)
		return page
	}
	return { asked, get_page }
}
const row = (id, path) => ({ id, paths: [path], mtime: 11 })

test("a places page with no rows still walks on — the tree names few records", async () => {
	const before = empty()
	const d = door([
		{ rows: [], more: true, next: "dabab" },
		{ rows: [row("fabab", "hosts/anna/Pictures")], more: true, next: "gabab" },
		{ rows: [], more: false, next: "habab" },
	])
	const snap = await walk_places(before, d.get_page)
	assert.deepEqual(d.asked, [undefined, "dabab", "gabab"], "a sparse page still moves the cursor")
	assert.deepEqual(snap.places.get("fabab"), { paths: ["hosts/anna/Pictures"], mtime: 11 })
	assert.equal(snap.places.size, 1)
	assert.equal(before.places, null, "the caller's snap is untouched")
})

test("a walk that names nothing still answers a Map, never null", async () => {
	const snap = await walk_places(empty(), door([{ rows: [], more: false }]).get_page)
	assert.ok(snap.places instanceof Map, "the walk is over — the engine reads a Map as answered")
	assert.equal(snap.places.size, 0)
})

test("the walk pages off the box's next, not off the last row it got", async () => {
	const d = door([
		{ rows: [row("babab", "a")], more: true, next: "zazab" },
		{ rows: [row("kabab", "b")], more: false, next: "zizab" },
	])
	const snap = await walk_places(empty(), d.get_page)
	assert.deepEqual(d.asked, [undefined, "zazab"], "next is the last id looked at, past the rows")
	assert.deepEqual([...snap.places.keys()], ["babab", "kabab"])
})

test("a box that sends no next cursor still pages off the last row", async () => {
	const d = door([
		{ rows: [row("babab", "a"), row("dabab", "b")], more: true },
		{ rows: [row("kabab", "c")], more: false },
	])
	const snap = await walk_places(empty(), d.get_page)
	assert.deepEqual(d.asked, [undefined, "dabab"], "an old box's dense pages walk the old way")
	assert.equal(snap.places.size, 3)
})

test("a box that says more but never moves the cursor ends the walk", async () => {
	const stuck = { rows: [row("babab", "a")], more: true, next: "babab" }
	const d = door([stuck, stuck, stuck, stuck])
	const snap = await walk_places(empty(), d.get_page)
	assert.deepEqual(d.asked, [undefined, "babab"], "one page, one that didn't move, then out")
	assert.equal(snap.places.size, 1)
})

test("a page that claims more with nothing to page from ends the walk", async () => {
	const d = door([{ rows: [], more: true }, { rows: [], more: true }])
	await walk_places(empty(), d.get_page)
	assert.equal(d.asked.length, 1, "no next, no rows — there is nowhere to walk to")
})

// ── what wants a /lanli/members ask ───────────────────────────────────────

test("need_sets asks for chosen semantic text and near, and nothing local", () => {
	const membership = M({
		all_of: [
			make_filter("kind", "image"),
			make_filter("label", "dog"),
			make_filter("text", "sunset"),
		],
		none_of: [{ type: "near", value: { seed: { type: "word", value: "dog" } } }],
	})
	const asks = need_sets(empty(), Q({ membership }))
	assert.deepEqual(
		asks.map((f) => f.type),
		["text", "near"],
		"kind is local, label is in the marks — neither settles",
	)
})

test("the live tail wants a set too, once, and not when it just repeats a pill", () => {
	const asks = need_sets(empty(), Q({ q: " beach " }))
	assert.deepEqual(asks, [{ type: "text", value: "beach" }], "trimmed, a real filter")
	const membership = M({ all_of: [make_filter("text", "beach")] })
	assert.equal(
		need_sets(empty(), Q({ membership, q: "beach" })).length,
		1,
		"the pill and the tail share one key — one ask",
	)
})

test("a landed or in-flight set is not asked again", () => {
	const membership = M({ all_of: [make_filter("text", "sunset")] })
	const landed = {
		...empty(),
		sets: new Map([[filter_key(make_filter("text", "sunset")), new Map()]]),
	}
	assert.deepEqual(need_sets(landed, Q({ membership })), [])
	const in_flight = {
		...empty(),
		sets: new Map([[filter_key(make_filter("text", "sunset")), null]]),
	}
	assert.deepEqual(need_sets(in_flight, Q({ membership })), [], "null means asked, settling")
})

// ── the module cache ──────────────────────────────────────────────────────

test("prime holds a snap by identity; invalidate drops it for the next pull", () => {
	invalidate()
	assert.equal(cached(), null)
	const snap = empty()
	assert.equal(prime(snap), snap)
	assert.equal(cached(), snap, "the very object, not a copy — identity is the cache key")
	invalidate()
	assert.equal(cached(), null)
})

test("ask_sets with nothing to ask answers the same snap, no wire touched", async () => {
	const snap = empty()
	assert.equal(await ask_sets(snap, []), snap)
	assert.equal(await ask_sets(snap, undefined), snap)
})

test("the clause asks at the widest floor: text at 0.01, near at a cut of 0", async () => {
	invalidate()
	let body = null
	const ask = (b) => {
		body = b
		return Promise.resolve({ sets: b.filters.map(() => []) })
	}
	const near = with_near_cut(near_word("guitar"), 0.35)
	await ask_sets(prime(empty()), [make_filter("label", "dog"), near], ask)
	assert.deepEqual(body.filters[0], { label: "dog", min: 0.01 })
	assert.deepEqual(body.filters[1], {
		near: { seed: { type: "word", value: "guitar" }, threshold: 0 },
	})
	// The landed set is the widest answer the door has, so dragging the
	// bar's cut asks nothing again — its key is the word, not the cut.
	assert.equal(cached().sets.has(filter_key(near)), true)
	assert.equal(cached().sets.has(filter_key(near_word("guitar"))), true, "one key per word")
})

// ── the asks ride the island's one bucket (`lanli.js`) ────────────────────
//
// The dev box's own log (`.tmp/nginx/dev/logs/access.log`) is the shape
// these pin, 22/Sep: nine typed `/lanli/members` asks in four seconds
// (08:40:49–08:40:52), the ninth refused at 08:40:52 — and the walk's own
// `/lanli/about` refused at 08:41:00. The typed asks spent the bucket the
// lightbox needed and saw neither the bucket nor the refusal.

/** The shape `fetchE` rejects with: the sentence, plus status and headers */
const refusal = (status, headers = {}) =>
	Object.assign(new String(`${status} slow down`), { status, headers: new Headers(headers) })

/** The key a `make_filter("text", w)` tail lands under */
const text_key = (w) => filter_key(make_filter("text", w))

test("a held bucket means the settling ask never leaves the client", async () => {
	invalidate()
	prime(empty())
	let t = 0
	const bucket = new Bucket(() => t)
	const wire = []
	const door = paced(bucket, (body) => {
		wire.push(body)
		return Promise.resolve({ sets: body.filters.map(() => []) })
	})
	bucket.hold(3000)
	const f = make_filter("text", "held")
	const err = await ask_sets(cached(), [f], door).then(
		() => null,
		(e) => e
	)
	assert.equal(err?.status, 429, "the on-the-spot refusal has the door's own shape")
	assert.equal(wait_ms_of(err), 3000)
	assert.equal(wire.length, 0, "the ask never left")
	assert.equal(cached().sets.has(text_key("held")), false, "no in-flight mark is left behind")
	// The wait is out: the same word goes, once
	t += 3000
	await ask_sets(cached(), [f], door)
	assert.equal(wire.length, 1)
	assert.ok(cached().sets.get(text_key("held")) instanceof Map)
})

test("the shipped /lanli/members door rides the island's one bucket", async () => {
	// The singleton bucket, held: the default door must refuse here rather
	// than reach for the network. Unpaced it would try `@utils/network`,
	// which plain `node --test` cannot resolve — a plain Error, not a 429.
	// The singleton's clock is the wall's, so the exact remaining ms drifts:
	// the refusal's shape is the claim, not the count.
	lanli.hold(60000)
	try {
		const err = await ask_sets(prime(empty()), [make_filter("text", "shipped")]).then(
			() => null,
			(e) => e
		)
		assert.equal(err?.status, 429)
		assert.equal(String(err).includes("librarian holding off"), true)
		assert.ok(wait_ms_of(err) > 0 && wait_ms_of(err) <= 60000)
	} finally {
		// One bucket for the island; leave it open for the next test
		lanli.until = 0
	}
})

test("a refusal holds every lanli ask for the wait the door named", async () => {
	invalidate()
	prime(empty())
	let t = 0
	const bucket = new Bucket(() => t)
	const wire = []
	const door = paced(bucket, (body) => {
		wire.push(body)
		if (wire.length === 1) return Promise.reject(refusal(429, { "retry-after": "2" }))
		return Promise.resolve({ sets: body.filters.map(() => []) })
	})
	const err = await ask_sets(cached(), [make_filter("text", "first")], door).then(
		() => null,
		(e) => e
	)
	assert.equal(is_refusal(err), true)
	assert.equal(bucket.wait_ms(), 2000, "the server's own number, not a guessed floor")
	// The next word's ask leaves nothing while the wait runs, and its key
	// stays unasked — the strip reads it as settling, not as in flight
	const err2 = await ask_sets(cached(), [make_filter("text", "second")], door).then(
		() => null,
		(e) => e
	)
	assert.equal(is_refusal(err2), true)
	assert.equal(wait_ms_of(err2), 2000)
	assert.equal(wire.length, 1, "no ask left while the door was refusing")
	assert.equal(cached().sets.has(text_key("second")), false)
	t += 2000
	await ask_sets(cached(), [make_filter("text", "second")], door)
	assert.equal(wire.length, 2, "the wait is out, the ask goes")
})

test("the log's sequence: a refused walk holds the typed word's ask", async () => {
	invalidate()
	let t = 0
	const bucket = new Bucket(() => t)
	const wire = []
	const about = paced(bucket, () => {
		wire.push("about")
		return Promise.reject(refusal(429, { "retry-after": "2" }))
	})
	const members = paced(bucket, (body) => {
		wire.push(...body.filters.map((c) => c.text))
		return Promise.resolve({ sets: body.filters.map(() => [["babab", 1]]) })
	})
	const err = await about("b3").then(
		() => null,
		(e) => e
	)
	assert.equal(wait_ms_of(err), 2000)
	// The person types while the walk's refusal is up: nothing leaves
	const err2 = await ask_sets(prime(empty()), [make_filter("text", "horse")], members).then(
		() => null,
		(e) => e
	)
	assert.equal(is_refusal(err2), true)
	assert.deepEqual(wire, ["about"], "the typed word spent none of the walk's wait")
	t += 2000
	await ask_sets(cached(), [make_filter("text", "horse")], members)
	assert.deepEqual(wire, ["about", "horse"], "the wait is out: the word goes, once")
})

test("an answer that lands after the question moved doesn't rewind the snapshot", async () => {
	invalidate()
	prime(empty())
	const wire = []
	let release
	const first_landed = new Promise((r) => (release = r))
	const door = (body) => {
		wire.push(body)
		if (wire.length === 1)
			return first_landed.then(() => ({ sets: body.filters.map(() => [["a", 1]]) }))
		return Promise.resolve({ sets: body.filters.map(() => [["b", 1]]) })
	}
	const slow = ask_sets(cached(), [make_filter("text", "hor")], door)
	const fast = ask_sets(cached(), [make_filter("text", "horse")], door)
	await fast
	assert.ok(cached().sets.get(text_key("horse")) instanceof Map)
	// `hor`'s slower answer lands now — into the live cache, not the snap it
	// was asked with, or `horse` is un-landed and the room asks it again
	release()
	await slow
	assert.ok(cached().sets.get(text_key("horse")) instanceof Map, "a landed word stays landed")
	assert.ok(cached().sets.get(text_key("hor")) instanceof Map)
})

test("a superseded answer for the same word is a no-op — the newer one stays", async () => {
	invalidate()
	prime(empty())
	const key = text_key("horse")
	let release
	const door = () => new Promise((r) => (release = r))
	const slow = ask_sets(cached(), [make_filter("text", "horse")], door)
	// a newer ask landed the same key while the first was out
	const newer = new Map([["babab", 0.9]])
	const fresh = prime({ ...cached(), sets: new Map([[key, newer]]) })
	release({ sets: [[["babab", 0.1]]] })
	const out = await slow
	assert.equal(out, fresh, "nothing changed — not even the snap's identity")
	assert.equal(out.sets.get(key), newer)
})

test("facts that landed after the ask are not rewound by its answer", async () => {
	invalidate()
	prime(empty())
	let release
	const door = () => new Promise((r) => (release = r))
	const asking = ask_sets(cached(), [make_filter("text", "later")], door)
	// a `media` ping's re-pull lands fresh facts while the ask is out
	prime({
		...empty(),
		facts: new Map([["babab", { id: "babab", name: "x.jpg" }]]),
	})
	release({ sets: [[["babab", 1]]] })
	const out = await asking
	assert.equal(out.facts.get("babab")?.name, "x.jpg", "the answer lands on the live cache")
	assert.ok(out.sets.get(text_key("later")) instanceof Map)
})

test("a refusal doesn't un-land an answer another ask delivered", async () => {
	invalidate()
	prime(empty())
	const key = text_key("horse")
	let refuse
	const door = () => new Promise((_, rej) => (refuse = rej))
	const slow = ask_sets(cached(), [make_filter("text", "horse")], door)
	// another ask landed the same word while this one was out
	const newer = new Map([["babab", 0.9]])
	prime({ ...cached(), sets: new Map([[key, newer]]) })
	refuse(refusal(429, { "retry-after": "2" }))
	const err = await slow.then(
		() => null,
		(e) => e
	)
	assert.equal(is_refusal(err), true)
	assert.equal(cached().sets.get(key), newer, "the landed answer is not this refusal's to remove")
})

test("the room's debounce asks a settled word once — and never again", async (t) => {
	t.mock.timers.enable({ apis: ["setTimeout"] })
	invalidate()
	prime(empty())
	const wire = []
	const door = (body) => {
		wire.push(body.filters.map((c) => c.text))
		return Promise.resolve({ sets: body.filters.map(() => [["babab", 1]]) })
	}
	// `Room.svelte`'s loop 1, exactly: a ~300 ms debounce over `need_sets` →
	// `ask_sets`, with the module cache carrying the in-flight marks
	const settle = debounce_trailing(async (q) => {
		const s = cached()
		const wanted = need_sets(s, q)
		if (wanted.length) await ask_sets(s, wanted, door)
	}, 300)
	const flush = async () => {
		for (let i = 0; i < 20; i++) await Promise.resolve()
	}
	try {
		for (const q of ["h", "ho", "hor", "hors", "horse"]) settle(Q({ q }))
		t.mock.timers.tick(300)
		await flush()
		assert.deepEqual(wire, [["h"], ["horse"]], "the first keystroke, then the settled word")
		// The same settled word again — a re-render, a ping — is no ask
		settle(Q({ q: "horse" }))
		t.mock.timers.tick(300)
		await flush()
		assert.deepEqual(wire, [["h"], ["horse"]], "asked once per settled word")
	} finally {
		t.mock.timers.reset()
	}
})

// ── the drop-in's own freshness ───────────────────────────────────────────
//
// A fence `in` is a told (`docs/kurji.md`, "the fence"): the record is in
// the view because the question's own evidence answers it, and the sweep
// reads that evidence off `snap.marks`. The snapshot the room holds may
// predate the told — a pull already out read its marks before the fence
// was called, and `store.js` may refuse or coalesce a new one — so a
// successful drop-in re-reads the door itself and the next sweep holds the
// file.

test("a drop-in lands → the next sweep holds the file", async () => {
	invalidate()
	const q = Q({ membership: M({ all_of: [make_filter("label", "dog")] }) })
	// The room before the seam: the record's facts are in, the label is not.
	const stale = prime(fold_facts_page(empty(), [{ id: "babab", kind: "image", created: 1 }]))
	assert.deepEqual(sweep(stale, q).ids, [], "pre-told marks — nothing here answers the question")
	// The door the moment the told folded: the label now names the file.
	const door = async () => ({
		words: [{ kind: "label", word: "dog", marks: [["babab", 1, true]] }],
		colours: [],
	})
	const fresh = await refresh_marks(door)
	assert.deepEqual(sweep(fresh, q).ids, ["babab"], "the next sweep holds the file")
	assert.equal(cached(), fresh, "and the room's cache is the fresh snap")
	assert.equal(fresh.facts.get("babab").kind, "image", "the facts it held are not touched")
	assert.equal(stale.marks.size, 0, "the snap it was folded from is untouched")
})

test("a marks read that fails leaves the snap exactly as it stands", async () => {
	invalidate()
	const snap = prime(empty())
	const refused = await refresh_marks(async () => {
		throw new Error("429 slow down")
	})
	assert.equal(refused, snap, "stale beats blank — the refusal changes nothing, not even identity")
	assert.equal(cached(), snap)
	// With no snap yet there is nothing to refresh.
	invalidate()
	assert.equal(await refresh_marks(async () => ({ words: [], colours: [] })), null)
})
