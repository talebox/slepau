/**
 * **The fold on a long message** (`lib/long.js`, `Clamp.svelte`) — nothing capped a
 * message's own words but the drawing, and this is the drawing: the body is capped
 * at a height, cut with a fade, and **lifted one step at a time** by a real button
 * (`Show more` doubles what is on screen), while the bytes — Copy, the editor, the
 * export and the next turn's prompt — are never touched.
 *
 * What the cells pin: the height is one rule (`CLAMP_REM * 2^step`, a step and
 * never a fraction), what makes a message a candidate (words, a persisted node —
 * never the turn in flight — and **never the row the reader watched arrive**: a row
 * drawn while it was still being written stays whole while it is the log's newest,
 * and folds like any other once a newer row lands — and **never a row of the
 * conversation that is hers alone**: in her 1:1 the log *is* the conversation being
 * read, so nothing is capped there), that the fold is decided by one
 * measure of the drawn body and never by a guess at the words, the step map's own
 * rule, and the two seams the fold reaches through: the reply's jump taking **one
 * step** so a landing is a screenful, and the log holding the row the eye is on
 * where it stood (that arithmetic is pinned where the machinery lives,
 * `autoscroll.test.js`).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

import {
	CLAMP_REM,
	FADE_REM,
	arrival,
	clampable,
	cut_at,
	folds,
	height_at,
	line_of,
	next_step,
	step_of,
	step_to,
	step_up,
	steps,
} from "./lib/long.js"
import { to_node } from "./lib/jump.js"
import { re_size } from "./lib/re_size.js"

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8")
const scss = read("./index.scss")
const clamp = read("./Clamp.svelte")
const user = read("./UserMessage.svelte")
const assistant = read("./AssistantMessage.svelte")
const slot = read("./MsgSlot.svelte")
const log = read("./Log.svelte")
const app = read("./App.svelte")
const jump = read("./lib/jump.js")
/** Source with runs of whitespace flattened: a rule read across a line break. */
const flat = (text) => text.replace(/\s+/g, " ")

