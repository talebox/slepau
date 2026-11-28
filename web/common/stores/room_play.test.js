/**
 * **The room, playing** (`docs/vidni.md` §7.1–§7.3, §7.9) — a fake box, the two
 * real halves of the screen store, and a list walked from a cast to the end of
 * its last track. No socket, no port, no timer outliving the test.
 *
 * One script, because a room is one: the device draws what the row names and
 * echoes its own clock, the element reaching its end moves the list on by
 * itself, a hand's press reaches the screen as an **act** (never a verb), and
 * the bar a hand reads is the screen's row — never the palm's own sound.
 *
 * **One process, one element** (`./room.js`'s note): the hand's own palm and the
 * screen's bed are `@stores/sound`'s one element here, so `attach`'s silence (it
 * pauses *the palm*) pauses the screen's sound too — until the next row the
 * device obeys. The presses below are that row, which is why the pauses and
 * plays are asserted on the element as well as on the row — and why they reach
 * the screen at all: a press goes to the *screen* only while the bar is the
 * screen's (`bar.remote`), which is the claim's reading.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { HAND, SCREEN, room } from "./room.js"
import { sound } from "./sound.js"

const ITEMS = [
	{ id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 },
	{ id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 120 },
]

const FACTS = {
	kama_tulip: { kind: "audio", name: "Kama" },
	sopa_lirun: { kind: "audio", name: "Sopa" },
	katu_rup: { kind: "raster", name: "Katu" },
	babab_dafilm: { kind: "video", name: "A film" },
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

test("a list plays, a track's end moves it on, and a hand presses the screen", async (t) => {
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()

	// **a cast is a `load` act** (`cue.js::act_of`): the hand names the list and
	// the item, and the device draws it — the row is the room, not a verb.
	r.play_list(SESSION)
	await r.flush()
	assert.equal(get(sound).id, "kama_tulip", "the bed's element holds the item the row names")
	assert.equal(get(sound).playing, true)
	assert.equal(bed_of(r).kind, "playlist")
	assert.equal(bed_of(r).source, "playlist:ruben/p1")
	assert.equal(bed_of(r).index, 0)
	assert.equal(bed_of(r).playing, true)
	assert.equal(get(r.screen.showing$).track.id, "kama_tulip", "the stage draws the item, not the index")

	// **the device's own clock is the element's** (§7.1): a length and a second
	// are said as one sample, and the page — not the box — carries the clock.
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	assert.equal(bed_of(r).position, 30)
	assert.equal(bed_of(r).duration, 190)
	assert.ok(bed_of(r).sampled_at > 0, "a sample says when it was read")
	assert.equal(r.box.row(SCREEN).by, SCREEN, "the page that holds the element is the row's author")

	// **a track that plays out moves the list on** (§7.9) — the device's act, not
	// a hand's: the list follows itself, and the new body starts at its own zero.
	el.end()
	await r.flush()
	assert.equal(bed_of(r).index, 1, "the screen advanced itself")
	assert.equal(bed_of(r).position, 0, "a new body starts at its own zero")
	assert.equal(bed_of(r).playing, true)
	assert.equal(r.box.row(SCREEN).by, SCREEN, "the skip is the device's own act")
	assert.equal(get(sound).id, "sopa_lirun", "and the element is on the new body")
	assert.equal(get(sound).playing, true)
	assert.ok(
		r.box.accepted.some((one) => one.device === SCREEN && one.act.bed?.index === 1),
		"a `skip` naming the index, written as an act",
	)

	// **attaching reads the screen** (§7.2): the bar is the screen's from the
	// first answer the box gives the claim — not from a press that would splice a
	// `device` into the one row the reading exists for (`hand.js::open_claim`).
	await r.as_hand(() => r.hand.attach(SCREEN))
	assert.equal(r.attached(), SCREEN, "the hand is on the screen at once")
	assert.equal(r.bar().pose, "landing", "and has nothing to draw a bar from yet")
	await r.flush()
	assert.equal(r.bar().pose, "bar", "the claim's own row is the bar's, with no press in between")
	assert.equal(get(r.hand.remote$).device, SCREEN)
	assert.equal(r.bar().id, "sopa_lirun", "the bar names the body the room moved to")
	assert.equal(r.bar().index, 1)
	assert.equal(r.bar().playing, true)

	// **a hand pauses, and the element is what pauses** (§7.1's one-clock pass:
	// the hand owns intent, the device owns the clock)
	await r.hand_press(() => r.hand.bar_toggle())
	await r.flush()
	assert.equal(bed_of(r).playing, false)
	assert.equal(get(sound).playing, false)
	assert.equal(r.bar().playing, false)
	await r.hand_press(() => r.hand.bar_toggle())
	await r.flush()
	assert.equal(bed_of(r).playing, true)
	assert.equal(get(sound).playing, true)

	// **a hand's seek is an intent and the device's echo is the sample**: the row
	// names the second with no anchor until the element is there, and then the
	// page re-anchors it (`screen.js::draw_bed`'s own echo)
	await r.hand_press(() => r.hand.bar_seek(90))
	await r.flush()
	assert.equal(get(sound).position, 90, "the element followed the hand's second")
	assert.equal(bed_of(r).position, 90)
	assert.ok(bed_of(r).sampled_at > 0, "and the page's own sample anchors it")

	// **the last track's end is the end of the list** (§7.3): the bed group is
	// emptied by name — nothing is paused at its end, nothing replays.
	el.duration = 120
	el.fire("loadedmetadata")
	el.end()
	await r.flush()
	assert.equal(bed_of(r).source, "", "the list is gone from the bed")
	assert.equal(bed_of(r).record, "")
	assert.equal(get(sound).id, "", "and the element let the body go")
	assert.equal(get(sound).playing, false)
})

test("a new bed plays under what is on top, and never takes the screen", async (t) => {
	// **The owner's ask** (2026-11-28): *"make the screen not change the view to
	// the music when setting a new bed and instead keep showing the cast (what's on
	// top)"*. A bed-setting act names the `bed` group and **no `show`** — the client
	// stopped sending `show: null` (`cue.js::act_of`), and the screen stopped taking
	// its own drawing down when the bed's body changed (`screen.js::bed_start`). A
	// picture is the case that was wrong: `load` cleared the show on the wire and the
	// screen cleared its own drawing for either verb, while only a film was exempt
	// by its own rule (§7.3).
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list(SESSION)
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 30
	el.fire("timeupdate")
	await r.flush()
	// **a picture is cast over the bed**: a raster record is the presentation
	// channel (§7.3), drawn full-bleed while the music keeps playing under it
	await r.hand_press(() => r.hand.cast(SCREEN, "present", { record: "katu_rup", kind: "raster" }))
	await r.flush()
	assert.equal(r.box.row(SCREEN).show.record, "katu_rup", "the row says a picture is up")
	assert.equal(get(r.screen.showing$).show.mode, "image", "and the screen draws it")
	assert.equal(get(sound).playing, true, "with the bed still playing under it")

	// **a song set to the bed is the bed's act alone**: the picture stands, and the
	// bed's body and clock move under it
	await r.hand_press(() => r.hand.cast(SCREEN, "play", { record: "sopa_lirun", kind: "audio" }))
	await r.flush()
	assert.equal(bed_of(r).record, "sopa_lirun", "the bed is the song")
	assert.equal(get(sound).id, "sopa_lirun", "and the element plays it")
	assert.equal(r.box.row(SCREEN).show.record, "katu_rup", "the row still holds the picture")
	assert.equal(get(r.screen.showing$).show?.record, "katu_rup", "so the screen still draws it")
	assert.equal(get(r.screen.showing$).show?.mode, "image")
	assert.equal(get(sound).playing, true, "the song plays under it — the picture is not a film")

	// …and a **list** to the bed is the same law
	await r.hand_press(() => r.hand.cast(SCREEN, "load", { session: { ...SESSION, index: 1 } }))
	await r.flush()
	assert.equal(bed_of(r).source, "playlist:ruben/p1", "the list took the bed")
	assert.equal(bed_of(r).index, 1)
	assert.equal(get(sound).id, "sopa_lirun")
	assert.equal(r.box.row(SCREEN).show.record, "katu_rup", "and the picture is still the screen's")
	assert.equal(get(r.screen.showing$).show?.record, "katu_rup")

	// **the strip a hand attached to this screen reads** (§7.2, §7.3, §12): the
	// **song** is loud — its name, its clock, its place, its transport, because the
	// pause acts on it — and the picture is the faint line, shown and said, never
	// named: its own sleeve and `a picture over the music`, plus the one `✕` a
	// hand may take it down with. This is the state the owner's screenshot came
	// from, made honest (§12.0, §12.4.2).
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	assert.equal(r.bar().id, "sopa_lirun", "the bar names the song the transport acts on")
	// **the faint channel's kind is the presentation's** (the echo's bed item carries
	// no kind in this fake; the picture's is what a sleeve is drawn of)
	assert.equal(r.bar().faint.kind, "raster")
	assert.equal(r.bar().transport, true, "the transport is the song's")
	assert.equal(r.bar().playing, true)
	assert.equal(r.bar().place, "2 of 2", "with the bed's own place under it")
	assert.equal(r.bar().faint.said, "a picture over the music", "the picture is said, never named")
	assert.match(r.bar().cover, /katu_rup/, "and the sleeve is the picture's while it stands")
	assert.equal(r.bar().faint.act, "Take the picture down", "one act, where a dismiss can act")
})

test("the rest of the stage's states are what they were: a still over a cleared bed, a film over a bed, and the gear", async (t) => {
	// **The other direction of the same cell** (§7.3): the change above must not
	// move anything else. A still or a film that is up **stays** when the bed is
	// emptied under it; a film is exclusive, so a bed item arriving under one
	// changes the bed and never the screen; and a room with nothing cast is the
	// gear, drawing neither channel.
	const r = room({
		facts: FACTS,
		// a list of its own (`./lists.js` keeps a resolved list per key for the
		// process, so another cell's list is another key)
		playlists: [{ id: "ruben/p2", name: "One song", tracks: [ITEMS[0].id] }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/p2", title: "One song", items: [ITEMS[0]], index: 0 })
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	await r.flush()
	await r.hand_press(() => r.hand.cast(SCREEN, "present", { record: "katu_rup", kind: "raster" }))
	await r.flush()
	assert.equal(get(r.screen.showing$).show.mode, "image", "a still is up over the bed")

	// **the list plays out** — its last item's end empties the bed by name
	// (`act_of`'s `clear`), which names no `show`: the still stands over a bed that
	// is simply gone, and the bar has no transport to draw (a still is words)
	el.end()
	await r.flush()
	assert.equal(bed_of(r).source, "", "the bed is emptied")
	assert.equal(r.box.row(SCREEN).show.record, "katu_rup", "and the still is still up")
	assert.equal(get(r.screen.showing$).show?.record, "katu_rup")
	assert.equal(get(r.screen.showing$).bed, null, "with nothing under it")

	// **a film is exclusive**: a bed item arriving under one changes the bed and
	// never the screen, and the music stays paused while the film is up
	await r.hand_press(() => r.hand.cast(SCREEN, "present", { record: "babab_dafilm", kind: "video" }))
	await r.flush()
	assert.equal(get(r.screen.showing$).show.mode, "video", "the film took the screen")
	await r.hand_press(() => r.hand.cast(SCREEN, "play", { record: "kama_tulip", kind: "audio" }))
	await r.flush()
	assert.equal(bed_of(r).record, "kama_tulip", "the bed changed under the film")
	assert.equal(r.box.row(SCREEN).show.record, "babab_dafilm", "and the film is still the screen's")
	assert.equal(get(r.screen.showing$).show.mode, "video")
	assert.equal(get(sound).playing, false, "a film holds the bed's element down")

	// **a stop empties both channels** — the whole room goes, and the screen draws
	// neither: what `showing$` holds is the **floor** and nothing over it — the
	// gear is the idle channel's empty value (`vidni.js::next_layers`, §7.5)
	await r.hand_press(() => r.hand.cast(SCREEN, "stop"))
	await r.flush()
	assert.equal(r.box.row(SCREEN).show, null, "the show is taken down by name")
	assert.equal(bed_of(r).record, "")
	const stage = get(r.screen.showing$)
	assert.equal(stage.bed, null, "no bed")
	assert.equal(stage.show, null, "nothing up")
	// the gear is the idle layer's **empty value**, and the layer carries its own
	// key (`home_key_of`, `"gear"` when nothing is pinned) so a pin that does not
	// move is not a redraw (§7.5)
	assert.deepEqual(stage.idle, { mode: "gear", key: "gear" }, "the floor is the gear: nothing is pinned")
	assert.equal(stage.home, "gear", "…and the stage reads the same fact")
})

test("a press that starts a clock anchors it at the press, and the echo does not move it", async (t) => {
	// **The owner's recording, frame by frame** (2026-11-30): pressing play on a
	// paused screen flipped the glyph in one frame, and the bar's clock read `0:28`
	// for two frames before snapping back to `0:23` — a projected start
	// extrapolating from the *paused* row's stale sample. The rule (`docs/vidni.md`
	// §7.1): a press that starts a clock anchors it at the press; the box's echo
	// then lands on the same number.
	const r = room({
		facts: FACTS,
		playlists: [{ id: "ruben/p9", name: "Kitchen list", tracks: ITEMS.map((one) => one.id) }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list({ ...SESSION, key: "playlist:ruben/p9" })
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 23
	el.fire("timeupdate")
	await r.flush()
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	// the screen plays at 23, and a hand pauses it: the element stops where it is
	// and the echo says where that was
	await r.hand_press(() => r.hand.bar_toggle())
	await r.flush()
	assert.equal(r.bar().playing, false)
	assert.ok(Math.abs(r.bar().position - 23) < 0.1, "the pause froze on the element's second")
	// **the page's clock runs five seconds past the pause** — the row is now as old
	// as the paused interval, and a start drawn from that sample would jump by it
	t.mock.timers.enable({ apis: ["Date"], now: Date.now() })
	t.mock.timers.tick(5_000)
	await r.hand_press(() => r.hand.bar_toggle())
	// **the glyph flips with the press, and the number is the second the bar was
	// showing** — not position + (now − the pause) = 28
	assert.equal(r.bar().playing, true, "the glyph flips in one frame")
	assert.equal(r.bar().position, 23, "the clock starts at the second the bar drew")
	// the box's echo (the element resumed at 23) lands on the same number, so
	// nothing jumps in either direction
	await r.flush()
	assert.equal(r.bar().playing, true)
	assert.ok(Math.abs(r.bar().position - 23) < 0.1, "the echo does not move the number")
})

test("a detached hand is its own element: no row, no projection", async (t) => {
	// **The other direction** (§7.2): the projection is a *claimed* reading's, so a
	// hand with no screen keeps its own element — the bar's clock is `@stores/sound`'s,
	// and a press of its transport writes no act at any screen.
	const r = room({ facts: FACTS })
	t.after(() => r.close())
	await r.flush()
	assert.equal(r.attached(), null, "this hand is on no screen")
	assert.equal(r.claimed(), null, "no reading, so no projection to draw")
	sound.set({ id: "kama_tulip", src: "/kurji/kurji/kama_tulip", kind: "audio", title: "Kama", playing: false, position: 7, duration: 190 })
	await r.flush()
	assert.equal(r.bar().remote, false, "no screen is this hand's bar")
	assert.equal(r.bar().position, 7, "the bar is the palm's own clock")
	assert.equal(r.bar().playing, false)
	const wrote = r.box.accepted.filter((one) => one.act.by === HAND).length
	await r.hand_press(() => r.hand.bar_toggle())
	await r.flush()
	assert.equal(get(sound).playing, true, "the palm's element is the one that moved")
	assert.equal(r.attached(), null, "…and no screen was attached by it")
	assert.equal(r.box.accepted.filter((one) => one.act.by === HAND).length, wrote, "a detached press writes no act")
})
