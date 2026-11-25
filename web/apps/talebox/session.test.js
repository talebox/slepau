/**
 * **A resolved list, and one clock, without a browser** (`docs/vidni.md` §7.2,
 * §7.7 B): a queue becomes a session-shaped list (items and their words), that
 * list becomes a queue again for "also play here", `skip` is the next item and
 * `null` at the end — and a bar between two rows is `bar_at`'s arithmetic on the
 * *sample* the row carries.
 *
 * **There is no second clock here.** §7.2 has no mirror: a hand reads the row and
 * extrapolates, so `drift_of`/`correction_of`/`accept` are gone with the
 * expectation they reconciled.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { room_source } from "../../common/stores/room_source.js"

import {
	ITEMS_MAX,
	KINDS,
	bar_at,
	bar_held,
	expected_at,
	item_of,
	next_of,
	place_of,
	prev_of,
	queue_of,
	session_of,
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

// **Two clocks, named** (§7.1): `at` is the box's merge stamp, `sampled_at` the
// screen's own anchor for `position`. A helper that leaves the anchor at the
// merge stamp is saying the box heard the sample as it was played.
const stage = ({ at = 1_000, sampled_at = at, position, index = 1, session = "album:k", playing = true } = {}) => ({
	at,
	sampled_at,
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
	// **a reel keeps its own kind in the queue and is never a bed kind** (§7.3):
	// a load of one becomes `show.list` (`cue.js::act_of`), so the fold has to
	// carry the word — and a kind this build does not know is an album
	assert.deepEqual(KINDS, ["album", "playlist", "reel"])
	assert.equal(session_of({ ...album, kind: "reel", key: "reel:1" }).kind, "reel")
	assert.equal(session_of({ ...album, kind: "noise" }).kind, "album")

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
	assert.equal(item_of(session, 9), null)
	assert.equal(place_of(session), "1 of 3")
	assert.equal(place_of({ ...session, index: 2 }), "3 of 3")
	assert.equal(place_of(null), "")
})

test("the bar's clock is the echo's sample, not the wire's next frame", () => {
	// **The wire carries samples for liveness, the page carries the clock**
	// (§7.1): `bar_at` is the one arithmetic a strip between echoes uses, and
	// `@stores/screens::claim` repaints it on a local tick.
	const echo = stage({ at: 1_000, position: 10 })
	assert.equal(bar_at(null, echo, 1_000), 10, "the echo's own sample, exactly")
	assert.equal(bar_at(null, echo, 3_500), 12.5, "…and the seconds since its own `sampled_at`")

	// **one clock**: the sample is `bed`'s (or `show`'s) own group, and a paused
	// sample does not tick (`expected_at`)
	assert.equal(expected_at(echo, 3_500), 12.5)
	assert.equal(expected_at({ position: 10, sampled_at: 1_000, playing: false }, 9_000), 10)
	assert.equal(expected_at(null), 0)

	// **the merge stamp is not a clock** (§7.1): `at` is the box noticing the
	// row, so it may be an age ahead or behind the sample — seconds come from
	// `sampled_at` alone
	assert.equal(expected_at({ position: 10, playing: true, at: 9_000, sampled_at: 1_000 }, 3_500), 12.5)
	// an anchor-less sample is an **intent**, and an intent does not tick:
	// a seek lands at 10 even though a hand wrote it a minute ago
	assert.equal(expected_at({ position: 10, playing: true }, 9_000), 10)
	assert.equal(expected_at({ position: 10, sampled_at: 0 }, 9_000), 10)

	// a paused screen does not tick: the bar is the echo's own number
	assert.equal(bar_at(null, stage({ at: 1_000, position: 10, playing: false }), 9_000), 10)
	assert.equal(bar_at(null, null, 9_000), 0, "no sample is no clock, not a throw")
})

test("a bar's published second never steps back inside one sample", () => {
	// **the owner's cast pause** (2026-11-25, the bar at 40 ms: `data-position`
	// `127 → 122 → 127`, the head falling 5.35 s for one publish). A pause is a word
	// the box merges onto the screen's *last clock sample*, so the merged row's second
	// is older than the line the hand drew. `bar_held` is the rule between two folds:
	// the same number cannot carry the bar back, a new number is a new sample.
	const last = { key: 122.07, at: 127.41 }
	assert.equal(bar_held(last, 122.07, 122.07), 127.41, "the same sample holds the second it published")
	assert.equal(bar_held(last, 122.07, 127.9), 127.9, "…and a climb is taken")
	assert.equal(bar_held(last, 30, 30), 30, "a new number is a new sample — a seek or a drag, behind or ahead")
	assert.equal(bar_held(null, 30, 30), 30, "the first fold is drawn as it is")
	assert.equal(bar_held(last, 122.07, 127.41), 127.41, "a standstill is a standstill")
})

test("a frozen playing sample stops at its own length, never past the end", () => {
	// **the screen went quiet, the track did not**: a row frozen at 190 s of a
	// 200 s track is five minutes old on a hand's page, and the extrapolation
	// used to read 8:10 / 3:20 — then a pause wrote 490 back as an act.
	const now = 1_700_000_300_000
	const frozen = { position: 190, duration: 200, at: now - 300_000, sampled_at: now - 300_000, playing: true }
	assert.equal(expected_at(frozen, now), 200, "the sample's duration, not 490")
	assert.equal(bar_at(frozen, null, now), 200, "and the bar reads the same number")
	// a paused sample keeps its own number, length or no length
	assert.equal(expected_at({ position: 190, duration: 200, sampled_at: now - 300_000, playing: false }, now), 190)
	// no duration known is no clamp: a sample cannot invent a length
	assert.equal(expected_at({ position: 190, sampled_at: now - 300_000, playing: true }, now), 490)
})

test("a claimed bar repaints between rows on the page's own tick", () => {
	// The store has no unit-test host here, so the wiring is read the way
	// `expiry.test.js` reads it: a rule that exists only in a paragraph is the
	// failure this cell is for.
	const SCREENS = room_source()
	// **the sample's instant is the page's** (`docs/vidni.md` §6, `cue.js::row_at`):
	// the claim extrapolates from an age turned into a page instant, never from
	// `bed.sampled_at` (the device's clock) subtracted from `Date.now()` — the mix
	// that froze a bar whose screen's clock ran ahead. **The row it folds is the
	// drawn one** (`cue.js::drawn_row`): the box's freshest answer while the roster
	// is behind, and the act on the glass while one is in flight (a projection is
	// as old as the press). **And the second it publishes is held inside one sample**
	// (`session.js::bar_held`, §12.19's frames): a pause is a word the box merges onto
	// the screen's last clock sample, so a publish carrying the same number may not
	// carry the bar back
	// **the second and the word are one line** (`hand.js::hold`): a play/pause is a
	// word the box merges onto a sample, so the publish carries the word that stood
	// beside the second, and a sample's echo may not flip it back
	assert.match(SCREENS, /const bed_line = hold\(device, "bed", state, drawn, now\)/)
	assert.match(SCREENS, /const show_line = film \? hold\(device, "show", state, drawn, now\) : null/)
	assert.match(SCREENS, /position: bed_line\.held/)
	assert.match(SCREENS, /playing: bed_line\.playing/)
	assert.match(SCREENS, /position: show_line \? show_line\.held : 0/)
	assert.match(SCREENS, /playing: show_line \? show_line\.playing : false/)
	// …and the number it holds is still that arithmetic, now read inside the one hold
	assert.match(SCREENS, /const drawn = row_at\(row\?\.\[slot\], row, now\)/, "row_at turns the age into a page instant")
	assert.doesNotMatch(SCREENS, /bar_at\(null, bed, Date\.now\(\)\)/, "never two machines' clocks subtracted")
	assert.doesNotMatch(SCREENS, /sampled_at: clocked/)
	assert.match(SCREENS, /const tick = setInterval\(\(\) => \{[\s\S]*?publish\(\)[\s\S]*?\}, CLOCK_TICK_MS\)/)
	assert.match(SCREENS, /clearInterval\(tick\)/, "the tick dies with the claim")
	// and the roster's own ageing is the page's: a local tick over `fresh_rows`
	assert.match(SCREENS, /setInterval\(push, FRESH_TICK_MS\)/)
	assert.match(SCREENS, /set\(fresh_rows\(list, Date\.now\(\)\)\)/, "the push is the page's fresh list")
	// **and the press is drawn now** (§7.1): the roster is folded with the box's
	// answer and the hand's own in-flight act before it is judged
	assert.match(SCREENS, /drawn_rows\(rows, answered, acts\)/)
	assert.match(SCREENS, /drawn_row\(state, answered\[device\], null\)/)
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
