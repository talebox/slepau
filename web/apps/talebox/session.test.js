/**
 * **The session and the hand's drift, without a browser** (`docs/vidni.md`
 * §7.2, §7.7 B): a queue becomes a wire session (display fields and all), a
 * session becomes a queue again for "also play here", `skip` is the next item
 * and `null` at the end, and a drifting hand writes **one** `seek` past ~1.5 s
 * — never below it, and never in a storm.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import {
	DRIFT_MIN_MS,
	DRIFT_S,
	ITEMS_MAX,
	accept,
	bar_at,
	correction_of,
	drift_of,
	expect_of,
	expected_at,
	item_of,
	next_of,
	place_of,
	queue_of,
	session_of,
	title_of,
} from "./session.js"

const album = {
	kind: "album",
	key: '["Mira Vane","Night Ferry"]',
	title: "Night Ferry",
	artist: "Mira Vane",
	cover: "babab_dabab",
	tracks: [
		{ id: "babab_dabad", title: "Slack Tide", duration: 30 },
		{ id: "babab_dabab", title: "Windward" },
		{ id: "babab_dabaf", title: "Tenth" },
	],
	index: 1,
}

const stage = ({ at, position, index = 1, session = "album:k", playing = true } = {}) => ({
	at,
	position,
	index,
	playing,
	session,
})

test("a queue becomes the wire's session, display fields included", () => {
	const session = session_of(album)
	assert.equal(session.id, `album:${album.key}`, "the session is the album, by its key")
	assert.equal(session.kind, "album")
	assert.equal(session.key, album.key)
	assert.equal(session.title, "Night Ferry")
	assert.equal(session.index, 1, "the queue's place is the session's")
	assert.deepEqual(
		session.items.map((i) => [i.id, i.title, i.artist]),
		[
			["babab_dabad", "Slack Tide", "Mira Vane"],
			["babab_dabab", "Windward", "Mira Vane"],
			["babab_dabaf", "Tenth", "Mira Vane"],
		],
		"a screen draws a bar from the items, never from a catalogue",
	)
	assert.equal(session.items[0].duration, 30, "a length the shelf knew rides along")
	assert.ok(!("duration" in session.items[1]), "and a length nobody knew is not invented")

	// a playlist keeps its own kind and a reel is a reel
	const list = session_of({ ...album, kind: "playlist", key: "playlist:night" })
	assert.equal(list.kind, "playlist")
	assert.equal(list.id, "playlist:playlist:night")
	assert.equal(session_of({ ...album, kind: "reel", key: "reel:1" }).kind, "reel")

	// nothing to play is no session at all
	assert.equal(session_of({ ...album, tracks: [] }), null)
	assert.equal(session_of(null), null)
	// a queue is clamped to the bound, and its place to what survives
	assert.equal(session_of({ ...album, tracks: album.tracks.slice(0, 2) }).index, 1)
	assert.equal(session_of({ ...album, index: 99 }).index, 2)
	assert.equal(session_of({ ...album, index: -4 }).index, 0)
	const long = { ...album, tracks: Array.from({ length: ITEMS_MAX + 20 }, (_, i) => ({ id: `id${i}` })) }
	assert.equal(session_of(long).items.length, ITEMS_MAX, `at most ${ITEMS_MAX} items`)
})

test("a session becomes the queue shape again, for also play here", () => {
	const queue = queue_of(session_of(album))
	assert.equal(queue.kind, "album")
	assert.equal(queue.key, album.key)
	assert.equal(queue.title, "Night Ferry")
	assert.equal(queue.artist, "Mira Vane")
	assert.equal(queue.index, 1)
	assert.deepEqual(queue.tracks.map((t) => t.id), album.tracks.map((t) => t.id))
	assert.equal(queue.tracks[0].duration, 30)
	assert.equal(queue.cover, null, "a cover is not on the wire; the hand's own queue may hold it")
	assert.equal(queue_of(null), null)
	assert.equal(queue_of({ id: "x", items: [] }), null)
})

test("skip is the session's next item, and null at the end", () => {
	const session = { ...session_of(album), index: 0 }
	assert.equal(next_of(session).index, 1, "one item on")
	assert.equal(next_of(next_of(session)).index, 2)
	assert.equal(next_of(next_of(next_of(session))), null, "an album is an album, not a ring")
	assert.equal(next_of(null), null)
	assert.equal(title_of(session, 0), "Slack Tide")
	assert.equal(item_of(session, 9), null)
	assert.equal(place_of(session), "1 of 3")
	assert.equal(place_of({ ...session, index: 2 }), "3 of 3")
	assert.equal(place_of(null), "")
})

test("the expectation advances with the clock, and the echo is judged at its own at", () => {
	const want = expect_of({ session: "album:k", index: 1, position: 10, at: 1_000, playing: true })
	assert.equal(expected_at(want, 1_000), 10)
	assert.equal(expected_at(want, 3_500), 12.5, "two and a half seconds later")
	// a paused screen's clock does not move
	const still = expect_of({ session: "album:k", index: 1, position: 10, at: 1_000, playing: false })
	assert.equal(expected_at(still, 9_000), 10)

	const row = stage({ at: 3_500, position: 12.5 })
	assert.equal(drift_of(want, row), 0, "the echo agrees")
	assert.equal(drift_of(want, stage({ at: 3_500, position: 14.5 })), 2, "two seconds ahead")
	assert.equal(drift_of(null, row), null)
})

test("the bar's clock is the echo's sample, not the wire's next frame", () => {
	// **The wire carries samples for liveness, the page carries the clock**
	// (§7.1): `bar_at` is the one arithmetic a strip between echoes uses, and
	// `@stores/screens::claim` repaints it on a local tick.
	const echo = stage({ at: 1_000, position: 10 })
	assert.equal(bar_at(null, echo, 1_000), 10, "the echo's own sample, exactly")
	assert.equal(bar_at(null, echo, 3_500), 12.5, "…and the seconds since its own `at`")

	// a hand's expectation, when it holds one, is the sample it re-anchored
	const want = expect_of({ position: 10, at: 1_000, playing: true })
	assert.equal(bar_at(want, echo, 3_500), 12.5)
	assert.equal(bar_at(expect_of({ position: 10, at: 1_000, playing: false }), echo, 9_000), 10)

	// a paused screen does not tick: the bar is the echo's own number
	assert.equal(bar_at(null, stage({ at: 1_000, position: 10, playing: false }), 9_000), 10)
	assert.equal(bar_at(null, null, 9_000), 0, "no sample is no clock, not a throw")
})

test("a claimed bar repaints between echoes on the page's own tick", () => {
	// The store has no unit-test host here, so the wiring is read the way
	// `expiry.test.js` reads it: a rule that exists only in a paragraph is the
	// failure this cell is for.
	const SCREENS = readFileSync(new URL("../../common/stores/screens.js", import.meta.url), "utf8")
	assert.match(SCREENS, /position: bar_at\(expect\[device\], echo, now\)/)
	assert.match(SCREENS, /const tick = setInterval\(\(\) => \{[\s\S]*?publish\(\)[\s\S]*?\}, CLOCK_TICK_MS\)/)
	assert.match(SCREENS, /clearInterval\(tick\)/, "the tick dies with the claim")
	// and the roster's own ageing is the page's: a local tick over `fresh_rows`
	assert.match(SCREENS, /setInterval\(push, FRESH_TICK_MS\)/)
	assert.match(SCREENS, /fresh_rows\(rows, Date\.now\(\)\)/)
})

test("one seek past ~1.5 s, none below it, and never in a storm", () => {
	const want = expect_of({ session: "album:k", index: 1, position: 10, at: 1_000, playing: true })
	const echo = (position, at = 1_000) => stage({ at, position })

	// below the threshold: the hand says nothing
	assert.equal(correction_of(want, echo(11.4)), null, "1.4 s is inside the agreement")
	assert.equal(correction_of(want, echo(8.6)), null, "…and so is 1.4 s behind")
	// past it: exactly one seek, to where the hand believes the screen should be
	const fix = correction_of(want, echo(11.6), { now: 1_100 })
	assert.deepEqual(fix, { position: 10.1 }, "seeks to the expectation at the moment of the write")

	// the rate limit: an echo 100 ms later cannot be a second seek
	assert.equal(
		correction_of(want, echo(15, 1_200), { last: 1_100, now: 1_200 }),
		null,
		"inside DRIFT_MIN_MS the hand holds its pen",
	)
	// once the window is open it may correct again
	assert.ok(
		correction_of(want, echo(20, 1_100 + DRIFT_MIN_MS), {
			last: 1_100,
			now: 1_100 + DRIFT_MIN_MS,
		}),
	)
	// a paused screen and a playing hand are not a drift to seek away
	assert.equal(
		correction_of(want, stage({ at: 2_000, position: 30, playing: false })),
		null,
		"a play-state disagreement is not corrected by seeking",
	)
	// another item, or another session, is not this hand's to correct
	assert.equal(correction_of(want, stage({ at: 2_000, position: 30, index: 2 })), null)
	assert.equal(correction_of(want, stage({ at: 2_000, position: 30, session: "album:other" })), null)
	assert.equal(correction_of(null, echo(30)), null)
	// the threshold is the constant the strip and the lane read
	assert.equal(DRIFT_S, 1.5)
	assert.ok(DRIFT_MIN_MS >= 2_000, "the storm floor is at least a beat")
})

test("an agreeing echo re-anchors the hand; a drifting one is left to correct", () => {	const want = expect_of({ session: "album:k", index: 1, position: 10, at: 1_000, playing: true })
	const agreed = accept(want, stage({ at: 3_000, position: 12 }))
	assert.equal(agreed.position, 12)
	assert.equal(agreed.at, 3_000)
	assert.equal(agreed.index, 1)

	const drifted = accept(want, stage({ at: 3_000, position: 20 }))
	assert.equal(drifted, want, "past the threshold the expectation stands, so the seek can fire")

	// another item (the screen's own end of the album) is the screen's word
	const moved = accept(want, stage({ at: 3_000, position: 1, index: 2 }))
	assert.equal(moved.index, 2)
	assert.equal(moved.position, 1)
})

/** **A reel's items carry their kind** (`docs/vidni.md` §7.3, slice C): a
 *  playlist may be pictures and notes as well as tracks, and the screen draws
 *  each by what the item says it is — from the same queue shape an album uses,
 *  so nothing about the hand's side is a second wire. */
test("a reel's items carry their kind, and an album's are tracks", () => {
	const reel = {
		kind: "reel",
		key: "reel:the-wall",
		title: "The wall",
		artist: "Mira Vane",
		tracks: [
			{ id: "babab_dapic", title: "Hall", kind: "raster" },
			{ id: "babab_dabad", title: "Slack Tide", kind: "audio" },
		],
	}
	const wire = session_of(reel)
	assert.equal(wire.kind, "reel")
	assert.deepEqual(wire.items.map((i) => i.kind), ["raster", "audio"])
	assert.equal(wire.items[0].title, "Hall")
	// a track a hand left unsaid carries **no** kind key at all: the screen
	// fetches the record's own answer instead of trusting a guess (§4)
	assert.equal("kind" in session_of(album).items[0], false)
	// …and back to the queue shape, so "also play here" is the same list
	assert.deepEqual(queue_of(wire).tracks.map((t) => t.kind), ["raster", "audio"])
})
