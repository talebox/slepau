/**
 * **The device reports the plays it performs** (`docs/rilti.md` §1) — the room's
 * own half, over the fake box, with the post held in the cell's hand.
 *
 * The bug these cells pin: only the hand's queue ever wrote a play fact
 * (`@stores/queue`, whose reporter is constructed beside the palm's element and
 * called only by its own `start`/`left`), so a list **cast to a screen** played
 * on the room's device and recorded nothing — *"the TV feeds nothing"*. The
 * device knows everything a fact is made of (which body it started, on which
 * second of its own clock, where the element got to and why it moved), so the
 * fact is written here, in Rilti's one shape (`apps/rilti/report.js`), through
 * the door the hand's queue posts to (`POST /rilti/played`).
 *
 * `route_played` is the seam (`./wire.js::back_with`'s shape, one level up): a
 * cell puts its own post in front of the box's, so what this half reports is
 * read here with no socket, no port and no `fetch`. The facts are posted on a
 * promised turn, so every cell `flush`es before it looks.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { SCREEN, room } from "./room.js"
import { route_played } from "./screen.js"
import { sound } from "./sound.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
}

const SESSION = {
	kind: "playlist",
	key: "playlist:ruben/p1",
	title: "Kitchen list",
	items: ITEMS,
	index: 0,
}

/** The bed as the box holds it — the state every surface reads. */
const bed_of = (r) => r.box.row(SCREEN).bed

/** **The page's state outlives a room** (`./room.js` is one process's halves):
 *  `bed_drawn` remembers the last body drawn, so two cells casting the *same*
 *  list would read as one drawing and the second would start nothing. Each cell
 *  gets its own playlist, which is one line and no state reset. */
let rooms = 0

/**
 * **A room with the cast already drawn, and the post in the cell's hand.** The
 * seam is installed *after* the cast, so the cell reads the facts the cast's own
 * play owes and not the act that made it; `t.after` closes the room first and
 * puts the box's door back, so one cell cannot see the next one's facts.
 */
