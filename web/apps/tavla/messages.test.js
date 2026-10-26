/**
 * **The device's copy of one conversation**, held bare (`lib/messages.js`).
 *
 * The rules these cells pin, in the order the module tells them: a message is
 * keyed by its node and its text never moves; order is kept as the *runs* the
 * box's own answers vouched for, joined only where they really touch; the
 * newest answer's `head`/`pending`/`seq` win, and a page that does not hold the
 * tail never clears the turn; and the query the log makes — the bounded window
 * around a key, the message above it, and "not here" for a key no run holds.
 *
 * The last cell reads the store's own lines as text (`store/views.js`): they
 * are what carries these rules to the app, and the pin this feature owes —
 * **with no window, the app draws exactly what it drew before** — is only true
 * if the store hands the tail's own list back untouched.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { PAGE, absorb, around, create_copy, drawn_of, held_of, holds, predecessor } from "./lib/messages.js"

/** One message, as a view carries it (narrowed to what these rules read). */
const msg = (node, extra = {}) => ({ node, role: "user", content: node, at: 1, ...extra })

/** A whole view (`docs/tavla_sync.md`): the whole read, with honest edges. */
const view = (seq, nodes, extra = {}) => ({
	seq,
	messages: nodes.map((n) => msg(n)),
	pending: null,
	before: null,
	has_before: false,
	has_after: false,
	head: nodes[nodes.length - 1] ?? null,
	...extra,
})

/** A page (`docs/tavla.md` §3): a stretch of keys, with the answer's own edges.
 *  A `before` handed in here is the **message** above the page's first key — the
 *  box's own shape (`view.rs::Window`, a whole `ViewMessage`), never a bare key. */
const page = (seq, nodes, edges = {}) => ({
	seq,
	messages: nodes.map((n) => msg(n)),
	pending: null,
	before: null,
	has_before: false,
	has_after: true,
	...edges,
})

test("a message is held under its node key, and a re-read never overwrites it", () => {
	const first = absorb(create_copy(), view(1, ["a", "b"]))
	assert.ok(holds(first, "a"), "the key the box drew it under")
	assert.ok(holds(first, "b"))
	assert.equal(holds(first, "c"), false, "and no other")
	// **A node's text is immutable** (`docs/tavla.md` §3): an edit forks, a
	// delete keeps the node — so a re-read under a key is set-if-absent, and a
	// window drawn over the copy can never draw text a later answer changed.
	const again = absorb(first, { ...view(2, ["a", "b"]), messages: [msg("a", { content: "the new words" }), msg("b")] })
	assert.equal(again.messages.get("a").content, "a", "what is held under a key stays")
	assert.equal(again.messages.get("b").content, "b", "…and the rest of the read is untouched")
	assert.equal(first.messages.get("a").content, "a", "the copy handed in is never written")
})

test("a newer whole view's order is the base, and the keys it dropped are still held", () => {
	// A fork (or a drop) moves the read: the same keys up to the anchor, a
	// different key after it. The copy holds both stretches' text, and the run
	// is the newer answer's own order — never a union that would draw `c` as if
	// it were really next to `b` (`docs/tavla.md` §3's fork/drop).
	let copy = absorb(create_copy(), view(1, ["a", "b", "c"]))
	copy = absorb(copy, view(2, ["a", "b", "d"]))
	assert.deepEqual(around(copy, "a").keys, ["a", "b", "d"], "the newer answer's own order")
	assert.equal(copy.messages.get("c").content, "c", "the message the read dropped is still held")
	assert.equal(holds(copy, "c"), false, "held as text, held by no run")
	assert.equal(around(copy, "c"), null, "so its key is `not here` — the caller asks the box")
})

