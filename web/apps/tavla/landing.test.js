/**
 * A link's landing (`lib/landing.js`): the one message a boot jumps to, read
 * from the address bar (`lib/link.js`'s `c=` and `n=` legs) and handed to the
 * jump seam — once, and never a second jump.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { land_link } from "./lib/landing.js"

const ROOM = "babab_dabab"
const NODE = "babab_babab_babab_babab"

test("a link's landing hands the key to the jump, once", () => {
	const calls = []
	const jump = (key, opts) => calls.push([key, opts])
	const open = () => {}

	// Nothing to land on: no key, no room, or a chat that has not drawn a
	// first row — no jump, and nothing asked of the box.
	assert.equal(land_link({ search: `?n=${NODE}`, drawn: 1, jump, open }), false)
	assert.equal(land_link({ search: `?c=${ROOM}`, drawn: 1, jump, open }), false)
	assert.equal(land_link({ search: `?c=${ROOM}&n=${NODE}`, drawn: 0, jump, open }), false)
	assert.equal(calls.length, 0, "nothing was jumped to")

	// The key, and the reply bar's own seam: `to_node` with the store's window
	// opener, so the one jump is the one the bar makes.
	assert.equal(land_link({ search: `?c=${ROOM}&n=${NODE}`, drawn: 3, jump, open }), true)
	assert.deepEqual(
		calls,
		[[NODE, { open, expand: undefined }]],
		"the key, and the seam's own options"
	)

	// Once: the guard is the caller's, and a boot that has landed does not ask
	// again on the log's next redraw.
	assert.equal(
		land_link({ search: `?c=${ROOM}&n=${NODE}`, drawn: 4, jumped: true, jump, open }),
		false
	)
	assert.equal(calls.length, 1, "one landing, never a re-jump on every redraw")
})

test("a message rides its room: another island's `n=` lands nowhere", () => {
	const calls = []
	const jump = (key) => calls.push(key)
	// A bare `n=` — a foreign island's own query meaning, not a message's — is
	// no landing here: the key is only a place in the chat its `c=` names.
	assert.equal(land_link({ search: `?n=${NODE}`, drawn: 1, jump }), false)
	assert.equal(land_link({ search: `?n=${NODE}&other=1`, drawn: 1, jump }), false)
	// …and a value the box never mints as a key is refused by `node_in` first.
	assert.equal(land_link({ search: "?c=babab_dabab&n=hello", drawn: 1, jump }), false)
	assert.equal(calls.length, 0, "no jump into a room the link did not name")
})

test("the App's own landing is the jump seam, and no second one", () => {
	const app = readFileSync(new URL("./App.svelte", import.meta.url), "utf8")
	assert.match(app, /import \{ land_link \} from "\.\/lib\/landing\.js"/)
	assert.match(app, /import \{ to_node \} from "\.\/lib\/jump\.js"/, "the reply bar's own seam")
	assert.match(app, /jump: to_node/, "handed to the one landing")
	assert.match(app, /open: open_window/, "…with the store's own window opener")
	assert.ok(!/open_around\s*\(/.test(app), "and no second window ask in the App")
})