test("the fold's height is one rule: step 0 is the fold's own cap, and each step doubles it", () => {
	// **At least the box a person types in**: the composer caps its own field at
	// 12rem (`index.scss`), so a message that fits the field it was written in is
	// never folded, while a 5,000-word answer is a page and not a transcript.
	assert.match(scss, /textarea \{[\s\S]*?max-height: 12rem;/, "the composer's own cap")
	assert.ok(CLAMP_REM > 12 && CLAMP_REM <= 48, `a fold of ${CLAMP_REM}rem`)
	// A drawing's own short fade, well inside the height it fades.
	assert.ok(FADE_REM > 0 && FADE_REM < CLAMP_REM / 2, `a fade of ${FADE_REM}rem`)

	// **The one rule**: `CLAMP_REM * 2^step` — step 0 is the fold's own height, and
	// each step a reader takes doubles what is on screen.
	assert.equal(height_at(0), CLAMP_REM, "the fold is the collapsed height")
	assert.equal(height_at(1), CLAMP_REM * 2, "one tap doubles it")
	assert.equal(height_at(2), CLAMP_REM * 4)
	assert.equal(height_at(3), CLAMP_REM * 8)
	// **A step count is never anything but a whole multiple of the fold**: no step is
	// another step's fraction, and a count below the fold (which nothing here makes)
	// floors at it rather than drawing a shorter cap.
	for (const step of [-3, -1, 0, 1, 2, 7, 9]) {
		assert.equal(height_at(step) % CLAMP_REM, 0, `step ${step} is a whole fold`)
	}
	assert.equal(height_at(-1), CLAMP_REM, "below the fold is the fold itself")

	// **The sheet holds no second copy of the height**: the wrapper hands it the
	// rule's own number, out of the module.
	assert.match(clamp, /style=\{candidate \? `--clamp-h:\$\{height_at\(step\)\}rem;--clamp-fade:\$\{FADE_REM\}rem` : null\}/)
	assert.match(rule(scss, ".clamp.clamped .clamp-body"), /max-height: var\(--clamp-h\)/)
	const fold = scss.slice(scss.indexOf(".clamp.clamped .clamp-body"), scss.indexOf(".clamp-more {"))
	assert.ok(!/max-height:\s*[\d.]/.test(fold), "no second copy of the height in the sheet")

	// And a device's taste, never a box knob: no settings screen names it.
	assert.ok(!/clamp|fold a message/i.test(read("./ChatSettings.svelte")))
})

test("a message is a candidate for the fold only with words, a persisted node, and no watched arrival", () => {
	assert.equal(clampable({ role: "user", node: "n1", content: "morning" }), true)
	assert.equal(
		clampable({ role: "assistant", node: "n2", content: "It's 58°F." }),
		true,
		"her words are read off the same field the work strip reads (`lib/work.js::doing_of`)"
	)
	assert.equal(clampable({ node: "n1", content: "   \n " }), false, "spaces are not words")
	assert.equal(clampable({ node: "n1" }), false, "no words, no fold — a picture-only message")
	assert.equal(clampable({ content: "no node" }), false, "a ghost, an owed send: nowhere to hold an open row")
	assert.equal(
		clampable({ node: "n1", content: "the answer arriving", pending: true }),
		false,
		"**the turn in flight is drawn whole**"
	)
	assert.equal(clampable(null), false)
	assert.equal(clampable(undefined), false)

	// The seam this rides: the pending row's node is a placeholder, not a node
	// (`lib/messages.js`) — which is why `pending` is asked at all, and why the fold
	// is held by node key above the log (`App.svelte::long_steps`).
	assert.match(read("./lib/messages.js"), /a pending answer's node[\s\S]{0,40}is a placeholder/)

	// **…and never the row this device watched arrive** (`lib/long.js::arrival`): the
	// scene in front of the reader's own eyes — the log autoscrolled to the end of
	// that row while it was being written, so a cap landing on it the moment it is
	// saved is the snap the owner found.
	const her_answer = { role: "assistant", node: "n3", content: "a page of an answer" }
	const mine = { role: "user", node: "n4", content: "a long letter" }
	assert.equal(clampable(her_answer, "n3"), false, "**the row that landed in front draws whole**")
	assert.equal(clampable(her_answer, "n9"), true, "**the same row folds once a newer message lands**")
	assert.equal(clampable(her_answer), true, "**a row loaded from history** — never watched arriving — folds as today")
	assert.equal(clampable(her_answer, null), true, "an explicit `null` is the same fact: nothing was watched")
	// **The same rule belongs to a person's message** — the wrapper is shared, and a
	// message just sent is exactly as in front of your eyes as her answer is.
	assert.equal(clampable(mine, "n4"), false, "my own long message, the moment it came back saved")
	assert.equal(clampable(mine, "n3"), true, "and it folds when something newer lands over it")
})

test("the fold stands down in the conversation that is hers alone", () => {
	// **The rule** (`lib/long.js::clampable`'s `hers`): where the room is the box and
	// me, nobody else, the log *is* the conversation being read — not the many-voiced
	// room the fold keeps scannable — so nothing is a candidate and nothing is capped,
	// whatever the row's own facts. The owner's ask, 2026-10-07: *"can we take off that
	// show more on 1:1's with Lyra"*.
	const page = { role: "assistant", node: "n1", content: "a page of an answer" }
	const mine = { role: "user", node: "n2", content: "a long letter" }
	assert.equal(clampable(page, null, true), false, "her answer in her 1:1")
	assert.equal(clampable(mine, null, true), false, "and my own long words there")
	// The other facts do not matter in it: an arrival that would mark the row changes
	// nothing, because `hers` is asked before any of them.
	assert.equal(clampable(page, "n9", true), false, "no arrival needed")
	// **A step kept for such a row is harmless** (`App.svelte::long_steps`, by node
	// key): a step is not even a candidate's question, and `Clamp.svelte` draws no cap,
	// no measure and no button where no candidate stands.
	const kept = step_to(steps(), "n1", 3)
	assert.equal(step_of(kept, "n1"), 3, "a step stands for the row")
	assert.equal(clampable(page, null, true), false, "and the row is no candidate still")
	// Any other conversation is the fold it always was, and the default with it.
	assert.equal(clampable(page, null, false), true, "**a room of people, or a 1:1 with a person**")
	assert.equal(clampable(page, null), true, "and no `hers` handed in is today's fold")

	// **A draft with nobody named is hers too** — the greeting screen, before the row
	// exists — so a first answer is never folded either. It is the house's own pane
	// predicate, not a second rule written here.
	assert.match(
		flat(read("./lib/rooms.js")),
		/export const her_chat = \(room, me = ""\) => !!room\?\.assistant && others\(room\?\.members, me\)\.length === 0/
	)
})

test("the one new fact reaches every row: the App hands it to the log, the log to both roles, Clamp reads it", () => {
	// **The fact** is the house's own predicate for the pane (`lib/rooms.js::her_chat`),
	// computed once in the App where the chat on screen is known, and threaded down the
	// road every fold fact takes — never re-derived inside a message.
	assert.match(app, /import \{ her_chat, pane_hue \} from "\.\/lib\/rooms\.js"/)
	assert.match(flat(app), /\$: hers_alone = her_chat\(\$room, \$me\$\)/)
	assert.match(flat(app), /hers=\{hers_alone\}/)
	// The log carries it and hands it to both roles…
	assert.match(flat(log), /export let hers = false/)
	assert.match(flat(log), /\{hers\}/)
	// …each role passes it to the one wrapper…
	assert.match(
		flat(user),
		/<Clamp msg=\{msg\} arrived=\{arrived\} step=\{long_step\} on_more=\{on_more\} \{hers\}>/
	)
	assert.match(
		flat(assistant),
		/<Clamp msg=\{msg\} arrived=\{arrived\} step=\{long_step\} on_more=\{on_more\} \{hers\}>/
	)
	// …and the wrapper asks it of the module's own rule, with the other two facts.
	assert.match(flat(clamp), /export let hers = false/)
	assert.match(flat(clamp), /\$: candidate = clampable\(msg, arrived, hers\)/)

	// **No cap, no measure, no button, whatever step is stored** (`Clamp.svelte`): a
	// non-candidate hands the sheet no `--clamp-h`, and the measure's two states
	// (`over`, `fit`) go with it — so a step kept for the row
	// (`App.svelte::long_steps`, by node key) cannot leave a stale cap or a mark
	// behind, and the row is drawn whole.
	assert.match(flat(clamp), /\$: if \(!candidate\) \{ over = false fit = false \}/)
	assert.match(clamp, /class:clamped=\{candidate\}/)
})

test("the row the reader watched arrive: drawn while it was written, marked the moment it becomes itself", () => {
	// **The transition the mark is made of** (`lib/long.js::arrival`): the drawn
	// log's tail a moment ago (`seen`), the tail now (`tail`), and the mark a moment
	// ago. This is the whole of the rule — a pending answer's placeholder becoming the
	// saved answer, the ghost of a message just sent becoming the message.
	const writing = { role: "assistant", node: "zumiv", content: "half an ans", pending: true }
	const answer = { role: "assistant", node: "n7", content: "half an answer, whole" }
	const sent = { role: "user", content: "a long letter", ghost: true, client_id: "c1" }
	const saved = { role: "user", node: "n5", content: "a long letter" }

	// The turn in flight is no persisted row yet: nothing has landed, so the mark
	// stands where it stood (a placeholder is a row the reader is watching arrive,
	// and it has not become itself).
	assert.equal(arrival(null, writing, null), null, "a placeholder is not an arrival")
	assert.equal(arrival(writing, writing, "n3"), "n3", "a row still being written spends nothing")
	// …and the moment it is saved, this device watched that row arrive.
	assert.equal(arrival(writing, answer, null), "n7", "the placeholder became this node, in front of the eye")
	assert.equal(arrival(sent, saved, null), "n5", "a message just sent is watched arriving too")

	// **Nothing newer has landed**: the same node is at the tail, so the mark stands.
	assert.equal(arrival(answer, answer, "n7"), "n7", "the row the reader watched land is still standing")
	// A ghost above it — a send of the reader's own still on its way — is no
	// persisted row either: the answer is still the newest node in the log.
	assert.equal(arrival(answer, sent, "n7"), "n7", "a row still on its way does not spend the mark")
	// **A newer row lands**: the mark is spent, and the row it named folds like any
	// other — the one way a watched row ever folds.
	assert.equal(arrival(answer, saved, "n7"), null, "a newer node at the tail spends the mark")

	// **A row the log already held is no arrival**: the first draw of a chat, a
	// reload, a chat opened later — nothing here watched it land, so the fold is
	// today's fold.
	assert.equal(arrival(null, answer, null), null, "a row already at the tail when the log is first drawn")
	assert.equal(arrival(answer, answer, null), null, "and one held across draws is not made one by drawing it")
	// A re-slice from history, a window, another chat's log: a different node at the
	// tail spends it.
	assert.equal(arrival(answer, { role: "assistant", node: "n2", content: "older" }, "n7"), null)

	// **Never the height, never the words**: the mark decides only whether
	// `clampable` caps the drawing at all — no cap, no measure, no button.
	assert.equal(clampable(answer, arrival(writing, answer, null)), false, "the two rules meet")
})

test("the mark lives in the log — read off the drawing, and every way it clears", () => {
	// **Where it lives** (`Log.svelte::arrived`): the log's own, read off `$drawn` on
	// every draw, and deliberately **not** held in the App with `long_steps` and the
	// open menus — those are key-held so a settle and a re-slice *cannot* drop them,
	// and this mark must drop on both (`lib/long.js::arrival`).
	assert.match(log, /import \{ arrival, step_of \} from "\.\/lib\/long\.js"/)
	assert.match(flat(log), /let arrived = null/)
	assert.match(flat(log), /let tail_seen = null/)
	assert.match(flat(log), /\$: watch_tail\(\$drawn\)/)
	assert.match(
		flat(log),
		/function watch_tail\(list\) \{ const tail = list\.length \? list\[list\.length - 1\] : null arrived = arrival\(tail_seen, tail, arrived\) tail_seen = tail \}/
	)
	// **The switch clears it by hand**: two chats' tails are two different rows, and
	// the row the old log was still writing must not mark the new one.
	assert.match(flat(log), /arrived = null tail_seen = null \}/)
	// …and the App holds no second copy of it: `arrived` is not a prop of the log.
	assert.ok(!/arrived/.test(app), "the mark is the log's own, read off the drawing it holds")

	// **It reaches the wrapper through both roles**, which are one rule: `Clamp` is
	// the one wrapper, and it reads the mark off the message's own node.
	assert.match(flat(log), /arrived=\{arrived\}/)
	assert.match(flat(clamp), /export let arrived = null/)
	assert.match(flat(clamp), /\$: candidate = clampable\(msg, arrived, hers\)/)
})

test("the fold is decided by one measure of the drawn body — never by a guess at the words", () => {
	// **The cut**: the body's own drawn height past the cap the row stands at.
	assert.equal(cut_at({ scrollHeight: 500 }, 384), 116, "more words than the cap draws")
	assert.equal(cut_at({ scrollHeight: 384 }, 384), 0, "a body that fits: no cut")
	assert.equal(cut_at({ scrollHeight: 100 }, 384), 0, "never less than nothing")
	assert.equal(cut_at(null, 384), 0, "an element that is not drawn hides nothing")

	// **And the cut has to be worth a tap**: under a line of the body's own leading
	// no words are left out — the last line is drawn, its descenders clipped at most —
	// so it is no fold, and the row is drawn whole instead (the owner, 2026-10-07:
	// *"show more on things that only expand literally a few pixels … just show it no
	// need for show more"*).
	assert.equal(folds(116, 25.6), true, "four lines hidden: a real fold")
	assert.equal(folds(26, 25.6), true, "a line and a bit: words left out")
	assert.equal(folds(25.6, 25.6), false, "exactly a line: nothing but the descenders")
	assert.equal(folds(6, 25.6), false, "a few pixels: just show it")
	assert.equal(folds(6, 0), true, "a leading nothing can read is the old answer: any cut folds")

	// **The line is the body's own drawn leading** — the browser's computed
	// `line-height`, which is what the words are really drawn at. A sheet that names a
	// number computes to px; `normal` is no height to read, and then nothing is slack.
	const style = (lineHeight) => () => ({ lineHeight })
	assert.equal(line_of({}, style("25.6px")), 25.6)
	assert.equal(line_of({}, style("normal")), 0, "the sheet says nothing this module can read")
	assert.equal(line_of({}, style("-2px")), 0, "and no negative leading")
	assert.equal(line_of(null, style("25.6px")), 0, "nothing to ask")
	assert.equal(line_of({}, null), 0, "no style to ask with: nothing is slack")

	// **The measure is taken against the cap this step draws**, out of the module's own
	// rule (`height_at`, in the same rem the sheet caps with) rather than off
	// `clientHeight`: a row **drawn whole** because its cut was a sliver has no
	// `clientHeight` cap to read, and a picture that lands in it still has to be
	// measured against the cap it would wear. A candidate is capped *before* it is
	// measured (`class:clamped={candidate}`), so a long row never flashes open for a
	// frame.
	// **The measure is re-taken by the body's own *drawn* size**
	// (`lib/re_size.js`: a `ResizeObserver`, never a markup observer, never a
	// one-shot timed to a lifecycle hook): the cap lands with the sheet, so a row
	// drawn before it had a size at all — the sheet arriving after the row, a row
	// drawn inside a `display: none` branch, a pane that was not on screen yet —
	// was measured once, as fitting, and kept that answer for ever: no `Show more`
	// anywhere. A body is drawn differently when its box is, which is the thing
	// the measure actually reads.
	assert.match(flat(clamp), /use:re_size=\{judge\}/)
	assert.match(
		read("./lib/re_size.js"),
		/new ResizeObserver\(run\)/,
		"the re-take rides the browser's own layout signal"
	)
	assert.ok(!/afterUpdate/.test(clamp), "no one-shot measure on a lifecycle hook")
	assert.match(
		flat(clamp),
		/const judge = \(node\) => { if \(!node\) return const cut = cut_at\(node, height_at\(step\) \* root_px\(\)\) over = candidate && folds\(cut, line_of\(node\)\)/
	)
	assert.match(clamp, /class:clamped=\{candidate\}/)
	assert.ok(!/\.length/.test(clamp), "never a character count")
})

test("a cut under a line is no fold: the row is drawn whole, and no mark is drawn", () => {
	// **The one state read back off the measure** (`Clamp.svelte`'s `fit`): a sliver of
	// a cut takes the cap away instead of buying a button for a couple of pixels — the
	// owner's *"just show it no need for show more"*. Its own state, and never the same
	// as a body that fits: a row drawn whole is still measured against the cap.
	assert.match(flat(clamp), /fit = candidate && cut > 0 && !over/)
	assert.match(flat(clamp), /class:clamped=\{candidate\} class:fit class:over/)

	// The sheet's own half: the cap comes off and the body is drawn whole. Written
	// **after** the cap's own rule on purpose — the two selectors have the same
	// specificity, so the order here is the rule.
	assert.match(rule(scss, ".clamp.fit .clamp-body"), /max-height: none/)
	assert.ok(
		scss.indexOf(".clamp.fit .clamp-body") > scss.indexOf(".clamp.clamped .clamp-body"),
		"the cap comes off after it was put on"
	)
})

test("the measure's re-take rides the body's own size — and a node nobody can watch still gets its pass", () => {
	// **The size shell's own contract** (`lib/re_size.js`): the pass is taken **now**,
	// on the element the caller bound, and taken again whenever that element's *drawn*
	// size changes — never on a markup change (a `MutationObserver` sees the words
	// move and never the box), and never on a lifecycle hook that fires before the
	// cap has landed. What a body is *drawn* to is the only thing that can change the
	// measure's answer, so it is the only thing watched.
	const node = { scrollHeight: 500, clientHeight: 384 }
	const calls = []
	const watched = []
	let stopped = 0
	let made = null
	const real = globalThis.ResizeObserver
	globalThis.ResizeObserver = class {
		constructor(pass) {
			made = this
			this.pass = pass
		}
		observe(el) {
			watched.push(el)
		}
		disconnect() {
			stopped += 1
		}
	}
	try {
		const action = re_size(node, (el) => calls.push(el))
		assert.deepEqual(calls, [node], "the pass is taken now, on the bound element")
		assert.deepEqual(watched, [node], "and it is that element's own size that is watched")
		made.pass()
		assert.equal(calls.length, 2, "a size the browser reports re-takes the measure")
		action.destroy()
		assert.equal(stopped, 1, "and the watch is let go with the element")
	} finally {
		if (real === undefined) delete globalThis.ResizeObserver
		else globalThis.ResizeObserver = real
	}

	// **A failure is never silent, and a node nobody can watch is no exception**: the
	// pass is still taken now (a browser without the constructor, a stub in a cell),
	// and a node that is not there is nothing to measure rather than a throw.
	const bare = []
	const action = re_size(node, (el) => bare.push(el))
	assert.deepEqual(bare, [node], "the pass is taken with the watch the browser cannot give")
	action.destroy()
	assert.equal(
		typeof re_size(null, () => assert.fail("a missing node is not measured")).destroy,
		"function",
		"a node that is not there is nothing to measure, never a throw"
	)

	// And the wrapper wears it (`Clamp.svelte`), which is the only place the shell is
	// reached from.
	assert.match(flat(clamp), /bind:this=\{box\} use:re_size=\{judge\}/)
})

test("the button is drawn only while the body overruns at the step it stands at", () => {
	// **`Show more` is the measure's own child** (`over`, the browser's answer at this
	// step's height, `lib/long.js::overflows`): drawn only where the body still
	// overruns, so a cap the words now fit promises nothing and shows no button.
	// **There is no `Show less`**: the fold is lifted a step at a time and never put
	// back by a tap.
	assert.match(
		flat(clamp),
		/\{#if over\} <button class="clamp-more" aria-expanded=\{step > 0\} on:click=\{more\}> Show more <\/button> \{\/if\}/
	)
	assert.ok(!/<button[^>]*>\s*Show less/.test(flat(clamp)), "one road: no step back")
	// **And the tap asks for the step that leaves no sliver behind**: the clamp reads
	// the body's own two numbers and asks `lib/long.js::next_step` — one step, or one
	// further where that step would have hidden less than a fold.
	assert.match(flat(clamp), /const more = \(\) => \{/)
	assert.match(
		flat(clamp),
		/next_step\(step, \{ whole: box\.scrollHeight, fold: box\.clientHeight \/ 2 \*\* Math\.max\(0, step\), \}\)/
	)
	// **What only a browser can decide**: whether a given body overruns a given
	// height. The pure module's `overflows` is that question handed the two numbers,
	// and *which* numbers a real body's box reports is the drawing's own answer — read
	// after layout, re-read whenever the body is drawn differently (`use:re_size`), and
	// never known to a cell here. The rule around it is what these cells can hold.
	assert.match(flat(clamp), /<div class="clamp-body" bind:this=\{box\} use:re_size=\{judge\}> <slot \/>/)
})

test("the step map: one Map of node keys, the fold at 0, and a new Map for every step", () => {
	let map = steps()
	assert.equal(map.size, 0, "every row folded to begin with")
	assert.equal(step_of(map, "n1"), 0, "a key it does not hold is the fold")

	// **One road, and it is up**: a tap on `Show more` adds one step, and there is no
	// step back — nothing folds a row by a tap.
	map = step_up(map, "n1")
	assert.equal(step_of(map, "n1"), 1, "a tap adds one step")
	map = step_up(map, "n1")
	assert.equal(step_of(map, "n1"), 2, "and again")
	assert.equal(height_at(step_of(map, "n1")), CLAMP_REM * 4, "the cap doubled twice")

	// **A new Map, never the one handed in**: Svelte draws on the new value — the
	// shape the ledger's own fold keeps (`App.svelte::work_keys`).
	const before = steps()
	const up = step_up(before, "n1")
	assert.equal(before.size, 0, "the map handed in is not written")
	assert.notEqual(up, before)

	// The App holds it by node key, per conversation, and asks the module's own rules
	// of it: `more_long` sets the step the clamp asked for (`next_step`'s answer,
	// never a raw doubling), and `expand_node` is the jump's own one step from the fold.
	assert.match(app, /let long_steps = steps\(\)/)
	assert.match(flat(app), /\$: if \(long_in !== \$current_id\) { long_in = \$current_id long_steps = steps\(\) }/)
	assert.match(
		flat(app),
		/function more_long\(key, step\) { long_steps = step_to\(long_steps, key, step\) }/
	)
})

test("a tap takes the last sliver with it: a step that would hide less than a fold is one step further", () => {
	// The owner's ruling, 2026-10-04: *if clicking on a show more leaves less than the
	// default first height of text behind another show more (unfold that last one
	// automatically)*. A fold is 384px here (24rem at a 16px root), and the cap at
	// `step` is `fold * 2^step` px, which `lib/long.js::next_step` is handed.
	const fold = 384
	const cap_at = (step) => height_at(step) * 16

	// A body just past the fold: the first tap covers it whole.
	assert.equal(next_step(0, { whole: 400, fold }), 1)
	assert.ok(cap_at(1) >= 400, "the first tap covers it")

	// A body 50rem tall: one tap would leave 2rem hidden — less than a fold — so the
	// tap takes that step too and the whole message lands.
	assert.equal(next_step(0, { whole: 800, fold }), 2, "the sliver goes with the tap")
	assert.ok(cap_at(2) >= 800, "and the body is covered")

	// A body tall enough to leave a whole fold or more: the plain doubling, one step
	// per tap, and the button is honest about it.
	assert.equal(next_step(0, { whole: fold * 3 + 1, fold }), 1, "a screenful or more left")
	assert.equal(next_step(0, { whole: fold * 8, fold }), 1, "far more left: one step")
	// From a step already above the fold the same rule holds.
	assert.equal(next_step(2, { whole: fold * 4 + 10, fold }), 3, "ten px short is a sliver")

	// Total: a body nobody measured is the plain doubling, never a stuck row.
	for (const bad of [{}, { whole: 0, fold }, { whole: 100, fold: 0 }, undefined]) {
		assert.equal(next_step(1, bad), 2, "the plain doubling")
	}
})

test("the body is capped and cut by the drawing: a fade at the cut, a real button to lift it", () => {
	const capped = rule(scss, ".clamp.clamped .clamp-body")
	assert.match(capped, /max-height: var\(--clamp-h\)/)
	assert.match(capped, /overflow: hidden/, "cut, never a scroller inside the body")

	// **The cut is a fade, not an edge** — and a mask rather than a colour laid over
	// the words: the ground under them is not one colour to lay (`--speech` mine,
	// `--voice` a voice's, the pane's own wash under her 1:1 prose).
	const faded = rule(scss, ".clamp.clamped.over .clamp-body")
	assert.match(faded, /-webkit-mask-image: linear-gradient\(to bottom, #000 calc\(100% - var\(--clamp-fade\)\), transparent\)/)
	assert.match(faded, /^\s*mask-image: linear-gradient\(/m)

	// **The ledger's own pattern is not copied**: a body is read, so it is capped and
	// tapped — never a second scroll box inside the log (`index.scss`'s `.ledger
	// .thought`/`.raw`, 16rem and `overflow: auto`, is for what she asked and what
	// came back).
	assert.ok(!/overflow: auto/.test(fold_section()), "no inner scroll on a message's body")

	// The mark: **the message's own last line** — drawn in flow under the cut, never
	// over a word, and held by the box that holds the message (a voice's plate, a
	// person's bubble, the document column where her words are the message). Quiet at
	// rest and full ink under the hand, and **drawn, never hover-only**: a finger has
	// no hover to find it with, and a fold nobody can find is a clamp nobody can lift.
	const more = rule(scss, ".clamp-more")
	assert.match(more, /cursor: pointer/)
	assert.ok(!/position: absolute/.test(more), "in flow under the cut: it never prints over a word")
	assert.match(more, /background: none/, "no ground at rest — the chip was the thing the owner refused")
	assert.match(more, /opacity: 0\.7/, "quiet until a hand is on it")
	// …and under the hand it is the mark it always was: full ink, and the ground it
	// takes there rather than at rest.
	const lit = rule(scss, ".clamp-more:hover,\n.clamp-more:focus-visible")
	assert.match(lit, /opacity: 1/, "full ink under the hand")
	assert.match(lit, /background: var\(--background-alt/, "the ground the mark takes under the hand")
	// On the message's own side, like the plate it folds: hers left, mine right.
	assert.match(more, /align-self: flex-start/)
	assert.match(rule(scss, ".msg.user .clamp-more"), /align-self: flex-end/, "my own bubble wears it on its right")
})

test("the fold is one wrapper, and both roles draw their own words through it", () => {
	assert.match(user, /<Clamp msg=\{msg\} arrived=\{arrived\} step=\{long_step\} on_more=\{on_more\} \{hers\}>/)
	assert.match(assistant, /<Clamp msg=\{msg\} arrived=\{arrived\} step=\{long_step\} on_more=\{on_more\} \{hers\}>/)

	// And the body is its slot, whole: the wrapper is handed the message for one
	// question (`clampable`) and never reads its words.
	assert.match(flat(clamp), /<div class="clamp-body" bind:this=\{box\} use:re_size=\{judge\}> <slot \/>/)
	assert.ok(!/msg\.content/.test(clamp), "the wrapper never touches the words")

	// **What is not folded**: the files (a picture is not something to hide behind a
	// tap), her work (the strip and the ledger a tap opens), and the editor — the
	// fold wraps the words' own drawing and nothing else.
	assert.ok(user.indexOf("<Clamp") > user.indexOf("<MediaBand files={msg.attachments} />"))
	assert.ok(assistant.indexOf("<Clamp") > assistant.indexOf("<Work msg={msg}"))
	assert.ok(user.indexOf("<Clamp") > user.indexOf("<div class=\"edit-box\">"))

	// Her own column's rhythm survives the fold, and a room's plate is untouched:
	// in a room the parts pay their own margins, as they always did.
	assert.match(flat(scss), /\.msg\.assistant:not\(\.participant\) \.plate \.clamp-body { display: flex; flex-direction: column; gap: 0\.35rem; }/)
})

test("the fold cuts the drawing, never the bytes", () => {
	// Copy reads the message itself, the editor opens on its own words, the export is
	// the box's own markdown bytes and the next turn's prompt carries them whole:
	// none of that road runs through the fold.
	assert.match(app, /navigator\.clipboard\.writeText\(msg\.content\)/)
	assert.match(user, /edit_text = msg\.content/)
	assert.match(
		read("./lib/export_md.js"),
		/export const href = \(id\) => `\/tavla\/conversations\/\$\{id\}\/export`/
	)
	assert.match(read("./store/turns.js"), /reply_to/)
	// And nothing here makes a shorter string: the clamp is a class and an overflow.
	assert.ok(!/\.slice\(|\.substring\(|substr\(/.test(clamp), "the words are handed in whole")
})

test("the jump steps its target up once before it lands: a clamped stub is no landing", async () => {
	// A root with one drawn row, and the three things the seam touches recorded.
	const calls = []
	const el = {
		scrollIntoView: (opts) => calls.push(["scroll", opts.block]),
		classList: { add: () => {}, remove: () => {} },
	}
	const root = { querySelector: (sel) => (sel === ".log" ? { dataset: {} } : el) }
	const expanded = []
	const frames = []
	const found = await to_node("n1", {
		root,
		lit_ms: 0,
		expand: (key) => expanded.push(key),
		wait: async () => frames.push(1),
	})
	assert.equal(found, el)
	assert.deepEqual(expanded, ["n1"], "the target's own body, stepped up once by the key the jump was told")
	assert.equal(frames.length, 1, "and one frame for the drawing before anything is measured or scrolled")
	assert.deepEqual(calls, [["scroll", "center"]])

	// With no expander there is nothing to open, and the jump is the jump it was.
	const bare = []
	await to_node("n1", { root, lit_ms: 0, wait: async () => bare.push(1) })
	assert.deepEqual(bare, [], "no expander, no extra frame to wait on")

	// The bar hands it the App's own expander, one level up the row it stands in.
	assert.match(slot, /export let expand = null/)
	assert.match(slot, /to_node\(bar\.node, \{ open: open_window, expand \}\)/)
	assert.match(flat(jump), /if \(expand\) { expand\(key\) await wait\(\) }/)
	assert.match(flat(log), /on_expand=\{on_expand\}/)
	assert.match(flat(user), /expand=\{on_expand\}/)
	assert.match(flat(assistant), /expand=\{on_expand\}/)
})

test("a fold is the log's own act to land: the row the eye is on stands where it stood", () => {
	// The tap comes back through the log: the row is read before the fold
	// (`hold_place`), the fold is given a frame to be drawn, and the place is resumed
	// after it (`resume_place`, through the log's own `place_held`) — the very
	// machinery a page landing above the eye uses, and **every step lands this way**.
	// The arithmetic is that one (`lib/autoscroll.js::park_shift`, pinned in
	// `autoscroll.test.js`): the log's scroll grows by exactly the height that landed
	// above the held row, and by nothing where the growth landed below it.
	assert.match(
		flat(log),
		/async function more_long\(key, step\) { const held = log_el \? hold_place\(log_el, key\) : null on_more\(key, step\) await next_frame\(\) await place_held\(held\) }/
	)
	// The App steps the key up one, and each row asks the module's own rule for how far
	// it stands.
	assert.match(flat(log), /long_step=\{step_of\(long_steps, key\)\}/)
	assert.match(flat(log), /on_more=\{\(step\) => more_long\(key, step\)\}/)
})

test("every component touched still compiles with no warnings", () => {
	for (const [name, text] of [
		["Clamp.svelte", clamp],
		["UserMessage.svelte", user],
		["AssistantMessage.svelte", assistant],
		["MsgSlot.svelte", slot],
		["Log.svelte", log],
		["App.svelte", app],
	]) {
		const { warnings } = compile(text, { generate: "dom", filename: name })
		assert.deepEqual(warnings.map((w) => `${w.code}: ${w.message}`), [], name)
	}
})

/** The fold's own section of the sheet (`lib/long.js`'s rules): from its heading to
 *  the ledger's `.clamp-more` mark. */
function fold_section() {
	return scss.slice(scss.indexOf("// ── **The fold on a long message**"), scss.indexOf(".clamp-more {"))
}

/** One SCSS rule by selector, brace-balanced (the house's own reader). */
function rule(text, selector) {
	const at = text.indexOf(`${selector} {`)
	assert.ok(at > -1, `${selector} has a rule`)
	const from = at + selector.length + 1
	let depth = 0
	for (let i = from; i < text.length; i++) {
		if (text[i] === "{") depth++
		else if (text[i] === "}") {
			depth--
			if (depth === 0) return text.slice(from + 1, i)
		}
	}
	assert.fail(`${selector}'s rule closes`)
}