test("runs join where the box's own facts touch, and nowhere else", () => {
	// A page below a page: its `before` names the held run's **last** key — an
	// answer's `before` is the message above *its own* first key.
	let copy = absorb(create_copy(), page(1, ["a", "b"], { has_after: true }))
	copy = absorb(copy, page(1, ["c", "d"], { before: msg("b"), has_before: true, has_after: false }))
	assert.deepEqual(around(copy, "a").keys, ["a", "b", "c", "d"], "one stretch, in order")
	assert.equal(around(copy, "a").has_after, false, "and the tail's own edge stands")
	assert.equal(around(copy, "a").has_before, false, "the read starts there")
	// Overlapping keys are the other touch — which is also the case a `before`
	// naming the other run's *first* key makes (an answer that named it would
	// hold the keys between).
	copy = absorb(copy, page(1, ["b", "c"], { before: msg("a"), has_before: true, has_after: true }))
	assert.deepEqual(around(copy, "a").keys, ["a", "b", "c", "d"], "an overlap is a join, not a second stretch")
	// **No invented adjacency**: a key nobody holds is not a seam. The two runs
	// stay what they are, and each keeps the edges its own answer gave.
	copy = absorb(create_copy(), page(1, ["a", "b"], { has_after: true }))
	copy = absorb(copy, page(1, ["x", "y"], { before: "w", has_before: true, has_after: false }))
	assert.deepEqual(around(copy, "a").keys, ["a", "b"], "the run it stands in, and no more")
	assert.equal(around(copy, "b").has_after, true, "still ending where the box said it ends")
	assert.equal(around(copy, "x").has_before, true, "and the other still starting where the box said")
})

test("a page never clears the turn it does not carry, and the newest answer's facts win", () => {
	const turn = { node: "p", content: "…" }
	let copy = absorb(create_copy(), view(1, ["a"], { pending: turn, head: "a" }))
	assert.deepEqual(copy.pending, turn)
	// An old page (`has_after` true) carries `pending: null` even while a turn
	// runs (`docs/tavla.md` §3) — and that null is not this copy's to take.
	copy = absorb(copy, page(1, ["a"], { has_after: true, pending: null }))
	assert.deepEqual(copy.pending, turn, "a page that is not the tail never clears the turn")
	// A page that *does* hold the tail reads exactly as the whole view does.
	copy = absorb(copy, page(1, ["a"], { has_after: false, pending: null }))
	assert.equal(copy.pending, null, "the tail's own answer says the turn is over")
	// `head` and `seq` are the newest answer's — a stale one moves nothing.
	copy = absorb(copy, { seq: 5, messages: [], pending: null, head: "b", has_after: false })
	assert.equal(copy.head, "b")
	assert.equal(copy.seq, 5)
	assert.equal(copy.pending, null, "the turn is over on the newest answer's own word")
	copy = absorb(copy, { seq: 4, messages: [msg("z")], head: "z", pending: turn, has_after: false })
	assert.equal(copy.head, "b", "an answer older than held moves no fact")
	assert.equal(copy.seq, 5)
	assert.equal(copy.pending, null, "…and does not put the turn back")
	assert.ok(holds(copy, "z"), "while the message it carried is held like any other")
})

test("the window is bounded, centred on its key, and honest about its edges", () => {
	const nodes = Array.from({ length: 60 }, (_, i) => `n${i}`)
	const copy = absorb(create_copy(), view(1, nodes))
	const win = around(copy, "n30", 5)
	assert.deepEqual(win.keys, ["n28", "n29", "n30", "n31", "n32"], "centred on the key it was asked for")
	assert.equal(win.has_before, true)
	assert.equal(win.has_after, true)
	assert.deepEqual(win.before, { key: "n27", message: copy.messages.get("n27") }, "the message above the slice")
	// The key is always drawn, however close to an edge it stands, and the edge
	// the path really ends at is the read's own — not the slice's.
	assert.ok(around(copy, "n59", 5).keys.includes("n59"))
	assert.equal(around(copy, "n59", 5).has_after, false, "the read ends there")
	assert.equal(around(copy, "n0", 5).has_before, false, "…and starts there")
	assert.equal(around(copy, "n0", 5).before, null, "nothing stands above it")
	// The width: one screenful by default — the box's own number
	// (`docs/tavla.md` §3) — and a limit below one reads as one, as it does there.
	assert.equal(PAGE, 50)
	assert.deepEqual(around(copy, "n30").keys, nodes.slice(6, 56), "one screenful, centred")
	assert.deepEqual(around(copy, "n30", 1).keys, ["n30"])
	assert.deepEqual(around(copy, "n30", 0).keys, ["n30"], "0 reads as a page of one")
})

