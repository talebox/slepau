/**
 * **The screen's two rows, without a browser** (`docs/vidni.md` §7.1): the
 * stage row's shape and its clock, the cue row's later-wins fold, the two
 * shapes never parsing as each other, and a fresh stage row being the picker's
 * whole directory.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import {
	AUTHORITY_MS,
	fresh_rows,
	CUE_STALE_MS,
	ERRORS,
	NOTE,
	POSE_WORDS,
	STAGE_BEAT_MS,
	STAGE_FRESH_MS,
	VERBS,
	cast,
	clock,
	clock_of,
	contested,
	dismissable_of,
	error_said_of,
	fold,
	fold_stage,
	holder_of,
	home_key_of,
	home_of,
	home_said_of,
	later,
	obey_pose,
	obeyed,
	pending_of,
	pose_word_of,
	reflects,
	request_of,
	row_of,
	shown_of,
	stale,
	stage_of,
	stage_row,
	strip_of,
	strip_of_bar,
	up,
	want_of,
} from "./cue.js"

const at = 1_700_000_000_000
const play = (from = "phone", when = at, kind = "audio") =>
	cast("play", { record: "babab_dabab", kind, from, at: when })
const echo = (when = at, position = 161, playing = true) =>
	stage_row({ at: when, position, duration: 252, playing })

test("a cue row is the built fields, and the verb is the only closed word", () => {
	assert.deepEqual(VERBS, [
		"load",
		"play",
		"pause",
		"skip",
		"stop",
		"seek",
		"present",
		"dismiss",
		"name",
		"refused",
		"pose",
		"pin",
		"release",
	])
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
	for (const bad of ["cast", "PLAY", "here", "pinned", "takeover", "", undefined])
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
	// C's two verbs carry their target: the record a `present` shows, and the one
	// a `dismiss` believes is up ("" for whatever is up)
	assert.equal(
		row_of(cast("present", { from: "phone", at, present: "babab_dabab", kind: "note" })).present,
		"babab_dabab",
	)
	assert.equal(row_of(cast("dismiss", { from: "phone", at })).present, undefined)
	assert.equal(row_of(cast("dismiss", { from: "phone", at, present: "babab_dabab" })).present, "babab_dabab")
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
		record: "",
		kind: "",
		session: "s1",
		index: 2,
		position: 161.4,
		duration: 252,
		playing: true,
		present: null,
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

test("a stage row names the bed's own record, so a bare cast has a body", () => {
	// **A single record has no session to name it with** (A's act): the echo's
	// `record` is the one fact a hand cannot reconstruct — without it the hand's
	// bar has no id, no sleeve and no name but the screen's (the owner's report).
	const row = stage_row({ at, record: "babab_dabab", kind: "audio", position: 12, duration: 40, playing: true })
	assert.equal(row.record, "babab_dabab")
	assert.equal(row.kind, "audio")
	assert.equal(row.session, undefined, "a bare record names no session")
	// …and it reads back off the wire the same way
	const read = stage_of(JSON.stringify(row))
	assert.equal(read.record, "babab_dabab")
	assert.equal(read.kind, "audio")
	assert.equal(read.session, "")
	// a row that names no record is the room at its gear, and keeps the two empty
	assert.equal(stage_of(echo()).record, "")
	assert.equal(stage_of(echo()).kind, "")
	// a stage row is still not a cue, record or no record
	assert.equal(row_of(row), null)
	// a session's item rides beside the bed's record and neither erases the other
	const session = stage_of({ ...row, session: "album:k", index: 3 })
	assert.equal(session.record, "babab_dabab")
	assert.equal(session.session, "album:k")
	assert.equal(session.index, 3)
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
	// **one beat, for the row's liveness** — the position is the page's clock now
	// (`session.js::bar_at`), so the wire only has to keep the screen fresh, and
	// three of its samples fit the 45 s window: one lost beat is not a screen gone
	assert.equal(STAGE_BEAT_MS, 15_000, "the box's own beat")
	assert.ok(STAGE_BEAT_MS * 3 <= STAGE_FRESH_MS, "a screen's beats fit the window")
	assert.ok(STAGE_BEAT_MS * 2 < STAGE_FRESH_MS, "…with one to lose")
})

test("the picker drops a row that went quiet on its own clock", () => {
	// **The wire no longer pings the roster to age a row out** (§7.1): the box
	// pings `stage` only when the list changes, so `@stores/screens::screens$`
	// re-filters the box's last answer with this rule on a local tick.
	const rows = [
		{ device: "tv", at: at },
		{ device: "tablet", at: at - STAGE_FRESH_MS },
		{ device: "phone", at: at - STAGE_FRESH_MS - 1 },
	]
	assert.deepEqual(
		fresh_rows(rows, at).map((r) => r.device),
		["tv", "tablet"],
		"the window's own edge is still up; a millisecond past it is not",
	)
	assert.deepEqual(fresh_rows(rows, at + 1).map((r) => r.device), ["tv"])
	assert.deepEqual(fresh_rows(null, at), [], "no answer is no list, not a throw")
	assert.deepEqual(fresh_rows([{ device: "tv" }], at), [], "a row with no clock is no screen")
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

test("the card reads the bar, and only while the bar is the screen's", () => {
	// **§7.13**: the card's own strip is a fold of `@stores/bar`, the same
	// derivation the sound slot draws — attached, the echo; detached, nothing
	// (a hand's own element is not a screen's bed)
	const bar = {
		remote: true,
		device: "kitchen",
		name: "Kitchen",
		playing: true,
		position: 161,
		duration: 252,
		place: "2 of 9",
		title: "Night Ferry",
		home: "gear",
		error: "",
		present: { record: "rec", kind: "note", at },
	}
	const view = strip_of_bar(bar)
	assert.equal(view.name, "Kitchen")
	assert.equal(view.clock, "2:41 / 4:12")
	assert.equal(view.said, "playing")
	assert.equal(view.place, "2 of 9")
	assert.equal(view.title, "Night Ferry")
	assert.equal(view.home_said, "home: the gear")
	assert.equal(view.over, "rec")
	assert.equal(view.over_said, "a note over the music")
	assert.equal(view.error_said, "")
	// **a detached hand has no screen's bed to describe**: the card says nothing
	assert.equal(strip_of_bar({ ...bar, remote: false }), null)
	assert.equal(strip_of_bar(null), null)
	// …and the echo's own `home` and `error` ride the same fold
	assert.equal(
		strip_of_bar({ ...bar, home: { record: "babab_danot", title: "Shopping list" }, error: "unknown" })
			.home_said,
		"home: Shopping list",
	)
	assert.match(strip_of_bar({ ...bar, error: "unknown" }).error_said, /won't play/)
})

test("a hand reads what is up over the bed off the echo, not off its own request", () => {
	// **§7.12**: the strip's `over` is the screen's `stage.present.record` — the
	// row the screen writes — and its phrase is the kind's own word placed by
	// what the kind did to the bed (`stage.js::word_of`, `bed_under`). A hand
	// that presented something and was refused reads nothing here, because
	// nothing is up.
	const quiet = strip_of("kitchen", stage_of(echo(at, 161)))
	assert.equal(quiet.over, "")
	assert.equal(quiet.over_said, "")
	assert.equal(quiet.over_kind, "")

	const up = (kind) =>
		strip_of("kitchen", stage_of({ ...echo(at, 161), present: { record: "rec", kind, at } }))
	assert.equal(up("note").over, "rec")
	assert.equal(up("note").over_kind, "note")
	assert.equal(up("note").over_said, "a note over the music")
	assert.equal(up("raster").over_said, "a picture over the music")
	// a video is not *over* the music: it took the screen and the bed waits
	assert.equal(up("video").over_said, "a video on the screen")
	// a record the screen cannot read is a sentence, and the music keeps playing
	assert.equal(up("unknown").over_said, "a sentence over the music")
	// the bed's own clock is untouched by it (§7.3)
	assert.equal(up("note").clock, quiet.clock)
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
	// **a picture is a drawer of its own since slice C** (§7.3): the picture rung
	// the planner renders, never the 500px poster a tile wears
	const picture = shown_of(request_of(play("phone", at, "raster")), { kind: "raster" })
	assert.equal(picture.mode, "image")
	assert.equal(picture.item.key, "image:babab_dabab")
	assert.match(picture.item.cover, /max=2000_2/, "the full-bleed rung, not the tile's")
	// a kind this stage has no drawer for is the same answer as an unknown:
	// words, no element
	const page = shown_of(request_of(play("phone", at, "document")), { kind: "document" })
	assert.equal(page.mode, "unknown")
	assert.match(page.item.said, /document/)
})

/** **The presentation is a field of the echo, never a second session**
 * (`docs/vidni.md` §7.3): it rides the stage row as `{record, kind, at, until?}`
 * and leaves the bed's own `session`/`index`/clock alone, in and out. */
