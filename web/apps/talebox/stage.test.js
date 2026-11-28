/**
 * **The two channels of the stage, without a browser** (`docs/vidni.md` §7.3,
 * §7.7 C): the kind → channel table, the three lifetimes' arithmetic (a cast
 * never expires, a reel ticks every `REEL_MS`, a pin stays), what a
 * presentation does to the bed (a note keeps it playing, a video pauses it),
 * and the one rule a bed action must never break — **skip advances the bed and
 * the note stays**. `@stores/screens` is the store; `Vidni.svelte` is the
 * pixels; these are the rules both obey.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { room_source } from "../../common/stores/room_source.js"

import {
	BED_KINDS,
	CHUNK_KINDS,
	IMAGE_KINDS,
	LEFT_MS,
	REEL_MS,
	STRIP_MS,
	after_of,
	bed_under,
	cast_of,
	channel_of,
	chunk_owned,
	drawn,
	exclusive_of,
	hold_of,
	left_of,
	mode_of,
	present_row,
	transport_shown,
	word_of,
} from "./stage.js"
import { NOTE } from "./cue.js"

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")
const STAGE = read("./stage.js")
const SCREENS = room_source()

/**
 * **Two questions this table used to answer a second time, and no longer
 * answers at all.**
 *
 * A **release clears the show** — the store's answer today (`cue.js::act_of`
 * empties both channels on `release`/`stop`, `cue.test.js`'s "a press becomes
 * an act" holds that cell, and `docs/vidni.md` §7.3 has a cast ending on
 * `home`, "a release/stop"). The dead `clears_presentation` said a release did
 * not: it listed `dismiss`, a new bed and `stop`, so it was a table that had
 * already drifted from the store it claimed to describe, and nothing ever
 * called it. The rule it was right about — a `skip` advances the bed and the
 * note stays — is that same cell's `skip` act, which names no `show` group.
 *
 * And a **row's hold is the store's `until` test** — `set_show` arms one timer
 * from the row's own `until` and lets the reel move on; a second `expired`
 * predicate next to it could only disagree about the boundary. Both are gone,
 * with `MODES`, `lasts_by_itself` and `PRESENT_KINDS` — three spellings of the
 * same three facts the rules below already carry (`mode_of`, `hold_of`, and
 * `channel_of`'s "everything else is a presentation").
 */