test("a key no run holds is `not here`, never a neighbouring page", () => {
	const copy = absorb(create_copy(), page(1, ["a", "b"], { before: msg("z"), has_before: true, has_after: true }))
	assert.equal(around(copy, "nope"), null, "the answer to a key nobody drew")
	assert.equal(holds(copy, "nope"), false)
	assert.equal(predecessor(copy, "nope"), null, "and nothing to stand above it")
	// **The predecessor is a message, not only a key** (`view.rs::Window`, the
	// shape the box sends): the key is the fact the runs are joined by, and the
	// message is what the boundary rules read — so this copy keeps it, under its
	// key and set-if-absent like any other message. **Held as a message, never as
	// order**: no run draws it, so a key nobody draws is still `not here`.
	assert.equal(predecessor(copy, "a").key, "z", "the key is still the fact")
	assert.deepEqual(predecessor(copy, "a").message, msg("z"), "and the box sent the message with it")
	assert.ok(copy.messages.has("z"), "held as a message")
	assert.equal(holds(copy, "z"), false, "held by no run")
	assert.equal(around(copy, "z"), null, "so its key is still the caller's to ask for")
	// An answer that named only a key is the same fact with nothing to read — the
	// join still holds, and the boundary rule is told it cannot see the row.
	const named = absorb(create_copy(), page(1, ["a", "b"], { before: "z", has_before: true }))
	assert.deepEqual(predecessor(named, "a"), { key: "z", message: null })
	assert.deepEqual(predecessor(copy, "b"), { key: "a", message: copy.messages.get("a") }, "and held, above a drawn one")
	const read = absorb(copy, view(1, ["a", "b"]))
	assert.equal(predecessor(read, "a"), null, "a run that starts the read has nothing above it")
})

test("what the log draws: the tail verbatim with no anchor, a slice around one", () => {
	const copy = absorb(create_copy(), view(1, ["a", "b", "c"]))
	// **The pin that matters**: with no window open the app draws exactly what
	// it drew before this feature existed — the very array, same order, same
	// objects (the components compare against the objects they were handed).
	const ghost = { role: "user", content: "not sent yet", client_id: "c1", ghost: true }
	const tail = [msg("a"), msg("b"), msg("c"), ghost]
	assert.equal(drawn_of(tail, copy, null), tail, "the same list, not a copy of it")
	assert.equal(drawn_of(tail, null, null), tail, "and with no copy at all")
	// A window: the bounded slice, in the box's order.
	assert.deepEqual(drawn_of(tail, copy, "b", 1).map((m) => m.node), ["b"])
	// A window that holds the tail draws the live edge's own rows under it — the
	// rows of the tail no run holds (`store/views.js::messages`' last three) —
	// exactly as the whole view does (`docs/tavla.md` §3).
	const held = drawn_of(tail, copy, "a")
	assert.deepEqual(held, tail, "the whole read, the live edge under it")
	assert.equal(held[3], ghost, "the very row the tail held")
	// **A window cut short of the tail draws none of them**: those rows are next
	// to the tail's last message, not to a slice, and the box said so
	// (`has_after` — the path continues below).
	const cut = absorb(create_copy(), page(1, ["a", "b"], { has_after: true }))
	assert.deepEqual(
		drawn_of(tail, cut, "a").map((m) => m.client_id ?? m.node),
		["a", "b"],
		"no ghost stands under a page"
	)
	// The live edge's own rows are the store's and stand at the tail; the slice
	// is the copy's, and an anchor no run holds draws nothing rather than the
	// tail it happens to sit beside.
	assert.deepEqual(drawn_of(tail, copy, "nope"), [], "not here is nothing, not the neighbour")
	// **A key with no message under it is not drawn.** A row drawn is a person's
	// click target (`Log.svelte`: every drawn row is a real message), so a stub
	// would be a hit that names nothing — it is left out, and its neighbours stay
	// exactly the neighbours they were.
	const stub = {
		messages: new Map([["a", msg("a")], ["c", msg("c")]]),
		runs: [{ keys: ["a", "gone", "c"], before: null, has_before: false, has_after: false }],
		head: null,
		pending: null,
		seq: 1,
	}
	assert.deepEqual(drawn_of([], stub, "a").map((m) => m.node), ["a", "c"], "no stub where a hand can hit it")
})

