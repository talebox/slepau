/**
 * **Selection mode** — the finger's acts (`lib/selection.js`), pure:
 *
 * - what a tap does: pick the message, or put a picked one back;
 * - what a *set* can carry: the acts every one of its messages can — Copy
 *   where all of them have words, Delete where all of them are the device's
 *   to drop — and, for one message, exactly that message's own acts (Retry
 *   on the box's answer, Edit on yours);
 * - and what leaving answers: `null`, the one value selection mode is off
 *   under — whether Escape, the header's `✕` or an act that landed asked.

 * `App.svelte` holds the state and runs the acts; this is the rule it runs
 * them by (`lib/acts.js` owns the single message's, which this file reads).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { chosen, count_said, key_of, leave, OFF_SCREEN, OFF_SCREEN_WHY, off_screen, selection_acts, toggle } from "./lib/selection.js"
import { mine_of, STILL } from "./lib/acts.js"

const src = readFileSync(new URL("./App.svelte", import.meta.url), "utf8")
const head = readFileSync(new URL("./Header.svelte", import.meta.url), "utf8")
const log = readFileSync(new URL("./Log.svelte", import.meta.url), "utf8")
const user = readFileSync(new URL("./UserMessage.svelte", import.meta.url), "utf8")
const sheet = readFileSync(new URL("./index.scss", import.meta.url), "utf8")

const msg = (fields) => ({ role: "user", content: "the words", node: "n1", ...fields })
const ids = (list) => list.map((a) => a.id)

test("a tap picks, and the same tap puts it back — in the order they were picked", () => {
	assert.deepEqual(toggle([], "a"), ["a"])
	assert.deepEqual(toggle(["a"], "b"), ["a", "b"])
	assert.deepEqual(toggle(["a", "b"], "a"), ["b"], "the same tap puts a picked message back")
	let keys = []
	keys = toggle(keys, "a")
	keys = toggle(keys, "b")
	keys = toggle(keys, "a")
	assert.deepEqual(keys, ["b"])
	assert.notEqual(toggle(["a"], "b"), undefined, "a new list, never the one handed in")
})

test("the picks name the messages the log drew, by the key it drew them under", () => {
	assert.equal(key_of(msg({})), "n1", "a saved message is its node")
	assert.equal(key_of(msg({ node: undefined, client_id: "c1" })), "c1", "an owed ghost its minted id")
	assert.equal(key_of({ role: "user", content: "x" }), "ghost", "the live one has one name")
	const msgs = [msg({ node: "a" }), msg({ node: "b" }), msg({ node: "c" })]
	assert.deepEqual(
		chosen(msgs, ["c", "a"]).map((m) => m.node),
		["a", "c"],
		"in the log's own order, whatever order they were picked"
	)
	assert.deepEqual(chosen(msgs, []), [])
})

test("one picked message carries exactly what that message carries", () => {
	const own = msg({})
	assert.deepEqual(
		ids(selection_acts([own], { mine: () => true })),
		["copy", "reply", "edit", "delete"],
		"your own words: copy, reply, edit, delete"
	)
	assert.deepEqual(
		ids(selection_acts([msg({ role: "assistant", author: "Lyra", name: "Lyra" })], {})),
		["copy", "reply", "retry", "delete"],
		"the box's answer: copy, reply, retry, delete"
	)
	assert.deepEqual(
		ids(selection_acts([own], { mine: () => true, busy: true })).length,
		4,
		"a refusal is drawn off, never dropped — the bar keeps its shape"
	)
	assert.deepEqual(selection_acts([], {}), [], "nothing picked is nothing to carry")
})

test("a set carries what every one of its messages can — and the forks are not a set's", () => {
	const mine = () => true
	const three = [
		msg({ node: "a" }),
		msg({ node: "b", role: "assistant", author: "Lyra", name: "Lyra" }),
		msg({ node: "c" }),
	]
	assert.deepEqual(
		ids(selection_acts(three, { mine })),
		["copy", "delete"],
		"every one has words and is yours to drop: copy and delete — never retry/edit"
	)
	assert.deepEqual(
		ids(selection_acts(three, { in_room: true, mine: (m) => mine_of(m, { in_room: true, me: "alice" }) })),
		["copy"],
		"a room's set copies, and drops nothing: the box's answer is not yours to take out"
	)
	assert.deepEqual(
		ids(
			selection_acts([msg({ node: "a" }), msg({ node: "b", author: "bob" })], {
				in_room: true,
				mine: (m) => mine_of(m, { in_room: true, me: "alice" }),
			})
		),
		["copy"],
		"a mixed set drops Delete rather than quietly deleting what it can: the shape says what happens"
	)
	assert.deepEqual(
		ids(selection_acts([msg({ node: "a", content: "" }), msg({ node: "b" })], { mine })),
		["delete"],
		"one with no words is not something the set can copy"
	)
	assert.deepEqual(
		ids(selection_acts([msg({ node: undefined, ghost: true, owed: true })], { mine })),
		["copy", "delete"],
		"a single owed ghost is the device's to drop — the same rule reads the queue"
	)
})

test("Escape, ✕ and every act that lands answer the one value the mode is off under", () => {
	assert.equal(leave(), null)
	assert.equal(leave([]) ?? null, null, "whatever was picked goes with it")
	assert.match(src, /selecting = leave\(\)/, "the bar's acts land and leave")
	assert.match(src, /else if \(selecting !== null\) leave_selecting\(\)/, "and Escape leaves the mode")
	// The bar itself is the header's (`Header.svelte`): the App hands it the
	// count, the acts and the said, and takes back the taps.
	assert.match(head, /Select messages…/, "the header's ⋯ is the one door in")
	assert.match(head, /class="sel-bar notch-clear"/, "and the header becomes the surface")
	assert.match(head, /aria-label=\{count_said\(picked, off_screen\)\}/, "the count is a numeral")
	assert.match(head, /<ActIcon id=\{act\.id\} size=\{18\} \/>/, "the acts are marks, not words")
	assert.match(head, /aria-label=\{act\.word\}/, "with every mark's name kept")
	assert.match(src, /acts=\{bar_acts\}/, "…and the App draws them from its own state")
})

test("a tap in the mode picks; a drag that selected text is not a tap", () => {
	assert.match(log, /picking=\{selecting !== null\}/, "the log hands the mode down")
	assert.match(user, /export let picking = false/, "the message holds it")
	assert.match(user, /\$: press_params = \{ picking, on_menu: on_acts, on_pick \}/, "and its press rules read it")
	assert.match(user, /use:press=\{press_params\}/)
	assert.match(log, /on_pick=\{\(\) => on_pick\(key\)\}/, "and a tap tells the log which key it picked")
	assert.match(user, /export let on_pick = \(\) => \{\}/)
	const press = readFileSync(new URL("./lib/press.js", import.meta.url), "utf8")
	assert.match(press, /picking/, "the press rules know the mode")
	assert.match(press, /had_selection/, "…and whether the press began with a selection already standing")
	assert.match(press, /window\.getSelection\(\)\?\.removeAllRanges\(\)/, "a stale selection is dropped, not picked under words")
})

test("the count is over the picks this device holds, and the bar says what is out of sight", () => {
	// **A pick is a node key and survives a page swap** (`lib/messages.js::held_of`):
	// the count is taken over the messages this device holds, so a window opening
	// around a jump does not shrink the selection under the hand. What the log is
	// *not* drawing is the other question, asked against the drawn list.
	const a = msg({ node: "a" })
	const b = msg({ node: "b" })
	const c = msg({ node: "c" })
	const picked = chosen([a, b, c], ["c", "a", "b"])
	assert.deepEqual(picked.map((m) => m.node), ["a", "b", "c"], "held, in the box's order")
	assert.deepEqual(
		off_screen(picked, [a, c]).map((m) => m.node),
		["b"],
		"the drawn list says which of them nobody can see"
	)
	assert.deepEqual(
		off_screen(picked, []).map((m) => m.node),
		["a", "b", "c"],
		"a window that draws none of them: all of them"
	)
	assert.deepEqual(off_screen(picked, [a, b, c]), [], "and nothing when everything is drawn")
	// A pick whose message this device no longer holds is in neither list: it is
	// not a pick any more (nothing to show, nothing to act on).
	assert.deepEqual(chosen([a, c], ["a", "b"]).map((m) => m.node), ["a"])
	// The bar's words, in one spelling for the numeral's name and the mark beside it.
	assert.equal(count_said(3, 0), "3 selected")
	assert.equal(count_said(3, 2), "3 selected, 2 off-screen")
	assert.equal(OFF_SCREEN, "off-screen")
})

test("a pick nobody can see carries only the acts that want no row", () => {
	const one = msg({})
	const other = msg({ node: "other" })
	const shown = selection_acts([one], { mine: () => true, drawn: [one] })
	const hidden = selection_acts([one], { mine: () => true, drawn: [other] })
	const off = (acts) => acts.filter((x) => x.off).map((x) => x.id)
	assert.deepEqual(ids(shown), ["copy", "reply", "edit", "delete"], "drawn: the message's own acts")
	assert.deepEqual(ids(hidden), ["copy", "reply", "edit", "delete"], "off-screen: the same shape")
	assert.deepEqual(off(shown), [], "nothing is drawn off while it is on screen")
	assert.deepEqual(
		off(hidden),
		["reply", "edit"],
		"the forks are drawn off, never dropped — the bar keeps its shape"
	)
	assert.equal(hidden.find((x) => x.id === "edit").why, OFF_SCREEN_WHY, "and say why")
	assert.ok(!hidden.find((x) => x.id === "delete").off, "Delete names the node and wants no row")
	assert.ok(!hidden.find((x) => x.id === "copy").off, "Copy reads the words the copy holds")
	// **A refusal already has a sentence of its own** (`busy`): the one that
	// stands is the one that was already said, never a second lie stacked on it.
	const busy = selection_acts([one], { mine: () => true, busy: true, drawn: [other] })
	assert.equal(busy.find((x) => x.id === "edit").why, STILL)
	// A caller that cannot say what is drawn claims nothing (`Header.svelte` and
	// the App always can — this is the seam's own default).
	assert.deepEqual(off(selection_acts([one], { mine: () => true })), [])
	// A set is copy/delete, which are operations on the messages' own facts: the
	// shape does not move for a window, and never did.
	const three = [msg({ node: "a" }), msg({ node: "b" }), msg({ node: "c" })]
	assert.deepEqual(ids(selection_acts(three, { mine: () => true, drawn: [] })), ["copy", "delete"])
	// **And they are already what this needs them to be** — nothing was added to
	// make them work off a drawn message: Delete names the key (`store/turns.js`
	// sends `{drop: msg.node}`) and Copy reads the words the copy holds.
	const turns = readFileSync(new URL("./store/turns.js", import.meta.url), "utf8")
	assert.match(turns, /body: \{ drop: msg\.node \}/, "Delete is a node-key operation")
	assert.match(src, /msgs\.map\(\(m\) => m\.content\)\.join\("\\n\\n"\)/, "Copy reads the words, not the DOM")
})

test("the App counts over the held copy, and the bar says how many are out of sight", () => {
	// What `App.svelte` reads, and what it hands the header: the count over the
	// conversation's held messages, the off-screen half against the drawn list,
	// and the drawn list itself to the rule that draws the rowless acts off.
	assert.match(src, /\$: picked_msgs = selecting \? chosen\(\$held, selecting\) : \[\]/)
	assert.match(src, /\$: off_picked = selecting \? off_screen\(picked_msgs, \$drawn\) : \[\]/)
	assert.match(src, /drawn: \$drawn,/, "the acts are told what the log draws")
	assert.match(src, /picked=\{picked_msgs\.length\}/, "the numeral is the picks that still name a message")
	assert.match(src, /off_screen=\{off_picked\.length\}/, "and the count nobody can see")
	assert.match(head, /\{#if off_screen\}[\s\S]*?\{off_screen\} \{OFF_SCREEN\}/, "said in the bar")
	// …and the store hands it the held list, never only what is drawn.
	const views = readFileSync(new URL("./store/views.js", import.meta.url), "utf8")
	assert.match(views, /held_of\(\$tail, \$id \? \$copies\.get\(\$id\) \?\? null : null\)/)
})

test("a picked message wears the light on its own block, not on the lane", () => {
	// The owner's ask, 2026-10-04: *could we style the message selection a little
	// nicer*. The row is the whole lane — a short `Hi` was a wide empty rectangle
	// with the burst's clock line caught inside it — so the box belongs to the
	// message's **own block**: a person's `.band` (words and pictures, one block,
	// `UserMessage.svelte`) and her `.plate` (`AssistantMessage.svelte`), leaving the
	// clock and the name row outside it.
	assert.match(sheet, /\.msg\.picked > \.band,\n\.msg\.picked > \.plate \{/)
	assert.ok(!/^\.msg\.picked \{/m.test(sheet), "the lane itself pays nothing")
	// The wash goes **over** the plate's own colour, never instead of it: that colour
	// is a fact about the speaker (`--speech` mine, `--voice` theirs), and being
	// picked is not a reason for it to be a lie.
	assert.match(
		sheet,
		/\.msg\.user\.picked \.bubble,\n\.msg\.assistant\.picked > \.plate \{\n\tbackground-image: linear-gradient\(/
	)
	assert.ok(
		!/\.msg\.picked[^{]*\{\n\tbackground: /.test(sheet),
		"no `background` — a plate's own colour survives being picked"
	)
})
