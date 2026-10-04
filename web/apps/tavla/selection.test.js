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

import { chosen, key_of, leave, selection_acts, toggle } from "./lib/selection.js"
import { mine_of } from "./lib/acts.js"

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
		["copy", "edit", "delete"],
		"your own words: copy, edit, delete"
	)
	assert.deepEqual(
		ids(selection_acts([msg({ role: "assistant", author: "Lyra", name: "Lyra" })], {})),
		["copy", "retry", "delete"],
		"the box's answer: copy, retry, delete"
	)
	assert.deepEqual(
		ids(selection_acts([own], { mine: () => true, busy: true })).length,
		3,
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
		ids(selection_acts([msg({ node: "a", ghost: true, owed: true })], { mine })),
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
	assert.match(head, /aria-label=\{`\$\{picked\} selected`\}/, "the count is a numeral")
	assert.match(head, /<ActIcon id=\{act\.id\} size=\{18\} \/>/, "the acts are marks, not words")
	assert.match(head, /aria-label=\{act\.word\}/, "with every mark's name kept")
	assert.match(src, /acts=\{bar_acts\}/, "…and the App draws them from its own state")
})

test("a tap in the mode picks; a drag that selected text is not a tap", () => {
	assert.match(log, /picking=\{selecting !== null\}/, "the log hands the mode down")
	assert.match(user, /export let picking = false/, "the message holds it")
	assert.match(user, /\$: press_params = \{ picking, on_menu: on_acts, on_pick \}/, "and its press rules read it")
	assert.match(user, /use:press=\{press_params\}/)
	assert.match(log, /on_pick=\{\(\) => on_pick\(key_of\(msg\)\)\}/, "and a tap tells the log which key it picked")
	assert.match(user, /export let on_pick = \(\) => \{\}/)
	const press = readFileSync(new URL("./lib/press.js", import.meta.url), "utf8")
	assert.match(press, /picking/, "the press rules know the mode")
	assert.match(press, /had_selection/, "…and whether the press began with a selection already standing")
	assert.match(press, /window\.getSelection\(\)\?\.removeAllRanges\(\)/, "a stale selection is dropped, not picked under words")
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