test("a presentation rides the echo and is not a session change", () => {
	const up = {
		at,
		position: 161,
		duration: 252,
		playing: true,
		session: "album:k",
		index: 1,
		present: { record: "babab_daccc", kind: "note", at },
	}
	const row = stage_of(up)
	assert.deepEqual(row.present, { record: "babab_daccc", kind: "note", at, until: 0 })
	assert.equal(row.session, "album:k")
	assert.equal(row.index, 1)
	assert.equal(row.position, 161)
	assert.equal(row.playing, true)

	// **a reel's clock is on the wire** (§7.3): a reel's item says when it ends by
	// itself, and a cast (`until: 0`) says only a hand ends it
	const held = stage_of({ ...up, present: { record: "babab_daccc", kind: "raster", at, until: at + 8000 } })
	assert.equal(held.present.until - held.present.at, 8000)

	// a stage row with nothing over it says so, and a torn one is nothing at all
	assert.equal(stage_of({ ...up, present: null }).present, null)
	assert.equal(stage_of({ ...up, present: { kind: "note", at } }).present, null, "a presentation names a record")

	// …and the screen writes it back exactly as it read it
	const written = stage_row({
		at,
		position: 161,
		duration: 252,
		playing: true,
		session: "album:k",
		index: 1,
		present: { record: "babab_daccc", kind: "note", at, until: 0 },
	})
	assert.deepEqual(written.present, { record: "babab_daccc", kind: "note", at })
})

