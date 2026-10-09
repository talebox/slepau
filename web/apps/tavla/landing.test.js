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

	// Once: the guard is the caller's own state, and a boot that has landed
	// does not ask again on the log's next redraw. The caller's pattern is the
	// App's own — a plain `let` the landing *checks*, set only when the jump
	// happened:
	//     $: if (land_link({ …, jumped })) jumped = true
	let jumped = false
	const redraw = (drawn) => {
		if (land_link({ search: `?c=${ROOM}&n=${NODE}`, drawn, jumped, jump, open })) jumped = true
	}
	redraw(1)
	redraw(2)
	redraw(3)
	assert.equal(calls.length, 2, "the first landing and the hand-made one, and no third")

	// The shape that re-jumps: a statement writing its own guard back stores
	// the refusal on the run after a landing, and the run after *that* lands
	// again — which is why the App may not be written this way.
	const calls_own = []
	const own_jump = (key) => calls_own.push(key)
	let own = false
	const own_runs = [1, 2, 3].map(
		(drawn) => (own = land_link({ search: `?c=${ROOM}&n=${NODE}`, drawn, jumped: own, jump: own_jump }))
	)
	assert.deepEqual(own_runs, [true, false, true], "the guard the reading resets")
	assert.equal(calls_own.length, 2, "two landings in three redraws — the bug's own shape")
})

test("the App checks the guard; it never writes the landing's own output back", () => {
	const app = readFileSync(new URL("./App.svelte", import.meta.url), "utf8")
	// The statement must *check* `land_link` and set the guard itself, so a
	// redraw of the log finds the landing already spent.
	assert.match(app, /\$: if \(\s*land_link\(\{/, "the landing is checked, then the guard is set")
	assert.match(app, /\n\s\tjumped = true/, "…and the guard is its own state")
	assert.ok(
		!/\$: landed = land_link\(/.test(app),
		"a statement that reads and writes its own guard re-lands on every other redraw"
	)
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