test("the stage has no second table for a rule the store owns", () => {
	for (const name of ["clears_presentation", "expired", "MODES", "lasts_by_itself", "PRESENT_KINDS"])
		assert.doesNotMatch(
			STAGE,
			new RegExp(`export (?:const|function) ${name}\\b`),
			`stage.js exports \`${name}\` again — the store is the survivor of that rule`,
		)
	// …and the survivor really is where the hold ends: the row's own `until`,
	// armed once in the store and fired by the reel's own clock. The idle channel
	// has no `until` (a pin of one record never ends, §7.5), so the show channel
	// is the one that arms the timer
	assert.match(
		SCREENS,
		/if \(which === "show" && next\?\.until\) \{[\s\S]{0,240}?advance_reel\("held"\)/,
		"the store's `until` test is the one that ends a held item",
	)
})

test("a note is chunk's record, and every other kind is kurji's", () => {
	// **Which door has a record's face** (`@stores/bar` reads this): a note is a
	// chunk record (`cue.js::NOTE`), so kurji's `/{id}/facts` and `/{id}/peaks`
	// can only refuse its id. Every other kind in the tables above is media.
	assert.deepEqual(CHUNK_KINDS, [NOTE], "the one chunk kind is the stage's note word")
	assert.equal(chunk_owned(NOTE), true)
	for (const kind of ["audio", "video", "raster", "raw", "vector", "document", "unknown", ""]) {
		assert.equal(chunk_owned(kind), false, `${kind || "(no kind)"} is not chunk's`)
	}
})

test("the record's own kind decides the channel", () => {
	// §7.3's table, as a function: music is the bed, everything a screen can draw
	// is a presentation over it (`kind_of`'s words, and chunk's own `note`)
	assert.deepEqual(BED_KINDS, ["audio"])
	assert.equal(channel_of("audio"), "bed")
	for (const kind of ["note", "raster", "raw", "vector", "video", "document", "unknown"]) {
		assert.equal(channel_of(kind), "present", kind)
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

test("a lifetime is a mode: a cast never expires, a reel ticks, a pin stays", () => {
	const at = 1_700_000_000_000
	// §7.3's three modes, and only one of them has a clock
	assert.equal(mode_of({}), "cast")
	assert.equal(mode_of({ reel: true }), "reel")
	assert.equal(mode_of({ pin: true }), "pin")
	assert.equal(mode_of({ reel: true, pin: true }), "reel", "a pinned reel is a reel's clock")

	// **a cast lasts until something replaces it or a hand dismisses it** — a
	// photograph included, which is the owner's correction: no 8 s hold outside a
	// reel, for any kind
	for (const kind of [...IMAGE_KINDS, "note", "document", "unknown", "audio", "video"]) {
		assert.equal(hold_of(kind, at), null, kind)
	}

	// **a reel's own clock** is where the 8 s rule lives: each presented item is
	// held `REEL_MS`, then the reel moves on
	assert.equal(REEL_MS, 8_000)
	for (const kind of [...IMAGE_KINDS, "note", "document", "unknown"]) {
		assert.deepEqual(hold_of(kind, at, { reel: true }), { at, until: at + REEL_MS }, kind)
	}
	// a film ends at its own end, and a reel's track is moved by its element
	assert.equal(hold_of("video", at, { reel: true }), null)
	assert.equal(hold_of("audio", at, { reel: true }), null)
})

test("the transport under a note is the bed's hairline, and a video's is its own", () => {
	const bed = { item: { key: "a", id: "a" } }
	const note = { mode: "note", item: { key: "note:n", id: "n" } }
	const image = { mode: "image", item: { key: "image:i", id: "i" } }
	const video = { mode: "video", kind: "video", item: { key: "video:v", id: "v" } }

	assert.deepEqual(drawn({ bed }), { cover: true, note: false, present: false, transport: "full" })
	assert.deepEqual(drawn({ bed, show: note }), {
		cover: true,
		note: true,
		present: true,
		transport: "hairline",
	})
	assert.deepEqual(drawn({ bed, show: image }), {
		cover: true,
		note: true,
		present: true,
		transport: "hairline",
	})
	// **no cover behind a video, and the video's own transport** (§7.3)
	assert.deepEqual(drawn({ bed, show: video }), {
		cover: false,
		note: false,
		present: true,
		transport: "video",
	})
	// a presentation with no bed is the whole room, and there is nothing to press
	assert.equal(drawn({ show: image }).transport, "none")
	assert.equal(drawn({ show: image }).cover, false)
	assert.equal(drawn({}).transport, "none")
})

/**
 * **The fullscreen player belongs to the empty floor** (`docs/vidni.md` §7.5; the
 * owner, 2026-12-06: *playing music from a hand will always bring the fullscreen
 * audio player if a screen only has an idle value set*). A pin is wallpaper: a
 * bed on a screen with an idle value set is the **strip** (the hairline) and the
 * corner's now-playing line, and only the screen with nothing pinned — the gear
 * — wears the ring over its cover.
 */
test("a pin keeps the bed small, and only an empty floor wears the fullscreen player", () => {
	const bed = { item: { key: "a", id: "a" } }
	const pin = { mode: "image", kind: "raster", key: "record:p", item: { key: "image:p", id: "p" } }
	const home = { record: "p", kind: "raster" }
	// a bed on the **empty floor** is the room's whole player, as it always was
	assert.deepEqual(drawn({ bed }), drawn({ bed, home: "gear" }))
	assert.equal(drawn({ bed, home: "gear" }).transport, "full")
	// …and over a **drawn floor** it is the hairline: the pin is the wallpaper
	assert.equal(drawn({ bed, idle: pin, home }).transport, "hairline")
	// the cover's own two jobs (the ring's ground and the note's scrim) are the
	// empty floor's: over a pin there is no cover to draw
	assert.equal(drawn({ bed, idle: pin, home }).cover, false)
	assert.equal(drawn({ bed, show: { mode: "note", item: { key: "note:n", id: "n" } }, idle: pin, home }).note, false)
	// a **list** pin's items are drawn on the show channel (§7.9), so its floor is
	// not a layer — and it still keeps the player small
	assert.equal(drawn({ bed, home: { kind: "reel", source: "kitchen" } }).transport, "hairline")
	// a pin of a **film** is the video's own transport, wherever it is drawn
	const film = { mode: "video", kind: "video", key: "record:v", item: { key: "v", id: "v" } }
	assert.equal(drawn({ idle: film, home: { record: "v", kind: "video" } }).transport, "video")
	// a picture alone, over a pin or not, has no clock to press
	assert.equal(drawn({ idle: pin, home }).transport, "none")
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
	// a video takes the screen and the music waits; a note and a picture wait for
	// a hand, because a cast has no clock (§7.3's three modes)
	assert.equal(cast_of("video").said, "takes the screen, and the music pauses until it ends")
	assert.equal(cast_of("note").said, "shows over the music until you take it down")
	assert.equal(cast_of("raster").said, "shows over the music until you take it down")
	assert.equal(cast_of("raw").said, cast_of("raster").said, "a picture is a picture")
	// a reel's item is held `REEL_MS`, and the sentence says so
	assert.equal(cast_of("raster", { reel: true }).said, `shows for ${REEL_MS / 1000} s, then the reel moves on`)
	assert.equal(cast_of("note", { reel: true }).said, cast_of("raster", { reel: true }).said)
	// a record the stage has no drawer for is a sentence, and the music plays on
	assert.equal(cast_of("unknown").said, "shows as its name and one sentence, and the music keeps playing")
	assert.equal(cast_of("document").said, cast_of("unknown").said)
	// **the sentence never disagrees with the stage**: a bed-verb record is drawn
	// on the bed's channel, everything else over it, and only a video pauses it
	for (const kind of [...BED_KINDS, "note", "raster", "raw", "vector", "video", "document", "unknown"]) {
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
	// a cast's picture has no clock at all — it waits for a hand, or for a pin
	assert.equal(hold_of("raster", 1_000), null)
	assert.equal(hold_of("raster", 1_000, { pin: true }), null, "a frame's one picture has no end")
	assert.equal(hold_of("video", 1_000, { pin: true }), null, "a pinned film is not held either")
	// **a pinned reel does hold each item** — a slideshow, one every 8 s
	assert.deepEqual(hold_of("raster", 1_000, { reel: true, pin: true }), {
		at: 1_000,
		until: 1_000 + REEL_MS,
	})
	assert.deepEqual(hold_of("note", 1_000, { reel: true, pin: true }), {
		at: 1_000,
		until: 1_000 + REEL_MS,
	})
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