async function cast(t, door) {
	const id = `ruben/p${++rooms}`
	const session = { ...SESSION, key: `playlist:${id}` }
	const r = room({
		facts: FACTS,
		playlists: [{ id, name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	const facts = []
	route_played((fact) => (door ? door(fact) : void facts.push(fact)))
	// one close per cell: the teardown cell closes the room itself, and a second
	// `close` would tear down a page that is already gone
	let shut = false
	const close = async () => {
		if (shut) return
		shut = true
		await r.close()
	}
	t.after(async () => {
		await close()
		route_played(null)
	})
	const el = r.element()
	await r.flush()
	r.play_list(session)
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	return { r, el, facts, session, close }
}

/** All but the clock the cell cannot own: `at` is the device's own second. */
const said_of = (one) => ({ id: one.id, heard_ms: one.heard_ms, ended: one.ended })

test("a cast's track that plays out is one `done` fact, and the room walks on", async (t) => {
	const started = Math.floor(Date.now() / 1000)
	const { r, el, facts } = await cast(t)

	el.currentTime = 189
	el.fire("timeupdate")
	await r.flush()
	el.end()
	await r.flush()

	// **the fact is the departure's** (`report.js`): the track is left when it
	// ran out, so the word is `done` and `heard_ms` is where the element stopped.
	assert.equal(facts.length, 1, "one fact per listen, and this was one listen")
	assert.deepEqual(said_of(facts[0]), { id: "kama_tulip", heard_ms: 190000, ended: "done" })
	assert.ok(facts[0].at >= started, "`at` is the second the device started it, on its own clock")
	// …and the music never stopped for the fact's sake
	assert.equal(bed_of(r).index, 1, "the screen advanced itself")
	assert.equal(get(sound).id, "sopa_lirun")
	assert.equal(get(sound).playing, true)
})

test("a track a press moves on early is a `skip`, at the second it was left", async (t) => {
	const { r, el, facts } = await cast(t)

	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	// a hand on the screen's bar — the cast's list is the room's, and its ⏭ is
	// the same `skip` the screen's own arrow makes
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	await r.hand_press(() => r.hand.bar_skip())
	await r.flush()

	assert.equal(facts.length, 1)
	assert.deepEqual(said_of(facts[0]), { id: "kama_tulip", heard_ms: 30000, ended: "skip" })
	// the ranker's skip is one item left *inside its list* — never a `done` (the
	// element did not run out) and never a second fact
	assert.equal(bed_of(r).index, 1)
	assert.equal(get(sound).playing, true)
})

test("the room letting go is a `stop` — the listen the cast began", async (t) => {
	const { r, el, facts } = await cast(t)

	el.currentTime = 42
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	// **the let-go is a cast like any other** (`docs/vidni.md` §7.2): the bed and
	// the show are emptied by name, and the device draws the room it left
	await r.hand_press(() => r.hand.cast(SCREEN, "stop"))
	await r.flush()

	assert.equal(facts.length, 1, "a stop is one fact, not a stop and a clear")
	assert.deepEqual(said_of(facts[0]), { id: "kama_tulip", heard_ms: 42000, ended: "stop" })
	assert.equal(bed_of(r).source, "", "the bed is emptied")
	assert.equal(bed_of(r).record, "")
	assert.equal(get(sound).playing, false, "and the element let the body go")
})

test("a cast the device played is the device's fact — the hand's half records nothing", async (t) => {
	const { r, el, facts, session } = await cast(t)
	// **the hand's own door is watched** (`@stores/queue`'s reporter posts
	// through `fetchJson`): this page runs both halves against one element, so the
	// guard is that only the half which *started* the listen reports it — the
	// device's door is `route_played`, and anything the hand's reporter claimed
	// would land on `fetch` instead.
	const posted = []
	const stub = globalThis.fetch
	globalThis.fetch = (url, init) => {
		posted.push(String(url))
		return stub(url, init)
	}
	t.after(() => (globalThis.fetch = stub))

	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	await r.hand_press(() => r.hand.cast(SCREEN, "load", { session }))
	await r.flush()
	el.end()
	await r.flush()

	assert.equal(facts.length, 1, "the device reports the listen it performed")
	assert.equal(facts[0].ended, "done")
	assert.deepEqual(
		posted.filter((url) => url.includes("/rilti/played")),
		[],
		"and the hand's queue wrote no fact for a cast it never played",
	)
})

test("a list's last item that plays out is a `done` — the bed's `clear` is not a stop", async (t) => {
	const { r, el, facts } = await cast(t)

	// walk to the last item, then let it run out (the list has nowhere to go, so
	// the device clears the bed — `advance_at_the_end`'s own last-item branch)
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	await r.hand_press(() => r.hand.bar_skip())
	await r.flush()
	el.duration = 120
	el.fire("loadedmetadata")
	el.currentTime = 120
	el.fire("timeupdate")
	el.end()
	await r.flush()

	// **the word is the element's, not the act's** (`@stores/queue::finished`):
	// the bed is emptied by a `clear`, and a track that ran out is still `done`
	assert.equal(bed_of(r).source, "", "the bed is emptied")
	assert.equal(facts.length, 2, "two listens, two facts")
	assert.deepEqual(said_of(facts[0]), { id: "kama_tulip", heard_ms: 30000, ended: "skip" })
	assert.deepEqual(said_of(facts[1]), { id: "sopa_lirun", heard_ms: 120000, ended: "done" })
})

test("the screen half being torn down settles the listen it was performing", async (t) => {
	const { r, el, facts, close } = await cast(t)

	el.currentTime = 12
	el.fire("timeupdate")
	await r.flush()
	// **the shell's teardown is a leave too** (§1: the app closed, the pose
	// changed): the element goes with the page, so the listen is left here, best
	// effort (`keepalive`) — a killed process is the one road that loses it.
	await close()
	await r.settle()

	assert.equal(facts.length, 1)
	assert.deepEqual(said_of(facts[0]), { id: "kama_tulip", heard_ms: 12000, ended: "stop" })
})

test("a re-cast of the same album at another item is a `stop`, not a `skip`", async (t) => {
	// **the ranker's `skip` is one item left** (`docs/rilti.md` §3): a cast that
	// replaces the body whole — even with another item of the *same* album — is a
	// `stop`. `moved_on` compared only `kind`+`source`, so a hand's jump to item 3
	// was reported as a walk to item 1; the index is part of the body's identity
	// (`cue.js::wire_body`).
	const id = `ruben/p${++rooms}`
	const items = [...ITEMS, { id: "tenth_dawn", title: "Tenth", artist: "Ana", duration: 100 }]
	const session = { ...SESSION, key: `playlist:${id}`, items, index: 0 }
	const r = room({
		facts: { ...FACTS, tenth_dawn: { kind: "audio", name: "Tenth" } },
		playlists: [{ id, name: "Kitchen list", tracks: items.map((one) => one.id) }],
	})
	const facts = []
	route_played((fact) => void facts.push(fact))
	t.after(async () => {
		await r.close()
		route_played(null)
	})
	const el = r.element()
	await r.flush()
	r.play_list(session)
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()

	// the hand re-casts the same album at its **third** item — the next item a
	// skip would name is the second, so the old rule cannot explain this away
	await r.hand_press(() => r.hand.cast(SCREEN, "load", { session: { ...session, index: 2 } }))
	await r.flush()

	assert.equal(facts.length, 1, "one listen ended, one fact")
	assert.deepEqual(said_of(facts[0]), { id: "kama_tulip", heard_ms: 30000, ended: "stop" })
	assert.equal(bed_of(r).index, 2, "the row is on the item the cast named")
	assert.equal(get(sound).id, "tenth_dawn")
})

test("a refused fact is swallowed, and the facts after it still go", async (t) => {
	// the box says no to the first fact and yes to the rest — a busy spine, a
	// proxy down, a session that expired: a play the box will not take must never
	// stop the music nor the fact after it
	const taken = []
	let tries = 0
	const { r, el, facts } = await cast(t, (fact) =>
		++tries === 1 ? Promise.reject("503 the spine is busy") : void taken.push(fact),
	)
	assert.equal(tries, 0)

	el.currentTime = 189
	el.fire("timeupdate")
	await r.flush()
	el.end()
	await r.flush()

	// **the refusal cost nothing**: the list moved on and the next body plays
	assert.equal(tries, 1, "the first fact was refused")
	assert.equal(facts.length, 0, "a refused fact is not a fact")
	assert.equal(bed_of(r).index, 1)
	assert.equal(get(sound).id, "sopa_lirun")
	assert.equal(get(sound).playing, true)

	// …and the chain is not stuck: the next departure is posted
	el.duration = 120
	el.fire("loadedmetadata")
	el.currentTime = 120
	el.fire("timeupdate")
	el.end()
	await r.flush()
	assert.equal(tries, 2, "the fact after a refused one still goes")
	assert.equal(taken.length, 1)
	assert.deepEqual(said_of(taken[0]), { id: "sopa_lirun", heard_ms: 120000, ended: "done" })
})
