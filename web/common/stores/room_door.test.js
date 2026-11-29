/**
 * **The cast door does not close behind a press** (`docs/vidni.md` §7.12, §7.13)
 * — the owner, having cast a picture from kurji's inspector, the picture on the
 * screen and the hand attached to it:
 *
 * > the cast button of the inspector grays out forever afterwards making me
 * > unable to cast anything else?
 *
 * Every record page's `Cast` is drawn off one word (`@stores/talebox/cast.js`'s
 * `door$`, `cue.js::cast_door_of`), and the word said `""` as soon as the hand
 * was *attached*: the fold read the attachment as "the question *where to?* is
 * answered", so the first cast of a session was the last. But attached is not
 * *cannot act* — the next record's press means **put this there instead**, the
 * same send the first press made (§7.12's *what a press does*: the record goes
 * to the screen this hand was last on). The fold reads the roster alone now, and
 * this cell is that seen from the store the pages actually read: the word is
 * re-derived on every roster push (`hand.js::tell_door`) and no press pokes it.
 *
 * Its second half is the owner's other ruling (*"skip drawing the cast glyph on
 * the hand if there's no screens available"*): the same two stores are what the
 * hand's own row and the panel's picker draw from, and **a hand that does not
 * know its own number yet** (`@stores/pose::device$` is `""` until the boot
 * answers) has no door to draw — an empty *not me* drops nothing, so this page's
 * own row would stand as a screen. `@stores/screen_door::marks_of` already keeps
 * that guard; `cue.js::cast_door_of` and `screens$` keep it now too, and this cell
 * is both seen from the stores the surfaces read.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { act_of } from "../../apps/talebox/cue.js"
import { door$ } from "../../apps/talebox/cast.js"
import { device$ } from "./pose.js"
import { SCREEN, room } from "./room.js"

/** A second screen in the room — another device's row, named so it is drawn. */
const TV = "tavla_batum"

test("a hand on a screen keeps its door: the next record replaces what is up", async (t) => {
	const r = room({})
	t.after(() => r.close())

	// **no other screen up**: the owner's first finding is kept — a door that
	// cannot act is not a door, so the press does not exist
	r.element()
	await r.flush()
	assert.equal(get(door$), "", "this room's own screen is not a screen to cast to")

	// **one other screen is up** — the picker has somewhere for a cast to land
	r.box.write(TV, act_of("name", { at: Date.now(), by: TV, name: "TV" }))
	await r.flush()
	assert.equal(get(door$), "Cast to a screen")

	// **the press that sent a picture attaches the hand** — and the door is still
	// a door: another record's press puts *that* on the screen instead
	await r.as_hand(() => r.hand.attach(SCREEN))
	await r.flush()
	assert.equal(r.attached(), SCREEN, "the hand is on a screen")
	assert.equal(get(door$), "Cast to a screen", "and its door did not close behind the press")

	// **letting go changes nothing**: the word was never the attachment's
	await r.as_hand(() => r.hand.detach())
	await r.flush()
	assert.equal(r.attached(), null)
	assert.equal(get(door$), "Cast to a screen")

	// …and a screen that goes away takes the door with it
	r.box.remove(TV)
	await r.flush()
	assert.equal(get(door$), "", "no other screen up is no press")

	// **a hand the boot has not named yet has no door either** — the guard
	// `@stores/screen_door::marks_of` keeps, seen from the two stores the cast
	// surfaces draw (`Screens.svelte`'s palm row reads `door$`, the panel's picker
	// reads `screens$`): `device$` is filled by the boot and `""` until it answers,
	// and every filter in `screens$` is *not me*. An empty name drops nothing, so
	// this page's own row would stand as a screen whose press claims the body that
	// pressed it — attach, pause the palm, land 45 s later. An empty answer is the
	// one that waits. (`cue.js::cast_door_of` keeps the same guard for the record
	// pages, which read the word and never the roster.)
	const was = get(device$)
	try {
		device$.set("")
		await r.flush()
		assert.deepEqual(get(r.hand.screens$), [], "a nameless hand is offered no row at all")
		assert.equal(get(door$), "", "…and cannot be told it has a door")
	} finally {
		device$.set(was)
	}
	await r.flush()
	assert.equal(get(door$), "", "the name settles it — and the only row left is its own")
	assert.deepEqual(get(r.hand.screens$), [], "this page's own row is never a screen")

	// **a real other screen is still a door**: the guard costs a page nothing it
	// had — the same room, one row from someone else
	r.box.write(TV, act_of("name", { at: Date.now(), by: TV, name: "TV" }))
	await r.flush()
	assert.equal(get(door$), "Cast to a screen")
	assert.deepEqual(get(r.hand.screens$).map((row) => row.device), [TV])
})