/** **`Dismiss` exists only when it has something to take down** (the owner,
 *  2026-11-25: *dismiss button doesn't work*) — a `dismiss` with nothing up is
 *  obeyed by `screens.js::end_presentation` answering `false` at its first line,
 *  which is a press that does nothing and says nothing. And a **pin is not a
 *  cast** (§7.5): the screen's home stays, so a presentation that *is* the home
 *  is not dismissable either — that is the press a photo frame would have worn
 *  all day. */
test("a dismiss is offered only when something is up that a hand can take down", () => {
	const nothing = stage_row({ at, position: 0, duration: 0, playing: false })
	assert.equal(dismissable_of(nothing), false, "nothing is up")
	assert.equal(dismissable_of(null), false, "no echo, no press")

	const note = { ...nothing, playing: true, present: { record: "babab_daccc", kind: "note", at } }
	assert.equal(dismissable_of(note), true, "a note over the gear is the hand's to take down")
	// the same note over a *pinned* screen: the pin is what it goes back to
	assert.equal(
		dismissable_of({ ...note, home: { record: "babab_daccc", kind: "note" } }),
		false,
		"a presentation that is the screen's home is not a cast",
	)
	// a different pin, with a note cast over it: the note is the hand's
	assert.equal(
		dismissable_of({ ...note, home: { record: "babab_dabab", kind: "raster" } }),
		true,
		"a cast over a pin is still a cast",
	)

	// a pinned *reel*: its items are the home while the echo's session is that pin
	const pin = { id: "reel:k", kind: "reel", key: "", title: "the wall", items: [{ id: "babab_daccc", title: "one" }], index: 0 }
	const reeled = { ...note, session: "reel:k", home: { session: pin } }
	assert.equal(dismissable_of(reeled), false, "the pin's own item is the home")
	assert.equal(
		dismissable_of({ ...reeled, session: "album:other" }),
		true,
		"a cast session's item is a cast, even with a reel pinned",
	)
})

/** **C's two verbs ask for the right act** (§7.3): a `present` names the record
 * it shows and a `dismiss` names nothing; a `present` with no target is no cue
 * at all, which is what the closed verb list is for. */
