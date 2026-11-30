/**
 * **A name door holds no socket after its caller has gone.** `chat_title` is
 * kurji's one lazy read of tavla's conversation list: `subscribe` is what
 * sends the ask, so the subscription *is* the read. It used to stop only when
 * an answer carried a name — no answer, or an answer this page sat out, left
 * `rows$.subscribe` standing for the life of the page, and a socket is open
 * exactly as long as something is watching it (`@stores/socket`). The caller
 * does not wait forever (`viewer.js::place_name` gives a name `NAME_WAIT_MS`
 * and then says "a chat you can't see"), so the door must not either: the
 * never-arrives path stops the subscription it armed.
 *
 * A source guard, in `store.test.js`'s idiom: `chats.js` reaches for
 * `@stores/bridge` and `@stores/socket` at import, so plain `node --test`
 * cannot load it (the `@stores` alias is parcel's). What is held here is the
 * door's own shape — every way out calls the unsubscribe, and the deadline is
 * the row's one patience.
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { strip_comments } from "../../lint_islands.js"

const src = strip_comments(readFileSync(new URL("./chats.js", import.meta.url), "utf8"))
const door = src.slice(src.indexOf("export const chat_title"))

test("the never-arrives path stops the read it armed", () => {
	// one patience, the row's: `viewer.js::NAME_WAIT_MS`, never a second number
	assert.match(src, /import \{ NAME_WAIT_MS \} from "\.\/viewer\.js"/)
	// the deadline answers, and — the fix — stops before it does
	assert.match(
		door,
		/const wait = setTimeout\(\(\) => \{\s*stop\?\.\(\)\s*yes\(null\)/,
		"an answer that never comes stops the subscription and answers null",
	)
	// an answer clears the deadline; both exits call the one unsubscribe
	assert.match(door, /clearTimeout\(wait\)/, "an answer cancels the door's own deadline")
	assert.equal(
		(door.match(/stop\?\.\(\)/g) ?? []).length,
		2,
		"every way out stops: the answer, and the wait",
	)
	// and it is still the lazy read: no subscription until a name is owed
	assert.match(door, /stop = rows\$\.subscribe\(/)
})
