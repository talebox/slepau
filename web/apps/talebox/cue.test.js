/**
 * **The screen's two rows, without a browser** (`docs/vidni.md` §7.1): the
 * stage row's shape and its clock, the cue row's later-wins fold, the two
 * shapes never parsing as each other, and a fresh stage row being the picker's
 * whole directory.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	IDLE_BEAT_MS,
	NOTE,
	STAGE_BEAT_MS,
	STAGE_FRESH_MS,
	VERBS,
	cast,
	clock,
	clock_of,
	fold,
	fold_stage,
	later,
	request_of,
	row_of,
	shown_of,
	stage_of,
	stage_row,
	strip_of,
	up,
} from "./cue.js"

const at = 1_700_000_000_000
const play = (from = "phone", when = at, kind = "audio") =>
	cast("play", { record: "babab_dabab", kind, from, at: when })
const echo = (when = at, position = 161, playing = true) =>
	stage_row({ at: when, position, duration: 252, playing })

test("a cue row is the built fields, and the verb is the only closed word", () => {
	assert.deepEqual(VERBS, ["load", "play", "pause", "skip", "stop", "seek", "name", "refused"])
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
	for (const bad of ["cast", "PLAY", "here", "present", "pin", "release", "", undefined])
		assert.equal(row_of({ verb: bad, at, from: "phone" }), null, `'${bad}' is no verb`)
	assert.equal(row_of("not json"), null)
	assert.equal(row_of(null), null)
	// no author, no clock: nothing to supersede and nothing to order
	assert.equal(row_of({ verb: "play" }), null)
	assert.equal(row_of({ verb: "play", from: "phone" }), null)
	// B's payloads ride the row as written: a session is an object, a seek's
	// position and a name's name are the verb's own
	const session = { id: "album:k", kind: "album", key: "k", title: "T", items: [{ id: "r1", title: "one" }], index: 0 }
	const load = row_of(cast("load", { from: "phone", at, session }))
	assert.deepEqual(load.session, session)
	assert.equal(row_of(cast("seek", { from: "phone", at, position: 12.5 })).position, 12.5)
	assert.equal(row_of(cast("name", { from: "phone", at, name: "Kitchen" })).name, "Kitchen")
})

test("a stage row parses into the drawer state, and its clock is the element's", () => {
	// a stage row as the box holds it, `device` folded in by `stage/{device}`
	const row = stage_of({
		at,
		device: "kitchen",
		session: "s1",
		index: 2,
		position: 161.4,
		duration: 252,
		playing: true,
	})
	assert.deepEqual(row, {
		at,
		name: "",
		home: "gear",
		session: "s1",
		index: 2,
		position: 161.4,
		duration: 252,
		playing: true,
		present: "",
		error: "",
	})
	// a string is the socket's value, parsed the same way
	assert.equal(stage_of(JSON.stringify(echo())).position, 161)
	// **not a stage row**: a cue carries no `playing`, and garbage is nothing
	assert.equal(stage_of(play()), null, "a cue never parses as an echo")
	assert.equal(stage_of({ at, position: 1, duration: 2 }), null)
	assert.equal(stage_of("not json"), null)
	assert.equal(stage_of(null), null)
	// the numbers a strip may not draw are floored to zero, never NaN
	assert.deepEqual(
		[stage_of({ at, position: NaN, duration: -4, playing: false }).position,
		 stage_of({ at, position: NaN, duration: -4, playing: false }).duration],
		[0, 0],
	)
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

test("the two rows never overwrite each other's fields", () => {
	// a cue written over a stage, and a stage written over a cue: each fold
	// keeps its own map, so neither row can lose the other's fields
	const held_cue = play("phone", at, "audio")
	const held_stage = stage_of(echo(at, 10))
	const cue_after = fold(held_cue, play("tablet", at + 1, "note"))
	assert.equal(cue_after.from, "tablet")
	assert.equal(cue_after.record, "babab_dabab", "the cue keeps its record")
	assert.equal(cue_after.position, undefined, "…and takes no clock from an echo")
	assert.equal(held_stage.position, 10, "the echo is untouched by the cue's fold")

	const stage_after = fold_stage(held_stage, stage_of(echo(at + 2000, 12)))
	assert.equal(stage_after.position, 12)
	assert.equal(stage_after.verb, undefined, "a stage row has no verb to obey")
	assert.equal(stage_after.from, undefined, "…and no author, because it has one writer")
	assert.equal(held_cue.at, at, "the cue is untouched by the echo's fold")
	// newest wins, and an older echo is dropped rather than folded in
	assert.equal(fold_stage(stage_after, stage_of(echo(at, 99))).position, 12)

	// a stage row carries no verb and a cue row carries no playing, so a
	// reader can never take one for the other (§7.1's whole point)
	assert.equal(row_of(stage_row({ at, position: 1, duration: 2, playing: true })), null)
	assert.equal(stage_of(play()), null)
})

test("only a fresh stage row is a screen a hand may pick", () => {
	const fresh = stage_of(echo(at))
	assert.ok(up(fresh, at + STAGE_FRESH_MS), "fresh inside the window")
	assert.ok(!up(fresh, at + STAGE_FRESH_MS + 1), "quiet past it is a screen that went away")
	assert.ok(up(fresh, at), "the beat itself is fresh")
	assert.ok(!up(stage_of(play()), at), "a hand's cast is not a screen saying it is up")
	assert.ok(!up(null, at))
	assert.ok(STAGE_BEAT_MS * 3 <= STAGE_FRESH_MS, "a playing screen's beats fit the window")
	assert.ok(IDLE_BEAT_MS < STAGE_FRESH_MS, "…and an idle screen's slow beat does too")
	assert.ok(STAGE_BEAT_MS < IDLE_BEAT_MS, "playing beats faster than idle")
})

test("the echo's clock is m:ss / m:ss, and never a dash", () => {
	assert.equal(clock(0), "0:00")
	assert.equal(clock(9), "0:09")
	assert.equal(clock(61), "1:01")
	assert.equal(clock(161.9), "2:41", "the second is floored, as an element's clock reads")
	assert.equal(clock(NaN), "0:00")
	assert.equal(clock(-4), "0:00")
	assert.equal(clock(Infinity), "0:00")
	assert.equal(clock_of(161, 252), "2:41 / 4:12")
	assert.equal(clock_of(0, 0), "0:00 / 0:00", "a screen with no length says zero, not —:—")
	const view = strip_of("kitchen", stage_of(echo(at, 161)))
	assert.match(view.clock, /^\d+:\d{2} \/ \d+:\d{2}$/)
	assert.equal(view.clock, "2:41 / 4:12")
	assert.equal(view.playing, true)
	assert.equal(view.said, "playing")
	assert.equal(view.name, "kitchen", "no name yet (D): the device id")
	// a hand that named the screen says the name (§7.4, declared here)
	assert.equal(strip_of("kitchen", { ...echo(), name: "Kitchen" }).name, "Kitchen")
	assert.equal(strip_of("kitchen", { ...echo(), playing: false }).said, "paused")
	assert.equal(strip_of("kitchen", play()), null, "a cue row is no strip")
})

test("a verb asks for one act, and a screen answers nothing to a refusal", () => {
	assert.deepEqual(request_of(play()), { action: "play", record: "babab_dabab", kind: "audio" })
	assert.deepEqual(request_of(cast("pause", { from: "phone", at })), { action: "pause" })
	assert.deepEqual(request_of(cast("skip", { from: "phone", at })), { action: "skip" })
	assert.deepEqual(request_of(cast("stop", { from: "phone", at })), { action: "stop" })
	assert.deepEqual(request_of(cast("refused", { from: "tv", at })), { action: "none" })
	// a play with no record is **resume** (the hand's pause/play toggle, §7.2)
	assert.deepEqual(request_of(cast("play", { from: "phone", at })), { action: "resume" })

	// B's verbs carry their own payload; a row missing one asks for nothing
	const session = { id: "album:k", kind: "album", key: "k", title: "T", items: [{ id: "r1", title: "one" }], index: 0 }
	assert.deepEqual(request_of(cast("load", { from: "phone", at, session })), { action: "load", session })
	assert.deepEqual(request_of(cast("load", { from: "phone", at })), { action: "none" })
	assert.deepEqual(request_of(cast("load", { from: "phone", at, session: { id: "x", items: [] } })), { action: "none" })
	assert.deepEqual(request_of(cast("seek", { from: "phone", at, position: 12.5 })), { action: "seek", position: 12.5 })
	assert.deepEqual(request_of(cast("seek", { from: "phone", at })), { action: "none" })
	assert.deepEqual(request_of(cast("name", { from: "phone", at, name: "Kitchen" })), { action: "name", name: "Kitchen" })
	assert.deepEqual(request_of(cast("name", { from: "phone", at })), { action: "none" })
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

test("a strip with a session says the item's title and the session's place", () => {
	const session = {
		id: "album:k",
		kind: "album",
		key: "k",
		title: "Night Ferry",
		items: [
			{ id: "babab_dabad", title: "Slack Tide", artist: "Mira Vane" },
			{ id: "babab_dabab", title: "Windward", artist: "Mira Vane" },
		],
		index: 0,
	}
	const cue = cast("load", { from: "phone", at, session })
	const row = stage_of({ ...echo(at, 12), session: "album:k", index: 1, duration: 30 })
	const view = strip_of("kitchen", row, cue)
	assert.equal(view.place, "2 of 2")
	assert.equal(view.title, "Windward")
	assert.equal(view.artist, "Mira Vane")
	assert.equal(view.clock, "0:12 / 0:30")
	assert.equal(view.of, 2)

	// a stage row on another session draws no title from a session it is not on
	assert.equal(strip_of("kitchen", { ...row, session: "album:other" }, cue).title, "")
	assert.equal(strip_of("kitchen", { ...row, session: "album:other" }, cue).place, "")
	// A's shape: no session on either row, and the strip is the clock and the name
	const plain = strip_of("kitchen", echo(at, 161))
	assert.equal(plain.title, "")
	assert.equal(plain.place, "")
	assert.equal(plain.of, 0)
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