// ── everything this device holds ──────────────────────────────────────

test("what this device holds: the box's order per answer, and the live edge under it", () => {
	// **The list selection reads** (`lib/selection.js`): a pick names a node key,
	// so what a pick can still name is what the conversation's copy holds — never
	// only the page the log happens to be drawing.
	let copy = absorb(
		create_copy(),
		page(1, ["a", "b"], { before: msg("z"), has_before: true, has_after: false })
	)
	const ghost = { role: "user", content: "not sent yet", client_id: "c1", ghost: true }
	const tail = [msg("a"), msg("b"), ghost]
	assert.deepEqual(
		held_of(tail, copy).map((m) => m.node ?? m.client_id),
		["a", "b", "c1"],
		"one answer's own order, the live edge under it"
	)
	// With no copy at all (a boot, a conversation just opened) the drawn list is
	// all there is to hold.
	assert.deepEqual(held_of(tail, null), tail)
	// **A jump's page stands above the tail's**: runs the box never joined are
	// strung by the ends it names — the run that starts the read (`has_before`
	// false) first, the one that holds the tail (`has_after` false) last — so a set
	// taken across the two copies in the conversation's order, and not in the order
	// the answers happened to arrive in (`join` keeps the newest answer's run
	// first).
	const jumped = absorb(copy, page(2, ["x", "y"], { has_before: false, has_after: true }))
	assert.deepEqual(
		held_of(tail, jumped).map((m) => m.node ?? m.client_id),
		["x", "y", "a", "b", "c1"],
		"the read's own first run above, the run holding the tail below"
	)
	// The live edge stands under them whoever drew it, so a pick of a ghost outlives
	// a window moving exactly as a pick of a saved message does.
	// **A key no run holds is held as text and named by nothing** (a fork or a drop
	// moves the read): it is not in this list, because it is not a row a person
	// could still be shown.
	let forked = absorb(create_copy(), view(1, ["a", "b", "c"]))
	forked = absorb(forked, view(2, ["a", "b", "d"]))
	assert.deepEqual(
		held_of([], forked).map((m) => m.node),
		["a", "b", "d"],
		"the read the box stands behind, and not the key it dropped"
	)
})

// ── the store's half of the same rules (`store/views.js`, as text) ─────

