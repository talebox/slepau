/**
 * `lib/tab.js`: the one reading of "a count that did not change writes
 * nothing" (`counted`, shared by the tab's own `badge` and the budget's
 * injected `speak`), and the voice's own speak path — which is browser-shaped
 * and so is pinned by reading the source, the way `shell.test.js` and
 * `store.test.js` next door pin theirs (`strip_comments`, so a refusal left
 * commented out is not mistaken for a live one).
 *
 * The source cells hold the three facts `docs/notifications.md` promises of
 * this half: the constructor is the whole path (no service worker, no phone),
 * a browser that did not grant — or a device that did not ask (`@stores/alerts`)
 * — says nothing at all, and a click opens the room it named.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { counted } from "./lib/tab.js"
import { strip_comments } from "../../lint_islands.js"

/** `lib/tab.js`, comments blanked: only the code a browser would run. */
const code = strip_comments(
	readFileSync(new URL("./lib/tab.js", import.meta.url), "utf8"),
)

test("the same count twice is one call; a changed count is a call", () => {
	const said = []
	const badge = counted((n) => said.push(n))
	badge(2)
	badge(2)
	assert.deepEqual(said, [2], "a count that did not change writes nothing")
	badge(3)
	badge(3)
	badge(0)
	badge(0)
	assert.deepEqual(said, [2, 3, 0], "each change is said once")
})

test("a count that is not a finite number reads as 0, and is only said once", () => {
	const said = []
	const badge = counted((n) => said.push(n))
	badge(NaN)
	badge(Infinity)
	badge(-1)
	badge(undefined)
	assert.deepEqual(said, [0], "every not-a-count is the same zero, said once")
	badge(0)
	assert.deepEqual(said, [0], "and zero was already said")
})

// ── The speak path (`show`) ────────────────────────────────────────────

test("a permission not granted — or a device that never asked — says nothing", () => {
	// The whole gate: the browser must allow it, the person must have asked
	// (`@stores/alerts::speaks`), and the tab must be hidden. Failures say
	// nothing, ever — the count and the dot carry the truth without a bubble.
	assert.match(code, /const Note = win\?\.Notification/)
	assert.match(code, /if \(!Note \|\| !speaks\(Note\) \|\| !doc\?\.hidden\) return/)
})

test("the constructor is the whole path — no service worker, no phone", () => {
	// A phone browser would need a service worker: Android Chrome's
	// `Notification` constructor throws outside one, and a worker needs a
	// secure context the dev lane (plain HTTP) is not. So this half never
	// registers one, and never reaches for `reg.showNotification`.
	assert.match(code, /new Note\(title, \{ tag \}\)/, "the desktop constructor")
	assert.ok(!/serviceWorker/.test(code), "no service worker is registered or awaited")
	assert.ok(!/showNotification/.test(code), "and no registration is asked to speak")
})

test("a click on the bubble opens the room it named", () => {
	// The one road: focus the tab, open the chat the budget named, put the
	// bubble away. Several rooms hand `chat: null` (a bubble about them brings
	// the tab forward and no more), and `open` ignores it.
	assert.match(
		code,
		/bubble\.onclick = \(\) => \{[\s\S]*?win\.focus\?\.\(\)[\s\S]*?open\(chat\)[\s\S]*?close\(\)/,
	)
})
