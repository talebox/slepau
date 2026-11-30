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
 * **The wait lives in `@stores/one_read::read_row` now** — the shared client
 * for another app's one read (`library.js` and `chats.js` are the same machine
 * read both ways round), so this cell follows the fix through that module:
 * `chats.js` must be the shared client with its own resources and verdict
 * words, and `read_row` must still stop every way out. `one_read.test.js`
 * holds the behaviour with a fake store; this is the source guard the two
 * reach-for-the-wire modules can have under plain `node --test` (the `@stores`
 * alias is parcel's).
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { strip_comments } from "../../lint_islands.js"

const read = (path) => strip_comments(readFileSync(new URL(path, import.meta.url), "utf8"))
const src = read("./chats.js")
/** The shared client's own text, with `read_row` sliced out of it. */
const shared = read("../../common/stores/one_read.js")
const read_row = shared.slice(shared.indexOf("export function read_row"))

test("the never-arrives path stops the read it armed", () => {
	// **one patience, the row's**: `viewer.js::NAME_WAIT_MS`, handed to the
	// shared client, never a second number in a second copy
	assert.match(src, /import \{ NAME_WAIT_MS \} from "\.\/viewer\.js"/)
	assert.match(src, /read_row\(rows\$, \(rows\) => name_in\(rows, id\), \{ wait_ms: NAME_WAIT_MS, none: null \}\)/)
	// the deadline answers, and — the fix — stops before it does
	assert.match(
		read_row,
		/const wait = setTimeout\(\(\) => \{\s*stop\?\.\(\)\s*yes\(none\)/,
		"an answer that never comes stops the subscription and answers the verdict",
	)
	// an answer clears the deadline; both exits call the one unsubscribe
	assert.match(read_row, /clearTimeout\(wait\)/, "an answer cancels the door's own deadline")
	assert.equal(
		(read_row.match(/stop\?\.\(\)/g) ?? []).length,
		2,
		"every way out stops: the answer, and the wait",
	)
	// and it is still the lazy read: no subscription until a name is owed
	assert.match(read_row, /if \(held !== undefined\) return yes\(held\)/)
	assert.match(read_row, /stop = rows\$\.subscribe\(/)
})

test("chats.js is the shared client, with its own resources and verdict words", () => {
	// **the other app's one read** — tavla's stream, its `conversations` list,
	// through the same machine `apps/tavla/lib/library.js` uses the other way
	// round
	assert.match(src, /one_read\(\{ stream: "\/tavla\/stream", resource: "conversations" \}\)/)
	// the verdict words are this door's: `undefined` waits (the list has not
	// answered), `null` is "a chat you can't see" — and the wait's `none` is the
	// same word
	assert.match(src, /if \(!Array\.isArray\(rows\)\) return undefined/)
	assert.match(src, /return row\?\.title \|\| null/)
	assert.doesNotMatch(src, /setTimeout|clearTimeout|\.subscribe\(/, "the wait is the shared module's, not a second copy here")
})