test("present and dismiss ask for a presentation, and nothing else", () => {
	const show = request_of(cast("present", { from: "phone", at, present: "babab_daccc", kind: "note" }))
	assert.deepEqual(show, { action: "present", record: "babab_daccc", kind: "note" })
	assert.deepEqual(request_of(cast("present", { from: "phone", at })), { action: "none" })
	assert.deepEqual(request_of(cast("dismiss", { from: "phone", at })), { action: "dismiss", record: "" })
	assert.deepEqual(request_of(cast("dismiss", { from: "phone", at, present: "babab_daccc" })), {
		action: "dismiss",
		record: "babab_daccc",
	})
})

/** **§7.10's `pose` is a closed word of its own** (`docs/vidni.md` §7.10): the
 *  row carries the word the device should become, the three pose words are the
 *  whole vocabulary, and anything else asks nothing. The device writes its own
 *  word when it hears it — the hand only asks — so the cell counts the turn. */
test("a pose cue carries a pose word, and the device turns once when it hears it", () => {
	assert.deepEqual(POSE_WORDS, ["auto", "screen", "hand"])
	const said = cast("pose", { from: "phone", at, pose: "hand" })
	assert.deepEqual(row_of(said), { verb: "pose", record: "", kind: "", at, from: "phone", pose: "hand" })
	assert.deepEqual(request_of(said), { action: "pose", pose: "hand" })
	assert.equal(pose_word_of(said), "hand")
	// the closed vocabulary: no word, a word this tree does not have, a control's
	// own name — none of them is a pose
	for (const bad of ["", "square", "SCREEN", "hand ", undefined]) {
		const row = cast("pose", { from: "phone", at, pose: bad })
		assert.equal(pose_word_of(row), null, `'${bad}' is no pose word`)
		assert.deepEqual(request_of(row), { action: "none" })
	}
	// the row does not need a record or a kind to mean what it means
	assert.equal(pose_word_of({ verb: "pose", at, from: "phone", pose: "screen" }), "screen")
})

test("hearing a pose:hand cue calls the pose turn exactly once", async () => {
	const words = []
	const turn = async (word) => {
		words.push(word)
		return word
	}
	const row = cast("pose", { from: "phone", at, pose: "hand" })
	assert.equal(await obey_pose(row, turn), "hand")
	assert.deepEqual(words, ["hand"], "one cue, one write of the device's own word")
	// a row that is not a pose asks for no turn at all
	assert.equal(await obey_pose(cast("play", { from: "phone", at, record: "r" }), turn), "")
	assert.deepEqual(words, ["hand"], "a play is not this device's pose")
	assert.equal(await obey_pose(cast("pose", { from: "phone", at, pose: "square" }), turn), "")
	assert.deepEqual(words, ["hand"], "a word this tree does not have is not a turn")
})

/** **An intent is obeyed at most once** (`docs/vidni.md` §7.2, §6): the screen
 *  holds the `(at, from)` of the last cue it executed, and the same row coming
 *  back — a resubscribed read, a focus/visibility re-read, a reconnecting
 *  socket, a duplicate ping — is an update to state, never a second act. This
 *  is the guard that makes a focus re-read safe: without it, coming back to a
 *  GTK window replayed the last `skip`. */
test("a redelivered cue is never a second act", () => {
	const skip = cast("skip", { from: "phone", at })
	const seen = { at: skip.at, from: skip.from }
	assert.equal(obeyed(seen, skip), true, "the same row again is already obeyed")
	// the row the screen reads off the wire, not the one it wrote
	assert.equal(obeyed(seen, row_of(JSON.stringify(skip))), true)
	assert.equal(obeyed({ at: 0, from: "" }, skip), false, "the first row is obeyed")
	assert.equal(obeyed(seen, cast("skip", { from: "phone", at: at + 1 })), false, "a later act is new")
	assert.equal(obeyed(seen, cast("pause", { from: "phone", at: at - 1 })), true, "an older row cannot act")
	// another hand in the same millisecond is the later row by the wire's own tie-break
	assert.equal(obeyed(seen, cast("skip", { from: "tablet", at })), false)
})

/** **What a request asks the echo to say** — one shape per bar verb, and a
 *  presentation (or a refusal) is not one. */
