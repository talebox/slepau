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
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { act_of } from "../../apps/talebox/cue.js"
import { door$ } from "../../apps/talebox/cast.js"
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
})
