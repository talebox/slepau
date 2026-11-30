/**
 * **Attaching, and letting go** (`docs/vidni.md` §7.1, §7.2, §7.4) — the hand's
 * half over a box it reads one screen from, and the two states a bar must not
 * confuse: *waiting for the screen…* (a claim whose read has not been answered
 * yet) and the bar itself (the row the box holds, with no press in between).
 *
 * The bug this pins: a claim drew `landing` for a screen it was attached to and
 * reading fine, because the one row its reading exists for was folded away as
 * "not a screen" (`cue.js::drawn_rows` is a *roster* fold, and a `stage/{device}`
 * answer names no device of its own). It was invisible in the common flow — a
 * hand usually presses something right after attaching, and a press's answer is
 * spliced with its device — so only the attach-then-read path showed it.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { SCREEN, room } from "./room.js"
import * as hand from "./hand.js"
import { item_of, queue$, route_music, track_of } from "./queue.js"
import { screen_door } from "./screen_door.js"
import { pause as sound_pause, play as sound_play, sound, stop as sound_stop } from "./sound.js"
import { session_of } from "../../apps/talebox/session.js"


const ITEM = { id: "kama_tulip", title: "Kama", artist: "Ana", duration: 190 }
const SOPA = { id: "sopa_lirun", title: "Sopa", artist: "Ana", duration: 200 }

test("a claim reads the screen it is on, and a quiet screen is not a screen a hand is on", async (t) => {
	const r = room({
		facts: { kama_tulip: { kind: "audio", name: "Kama" } },
		playlists: [{ id: "ruben/p1", name: "Kitchen list", tracks: [ITEM.id] }],
	})
	t.after(() => r.close())
	const el = r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/p1", title: "Kitchen list", items: [ITEM], index: 0 })
	await r.flush()
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 187
	el.fire("timeupdate")
	await r.flush()

	// **a detached hand reads its own palm** (§7.1): nothing of the screen's
	const before = r.box.accepted.length
	assert.equal(r.bar().pose, "own")
	assert.equal(get(r.hand.remote$), null)

	await r.as_hand(() => r.hand.attach(SCREEN))
	assert.equal(r.attached(), SCREEN, "the hand is on the screen at once")
	assert.equal(r.bar().pose, "landing", "and has nothing to draw a bar from yet")
	assert.equal(get(r.hand.remote$), null)

	// **the box answers the claim's read** — and that is the whole of it: no
	// press, no act, nothing spliced in by a write.
	await r.flush()
	assert.equal(r.bar().pose, "bar", "the reading landed, so the bar is the screen's")
	assert.equal(get(r.hand.remote$).device, SCREEN)
	assert.equal(get(r.hand.remote$).id, "kama_tulip")
	assert.ok(get(r.hand.remote$).position >= 187, "the row's own second, extrapolated on this page")
	assert.equal(r.claimed().quiet, false)
	assert.equal(r.claimed().stage.bed.playing, true)
	assert.equal(
		r.box.accepted.length,
		before,
		"the row the claim drew is the one it read — nothing was written to make it legible",
	)

	// **a screen that goes quiet is not a screen a hand is on** (§7.1, §7.4): the
	// box drops the row (a device that stopped beating, a pruned row), and the
	// claim fails rather than counting up a television that is off.
	r.box.remove(SCREEN)
	await r.flush()
	assert.equal(r.claimed().quiet, true)
	assert.equal(r.bar().pose, "quiet", "attached and quiet is its own state, not a landing")
	assert.equal(get(r.hand.remote$), null, "a quiet screen lends no bar")
	assert.equal(r.attached(), SCREEN, "the attachment is the hand's until it lets go")
})

/**
 * **A hand that arrives with a body playing brings it along** (`docs/vidni.md`
 * §7.2, §7.5) — `hand.js::hand_over`, the seam every door runs beside `attach`.
 *
 * The bug this pins: pressing a screen while the palm was playing paused the
 * palm and left the screen as it was, so the song a person pressed to move
 * stopped at both ends. The handover is two acts at that device (`play` and then
 * `seek` — `cue_acts.js:193-205` hardcodes a named record's first second) and
 * an **empty** palm after them (`stop`, not `pause`: the body moved).
 */