test("the store hands the tail its own list, and asks the box for a page", () => {
	const views = readFileSync(new URL("./store/views.js", import.meta.url), "utf8")
	// **The pin the app owes**: with no anchor the drawn list *is* `messages`'
	// own array — same order, same objects — so a log with no window is today's.
	// The rule itself is `drawn_of`'s (the cell above), and this is the one line
	// that hands it the tail, the conversation's own copy and the anchor.
	assert.match(
		views,
		/drawn_of\(\$tail, \$id \? \$copies\.get\(\$id\) \?\? null : null, \$anchor\)/,
		"the tail, the copy of the conversation on screen, and the anchor"
	)
	// A page is an **ask on the socket** (`send_promise`), the shape
	// `search_chats` asks in — never the subscription, which stays the tail.
	assert.match(
		views,
		/socket\.send_promise\(\{\n\t+resource: `conversations\/\$\{id\}`,\n\t+value: JSON\.stringify\(\{ around: key, limit \}\)/,
		"the read with a value"
	)
	// **The tail is a read with a value too.** The same subscription now asks the
	// box for the newest page — `TAIL`, the box's own screenful
	// (`lib/messages.js::PAGE`) — and keeps asking for it on every re-request
	// (the socket's own rule: the value rides the first ask, the ping's re-ask
	// and the reconnect's, `common/stores/socket.ts::request_for`; the cells for
	// those three doors are `wire.test.js`'s). What this replaced is the whole
	// path riding the wire on every ping — the thing windowing was unreachable
	// for.
	assert.match(
		views,
		/socket\.subscribeTo\(`conversations\/\$\{\$id\}`, \{\n\t+value: JSON\.stringify\(\{ limit: TAIL \}\),\n\t+\}\)/,
		"the tail is the subscription, bounded by `TAIL`"
	)
	assert.match(views, /export const TAIL = PAGE/, "one number: the box's own screenful")
	// **The tail's own edges are the answer's** (`edges`, above): with no window
	// the drawn list *is* the tail answer's `messages`, so `before`/`has_before`
	// come from that answer rather than from nothing — the read is a page now, and
	// a page says where it was cut.
	assert.match(views, /const above = \$t\?\.before \?\? null/, "the tail answer's own predecessor")
	assert.match(
		views,
		/const message = above && typeof above === "object" \? above : null/,
		"which the box sends as a message, not as a bare key (`view.rs::Window`)"
	)
	assert.match(views, /has_before: !!\$t\?\.has_before/, "and its own edges")
	// A window opens around an address and closes by forgetting it — the store's
	// half of the log's "back to the newest" (`Log.svelte`), the counterpart this
	// module had deliberately left unwritten until there was a caller.
	assert.match(
		views,
		/export function close_window\(id = get\(current_id\)\)/,
		"close_window is the window's other door"
	)
	// The store hands the window's own list, and the **held** one beside it: the
	// drawn slice is what the log paints, the held list is what a pick
	// (`lib/selection.js`) can still name.
	assert.match(
		views,
		/held_of\(\$tail, \$id \? \$copies\.get\(\$id\) \?\? null : null\)/,
		"everything this device holds, off the same copy the window is cut from"
	)
	// **A failure is never silent**: the sentence naming the key is said where
	// this app says failures (`store/errors.js::fail`, wired by
	// `failures_said_by`), never a quiet fall back to the tail.
	assert.match(views, /No message \$\{key\} in this conversation/)
	assert.match(views, /failures_said_by\(fail\)/, "the toast's own `fail` says it")
})

test("the turn in flight is read off the view, so Stop answers with it off-page", () => {
	const views = readFileSync(new URL("./store/views.js", import.meta.url), "utf8")
	// A parked window draws none of the live edge (`drawn_of`, above): the turn's
	// `pending`, this device's owed messages and its ghost all stand at the tail,
	// and a window cut short of it draws none of them. What the composer's **Stop**
	// and the header's answering mark read is therefore `store/views.js::busy` — the
	// **transcript view's** own `pending` and the ghost map, never the drawn list and
	// never the DOM — so the answer being written is known while no row of it is on
	// screen (and the log's seams grow the page toward it with no press of its own).
	assert.match(
		views,
		/export const busy = derived\(\s*\[transcript, sync\.ghosts\$, current_id\],/,
		"the view and the ghosts, not the log"
	)
	assert.match(views, /!!\$t\?\.pending \|\| \$ghosts\.has\(\$id\)/, "the tail's own turn")
	assert.ok(!/\bdocument\b/.test(views), "and this store never reads the DOM")
})