test("a request's wish is the echo's fields, per verb", () => {
	assert.deepEqual(want_of("load", { at, from: "phone", session: "s1", index: 2, title: "Boys" }), {
		verb: "load",
		at,
		from: "phone",
		session: "s1",
		index: 2,
		title: "Boys",
	})
	assert.deepEqual(want_of("skip", { at, from: "phone", session: "s1", index: 3 }), {
		verb: "skip",
		at,
		from: "phone",
		session: "s1",
		index: 3,
		title: "",
	})
	assert.deepEqual(want_of("pause", { at, from: "phone" }), { verb: "pause", at, from: "phone", playing: false })
	assert.deepEqual(want_of("seek", { at, from: "phone", position: 12 }), {
		verb: "seek",
		at,
		from: "phone",
		position: 12,
	})
	assert.deepEqual(want_of("stop", { at, from: "phone" }), { verb: "stop", at, from: "phone", session: "" })
	assert.equal(want_of("present", { at, from: "phone" }), null, "the stage channel asks nothing of the bar")
})

/** **A stale echo is dropped, not obeyed** — the one thing a focus re-read can
 *  hand back is an old row, and it must never confirm a request it predates.
 *  A row *newer* than the request that ignores it is the screen's answer, so
 *  the request ends there rather than pending forever. */
test("an out-of-order echo neither confirms a request nor strands it", () => {
	const want = want_of("load", { at, from: "phone", session: "s2", index: 1, title: "Boys" })
	// the echo that reflects it — a ping applied the row, with no tick in sight
	const landed = stage_row({ at: at + 40, session: "s2", index: 1, position: 0, duration: 200, playing: true })
	assert.equal(reflects(want, landed), true)
	assert.equal(pending_of(want, landed), null, "the echo answered the request")

	// the old row, redelivered by a focus re-read (older than the request)
	const stale = stage_row({ at: at - 4000, session: "s1", index: 4, position: 90, duration: 200, playing: true })
	assert.equal(reflects(want, stale), false)
	assert.deepEqual(pending_of(want, stale), want, "a stale echo is not evidence either way")

	// a *newer* row that is not what was asked: lost or superseded, and the bar
	// must not keep it pending
	const other = stage_row({ at: at + 900, session: "s3", index: 0, position: 0, duration: 200, playing: true })
	assert.equal(pending_of(want, other), null)

	// no echo at all still means "in flight"
	assert.deepEqual(pending_of(want, null), want)
	assert.equal(pending_of(null, stale), null, "nothing asked, nothing pending")
})

/** **A request is drawn beside the echo, never instead of it** (`docs/vidni.md`
 *  §7.2's bar): the strip keeps the screen's item until the echo reflects the
 *  hand's request — the person sees *the screen's truth* with the request
 *  visibly on its way. */test("the bar keeps the echoed item while a request is in flight", () => {
	const session = { id: "s1", kind: "album", key: "k", title: "The Fame", items: [{ id: "a", title: "Alejandro" }, { id: "b", title: "Boys Boys Boys" }] }
	const echoed = stage_row({ at: at - 10, session: "s1", index: 0, position: 30, duration: 200, playing: true })
	const before = strip_of("tv", echoed, { session })
	assert.equal(before.title, "Alejandro")
	assert.equal(before.place, "1 of 2")
	// the hand taps track 2: the request is in flight, the echo is still track 1
	const want = want_of("load", { at, from: "phone", session: "s1", index: 1, title: "Boys Boys Boys" })
	assert.deepEqual(pending_of(want, { ...echoed, at: at - 10 }), want)
	// …and the echo that reflects it is the bar's new item
	const after = strip_of("tv", stage_row({ at: at + 20, session: "s1", index: 1, position: 0, duration: 200, playing: true }), { session })
	assert.equal(after.title, "Boys Boys Boys")
	assert.equal(after.place, "2 of 2")
	assert.equal(pending_of(want, stage_row({ at: at + 20, session: "s1", index: 1, position: 0, duration: 200, playing: true })), null)
})

/** **A screen's home is the gear, or a pin** (`docs/vidni.md` §7.5): one record
 *  (a fridge tablet on a shopping list, a frame on one picture) or a session (a
 *  photo frame on a reel). Three shapes on the wire, one phrase a hand reads, and
 *  one identity for "the same home". */
