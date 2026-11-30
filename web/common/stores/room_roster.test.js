/**
 * **The box's roster rule, in the fake** (`docs/vidni.md` §7.1) — when a write
 * re-lists the screens that are up, and what its notice carries.
 *
 * `slepau/chunk/src/db/cue.rs::Cues::apply` re-lists on `before != listed(now)`,
 * where `listed` is **the row a picker draws with the box's stamps left out**
 * (`db/cue.rs::drawn`): the device and the row's `name`, `idle`, `bed` (words and
 * clock), `show` and `error` — no `at`, no `by`, no group's `at`, and never the
 * served `age_ms` (which is recomputed on every answer, so a fold that carried it
 * would re-list on a timer). The fake modelled only a narrow half (`chose || a
 * new beat bucket`), so a screen's **first** word — `{bed: {}}`, no choice and no
 * sample — never re-listed `stage`, and a cell could not see a screen come up the
 * way a picker does. The box is the truth; the fake is test support, and this
 * cell is the gap closed. (`room_listing.test.js` is the rest of the rule: a
 * seek's write re-lists once, a beat's does, a re-stamp's does not.)
 *
 * **The notice carries the list** (`slepau/chunk/src/socket.rs`: the roster is
 * built once from the read's own helper), and it reaches its writer
 * (`SocketCtx::broadcast`): a hand's own press is exactly when its picker must
 * move, so no bare roster ping and no read remain on this road.
 *
 * One room, one file: a page's stores outlive a room (`./room.js`), and a second
 * room in one process would be read by the first room's screen.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { SCREEN, room } from "./room.js"

test("a screen appearing sends the roster, carrying the list, to its writer", async (t) => {
	const r = room()
	t.after(() => r.close())
	await r.flush()
	// the screen's first read is answered `null`, and its answer is the liveness
	// word (`screen.js::heard`'s `!row` branch) — the act with no choice in it
	assert.ok(r.box.row(SCREEN).at > 0, "the screen announced itself")
	const frames = r.box.delivered.filter((frame) => frame.resource === "stage")
	assert.equal(
		frames.filter((frame) => !("value" in frame)).length,
		0,
		"the roster is never a bare ping: every notice carries the list",
	)
	// the last frame is the write's notice (the first was the boot's read answer)
	const notice = frames.at(-1)
	assert.deepEqual(
		notice.value,
		r.box.roster(),
		"the notice carries the same list a read would answer",
	)
	assert.deepEqual(
		notice.value.map((row) => row.device),
		[SCREEN],
		"and the roster now names the screen",
	)
})
