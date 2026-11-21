/**
 * **The two channels of the stage, without a browser** (`docs/vidni.md` §7.3,
 * §7.7 C): the kind → channel table, the 8 s image hold's arithmetic, what a
 * presentation does to the bed (a note keeps it playing, a video pauses it),
 * and the one rule a bed action must never break — **skip advances the bed and
 * the note stays**. `@stores/screens` is the store; `Vidni.svelte` is the
 * pixels; these are the rules both obey.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	BED_KINDS,
	HOLD_MS,
	IMAGE_KINDS,
	PRESENT_KINDS,
	STRIP_MS,
	bed_under,
	channel_of,
	clears_presentation,
	drawn,
	exclusive_of,
	expired,
	hold_of,
	present_row,
	transport_shown,
} from "./stage.js"

test("the record's own kind decides the channel", () => {
	// §7.3's table, as a function: music is the bed, everything a screen can draw
	// is a presentation over it (`kind_of`'s words, and chunk's own `note`)
	assert.deepEqual(BED_KINDS, ["audio"])
	assert.equal(channel_of("audio"), "bed")
	for (const kind of ["note", "raster", "raw", "vector", "video", "document", "unknown"]) {
		assert.equal(channel_of(kind), "present", kind)
		assert.ok(PRESENT_KINDS.includes(kind), kind)
	}
	// an empty or unknown word is a presentation, never a sound: a record the
	// screen cannot read must not get the one element the bed owns (§4)
	assert.equal(channel_of(""), "present")
	assert.equal(channel_of("station"), "present")
})

test("a note and a picture keep the bed playing; a video pauses it", () => {
	assert.equal(bed_under("note"), "plays")
	assert.equal(bed_under("raster"), "plays")
	assert.equal(bed_under("unknown"), "plays")
	assert.equal(bed_under("video"), "paused")
	assert.equal(exclusive_of("video"), true)
	for (const kind of ["note", "raster", "audio", "unknown"]) assert.equal(exclusive_of(kind), false, kind)
})

test("an image is held eight seconds, and a note is not", () => {
	const at = 1_700_000_000_000
	assert.deepEqual(hold_of("raster", at), { at, until: at + HOLD_MS })
	assert.deepEqual(hold_of("raw", at), { at, until: at + HOLD_MS })
	assert.deepEqual(hold_of("vector", at), { at, until: at + HOLD_MS })
	assert.equal(HOLD_MS, 8_000)
	// **a note is a hand's to take down** (§7.3): only a reel's own note is held,
	// because a reel that waits for a hand is a stopped reel
	assert.equal(hold_of("note", at), null)
	assert.deepEqual(hold_of("note", at, { reel: true }), { at, until: at + HOLD_MS })
	// a video ends when it ends; a sentence has nothing to time
	assert.equal(hold_of("video", at), null)
	assert.equal(hold_of("unknown", at), null)

	// …and the hold's arithmetic reads: nothing has elapsed, then it has
	const held = hold_of("raster", at)
	assert.equal(expired(held, at), false)
	assert.equal(expired(held, at + HOLD_MS - 1), false)
	assert.equal(expired(held, at + HOLD_MS), true)
	assert.equal(expired({ at, until: 0 }, at + HOLD_MS * 100), false, "a hand's to end")
	assert.equal(expired(null, at), false)
})

test("a bed action never dismisses a note", () => {
	// the owner's answer, 2026-11-21: skip advances the bed and the note stays
	for (const verb of ["skip", "pause", "seek", "name", "present"]) {
		assert.equal(clears_presentation(verb), false, verb)
	}
	// a `play` of a *presentation* is the presentation itself, not a clearance
	assert.equal(clears_presentation("play", "present"), false)
	// …the two things that do: the hand taking it down, and a **new bed** —
	// asking for a song is asking for the song
	assert.equal(clears_presentation("dismiss"), true)
	assert.equal(clears_presentation("stop"), true)
	assert.equal(clears_presentation("load"), true)
	assert.equal(clears_presentation("play", "bed"), true)
	// an image's own end is not a verb: the store ends it and does nothing else
	assert.equal(clears_presentation("held"), false)
})

test("the transport under a note is the bed's hairline, and a video's is its own", () => {
	const bed = { item: { key: "a", id: "a" } }
	const note = { mode: "note", item: { key: "note:n", id: "n" } }
	const image = { mode: "image", item: { key: "image:i", id: "i" } }
	const video = { mode: "video", item: { key: "video:v", id: "v" } }

	assert.deepEqual(drawn({ bed }), { cover: true, note: false, present: false, transport: "full" })
	assert.deepEqual(drawn({ bed, present: note }), {
		cover: true,
		note: true,
		present: true,
		transport: "hairline",
	})
	assert.deepEqual(drawn({ bed, present: image }), {
		cover: true,
		note: true,
		present: true,
		transport: "hairline",
	})
	// **no cover behind a video, and the video's own transport** (§7.3)
	assert.deepEqual(drawn({ bed, present: video }), {
		cover: false,
		note: false,
		present: true,
		transport: "video",
	})
	// a presentation with no bed is the whole room, and there is nothing to press
	assert.equal(drawn({ present: image }).transport, "none")
	assert.equal(drawn({ present: image }).cover, false)
	assert.equal(drawn({}).transport, "none")
})

test("a video's transport is away until a gesture, and a paused one keeps it", () => {
	// **the bed's own transports are always on**: they are the room's controls,
	// and what is under them is a cover or a note a hand asked to see (§7.3)
	assert.equal(transport_shown("full"), true)
	assert.equal(transport_shown("hairline", { playing: true }), true)
	assert.equal(transport_shown("none"), false)
	// **a video's is away by default** — a playing picture wearing three big
	// discs is the owner's report — and a gesture brings it back for `STRIP_MS`
	assert.equal(transport_shown("video", { playing: true }), false)
	assert.equal(transport_shown("video", { playing: true, touched: 1_000, now: 3_999 }), true)
	// and it leaves on its own: the timer is the component's, the rule is here
	assert.equal(
		transport_shown("video", { playing: true, touched: 1_000, now: 1_000 + STRIP_MS }),
		false,
	)
	// **a paused video keeps its controls**, whatever the clock says: a picture
	// with no controls is a room nobody can start again from a remote
	assert.equal(transport_shown("video", { playing: false }), true)
	assert.equal(transport_shown("video", { playing: false, touched: 1_000, now: 99_000 }), true)
	assert.equal(STRIP_MS, 3_000)
})

test("the echo's presentation is {record, kind, at, until?}, and nothing for nothing", () => {
	const at = 1_700_000_000_000
	assert.deepEqual(present_row({ record: "r", kind: "note", at, until: 0 }), {
		record: "r",
		kind: "note",
		at,
	})
	assert.deepEqual(present_row({ record: "i", kind: "raster", at, until: at + 8_000 }), {
		record: "i",
		kind: "raster",
		at,
		until: at + 8_000,
	})
	assert.equal(present_row(null), null)
	assert.equal(present_row({ record: "" }), null)
	assert.ok(IMAGE_KINDS.includes("raster"))
})