test("a home is the gear, a record or a reel — and a hand reads it in one phrase", () => {
	const note = { record: "babab_danot", kind: NOTE, title: "Shopping list" }
	const reel = { id: "reel:the-wall", kind: "reel", key: "reel:the-wall", title: "The wall", items: [{ id: "a" }, { id: "b" }], index: 0 }

	assert.equal(home_of(undefined), "gear", "a row with no home is a screen on its gear")
	assert.equal(home_of("gear"), "gear")
	assert.deepEqual(home_of(note), note, "a pin to one record is the record, its kind and its words")
	assert.deepEqual(home_of({ session: reel }), { session: reel }, "a pin to a reel is §7.2's own session")
	// a home this build cannot read is **the gear**: a hand must not offer a
	// release to a pin that is not there
	assert.equal(home_of({ record: "" }), "gear")
	assert.equal(home_of({ kind: "note" }), "gear")
	assert.equal(home_of({ session: { id: "s", items: [] } }), "gear", "a session with no items is no reel")
	assert.equal(home_of(7), "gear")

	assert.equal(home_said_of("gear"), "home: the gear")
	assert.equal(home_said_of(note), "home: Shopping list")
	assert.equal(home_said_of({ session: reel }), "home: The wall")
	assert.equal(home_said_of({ record: "babab_danot" }), "home: babab_danot", "no words is the record's id")

	assert.equal(home_key_of("gear"), "gear")
	assert.equal(home_key_of(note), "record:babab_danot")
	assert.equal(home_key_of({ session: reel }), "session:reel:the-wall")
	assert.equal(
		home_key_of({ ...note, title: "Groceries" }),
		home_key_of(note),
		"the same home under another title is the same home",
	)
})

/** **The echo carries the home, and the strip says it** — where a released screen
 *  lands is read off the row the *screen* wrote, never off the hand's hope. */
test("the stage echoes the home, and the strip says where a release lands", () => {
	const pin = { record: "babab_danot", kind: NOTE, title: "Shopping list" }
	const row = stage_of(
		JSON.parse(
			JSON.stringify(
				stage_row({ at, home: pin, session: "s1", index: 1, position: 10, duration: 200, playing: true }),
			),
		),
	)
	assert.deepEqual(row.home, pin, "the row round-trips through JSON with the pin on it")
	assert.equal(strip_of("fridge", row).home_said, "home: Shopping list")
	assert.equal(strip_of("fridge", row).home.record, "babab_danot")
	// a screen on its gear says so, and an old row with no home is one
	assert.equal(strip_of("fridge", stage_of(stage_row({ at, playing: false }))).home_said, "home: the gear")
	assert.equal(stage_of({ at, playing: true, home: { record: "" } }).home, "gear")
})

/** **`pin` and `release` are the wire's own verbs** (`docs/vidni.md` §7.5, §7.7
 *  D) — a pin carries the home it sets and is an act a screen obeys; a release
 *  carries nothing and asks for the home the screen has. Both are in the closed
 *  list `db/cue.rs::VERBS` refuses, and neither is a `refused`. */
test("pin and release are closed verbs, and a pin carries its home", () => {
	assert.ok(VERBS.includes("pin") && VERBS.includes("release"), `the verbs are [${VERBS.join(" | ")}]`)

	const pin = cast("pin", {
		from: "phone",
		at,
		home: { record: "babab_danot", kind: NOTE, title: "Shopping list" },
	})
	const asked = request_of(pin)
	assert.equal(asked.action, "pin")
	assert.equal(asked.home.record, "babab_danot")
	// a row that names no home pins nothing
	assert.equal(request_of(cast("pin", { from: "phone", at })).action, "none")

	const release = cast("release", { from: "phone", at: at + 1 })
	assert.equal(request_of(release).action, "release", "a release asks for the home it has")
	// **a release asks the bar nothing** (§7.5): what it changes is the stage, and
	// the echo's own `home` line is the answer
	assert.equal(want_of("release", { at, from: "phone" }), null)

	// a pin's wish is the home, and the echo that carries it is the answer
	const wish = want_of("pin", { at, from: "phone", home: { record: "babab_danot", kind: NOTE } })
	assert.equal(wish.verb, "pin")
	assert.equal(wish.home.record, "babab_danot")
	assert.equal(reflects(wish, stage_row({ at: at + 40, home: { record: "babab_danot", title: "Groceries" }, playing: false })), true)
	assert.equal(reflects(wish, stage_row({ at: at + 40, home: "gear", playing: false })), false)
	assert.equal(pending_of(wish, stage_row({ at: at + 40, home: { record: "babab_danot" }, playing: false })), null)
})

