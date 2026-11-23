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
	LEFT_MS,
	PRESENT_KINDS,
	STRIP_MS,
	after_of,
	bed_under,
	cast_of,
	channel_of,
	clears_presentation,
	drawn,
	exclusive_of,
	expired,
	hold_of,
	left_of,
	present_row,
	transport_shown,
	word_of,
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

test("what a cast of one kind is: its verb, and the one sentence the picker says", () => {
	// **§7.12's rule**: the record's own kind decides both — the channel says
	// `play` or `present` (`present` is the only verb a *presentation* has), and
	// the same three answers the stage obeys say what will happen to the room
	assert.deepEqual(cast_of("audio"), {
		act: "play",
		said: "takes the music's place on the screen",
	})
	for (const kind of ["note", "raster", "raw", "vector", "video", "document", "unknown", ""]) {
		assert.equal(cast_of(kind).act, "present", kind)
	}
	// a video takes the screen and the music waits; a note shows and waits for a
	// hand; a picture is the hold's own number, worded from `HOLD_MS` itself
	assert.equal(cast_of("video").said, "takes the screen, and the music pauses until it ends")
	assert.equal(cast_of("note").said, "shows over the music until you take it down")
	assert.match(cast_of("raster").said, /shows over the music, and the cover comes back after 8 s/)
	assert.equal(cast_of("raster").said, `shows over the music, and the cover comes back after ${HOLD_MS / 1000} s`)
	// a reel's note is held like an image (§7.3), and says so
	assert.match(cast_of("note", { reel: true }).said, /comes back after 8 s/)
	// a record the stage has no drawer for is a sentence, and the music plays on
	assert.equal(cast_of("unknown").said, "shows as its name and one sentence, and the music keeps playing")
	assert.equal(cast_of("document").said, cast_of("unknown").said)
	// **the sentence never disagrees with the stage**: a bed-verb record is drawn
	// on the bed's channel, everything else over it, and only a video pauses it
	for (const kind of [...BED_KINDS, ...PRESENT_KINDS]) {
		const deed = cast_of(kind)
		assert.equal(deed.act, channel_of(kind) === "bed" ? "play" : "present", kind)
	}
})

test("a hand says what a kind is with the drawer's own words", () => {
	assert.equal(word_of("note"), "a note")
	assert.equal(word_of("raster"), "a picture")
	assert.equal(word_of("raw"), "a picture")
	assert.equal(word_of("vector"), "a picture")
	assert.equal(word_of("video"), "a video")
	assert.equal(word_of("audio"), "a sound")
	assert.equal(word_of("document"), "a page")
	assert.equal(word_of("unknown"), "a sentence")
	// never a guess at a medium
	assert.equal(word_of("station"), "something")
	assert.equal(word_of(""), "something")
})

/**
 * **A pin is drawn by the same kind table as a cast, and it does not end**
 * (`docs/vidni.md` §7.5) — the one difference, in two cells: a frame's picture
 * has no 8 s hold, and a frame's reel goes round again. A **cast's** picture and
 * a **cast's** reel still do neither (§7.3), which is the half of the rule that
 * must not be lost.
 */
test("a pinned picture is held for ever, and a pinned reel keeps going", () => {
	// a cast's picture is held `HOLD_MS`; a pin's is the screen's home and stays
	assert.deepEqual(hold_of("raster", 1_000), { at: 1_000, until: 1_000 + HOLD_MS })
	assert.equal(hold_of("raster", 1_000, { pin: true }), null, "a frame's one picture has no end")
	assert.equal(hold_of("video", 1_000, { pin: true }), null, "a pinned film is not held either")
	// **a pinned reel does hold each item** — a slideshow, one every 8 s
	assert.deepEqual(hold_of("raster", 1_000, { reel: true, pin: true }), {
		at: 1_000,
		until: 1_000 + HOLD_MS,
	})
	assert.deepEqual(hold_of("note", 1_000, { reel: true, pin: true }), { at: 1_000, until: 1_000 + HOLD_MS })
	// and a note that is nobody's frame still waits for a hand
	assert.equal(hold_of("note", 1_000), null)

	const reel = {
		id: "reel:the-wall",
		kind: "reel",
		items: [{ id: "a" }, { id: "b" }, { id: "c" }],
		index: 0,
	}
	// **a cast's reel does not loop** (§7.3): its last item is the end of it
	assert.equal(after_of(reel), 1)
	assert.equal(after_of({ ...reel, index: 1 }), 2)
	assert.equal(after_of({ ...reel, index: 2 }), null, "the end of a cast reel is nothing")
	// **a pinned reel may loop** (§7.5): round to its first picture
	assert.equal(after_of({ ...reel, index: 2 }, { pin: true }), 0)
	assert.equal(after_of(reel, { pin: true }), 1, "the loop only changes the end")
	// degenerate rows answer nothing rather than wrapping somewhere
	assert.equal(after_of(null), null)
	assert.equal(after_of({ items: [] }), null)
	assert.equal(after_of({ items: [{ id: "a" }], index: 7 }, { pin: true }), 0)
})

/** **A television's left arrow is the song's, and the ten seconds are pinned at
 *  both ends** (`docs/vidni.md` §7.3; the owner, 2026-11-25: *"left goes to
 *  beginning of song except in first 10s in which case it goes to the previous
 *  song"*). The rule is one comparison, and the whole point of a cell for it is
 *  the boundary: `10.0` is still "the previous item", `10.001` is "the start".
 *  The same both-ends discipline E's `CUE_STALE_MS` cell used, because a
 *  boundary tested on one side only is a boundary nobody has checked. */
test("left is this song's beginning after ten seconds, and the previous item before", () => {
	assert.equal(LEFT_MS, 10_000, "ten seconds, and the two skip buttons beside the dial agree")
	// both ends of the rule
	assert.equal(left_of(10), "prev", "10.0 s is still the first ten seconds")
	assert.equal(left_of(10.001), "start", "and a millisecond past it is the song's beginning")
	// the ordinary cases
	assert.equal(left_of(0), "prev")
	assert.equal(left_of(5.5), "prev")
	assert.equal(left_of(30), "start")
	assert.equal(left_of(161), "start")
	// a screen with no clock yet is at its first ten seconds, never past them
	assert.equal(left_of(0, 10), "prev")
	assert.equal(left_of(undefined), "prev")
	// …and the threshold is a parameter, because the number is `LEFT_MS`'s, once
	assert.equal(left_of(4, 4), "prev")
	assert.equal(left_of(4.5, 4), "start")
})