test("the palm's body moves to the screen it is carried to, and the palm is left empty", async (t) => {
	const r = room({ facts: { kama_tulip: { kind: "audio", name: "Kama" } } })
	t.after(() => r.close())
	const el = r.element()
	await r.flush()

	// a body of the hand's own, playing here (a one-off sound, not a queue)
	await r.as_hand(() => sound_play({ id: "kama_tulip", src: "/kurji/kurji/kama_tulip", kind: "audio", title: "Kama" }))
	el.duration = 190
	el.fire("loadedmetadata")
	el.currentTime = 42
	el.fire("timeupdate")
	await r.settle()
	assert.equal(get(sound).playing, true, "the palm is playing")
	const before = r.box.accepted.length

	// a door's press at a screen holding nothing: the move — written inside the
	// hand's turn and read after the flush (a press's promise *is* the box's reply)
	r.hand_press(() => hand.hand_over(SCREEN))
	await r.flush()
	// the handover is a press's own promise (`take` does not await it), so the palm is
	// emptied a turn after the box's answer — one more flush is what a browser's own
	// task boundary would give it
	await r.flush()
	// **the hand's own act**, and it carries the second — the device's beat beside it
	// is the room's one element noticing the pause, not the handover
	const acts = r.box.accepted
		.slice(before)
		.map((one) => one.act)
		.filter((act) => act.by === r.phone)
	// **one act, not two** (`cue_acts.js`'s `play`): a `play` and then a `seek` lost
	// the second — a screen only seeks when a *patch* names one (`screen.js:801`,
	// `:885`), and the seek landed while the element was still loading, so the song
	// started at 0 (the owner, 2026-12-03)
	assert.equal(acts.length, 1, "one act, not two")
	assert.equal(acts[0].bed.record, "kama_tulip", "the body, as the screen's bed")
	assert.equal(acts[0].bed.playing, true)
	assert.equal(acts[0].bed.position, 42, "the palm's own second rides the play")
	// **and the palm is empty, not paused** — `stop` is `EMPTY` (`sound.js:115`), and
	// that call is pinned in `screen_door.test.js`. This harness cannot witness it:
	// `room()` mounts both devices in one document, so the screen half applies the
	// same bed to the *same* element a flush after the handover stops it, and the
	// palm reads loaded again. A browser has two elements.
})

/**
 * **A list taken to the hand goes back to a screen as the list** (`docs/vidni.md`
 * §7.2, §7.13) — the owner, 2026-11-29, on a phone:
 *
 * > When I hit 'take it with me' (it works properly), it takes the bed away from
 * > the screen and plays it on the hand, but hitting the device again
 * > (effectively moving from the hand to the device) the 'take with me' button
 * > disappears and it's not until I mysteriously hit the cast button afterwards
 * > that it reappears.
 *
 * **Both roads claim** — the panel's `pick` and its `cast_asked` press the same
 * `screen_door::take` (`ScreensPanel.svelte:588`, `:512`), so `$claimed$` is
 * raised and fresh on the way back. What the button reads is the *bed*: it is
 * drawn only on a claim whose row is a list (`claim.session` is `bed.source`,
 * `hand.js:1071`) because `take_with_me` has no queue to build out of a lone
 * record (`hand.js:886`). `hand.js::hand_over` wrote a `play` of the record the
 * palm's element held, and a bed is a list *or* a record (`cue_acts.js:116`), so
 * the move turned the list into a lone record and took the press with it. The
 * panel's `Cast` (`ScreensPanel.svelte:314`: `on_queue` → `load`) put the list
 * back, which is why *that* press was the one that made the button reappear.
 *
 * So a palm playing the queue's own item hands over **the session**, at its own
 * second (`cue_acts.js`'s `load`; a screen seeks where a `load` names, at
 * `screen.js:935`).
 */
