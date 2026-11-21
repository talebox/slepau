/**
 * **A room that mounts with a snapshot in hand still asks the box.**
 *
 * The snapshot is the box's own facts, shipped once a page session and kept in
 * `snapshot.js`'s module cache. The room is an island in a shell that swaps
 * islands without reloading the page, so coming back to kurji mounts the room
 * over whatever the *last* visit left — and an unmounted island hears no
 * `media` ping (a snapshot is nobody's subscription; a hidden tab's socket
 * hears nothing either). Everything filed in between is therefore in the box
 * and not on the wall: the owner's report of 2026-11-21 — eleven pictures
 * `gen_image` filed while he was in the chat, each of them a perfect record
 * (`facts/mine` holds all eleven, the room's own engine puts them first), and
 * a wall that showed them only after the page was reloaded.
 *
 * `ensure_snapshot` used to gate on `!get(snap$)`, which made its own
 * doc-comment ("pull once") true of a session and false of a shelf: one visit
 * decided the wall until a reload. The mount is now one more ask at the door
 * the pings already use — coalesced, latched, owed when a pull is out — so a
 * mount costs a refresh and never a second pull.
 *
 * The seam is text, like `snap_owed.test.js` beside it: the store reaches
 * Svelte and the shell's aliases at module scope, so `node --test` reads it
 * rather than importing it.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const store = readFileSync(new URL("./store.js", import.meta.url), "utf8")

/** One function's body: from `from` to the next `to`. */
const body = (from, to) => {
	const at = store.indexOf(from)
	assert.ok(at >= 0, `${from} is where we think it is`)
	const end = store.indexOf(to, at)
	assert.ok(end > at, `${to} closes it`)
	return store.slice(at, end)
}

const mount = body("export const ensure_snapshot", "/** How long a burst of `media` pings")

test("a mount over a cached snapshot asks the box, through the pings' own door", () => {
	assert.match(mount, /pull_wanted = true/, "the mount is what wants a snapshot")
	assert.match(mount, /if \(!get\(snap\$\)\) pull_snapshot\(\)/, "nothing in hand: the pull, at once")
	assert.match(
		mount,
		/else snap_ask\(\)/,
		"something in hand: the same ask a ping makes — never a fresh snapshot trusted as the truth"
	)
	// The one thing a mount may not do is bypass the door that keeps one pull
	// on the wire and pays a refused ask (`snap_owed.test.js`).
	assert.doesNotMatch(mount, /else pull_snapshot\(\)/, "a mount is an ask, not a second pull")
})

test("the ask a mount makes is the coalesced, latched one", () => {
	// It is the *same* function the `media` ping calls — one rule, one door.
	const ping = body("const snap_ask = coalesce", "/** The naming leg's refresh")
	assert.match(ping, /if \(!pull_open\(pull_since, Date\.now\(\)\)\)/, "a pull already out is respected")
	assert.match(store, /if \(eff\.snapshot\) this\.maybe_refresh_snapshot\(\)/, "the ping's own road")
	assert.match(
		body("maybe_refresh_snapshot", "/** The naming leg's own ask"),
		/snap_ask\(\)/,
		"…and the mount's road is the same function, so a mount can never out-ask a ping"
	)
})
