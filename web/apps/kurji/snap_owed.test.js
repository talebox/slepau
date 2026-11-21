/**
 * **A ping that asked while a pull was already out is owed, not dropped.**
 *
 * The room re-asks on a `media` ping (`resource_ping.js`: a record changed, so
 * the whole snapshot is re-pulled). But `pull_snapshot` refuses a second pull
 * while one is on the wire (`pull_open`), and the refusal used to be the end of
 * the ping: a record landing while the room walked its places stayed invisible
 * until an unrelated ping or a reload. The pixels lane's `kurji-arrival` holds
 * that walk open, uploads through the real door, and the open room stays 12
 * cells — the box's `media` ping is in the page's frames and the page asks
 * nothing back. So the ask is remembered and run when the pull lands.
 *
 * The seam is text, like `offline_poll.test.js` and `offline.test.js`: the
 * store reaches Svelte and the shell's aliases at module scope, so `node
 * --test` reads it rather than importing it.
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

const ask = body("const snap_ask = coalesce", "/** The naming leg's refresh")
const pull = body("export async function pull_snapshot", "/** The mounting room's move")

test("the ask the latch refuses is remembered, never thrown away", () => {
	assert.match(store, /let snap_owed = false/, "the debt has one name")
	assert.match(
		ask,
		/if \(!pull_open\(pull_since, Date\.now\(\)\)\) \{\s*\n\s*snap_owed = true\s*\n\s*return/,
		"a pull already out owes this ask, and it does not fire a second pull"
	)
	assert.match(ask, /pull_snapshot\(\)/, "…and an open door pulls at once, as it always did")
})

test("the pull on the wire pays the debt the moment it lands", () => {
	// The `finally` is the one place both a landed and a failed pull pass
	// through: a pull that answered nothing must not eat the arrival either.
	const finally_at = pull.indexOf("} finally {")
	assert.ok(finally_at > 0, "the pull has its one settle")
	const settle = pull.slice(finally_at)
	assert.match(
		settle,
		/if \(snap_owed\) \{\s*\n\s*snap_owed = false\s*\n\s*pull_snapshot\(\)/,
		"one deferred ask, after the pull that refused it has settled"
	)
	// The deadline's own settle: a pull that never lands must not swallow the
	// debt either (`docs/room.md` §2 — past the deadline the next ask may pull).
	const deadline = pull.slice(pull.indexOf("pull_timer = setTimeout"), finally_at)
	assert.match(
		deadline,
		/if \(snap_owed\) \{\s*\n\s*snap_owed = false\s*\n\s*pull_snapshot\(\)/,
		"a pull that outlived its deadline pays it too"
	)
})

test("the debt is one deferred ask, not a poll", () => {
	// Nothing here may become a timer that asks again on its own: the ping is
	// the design (`docs/room.md` §2), and a room that polls is the bug.
	assert.doesNotMatch(store, /setInterval/)
	// The debt is cleared before the deferred pull, so the deferred pull's own
	// settle cannot re-run it; only a fresh ping can owe again. Three spellings:
	// the declaration, and the two places a pull settles (landed, expired).
	assert.equal(
		(store.match(/snap_owed = false/g) ?? []).length,
		3,
		"one declaration, and the debt is paid exactly where a pull lands and where it expires"
	)
})
