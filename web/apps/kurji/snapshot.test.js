import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import {
	ASK_DEADLINE_MS,
	ASK_TIMEOUT_LINE,
	ASK_TRIES,
	ask_sets,
	ask_wake_ms,
	cached,
	expire_asks,
	facts_state,
	fold_arriving,
	fold_facts_page,
	fold_marks,
	fold_now,
	fold_places_page,
	invalidate,
	mark_source,
	marks_state,
	need_sets,
	next_ask_due,
	owed_sets,
	PULL_DEADLINE_MS,
	places_state,
	prime,
	pull_open,
	pull_expired,
	pull_state,
	refresh_facts,
	refresh_marks,
	refresh_runs,
	same_corpus,
	set_answer,
	set_refusal,
	source_refusal,
	walk_facts,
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

// ── the box's own clock ───────────────────────────────────────────────────

// The page clock the run card's ages are measured against: the row's stamps
// are the box's, so the browser's clock must never enter the subtraction
// (`apps/kurji/ingest.js`'s `runs_news`/`quiet_line`). It rides the answers
// that carry it — `facts/mine`'s first page and the runs door's own body —
// and the fold is "the body answered": whatever it lands is a new snap, and
// a body without it leaves the snap *identical*.
test("the box's clock folds off an answer, and one without it changes nothing", () => {
	const before = empty()
	const one = fold_now(before, { rows: [], more: true, now: 1758096000 })
	assert.equal(one.now, 1758096000)
	assert.equal(before.now, undefined, "the caller's snap is untouched")
	assert.notEqual(one, before, "an answered body is a new snap — reactivity keys off identity")
	assert.equal(fold_now(one, { rows: [], more: false }), one, "no field, same object, no flicker")
	assert.equal(fold_now(one, null), one)
	assert.equal(fold_now(one, { now: null }), one, "an explicit null is the box saying nothing")
	assert.equal(
		fold_now(one, { rows: [], more: false, now: 1758096060 }).now,
		1758096060,
		"a later body carrying it again lands it — the fold is 'the body answered'",
	)
})

// ── the pull's own state (K2) ─────────────────────────────────────────────
//
// One hung `GET /kurji/facts/mine` used to be a wordless spinner for the
// session: `snap$` stayed null, `pulling` latched shut, and no later ping
// or post-write pull could land. The rules below are the pure half of the
// fix (`docs/ui/plan.md` §Owed, K2); `store.js` is their thin shell.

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

/** A canned paged door: these pages in order, and the `after` each was
 * asked with — the places walk and the facts walk share it. A walk that
 * runs past them fails the test loudly instead of spinning — every test
 * here is also a termination test. */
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

// ── the facts walk (`walk_places`' sibling, the pull's facts leg) ────────

/** One facts row off `GET /kurji/facts/mine` — the shape `fold_facts_page`
 * keys by id. */
const frow = (id, name = "a.jpg") => ({ id, name, kind: "image", created: 1 })

test("a facts page folds rows, arriving and the box's clock — and the walk lands", async () => {
	const before = empty()
	const d = door([
		{
			rows: [frow("babab"), frow("dabab", "b.jpg")],
			more: true,
			arriving: 3,
			now: 1_790_120_360,
		},
		{ rows: [frow("fabab", "c.mp4")], more: false, now: 1_790_120_362 },
	])
	const seen = []
	const snap = await walk_facts(before, d.get_page, (s) => seen.push(s))
	assert.deepEqual(d.asked, [undefined, "dabab"], "the walk pages off the last row's id")
	assert.deepEqual([...snap.facts.keys()], ["babab", "dabab", "fabab"])
	assert.equal(snap.arriving, 3, "page one's count lands")
	assert.equal(snap.now, 1_790_120_362, "the box's clock, as the last page that carried it said")
	assert.equal(facts_state(snap), "landed")
	assert.equal(source_refusal(snap, "facts"), "")
	assert.equal(seen.length, 2, "on_page fires after each page with rows, for progressive first paint")
	assert.equal(before.facts.size, 0, "the caller's snap is untouched")
})

test("a facts page with no rows ends the walk — an empty library is a landed answer", async () => {
	const d = door([{ rows: [], more: false, now: 1_790_120_360 }])
	const snap = await walk_facts(empty(), d.get_page)
	assert.equal(d.asked.length, 1)
	assert.equal(snap.facts.size, 0)
	assert.equal(snap.now, 1_790_120_360, "the clock still folds off a page with no rows")
	assert.equal(facts_state(snap), "landed", "the walk is over; the room knows the library is empty")
})

test("a facts page that says more but hands back no rows ends the walk", async () => {
	// the same termination guard `walk_places` pays: no box gets to spin this
	const d = door([{ rows: [], more: true }])
	await walk_facts(empty(), d.get_page)
	assert.equal(d.asked.length, 1, "nowhere to walk to, and it still lands")
})

test("a later facts page that dies is partial — the rows that landed stay", async () => {
	const asked = []
	const half = await walk_facts(empty(), async (after) => {
		asked.push(after)
		if (asked.length === 1) return { rows: [frow("babab")], more: true, now: 1_790_120_360 }
		throw new Error("500 boom")
	})
	assert.equal(asked.length, 2)
	assert.equal(facts_state(half), "partial")
	assert.match(source_refusal(half, "facts"), /Couldn't finish loading the library/)
	assert.equal(half.facts.get("babab").name, "a.jpg", "what landed stays")
})

test("a first facts page that dies over an empty snap throws — the pull's own failure", async () => {
	await assert.rejects(
		walk_facts(empty(), async () => {
			throw new Error("500 boom")
		}),
		/boom/,
		"nothing landed and there is no library: `pull_state` says failed, never a blank room",
	)
})

test("a first facts page that dies over a live snap is failed — the library it kept stays", async () => {
	const old = fold_facts_page(empty(), [frow("babab")])
	const snap = await walk_facts(old, async () => {
		throw new Error("500 boom")
	})
	assert.equal(facts_state(snap), "failed", "the very first page died — the read never got anywhere")
	assert.match(source_refusal(snap, "facts"), /Couldn't finish loading the library/)
	assert.equal(snap.facts.get("babab").name, "a.jpg", "the library stays — stale beats blank, and says so")
})

test("a facts page's runs field is not this walk's to fold — the runs have one door", async () => {
	const before = { ...empty(), runs: [{ run: "ingest_1a2b3c_x9y8z7" }] }
	const d = door([{ rows: [frow("babab")], more: false, runs: [{ run: "ingest_elsewhere_x9y8z7" }] }])
	const snap = await walk_facts(before, d.get_page)
	assert.equal(snap.runs, before.runs, "left exactly as it stood — `GET /kurji/ingest/runs` is the one source")
})

// ── one answer state per source (docs/room.md §2) ────────────────────────
//
// A wait is not a failure and a failure is not an empty library: every
// read the snapshot is made of answers landed, partial, failed — with the
// box's own sentence — or still out, and a surface prints only what
// landed. The states are folds, so `node --test` holds them with no wire.

test("a source state is read back as what it says, and a bare snap reads whole", () => {
	const bare = empty()
	assert.equal(facts_state(bare), "landed", "a hand-built snap is as whole as its fields")
	assert.equal(places_state(bare), "idle", "no places on it is no tree read")
	assert.equal(marks_state(bare), "landed")
	assert.equal(places_state({ ...bare, places: new Map() }), "landed")
	const half = mark_source(mark_source(bare, "places", "partial", "429 slow down"), "facts", "changing")
	assert.equal(facts_state(half), "changing", "the state is a word, not a whitelist")
	assert.equal(places_state(half), "partial")
	assert.equal(source_refusal(half, "facts"), "", "a plain wait has no sentence")
	assert.equal(source_refusal(half, "places"), "429 slow down")
	assert.equal(source_refusal(half, "marks"), "", "landed sources have nothing to excuse")
	assert.equal(bare.sources, undefined, "a fold never touches the input")
})

test("a walk that dies leaves places null and says why — never a zero count", async () => {
	const died = await walk_places(empty(), async () => {
		throw Object.assign(new Error("429 slow down"), { status: 429 })
	})
	assert.equal(died.places, null, "nothing named is not '0 places'")
	assert.equal(places_state(died), "failed")
	assert.match(source_refusal(died, "places"), /Couldn't read where these live/)
	// a page that landed and a later one that didn't: partial, rows kept
	const asked = []
	const half = await walk_places(empty(), async (after) => {
		asked.push(after)
		if (asked.length === 1) return { rows: [row("babab", "hosts/anna/Pictures")], more: true, next: "zabab" }
		throw new Error("500 boom")
	})
	assert.equal(places_state(half), "partial")
	assert.equal(half.places.get("babab").paths[0], "hosts/anna/Pictures", "what landed stays")
	assert.match(source_refusal(half, "places"), /Couldn't read where these live/)
})

test("a completed walk is landed — even one that named nothing", async () => {
	const snap = await walk_places(empty(), door([{ rows: [], more: false }]).get_page)
	assert.equal(places_state(snap), "landed")
	assert.equal(source_refusal(snap, "places"), "")
	assert.ok(snap.places instanceof Map, "a completed walk is a Map, never null")
})

// ── one source of truth for asks (docs/room.md §2) ───────────────────────

test("the corpus is the facts and the marks; any fresh read is a different one", () => {
	const a = empty()
	assert.equal(same_corpus(a, { ...a }), true, "a fold that keeps the maps is the same corpus")
	assert.equal(same_corpus(a, { ...a, facts: new Map() }), false)
	assert.equal(same_corpus(a, { ...a, marks: new Map() }), false)
	assert.equal(same_corpus(a, { ...a, places: new Map(), sets: new Map([[1, 2]]) }), true, "places and sets are not the corpus")
	assert.equal(same_corpus(a, null), false)
	assert.equal(same_corpus(null, a), false)
})

test("a refused ask is a state of its own — not in flight, and not an answer", async () => {
	invalidate()
	prime(empty())
	const f = make_filter("text", "horse")
	const key = text_key("horse")
	const err = await ask_sets(cached(), [f], () => Promise.reject(refusal(429))).catch((e) => e)
	assert.equal(err?.status, 429, "the refusal still throws")
	assert.equal(set_answer(cached(), key), null, "no answer")
	assert.match(set_refusal(cached(), key), /librarian/, "and the sentence is the state")
	assert.notEqual(cached().sets.get(key), null, "distinct from in flight — a surface can say the sentence")
	assert.deepEqual(need_sets(cached(), Q({ q: "horse" })), [], "and the same word isn't hammered again")
	// a retry that lands replaces the refusal
	const fresh = await ask_sets(cached(), [f], () => Promise.resolve({ sets: [[["babab", 1]]] }))
	assert.ok(set_answer(fresh, key) instanceof Map)
	assert.equal(set_refusal(fresh, key), "")
})

test("a fresh marks read retires every word-set and settles the reader", async () => {
	invalidate()
	prime({
		...empty(),
		sets: new Map([[text_key("horse"), new Map([["babab", 1]])]]),
		asks: new Map([[text_key("horse"), { at: 0, tries: 1 }]]),
		sources: { facts: { state: "landed" }, places: { state: "idle" }, marks: { state: "failed", why: "429 slow down" } },
	})
	const fresh = await refresh_marks(async () => ({
		words: [{ kind: "label", word: "dog", marks: [["babab", 1, true]] }],
		colours: [],
	}))
	assert.equal(marks_state(fresh), "landed", "the librarian answered this time")
	assert.equal(source_refusal(fresh, "marks"), "")
	assert.equal(fresh.sets.size, 0, "a new corpus retires every answer asked before it")
	assert.equal(fresh.asks.size, 0, "and starts the ask bookkeeping over — one re-ask per corpus")
	assert.equal(fresh.marks.get("label:dog").marks.get("babab").told, true)
})

// ── the stuck ask: a wait that ends, and one re-ask ───────────────────────
// `need_sets` skips a key whose ask is out, and #127 kept `{refused}` as a
// state of its own — but nothing bounded the *wait*: an ask that never
// landed left the room saying `…` forever. A deadline turns the wait into a
// definite answer (the box's sentence), and one re-ask rides the bucket.

test("an ask past its deadline reads as un-answered, not a wait", () => {
	const f = make_filter("text", "horse")
	const key = text_key("horse")
	const q = Q({ membership: M({ all_of: [f] }) })
	const asked = {
		...empty(),
		sets: new Map([[key, null]]),
		asks: new Map([[key, { at: 1_000, tries: 1 }]]),
	}
	assert.equal(set_answer(asked, key), null)
	assert.equal(set_refusal(asked, key), "", "inside the deadline the wait is honest")
	assert.equal(expire_asks(asked, 1_000 + ASK_DEADLINE_MS - 1), asked, "not one millisecond early")
	const late = expire_asks(asked, 1_000 + ASK_DEADLINE_MS)
	assert.notEqual(late, asked, "the deadline is a new snap")
	assert.equal(set_answer(late, key), null, "no answer")
	assert.equal(set_refusal(late, key), ASK_TIMEOUT_LINE, "but a sentence, not a wait")
	assert.equal(asked.sets.get(key), null, "and the snap it came from is untouched")
	assert.deepEqual(need_sets(late, q), [], "a definite state, not a new ask")
	assert.deepEqual(owed_sets(late, q), [f], "one re-ask is owed")
	assert.equal(next_ask_due(late), null, "and nothing is in flight to wake for")
})

test("the one re-ask is stamped, and spent exactly once", async () => {
	invalidate()
	const f = make_filter("text", "horse")
	const key = text_key("horse")
	const q = Q({ membership: M({ all_of: [f] }) })
	let calls = 0
	const ask = () => {
		calls++
		return Promise.resolve({ sets: [[["babab", 1]]] })
	}
	// One corpus: the flight and the re-ask are the same room's, as the
	// snapshot's own `same_corpus` demands.
	const base = empty()
	const first = await ask_sets(base, [f], ask, 1_000)
	assert.equal(calls, 1)
	assert.equal(first.asks.get(key).tries, 1, "the ask is stamped")
	// In flight: not a new ask, not a re-ask, and the loop knows when to
	// wake for the deadline.
	const flight = {
		...base,
		sets: new Map([[key, null]]),
		asks: new Map([[key, { at: 1_000, tries: 1 }]]),
	}
	assert.deepEqual(need_sets(flight, q), [], "in flight is not a new ask")
	assert.deepEqual(owed_sets(flight, q), [], "and the deadline hasn't passed")
	assert.equal(next_ask_due(flight), 1_000 + ASK_DEADLINE_MS, "the loop knows when to wake")
	// The deadline passes: the state says the sentence, and the re-ask is
	// owed on the owed list only — a keystroke's own list stays empty.
	const late = expire_asks(flight, 1_000 + ASK_DEADLINE_MS)
	assert.deepEqual(need_sets(late, q), [], "a keystroke may not re-ask it")
	assert.deepEqual(owed_sets(late, q), [f], "the owed re-ask is its own list")
	const again = await ask_sets(late, [f], ask, 1_000 + ASK_DEADLINE_MS)
	assert.equal(calls, 2, "one re-ask")
	assert.equal(again.asks.get(key).tries, 2, "stamped as the second")
	// A second deadline is final: the sentence stands, nothing loops.
	const spent = expire_asks(
		{ ...again, sets: new Map([[key, null]]) },
		1_000 + 2 * ASK_DEADLINE_MS,
	)
	assert.equal(set_refusal(spent, key), ASK_TIMEOUT_LINE, "the sentence stands")
	assert.deepEqual(owed_sets(spent, q), [], "the one re-ask is spent")
	assert.deepEqual(need_sets(spent, q), [])
	assert.equal(next_ask_due(spent), null, "nothing left to wake for")
})

test("the owed re-ask rides the bucket, and a marked map is not the wait's own", () => {
	const f = make_filter("text", "horse")
	const key = text_key("horse")
	const q = Q({ membership: M({ all_of: [f] }) })
	const late = expire_asks(
		{ ...empty(), sets: new Map([[key, null]]), asks: new Map([[key, { at: 0, tries: 1 }]]) },
		ASK_DEADLINE_MS,
	)
	// The door is closed for 5s: the wake waits it out, then the re-ask goes.
	assert.equal(ask_wake_ms(late, q, 5_000, ASK_DEADLINE_MS), 5_000)
	assert.equal(ask_wake_ms(late, q, 0, ASK_DEADLINE_MS), 0, "an open door asks on the loop's own beat")
	// Nothing owed and nothing in flight: no wake at all.
	assert.equal(ask_wake_ms({ ...empty() }, q, 5_000), null)
	// A live ask wakes at its own deadline, even while the bucket is closed.
	const flight = {
		...empty(),
		sets: new Map([[key, null]]),
		asks: new Map([[key, { at: 1_000, tries: 1 }]]),
	}
	assert.equal(ask_wake_ms(flight, q, 5_000, 1_000), ASK_DEADLINE_MS)
	// A door refusal is terminal — a refusal is not a wait, and no re-ask is
	// owned for it (the states must not read alike).
	const refused = { ...empty(), sets: new Map([[key, { refused: "429 slow down" }]]) }
	assert.deepEqual(owed_sets(refused, q), [])
	assert.deepEqual(need_sets(refused, q), [])
	assert.equal(ask_wake_ms(refused, q, 5_000), null)
})

// ── what wants a /kurji/members ask ───────────────────────────────────────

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
// The dev box's own log (`.tmp/dev/nginx/logs/access.log`) is the shape
// these pin, 22/Sep: nine typed `/kurji/members` asks in four seconds
// (08:40:49–08:40:52), the ninth refused at 08:40:52 — and the walk's own
// `/kurji/about` refused at 08:41:00. The typed asks spent the bucket the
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
	assert.equal(set_answer(cached(), text_key("held")), null, "and no answer is left behind")
	assert.match(set_refusal(cached(), text_key("held")), /librarian/, "the refusal says so")
	// The wait is out: the same word goes, once
	t += 3000
	await ask_sets(cached(), [f], door)
	assert.equal(wire.length, 1)
	assert.ok(cached().sets.get(text_key("held")) instanceof Map)
})

test("the shipped /kurji/members door rides the island's one bucket", async () => {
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
	assert.equal(set_answer(cached(), text_key("second")), null)
	assert.match(set_refusal(cached(), text_key("second")), /librarian/)
	t += 2000
	await ask_sets(cached(), [make_filter("text", "second")], door)
	assert.equal(wire.length, 2, "the wait is out, the ask goes")
	assert.ok(set_answer(cached(), text_key("second")) instanceof Map, "and lands")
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

test("a fresh facts read retires the ask: the answer is discarded, never re-parented", async () => {
	invalidate()
	prime(empty())
	let release
	const door = () => new Promise((r) => (release = r))
	const asking = ask_sets(cached(), [make_filter("text", "later")], door)
	// a `media` ping's re-pull lands fresh facts while the ask is out — a
	// new corpus, so the word was never asked about this library
	const fresh = prime({
		...empty(),
		facts: new Map([["babab", { id: "babab", name: "x.jpg" }]]),
	})
	release({ sets: [[["babab", 1]]] })
	const out = await asking
	assert.equal(out, fresh, "the live snapshot is handed back untouched")
	assert.equal(out.facts.get("babab")?.name, "x.jpg", "and it is never rewound")
	assert.equal(set_answer(out, text_key("later")), null, "the stale answer landed nowhere")
	assert.equal(out.sets.has(text_key("later")), false, "not even a mark — the settling loop re-asks")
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

test("a marks read that fails says so, and keeps the stale words it has", async () => {
	invalidate()
	const snap = prime(
		fold_marks(empty(), {
			words: [{ kind: "label", word: "dog", marks: [["babab", 1]] }],
			colours: [],
		}),
	)
	const failed = await refresh_marks(async () => {
		throw new Error("429 slow down")
	})
	// A failed re-read is a state, not a silent no-op: `sources.marks` is
	// the room's one answer state per read (`docs/room.md` §2), and the same
	// door can say `failed` elsewhere in the same session — the two must
	// agree about what the room is showing.
	assert.notEqual(failed, snap, "a failed read is a new snap, the way identity is read")
	assert.equal(marks_state(failed), "failed", "the source says the read failed")
	assert.match(source_refusal(failed, "marks"), /librarian/, "with the door's sentence")
	assert.equal(
		failed.marks.get("label:dog").marks.get("babab").s,
		1,
		"the words it has stay — stale beats blank, and now say they are stale",
	)
	assert.equal(failed.facts, snap.facts, "and nothing else about the snap moved")
	assert.equal(failed.sets, snap.sets, "a failed read is not a new corpus — no set is retired")
	assert.equal(cached(), failed, "the room's cache is the state")
	// A read that lands clears the failure and retires the old sets.
	const fresh = await refresh_marks(async () => ({ words: [], colours: [] }))
	assert.equal(marks_state(fresh), "landed")
	assert.equal(source_refusal(fresh, "marks"), "")
	// With no snap yet there is nothing to refresh.
	invalidate()
	assert.equal(await refresh_marks(async () => ({ words: [], colours: [] })), null)
})

// ── the naming leg's refresh (the facts pages alone) ─────────────────────
//
// `ingest/tree` is the one ping that makes records newly visible: a record
// lands nameless and joins the facts when its tree leg names it
// (`docs/anchor.md` §ingest). The refresh walks the facts pages onto the
// live snapshot and asks nothing else — no marks, no places walk
// (`docs/ingest_status.md` §6); a fresh facts read is a new corpus, as one
// always is.

test("the naming leg folds onto the live snapshot — places, marks, sets and runs all survive", async () => {
	invalidate()
	const live = prime({
		...empty(),
		places: new Map([["babab", { paths: ["hosts/anna/Pictures"], mtime: 11 }]]),
		marks: new Map([["label:dog", { kind: "label", word: "dog", marks: new Map() }]]),
		sets: new Map([[text_key("horse"), new Map([["babab", 1]])]]),
		asks: new Map([[text_key("horse"), { at: 1_000, tries: 1 }]]),
		runs: [{ run: "ingest_1a2b3c_x9y8z7" }],
	})
	const d = door([{ rows: [frow("babab"), frow("dabab", "b.jpg")], more: false, now: 1_790_120_360 }])
	const fresh = await refresh_facts(d.get_page)
	assert.equal(facts_state(fresh), "landed")
	assert.deepEqual([...fresh.facts.keys()], ["babab", "dabab"], "the fresh read replaces the facts map")
	assert.notEqual(fresh.facts, live.facts, "a landed page is a new corpus for `same_corpus`")
	assert.equal(fresh.places, live.places, "the tree walk is not re-read")
	assert.equal(fresh.marks, live.marks, "the librarian is not re-read")
	assert.equal(fresh.sets, live.sets, "the word-sets ride the live snapshot")
	assert.equal(fresh.asks, live.asks)
	assert.equal(fresh.runs, live.runs, "the runs are their own door's")
	assert.equal(fresh.now, 1_790_120_360, "the naming leg's clock lands too")
	assert.equal(cached(), fresh, "the live cache is the answer")
})

test("a facts refresh that dies says so, over the library it kept", async () => {
	invalidate()
	prime(fold_facts_page(empty(), [frow("babab")]))
	const half = await refresh_facts(async (after) => {
		if (after == null) return { rows: [frow("dabab", "b.jpg")], more: true, now: 1_790_120_360 }
		throw new Error("500 boom")
	})
	assert.equal(facts_state(half), "partial", "a page landed; the rest never came")
	assert.match(source_refusal(half, "facts"), /Couldn't finish loading the library/)
	assert.equal(half.facts.size, 2, "the page that landed is kept")
	assert.equal(cached(), half, "a failed read is a state — stale beats blank, and says so")
	// Over a cache with no library at all, the same death is `failed`.
	invalidate()
	prime(empty())
	const dead = await refresh_facts(async () => {
		throw new Error("500 boom")
	})
	assert.equal(facts_state(dead), "failed")
	assert.match(source_refusal(dead, "facts"), /Couldn't finish loading the library/)
	assert.equal(cached(), dead)
})

test("a facts refresh with nothing cached pulls nothing", async () => {
	invalidate()
	let asked = false
	assert.equal(
		await refresh_facts(() => {
			asked = true
			return Promise.resolve({ rows: [], more: false })
		}),
		null,
	)
	assert.equal(asked, false, "nothing cached, nothing asked")
})

test("a facts answer that lands after the cache moved is discarded", async () => {
	invalidate()
	prime(fold_facts_page(empty(), [frow("babab")]))
	const newer = { ...empty(), facts: new Map([["newer", frow("newer")]]), now: 1 }
	const fresh = await refresh_facts(async () => {
		// A whole pull adopts a newer snapshot while this walk is out: the
		// older read must not overwrite it.
		prime(newer)
		return { rows: [frow("dabab", "b.jpg")], more: false }
	})
	assert.equal(fresh, newer, "the live cache is what the caller is handed")
	assert.equal(cached(), newer, "and the newer snapshot is still the live one")
	assert.equal(newer.facts.has("dabab"), false, "the older read never landed on it")
})

// ── the runs door (the card's one source) ────────────────────────────────

test("the runs door's answer folds its rows and the box's clock onto the live snapshot", async () => {
	invalidate()
	const live = prime({
		...empty(),
		facts: new Map([["babab", frow("babab")]]),
		places: new Map([["babab", { paths: ["hosts/anna/Pictures"], mtime: 11 }]]),
	})
	const fresh = await refresh_runs(async () => ({
		runs: [{ run: "ingest_1a2b3c_x9y8z7", files: 2 }],
		now: 1_790_120_360,
	}))
	assert.equal(fresh.runs.length, 1)
	assert.deepEqual([fresh.runs[0].run, fresh.runs[0].files], ["ingest_1a2b3c_x9y8z7", 2])
	assert.equal(fresh.now, 1_790_120_360, "the box's clock rides the door's answer")
	assert.equal(fresh.facts, live.facts, "no facts page is read")
	assert.equal(fresh.places, live.places, "no places walk is paid")
	assert.equal(cached(), fresh)
	assert.notEqual(fresh, live, "an answered ask is a new snap")
})

test("a dead runs door leaves the snapshot untouched and silent", async () => {
	invalidate()
	const live = prime({ ...empty(), runs: [{ run: "ingest_old_x9y8z7" }], now: 7 })
	const same = await refresh_runs(async () => {
		throw new Error("404 no such door")
	})
	assert.equal(same, live, "the very snapshot — the card simply doesn't move")
	assert.equal(cached(), live, "and it is still the cache")
	assert.equal(source_refusal(same, "facts"), "", "no source state is minted for a missing door")
	assert.equal(source_refusal(same, "places"), "")
})

test("a runs ask with nothing cached pulls nothing", async () => {
	invalidate()
	let asked = false
	assert.equal(
		await refresh_runs(() => {
			asked = true
			return Promise.resolve({ runs: [] })
		}),
		null,
	)
	assert.equal(asked, false)
})

test("a runs answer that lands after the cache moved is discarded", async () => {
	invalidate()
	prime({ ...empty(), runs: [] })
	const newer = { ...empty(), runs: [{ run: "ingest_newer_x9y8z7" }] }
	const fresh = await refresh_runs(async () => {
		prime(newer)
		return { runs: [{ run: "ingest_1a2b3c_x9y8z7" }], now: 1 }
	})
	assert.equal(fresh, newer, "the live cache is handed back")
	assert.equal(cached(), newer)
	assert.deepEqual(newer.runs, [{ run: "ingest_newer_x9y8z7" }], "the older answer never landed")
})

// ── guards: a shape the wire never had never crashes a room ─────────────
// One normalization door decides what a filter, a membership and a fence
// payload is (`docs/room.md` §3); the folds guard their own page shapes.
// Every one of these took a crash on the unfixed source.

test("a facts page that isn't an array folds nothing", () => {
	assert.equal(fold_facts_page(empty(), 5).facts.size, 0)
	assert.equal(fold_facts_page(empty(), "rows").facts.size, 0, "nor a string, char by char")
	assert.equal(fold_facts_page(empty(), null).facts.size, 0)
})

test("a places page that isn't an array folds nothing", () => {
	assert.equal(fold_places_page(empty(), 5).places.size, 0)
	assert.equal(fold_places_page(empty(), { paths: 5 }).places.size, 0)
})

test("a marks body in any wrong shape folds an empty vocabulary", () => {
	const snap = fold_marks(empty(), { words: 5, colours: 7 })
	assert.equal(snap.marks.size, 0)
	assert.equal(snap.colours.size, 0)
	const rows = fold_marks(empty(), { words: [{ word: "dog", kind: "label", marks: 5 }] })
	assert.equal(rows.marks.get("label:dog").marks.size, 0)
})

test("a walk over pages in the wrong shape still ends", async () => {
	const snap = await walk_places(empty(), async () => ({ rows: 5, more: true }))
	assert.ok(snap.places instanceof Map, "nowhere to walk to, and it still lands")
	assert.equal(places_state(snap), "landed")
})

test("need_sets over a membership whose groups aren't lists asks nothing", () => {
	const asks = need_sets(empty(), Q({ membership: { all_of: "dog", none_of: { type: "text" } } }))
	assert.deepEqual(asks, [])
})

test("a clause nobody can read is never asked", async () => {
	const odd = { type: "near", value: { seed: { type: "vibe", value: "x" } } }
	const asks = need_sets(
		empty(),
		Q({ membership: { all_of: [odd, make_filter("text", "horse")] } }),
	)
	assert.deepEqual(asks.map((f) => f.type), ["text"], "the newer seed kind has no clause to send")
	const snap = empty()
	let wired = false
	assert.equal(
		await ask_sets(snap, [odd], () => ((wired = true), Promise.resolve({ sets: [] }))),
		snap,
		"and handed one anyway, no ask leaves and the caller's snap comes back",
	)
	assert.equal(wired, false)
})

// ── the ask's own bookkeeping, pinned where a wire can't reach ──────────
// `store.js`'s pull and the doors' adoptions aren't node-testable (a
// socket, a fetch), so their *shape* is held as source — `views.test.js`'s
// own idiom for the surfaces a headless run cannot mount.

const store_src = readFileSync(new URL("./store.js", import.meta.url), "utf8")
const pull_src = store_src.slice(
	store_src.indexOf("export async function pull_snapshot"),
	store_src.indexOf("/** The mounting room's move"),
)
const snapshot_src = readFileSync(new URL("./snapshot.js", import.meta.url), "utf8")
/** One function's own body: from its `export` to the first line that is
 * just `}` — enough to hold what it does and doesn't do. */
const body_of = (name) => {
	const src = snapshot_src.slice(snapshot_src.indexOf(`export async function ${name}`))
	return src.slice(0, src.indexOf("\n}") + 2)
}

test("a re-pull carries no word-set over its fresh corpus", () => {
	assert.ok(pull_src.length > 0, "the pull is where we think it is")
	assert.ok(!/old\?\.sets/.test(pull_src), "the old sets are not transplanted — a fresh read is a new corpus")
	assert.ok(/prime\(/.test(pull_src), "the answer is adopted (prime) by the pull, once it is still current")
	assert.match(
		pull_src,
		/same_corpus\(live, fresh\)/,
		"and a set that landed on this corpus while the places walk ran rides along — not lost",
	)
	assert.match(
		pull_src,
		/sets: live\.sets, asks: live\.asks/,
		"with the ask stamps those sets answer to: a carried `null` without its stamp is an unbounded wait",
	)
})

test("every await in the pull is followed by its own token check", () => {
	const lines = pull_src.split("\n")
	lines.forEach((line, i) => {
		if (!/[^.]await /.test(line) || /\/\//.test(line)) return
		assert.ok(
			/n !== pull_n/.test(lines.slice(i, i + 3).join("\n")),
			`an await without a token check: ${line.trim()}`,
		)
	})
})

test("a pull's own pages never prime the cache mid-pull", () => {
	const load = body_of("load_snapshot")
	assert.ok(load.length > 0 && load.length < snapshot_src.length / 2)
	assert.ok(!/prime\(/.test(load), "load_snapshot answers; the store adopts (docs/room.md §2)")
	assert.ok(!/prime\(/.test(body_of("walk_places")), "and the walk, inside it, primes nothing either")
	assert.ok(!/prime\(/.test(body_of("walk_facts")), "and neither does the facts walk")
})

test("an ingest ping is never a snapshot trigger — the store routes it to its own asks", () => {
	// The pure rule (`resource_ping.test.js`) says which flags an ingest ping
	// raises; this is the other half, and the two together are the claim
	// (`docs/ingest_status.md` §6): `ingest/*` raises no `snapshot`, and the
	// store sends `facts`/`runs` to their own doors.
	const msg = store_src.slice(
		store_src.indexOf("on_message(text)"),
		store_src.indexOf("\n}\n\nexport const db"),
	)
	assert.ok(msg.length > 0, "on_message is where we think it is")
	assert.match(msg, /if \(eff\.snapshot\) this\.maybe_refresh_snapshot\(\)/)
	assert.match(msg, /if \(eff\.facts\) this\.maybe_refresh_facts\(\)/)
	assert.match(msg, /if \(eff\.runs\) this\.maybe_refresh_runs\(\)/)
	assert.match(
		store_src,
		/if \(pull_wanted && no_box\.allowed\(\)\)\s*\n\s*refresh_facts\(\)/,
		"the facts refresh is its own door",
	)
	assert.match(
		store_src,
		/if \(pull_wanted && no_box\.allowed\(\)\)\s*\n\s*refresh_runs\(\)/,
		"and the runs ask is the card's one door",
	)
})
