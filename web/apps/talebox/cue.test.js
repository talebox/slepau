/**
 * **The cue, without a browser** (`docs/vidni.md` §2, §5.7): the row's shape,
 * later-wins folding (a second hand supersedes the first), a screen that is up
 * and one that went quiet, and the verb→state rule — including the kind gate,
 * where a sender's word loses to the record's fetched answer.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	BEAT_MS,
	HERE_MS,
	NOTE,
	VERBS,
	cast,
	fold,
	later,
	request_of,
	row_of,
	shown_of,
	up,
} from "./cue.js"

const at = 1_700_000_000_000
const play = (from = "phone", when = at, kind = "audio") =>
	cast("play", { record: "babab_dabab", kind, from, at: when })

test("a row is the five fields, and the verb is the only closed word", () => {
	assert.deepEqual(VERBS, ["play", "pause", "skip", "stop", "here", "refused"])
	assert.deepEqual(row_of(JSON.stringify(play())), {
		verb: "play",
		record: "babab_dabab",
		kind: "audio",
		at,
		from: "phone",
	})
	// an object is the same row the socket hands a store
	assert.equal(row_of(play()).verb, "play")
	// a verb this build does not know is no cue at all — a screen that obeyed
	// it would be taking orders in a stranger's vocabulary
	for (const bad of ["cast", "PLAY", "", undefined])
		assert.equal(row_of({ verb: bad, at, from: "phone" }), null, `'${bad}' is no verb`)
	assert.equal(row_of("not json"), null)
	assert.equal(row_of(null), null)
	// no author, no clock: nothing to supersede and nothing to order
	assert.equal(row_of({ verb: "play" }), null)
	assert.equal(row_of({ verb: "play", from: "phone" }), null)
})

test("later wins by (at, from), so a second hand supersedes the first", () => {
	const first = play("phone", at)
	const second = play("tablet", at + 1)
	assert.ok(later(second, first), "a later clock wins")
	assert.equal(fold(first, second), second, "the row is the second hand's")
	assert.equal(fold(second, first), second, "…and an earlier write cannot take it back")
	// one millisecond, two hands: the device id still tells them apart
	assert.ok(later(play("tablet", at), play("phone", at)), "the later id wins a tie")
	assert.ok(!later(play("phone", at), play("tablet", at)))
	// two rows of one hand: later still wins
	assert.ok(later(play("phone", at + 5), play("phone", at)))
})

test("only a fresh `here` is a screen a hand may pick", () => {
	const here = cast("here", { from: "tv", at, record: "babab_dabab", kind: "audio" })
	assert.ok(up(here, at + HERE_MS), "fresh inside the window")
	assert.ok(!up(here, at + HERE_MS + 1), "quiet past it is a screen that went away")
	assert.ok(up(here, at), "the beat itself is fresh")
	assert.ok(!up(play(), at), "a hand's cast is not a screen saying it is up")
	assert.ok(!up(null, at))
	assert.ok(BEAT_MS * 3 <= HERE_MS, "three beats fit the window: one lost beat is not a screen gone")
})

test("a verb asks for one act, and a screen answers nothing to its own `here`", () => {
	assert.deepEqual(request_of(play()), { action: "play", record: "babab_dabab", kind: "audio" })
	assert.deepEqual(request_of(cast("pause", { from: "phone", at })), { action: "pause" })
	assert.deepEqual(request_of(cast("skip", { from: "phone", at })), { action: "skip" })
	assert.deepEqual(request_of(cast("stop", { from: "phone", at })), { action: "stop" })
	assert.deepEqual(request_of(cast("here", { from: "tv", at })), { action: "none" })
	assert.deepEqual(request_of(cast("refused", { from: "tv", at })), { action: "none" })
	assert.deepEqual(request_of(cast("play", { from: "phone", at })), { action: "none" }, "a play with no record")
	assert.deepEqual(request_of(null), { action: "none" })
})

test("a play draws by the fetched kind, and a disagreeing hint draws nothing", () => {
	const request = request_of(play("phone", at, "audio"))
	const sound = shown_of(request, { kind: "audio", title: "night shift", poster: "type=image/webp&max=500_2" })
	assert.equal(sound.mode, "sound")
	assert.equal(sound.item.key, "babab_dabab")
	assert.equal(sound.item.title, "night shift")
	assert.equal(sound.item.cover, "/kurji/kurji/babab_dabab?type=image/webp&max=500_2")

	// a video's drawer is the video, and its poster is the record's own rung
	const video = shown_of(request_of(play("phone", at, "video")), {
		kind: "video",
		title: "a clip",
		poster: "type=image/webp&max=1000_2&ss=1",
	})
	assert.equal(video.mode, "video")
	assert.equal(video.item.cover, "/kurji/kurji/babab_dabab?type=image/webp&max=1000_2&ss=1")

	// **the gate**: the sender said raster, the probe says video — no element
	const lied = shown_of(request_of(play("phone", at, "raster")), { kind: "video" })
	assert.equal(lied.mode, "unknown")
	assert.equal(lied.item.id, "babab_dabab")
	assert.match(lied.item.said, /raster.*video/)
	// a hint the truth agrees with is not a disagreement
	assert.equal(shown_of(request_of(play("phone", at, "note")), { kind: NOTE, title: "t", body: "b" }).mode, "note")
	assert.equal(shown_of(request_of(play("phone", at, "audio")), { kind: "audio" }).mode, "sound")
})

test("a note is drawn from its fields, and unknown draws the id and a sentence", () => {
	const note = shown_of(request_of(play("phone", at, NOTE)), {
		kind: NOTE,
		title: "The spine",
		body: "The power went at 2 a.m.\n",
	})
	assert.equal(note.mode, "note")
	assert.equal(note.item.key, "note:babab_dabab")
	assert.equal(note.item.title, "The spine")
	assert.equal(note.item.body, "The power went at 2 a.m.\n")

	const unknown = shown_of(request_of(play("phone", at, "audio")), {
		kind: "unknown",
		said: "The box can't tell what this record is.",
	})
	assert.equal(unknown.mode, "unknown")
	assert.equal(unknown.item.said, "The box can't tell what this record is.")
	assert.ok(!unknown.item.cover, "no element, so nothing for a cover to be")
	// a kind this stage has no drawer for is the same answer: words, no element
	const picture = shown_of(request_of(play("phone", at, "raster")), { kind: "raster" })
	assert.equal(picture.mode, "unknown")
	assert.match(picture.item.said, /raster/)
})