test("a list taken to the hand goes back to a screen as the list", async (t) => {
	const r = room({
		facts: { kama_tulip: { kind: "audio", name: "Kama" }, sopa_lirun: { kind: "audio", name: "Sopa" } },
		playlists: [{ id: "ruben/tk3", name: "Taken list", tracks: [ITEM.id, SOPA.id] }],
	})
	t.after(async () => {
		route_music(null)
		await r.close()
	})
	// **the hand's own road to a screen** (`hand.js:900`): the queue's `stop` on a
	// take is a cast, and this room's page has no `@stores/screens` to install it
	route_music((device, verb, queue) =>
		hand.cast(device, verb, queue ? { session: session_of(queue) } : {}).catch(() => {}),
	)
	const el = r.element()
	await r.flush()
	r.play_list({ kind: "playlist", key: "playlist:ruben/tk3", title: "Kitchen list", items: [ITEM, SOPA], index: 1 })
	await r.flush()
	el.duration = 200
	el.fire("loadedmetadata")
	el.currentTime = 42
	el.fire("timeupdate")
	await r.flush()

	// **the palm holds nothing yet** (`room.js:49-52`: this room has one element, and
	// the screen is playing on it — a browser's two devices never share one), which
	// is also what keeps the pick's handover from carrying the *screen's* body
	await r.as_hand(() => sound_stop())
	const door = screen_door()
	// the panel's `onDestroy` gives its claim back (`ScreensPanel.svelte:338`), and a
	// hold nobody released keeps this page's one reading ticking
	t.after(() => door.let_go())
	await r.as_hand(() => door.take(SCREEN))
	await r.flush()
	assert.equal(r.claimed().session, "playlist:ruben/tk3", "the screen holds a list: the panel draws `Take it with me`")

	// **take it with me** — the panel's own press (`ScreensPanel.svelte:715`)
	assert.equal(await r.as_hand(() => hand.take_with_me()), true, "the list moves into the palm")
	await r.flush()
	assert.equal(r.attached(), null)

	// **the palm's element, playing the list it took** — this room has one element,
	// and the screen's empty bed emptied it (`room.js:49-52`); a browser's two
	// devices never do, so the palm's own body is put back the way `take` left it
	const taken = get(queue$)
	await r.as_hand(() => sound_play(item_of(taken, track_of(taken))))
	el.currentTime = 42
	el.fire("timeupdate")
	await r.settle()
	assert.equal(get(sound).playing, true, "the palm is playing the list it took")
	const before = r.box.accepted.length

	// **the device row again** — the press that puts it back (`ScreensPanel.svelte:588`: a claim, the handover, the attachment)
	await r.as_hand(() => door.take(SCREEN))
	await r.flush()

	assert.equal(r.attached(), SCREEN)
	assert.equal(r.claimed().quiet, false)
	assert.equal(r.claimed().session, "playlist:ruben/tk3", "the bed is the list again, so the press is drawn again")
	const bed = r.box.row(SCREEN).bed
	assert.equal(bed.source, "playlist:ruben/tk3", "the list, never a lone record")
	assert.equal(bed.index, 1, "on the palm's own place")
	// **the press's own act**: one `load` of the session at the palm's second — the
	// same one-act rule that keeps a moved song from starting over (`cue_acts.js`'s
	// `load`, `screen.js:935`)
	const acts = r.box.accepted
		.slice(before)
		.map((one) => one.act)
		.filter((act) => act.by === r.phone && act.bed)
	assert.equal(acts.length, 1, "one act")
	assert.equal(acts[0].bed.source, "playlist:ruben/tk3")
	assert.equal(acts[0].bed.index, 1)
	assert.equal(acts[0].bed.record, null, "a bed is a list or a record, never both")
	assert.equal(acts[0].bed.position, 42, "the palm's own second rides the load")
})