/** **Authority is the hand that wrote the last intent — and it expires**
 *  (`docs/vidni.md` §7.4): 30 minutes with no intent and any hand may take the
 *  screen *without a fight*, which is the loser's sentence not being said. No
 *  sleeping: the edge is an `at` far enough back. */
test("authority is the last hand, and it expires after thirty minutes", () => {
	assert.equal(AUTHORITY_MS, 30 * 60_000, "thirty minutes, in ms")

	const row = cast("skip", { from: "phone", at })
	const fresh = holder_of(row, at + AUTHORITY_MS - 1)
	assert.deepEqual(fresh, { from: "phone", at, live: true, until: at + AUTHORITY_MS })
	// the edge itself: at exactly thirty minutes the hold is over
	assert.equal(holder_of(row, at + AUTHORITY_MS).live, false)
	assert.equal(holder_of(row, at + 3 * AUTHORITY_MS).live, false)

	assert.equal(contested({ at }, at + 1_000), true)
	assert.equal(contested({ at }, at + AUTHORITY_MS), false)
	assert.equal(contested(null, at), false, "a hand that never wrote holds nothing")
	assert.equal(contested({ at: 0 }, at), false)

	// a screen's own answer is not a hand holding the screen (§2, §7.4)
	assert.equal(holder_of(cast("refused", { from: "tv", at }), at), null)
	assert.equal(holder_of(null, at), null)
	assert.equal(holder_of({ verb: "nonsense", at, from: "phone" }, at), null)
})

test("a cue older than two minutes is not a cue, and the edge is exact", () => {
	assert.equal(CUE_STALE_MS, 2 * 60_000, "two minutes, in ms — the box's own number")
	const row = play("phone", at)
	assert.equal(stale(row, at), false, "the instant it was said, a cue is a cue")
	assert.equal(stale(row, at + CUE_STALE_MS - 1), false, "one millisecond short of two minutes it is still one")
	assert.equal(stale(row, at + CUE_STALE_MS), true, "at exactly two minutes it is stale")
	assert.equal(stale(row, at + 10 * CUE_STALE_MS), true, "a ten-minute-old cast is no cast")
	// a row whose clock is ahead of the page's is skew, never age
	assert.equal(stale(row, at - 60_000), false)
	// a row with no clock is no cue at all (`row_of` refuses it first), and this
	// rule will not turn it into one
	assert.equal(stale({}, at), false)
	assert.equal(stale(null, at), false)

	// the default clock is now: a hand's row from ten minutes ago is stale tonight
	assert.equal(stale(play("phone", Date.now() - 10 * 60_000)), true)
	// …and a screen's session/position fields change nothing about the judgement
	const loaded = cast("load", { from: "phone", at: at - CUE_STALE_MS, session: { id: "s", kind: "album", key: "", title: "", items: [], index: 0 } })
	assert.equal(stale(loaded, at), true)
})

test("an error is a closed word, and a hand reads it as a sentence", () => {
	assert.deepEqual(ERRORS, ["media", "unknown"], "two words, and they are `sound.js`'s and `media.js`'s")
	assert.equal(error_said_of(""), "", "a screen with nothing wrong says nothing")
	assert.equal(error_said_of(null), "")
	assert.match(error_said_of("unknown"), /^won't play: the box has no such record$/)
	assert.match(error_said_of("media"), /^won't play: the element refused it$/)
	// a word outside the set is not a stack in a strip: it is still one sentence
	assert.match(error_said_of("TypeError: x is not a function"), /^won't play: the screen could not play it$/)

	// the echo carries the word, and only a word from the set
	assert.equal(stage_row({ error: "unknown" }).error, "unknown")
	assert.equal(stage_row({ error: "TypeError: x" }).error, undefined, "the writer refuses what the box would")
	assert.equal(stage_row().error, undefined, "the ordinary screen has none")
	assert.equal(stage_of(JSON.stringify({ ...echo(), error: "media" })).error, "media")

	// the strip draws it beside what is over the bed, and it survives the fade
	const said = strip_of("tv", { ...echo(at, 0, false), home: "gear", error: "unknown" })
	assert.equal(said.error, "unknown")
	assert.equal(said.error_said, "won't play: the box has no such record")
	assert.equal(strip_of("tv", echo()).error_said, "", "a screen that plays says nothing about it")
})
