/**
 * **The message's own facts** — the acts model's rules (`lib/acts.js`) and
 * the drawings of them, held to the human's ruling ("lets do ii", WhatsApp's
 * shape):
 *
 * - the time is **stated once per burst, above the message** (the owner's
 *   ruling, 2026-09-28: one voice's messages under a minute apart share one
 *   clock — `lib/runs.js::time_marks`): a line of its own in the flow, on the
 *   message's own side, always drawn — and *nothing* stands **beside** a plate
 *   any more (no gutter, no lane, no row, no floor under a plate's width). A
 *   message inside a burst states nothing; its hover still carries its own
 *   instant and relative phrase;
 * - **nothing else stands under a message**: the `.msg-line` row is gone —
 *   from the stylesheet, from both message components, and from the log;
 * - the acts are **behind the hand**: a small `⋯` at the message's own block's
 *   top corner (`GutterAct.svelte`), a right-click (`lib/press.js`), and a
 *   menu that names its items (`MsgMenu.svelte`) — and *marks*, never words
 *   standing in the flow: every mark's name is its `title`/`aria-label`;
 * - a state takes the time's slot as a mark — a clock, a red `!` — and **a
 *   failure is never silent**: its sentence is the mark's `aria-label`, and
 *   the mark is the act's own door (a refused send opens Send again /
 *   Delete);
 * - and the one state that has to outlive a pending answer settling into its
 *   saved node (`turns.rs` rekeys it; the `<article>` is rebuilt) is held
 *   above the log in `App.svelte`, not in the message.
 *
 * Plus the refusals the model is honest about: a drop the box refuses mid-turn
 * (409 "Still answering" — `ends.rs`) and a clipboard that says no are both
 * said where the act was, never swallowed.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

import {
	STILL,
	acts_of,
	line_state,
	mine_of,
	refusal_of,
	refusal_text,
	side_of,
	stamp_said,
} from "./lib/acts.js"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const src = read("./App.svelte")
const log = read("./Log.svelte")
const head = read("./Header.svelte")
const chips = read("../../common/comps/FaceStack.svelte")
const drawer = read("./Sidebar.svelte")
const assistant = read("./AssistantMessage.svelte")
const user = read("./UserMessage.svelte")
const slot = read("./MsgSlot.svelte")
const gutter = read("./GutterAct.svelte")
const menu = read("./MsgMenu.svelte")
const composer = read("./Composer.svelte")
const icon = read("./ActIcon.svelte")
const scss = read("./index.scss")

/** The template only — the scripts and a component's own stylesheet out of the way. */
const markup = (s) => s.slice(s.lastIndexOf("</script>") + "</script>".length).split("<style>")[0]

/** One SCSS rule by selector, brace-balanced, so a pin cannot be met by a
 *  neighbour's line. */
function rule(text, selector) {
	const at = text.indexOf(`${selector} {`)
	assert.ok(at > -1, `${selector} has a rule`)
	const from = at + selector.length + 1 // the selector's own `{`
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

const msg = (fields) => ({ role: "user", content: "morning — are we bringing the amp?", node: "n1", ...fields })

// ── the rule (`lib/acts.js`) ────────────────────────────────────────────

test("a message's side follows its author; the box's own words are the column's", () => {
	assert.equal(side_of(msg({}), { in_room: true, mine: true }), "right", "mine on the right")
	assert.equal(side_of(msg({ author: "bob" }), { in_room: true, mine: false }), "left", "theirs on the left")
	assert.equal(side_of(msg({}), {}), "right", "a one-to-one is all mine")
	assert.equal(
		side_of(msg({ role: "assistant", name: "Lyra" }), { in_room: true, mine: false }),
		"right",
		"the box's own words keep the document column's edge, in a room like anywhere else"
	)
})

test("mine is whose message it is, and a ghost is always the device's own", () => {
	assert.equal(mine_of(msg({}), {}), true, "a one-to-one is all mine")
	assert.equal(mine_of(msg({ author: "bob" }), { in_room: true, me: "alice" }), false)
	assert.equal(mine_of(msg({ author: "alice" }), { in_room: true, me: "alice" }), true)
	assert.equal(
		mine_of(msg({ author: "bob", ghost: true }), { in_room: true, me: "alice" }),
		true,
		"a ghost has not left this device yet — whoever's name is on it"
	)
	assert.equal(
		mine_of(msg({ role: "assistant", name: "Lyra" }), { in_room: true, me: "alice" }),
		false,
		"the box's words are not a person's"
	)
})

test("a state is a mark with its sentence a hover away, and only a ghost has one", () => {
	assert.deepEqual(
		line_state(msg({ ghost: true, queued: true })),
		{ id: "queued", mark: "clock", said: "Waiting to send.", bad: false },
		"queued: a clock, whose words are Waiting to send."
	)
	assert.deepEqual(
		line_state(msg({ ghost: true, failed: true })),
		{ id: "failed", mark: "!", said: "Didn't send.", bad: true },
		"refused: a red !, whose words are Didn't send."
	)
	assert.equal(line_state(msg({ ghost: true })), null, "on the wire the bubble's pulse says it")
	assert.equal(line_state(msg({})), null, "a saved message's state is its time")
})

test("the acts are the message's own, in one order, whoever is looking", () => {
	const ids = (list) => list.map((a) => a.id)
	assert.deepEqual(ids(acts_of(msg({}), { mine: true })), ["copy", "reply", "edit", "delete"])
	assert.deepEqual(
		ids(acts_of(msg({ role: "assistant", name: "Lyra" }), {})),
		["copy", "reply", "retry", "delete"],
		"the box's own answer can be answered too"
	)
	assert.deepEqual(
		ids(acts_of(msg({ role: "assistant", content: "" }), {})),
		["retry", "delete"],
		"nothing said yet is nothing to copy — the menu stays, for the drop"
	)
	assert.deepEqual(
		ids(acts_of(msg({ ghost: true, queued: true, node: undefined }), { mine: true })),
		["copy"],
		"a *live* ghost is one in flight and has no node: the box may already hold it, so nothing here un-sends it"
	)
	assert.deepEqual(
		ids(acts_of(msg({ ghost: true, content: "" }), { mine: true })),
		[],
		"a ghost with no words has nothing to ask for — no mark, so no lie"
	)
})

test("a message the device still owes the box is the device's to fix or drop", () => {
	// The failed-send reachability finding, pinned: a *refused* ghost used to
	// be offered nothing but Copy — no act anywhere fixed it. The `!` opens
	// these (WhatsApp's own: tap the `!` → send again / delete).
	const failed = acts_of(
		msg({ ghost: true, owed: true, failed: true, content: "send me", node: undefined }),
		{
			mine: true,
		}
	)
	assert.deepEqual(failed.map((a) => a.id), ["copy", "again", "delete"])
	assert.equal(failed.find((a) => a.id === "again").word, "Send again")
	const queued = acts_of(msg({ ghost: true, owed: true, queued: true, node: undefined }), {
		mine: true,
	})
	assert.deepEqual(queued.map((a) => a.id), ["copy", "delete"], "a queued one can be dropped")
	// A live ghost (owed false) keeps Copy alone: `store.js`'s `messages`
	// marks only what the queue holds.
	assert.deepEqual(
		acts_of(msg({ ghost: true, node: undefined }), { mine: true }).map((a) => a.id),
		["copy"]
	)
})

test("a room forks nothing, and drops only what is yours", () => {
	// Retry and edit are the assistant-chat's (`docs/tavla.md` §2): forking a
	// room for everyone is a shared history rewrite. Reply is nobody's fork — it
	// leaves the message and points back at it — so it is there in a room too.
	assert.deepEqual(
		acts_of(msg({ role: "assistant", name: "Lyra" }), { in_room: true }).map((a) => a.id),
		["copy", "reply"],
		"the box's answer in a room: read it, answer it, or copy it"
	)
	assert.deepEqual(
		acts_of(msg({ author: "bob" }), { in_room: true, mine: false }).map((a) => a.id),
		["copy", "reply"],
		"somebody else's words are not yours to take out — but they are yours to answer"
	)
	assert.deepEqual(
		acts_of(msg({}), { in_room: true, mine: true }).map((a) => a.id),
		["copy", "reply", "delete"],
		"your own line, in a room"
	)
})

test("an act refused right now is drawn off, not dropped: the menu keeps its shape", () => {
	const busy = acts_of(msg({}), { mine: true, busy: true })
	assert.deepEqual(
		busy.map((a) => a.id),
		["copy", "reply", "edit", "delete"],
		"same acts, same order"
	)
	const edit = busy.find((a) => a.id === "edit")
	assert.equal(edit.off, true)
	assert.equal(edit.why, STILL, "and the reason is the sentence the box would have said")
	assert.equal(busy.find((a) => a.id === "copy").off, false, "copying what is on screen is honest")
	assert.equal(
		busy.find((a) => a.id === "delete").off,
		false,
		"a drop mid-turn is the box's refusal to give, not ours to pre-empt"
	)
})

test("the mark names the message it opens, and a room's box by the name it answers to", () => {
	assert.equal(stamp_said(msg({}), {}), "Actions for your message")
	assert.equal(stamp_said(msg({ role: "assistant" }), {}), "Actions for this answer")
	assert.equal(
		stamp_said(msg({ author: "bob", name: "bob" }), { in_room: true, mine: false }),
		"Actions for bob's message"
	)
	assert.equal(
		stamp_said(msg({ role: "assistant", name: "household-big" }), {
			in_room: true,
			assistant_name: "Lyra",
		}),
		"Actions for Lyra's answer",
		"one box, one name — the view's name is the model's, the room's is the box's"
	)
	assert.equal(
		stamp_said(msg({ role: "assistant" }), { in_room: true }),
		"Actions for the box's answer",
		"no name to say is not a name invented"
	)
})

test("a refusal reads as a sentence, never as a status or a page", () => {
	assert.equal(refusal_of("409 Still answering. Change it once it's done, or stop it."), STILL)
	assert.equal(
		refusal_of("404 That message isn't in this conversation."),
		"That message isn't in this conversation."
	)
	assert.equal(
		refusal_text("502 <html><body>nginx</body></html>"),
		"Couldn't reach the box just now.",
		"a page is not a sentence"
	)
	assert.equal(refusal_of("Couldn't reach /tavla just now"), "Couldn't reach /tavla just now")
})

// ── the drawings ───────────────────────────────────────────────────────

test("the time is the clock time beside the message's plate, never a day word", () => {
	// `lib/time.js::time_of` is the one clock reading and `when` the triple
	// (time.test.js); this is where they are read — the clock on screen, the
	// instant a machine reads, the hover.
	assert.match(slot, /import \{ time_of, when \} from "\.\/lib\/time\.js"/)
	assert.match(slot, /\$: at = when\(msg\?\.at, \{ ago \}\)/, "the message's own line is the one rule")
	assert.match(
		slot,
		/\$: said = msg\?\.at \? time_of\(msg\.at\) : null/,
		"the visible reading is the clock time"
	)
	assert.match(slot, /\{said\}/, "…and it is what stands on screen")
	assert.match(slot, /datetime=\{at\.datetime\}/)
	assert.match(slot, /title=\{at\.title\}/, "the relative reading and the absolute instant are a hover away")
	assert.ok(!/\{at\.text\}/.test(slot), "no day word (or date) stands on a message's line any more")
	assert.ok(!/PassedSince/.test(markup(slot)), "no ticking phrase stands in the flow any more")

	// Both messages carry their facts — and **they stand in one row**: the burst's
	// clock, and the speaker's face and name **in the clock's own row** where a
	// name is owed (the owner's ask, 2026-09-28: *on a new message in a group chat
	// can we have the person's face/name show up in the same row as the clock* —
	// and only where it is already owed: `lib/rooms.js`'s two rules, a room's run
	// head). One clock describes a whole *burst* (`lib/runs.js::time_marks`), so
	// nothing stands **beside** a plate any more — no gutter, no lane, no row
	// reserved inside a plate, no floor under a plate's width — and the numeral is
	// always drawn (a screen you hold has no hand to summon it with).
	assert.match(
		user,
		/<MsgSlot[\s\S]{0,60}\{msg\}[\s\S]{0,400}who=\{owes_name \? msg\.name \|\| msg\.author : ""\}[\s\S]{0,160}face=\{msg\.author \? face : null\}/,
		"a person's message carries it, above the band"
	)
	assert.match(
		assistant,
		/<MsgSlot \{msg\} \{stated\} box=\{true\} who=\{owes_name \? \$assistant_name \|\| msg\.name : ""\} expand=\{on_expand\} \/>/,
		"the box's answer carries its own"
	)
	// **The names are the ones they always were** — `person_name_owed` /
	// `box_name_owed`, a room's run head, once per run — and only their *row*
	// moved: neither message draws a `who` of its own any more, and `MsgSlot`
	// draws the face, the name and the clock as the one line they are.
	assert.match(
		user,
		/\$: owes_name =\n\t\t\$in_room && !mine && run_head && person_name_owed\(\$room\.others\)/,
		"a pair still owes no name"
	)
	assert.match(assistant, /\$: owes_name = run_head && box_name_owed\(\$room\.others\)/)
	assert.ok(
		!/<span class="who">/.test(markup(user) + markup(assistant)),
		"no who row of their own — it stands in the clock's now"
	)
	assert.match(slot, /<span class="msg-slot time-slot">/, "the message's facts are one row")
	assert.match(slot, /\{#if who\}[\s\S]{0,500}\{#if msg\?\.at && stated\}/, "the name before the clock")
	assert.match(
		slot,
		/<UserImg size=\{16\} user=\{face\.user\} photo=\{face\.photo\} \/>/,
		"the disc a person wears on every other surface"
	)
	assert.match(slot, /<LyraMark size=\{16\} \/>/, "and hers where the words are the box's")
	assert.ok(
		user.indexOf("<MsgSlot") < user.indexOf('class="band"'),
		"and it stands above what was said"
	)
	assert.match(rule(scss, ".msg .time-slot"), /display: flex/, "in the flow, never placed")
	assert.ok(!/position: absolute/.test(rule(scss, ".msg .time-slot")), "never absolute")
	assert.match(rule(scss, ".msg .at"), /opacity: 0\.7/, "drawn always — desk and hand alike")
	assert.ok(!/\$time-lane|\$time-gap/.test(scss), "no lane, no gutter air, anywhere")
	assert.ok(!/band-slot/.test(user + scss), "no corner plate over a picture either")
	// **The rule the view asks** (`lib/runs.js::time_marks`): the head of a burst
	// states the time, the rest of it say nothing — and the drawn list is a window,
	// so the rule is told what stands above it (`store/views.js::edges`,
	// `lib/messages.js::predecessor`): a first row the window did not earn states no
	// clock of its own.
	assert.match(log, /import \{ is_run_head, time_marks \} from "\.\/lib\/runs\.js"/)
	assert.match(
		log,
		/\$: marks = new Set\(\n\t\ttime_marks\(\$drawn, new Date\(\), \$edges\.before\)\.map\(\(m\) => key_of\(\$drawn\[m\.i\]\)\)\n\t\)/,
		"the log draws the rule's own answer, told the window's own predecessor"
	)
	assert.match(log, /stated=\{marks\.has\(key\)\}/, "and hands each message its own")

	// The **state** takes the time's slot — and it is the one thing never
	// hidden: a failure is never silent, and the mark is the act's door.
	assert.match(slot, /\{#if state\}/, "the state stands in the slot's place")
	assert.match(slot, /\{:else if who \|\| \(msg\?\.at && stated\)\}/, "and a burst's head states its time")
	assert.match(
		rule(read("./UserMessage.svelte").split("<style>")[1], ".band-wrap"),
		/min-width: 0/,
		"the picture is still a flexible child"
	)
})

test("the state mark takes the time's slot, is named, and opens the acts that fix it", () => {
	assert.match(slot, /class="state-mark"/)
	assert.match(slot, /title=\{state\.said\}/, "the sentence is the mark's title")
	assert.match(slot, /aria-label=\{state\.said\}/, "…and its name")
	assert.match(slot, /class:bad=\{state\.bad\}/, "a refusal is the loud one")
	assert.match(slot, /state\.mark === "!"/, "the refused mark is the `!`")
	assert.match(slot, /<ActIcon id="queued" size=\{14\} \/>/, "a queued one is the clock mark")
	assert.match(
		slot,
		/on:click\|stopPropagation=\{\(e\) => on_acts\?\.\(anchor_below\(e\.currentTarget\)\)\}/,
		"and the mark is the acts' own door — no failure without a way out of it"
	)
	assert.ok(!/Didn't send\.[^"]*<\/?span/.test(markup(slot)), "the sentence is never drawn")

	// The media message is not an exception: its pictures and its words are one
	// block, the slot stands above both like any other message's, and the corner
	// plate that used to hang over a picture is gone with the lane it sat in.
	assert.match(user, /<MsgSlot[\s\S]{0,60}\{msg\}[\s\S]{0,120}\{state\}[\s\S]{0,240}\{stated\}/)
	assert.match(user, /<div class="band-wrap">\s*<MediaBand files=\{msg\.attachments\} \/>/)
})

test("the acts are marks behind the hand: the gutter ⋯, the menu that names them", () => {
	// One mark per message that has acts, both message components — and **a child
	// of the block it hugs** (`GutterAct.svelte`'s own doc): the band a person's
	// message is, the plate her answer is, the editor while it is open, and the row
	// itself only where there is no block to hug at all.
	assert.match(user, /<GutterAct[\s\S]*?say=\{stamp_said\(msg, \{ in_room: \$in_room, mine \}\)\}/)
	assert.match(assistant, /<GutterAct[\s\S]*?say=\{stamp_said\(msg, \{ in_room: \$in_room, mine: false \}\)\}/)
	assert.equal(
		(user.match(/<GutterAct/g) ?? []).length,
		3,
		"the band's, the editor's, and the row's own where there is no block"
	)
	assert.equal(
		(assistant.match(/<GutterAct/g) ?? []).length,
		2,
		"the plate's, and the row's own for her wordless answer"
	)
	assert.match(user, /<div class="band">[\s\S]*?<GutterAct[\s\S]*?\/>\n\t\t\t<\/div>/, "the band's mark is inside the band")
	assert.match(
		assistant,
		/<div class="plate">[\s\S]*?<GutterAct[\s\S]*?\/>\n\t\t<\/div>/,
		"and the plate's inside the plate"
	)
	assert.match(gutter, /\{#if items\.length\}/, "no acts, no mark — a button that opens nothing is a lie")
	assert.match(gutter, />⋯<\/button>/, "the mark itself")
	assert.match(gutter, /aria-expanded=\{open\}/, "and it says whether its menu is open")
	assert.match(gutter, /title=\{say\}/, "named: which message these acts are about")
	// **No gutter prop decides a side**: the corner is the sheet's, keyed on the
	// row's own shape (`index.scss`) — never on `lib/acts.js::side_of`, whose right
	// gutter her 1:1 mark shared while her words stood on the left.
	assert.ok(!/export let side/.test(gutter), "no side prop: the sheet places the mark")
	assert.ok(
		!/side_of/.test(user + assistant),
		"and the drawing never asks which side a message stands on — the block it hugs says"
	)

	// The menu: deliberately opened, so it names its items — icon *and* label.
	assert.match(menu, /\{#each items as act \(act\.id\)\}/)
	assert.match(menu, /<ActIcon id=\{act\.id\} \/>/)
	assert.match(menu, /<span class="word">\{act\.word\}<\/span>/)
	assert.match(menu, /disabled=\{act\.off\}/, "an act refused now is drawn off")
	assert.match(menu, /title=\{act\.off && act\.why \? act\.why : act\.said\}/, "with its reason")
	assert.match(menu, /\{#if said\}[\s\S]*?<RefusalMark \{said\} \/>/, "a refusal is said where the act was")
	assert.match(menu, /role="menu" aria-label=\{say\}/, "and the menu names the message it is about")

	// Every mark keeps its name: the icons are the house's own vocabulary.
	assert.match(icon, /id === "copy"/)
	assert.match(icon, /id === "retry" \|\| id === "again"/)
	assert.match(icon, /id === "edit"/)
	assert.match(icon, /id === "reply"/, "and the reply arrow, the act that leaves the message")
	assert.match(icon, /id === "delete"/)
	assert.match(icon, /aria-hidden="true"/)
})

test("the press rules: the browser's menu over a selection, the app's everywhere else", () => {
	const press = read("./lib/press.js")
	assert.match(press, /node\.addEventListener\("contextmenu", menu\)/)
	assert.match(
		press,
		/export function opens_menu/,
		"the rule is one pure function, so a test can hold it without a browser"
	)
	assert.match(press, /if \(selected \|\| shift\) return "native"/, "a selection, and Shift, are the browser's own menu")
	assert.match(press, /pointer !== "mouse" && prose/, "a finger on prose is the platform's own")
	assert.match(
		press,
		/node\.addEventListener\("pointerdown", down\)[\s\S]*?setTimeout/,
		"a finger's hold is the app's own clock, not the platform's contextmenu — the event a phone does not fire over words"
	)
	assert.match(press, /node\.addEventListener\("pointerup", stop\)/, "…and a hand that lifts, slides off or is cancelled drops it")
	assert.match(press, /e\.preventDefault\(\)/, "anywhere else the app's menu opens")
	assert.match(press, /export function over_prose/)
	assert.match(
		press,
		/opens_menu\(\{ picking: !!params\.picking, pointer, prose: over_prose\(e\.target\) \}\) !== "app"/,
		"a finger's press is classified at the hand, and one the platform's own gets no timer at all"
	)
	assert.match(press, /export function press/)
	// Selection mode's tap, and the drag that is still a drag.
	assert.match(press, /selection_text\(\) && !had_selection/, "a drag that selected text is not a pick")
	assert.match(press, /Math\.hypot\(e\.clientX - down_at\.x, e\.clientY - down_at\.y\) > 6/, "a hand that moved is selecting words, not tapping")
	assert.match(press, /node\.addEventListener\("click", click, true\)/, "a pick, not the lightbox under it")
	// Nothing here is `user-select: none`: prose and code stay selectable.
	assert.ok(!/user-select\s*:/.test(press + scss + slot + user), "no user-select anywhere in the band")
})

test("the one state that must outlive a settle is held above the log", () => {
	assert.match(src, /let menu_key = null/, "App holds it, by the message's node key")
	// The log hands it down by that key — both message components are told the
	// key they were asked from (`Log.svelte`), and the App keeps the state.
	assert.match(log, /on_acts=\{\(at\) => on_acts\(key, at\)\}/, "and hands it down by that key")
	assert.equal(
		(log.match(/on_acts=\{\(at\) => on_acts\(key, at\)\}/g) ?? []).length,
		2,
		"both message components are told the key they were asked from"
	)
	assert.match(src, /if \(menu_in !== \$current_id\)/, "another conversation closes it")
	assert.match(src, /closest\?\.\("\.msg-menu, \.gutter-act, \.state-mark"\)/, "a click outside the menu puts it away")
	assert.match(src, /if \(menu_key !== null\) menu_key = null/, "and so does Escape")
	assert.match(
		src,
		/if \(sidebar\?\.escape\(\) \|\| header\?\.escape\(\)\) return\n\t\tif \(menu_key !== null\) menu_key = null\n\t\telse if \(selecting !== null\) leave_selecting\(\)/,
		"the ladder stays ordered: the surfaces' own transients first (picker, then the header's menus), then the menu, then the mode"
	)
	assert.ok(
		!/menu_key/.test(assistant) && !/menu_key/.test(user),
		"no message keeps the state itself — the pending→saved swap rebuilds it"
	)
})

test("one owner of the window's keydown: each surface answers `escape()`", () => {
	// §2 trap 3: if Header and Sidebar each registered their own window
	// listener, Escape's priority would be registration order. They answer for
	// their own transients instead, and the App orders them.
	assert.match(head, /export function escape\(\)/, "the header answers for its menus")
	assert.match(
		head,
		/if \(menu_open\) \{[\s\S]*?return true[\s\S]*?return effort\?\.escape\(\) \?\? false/,
		"the ⋯ first, then the effort control it hosts — the order the old ladder kept"
	)
	// **The effort control answers for its own menu** (`Effort.svelte`), wherever
	// it stands: the header hands its `escape()`/`click_away()`/`close()` over, and
	// so does the settings screen (the owner's ruling moved the control there for
	// a room with people she is in).
	const effort = read("./Effort.svelte")
	assert.match(effort, /export function escape\(\)/, "the control answers for its menu")
	assert.match(effort, /if \(!effort_open\) return false/, "and only when it is open")
	assert.match(effort, /export function click_away\(e\)/, "and for a click elsewhere")
	assert.match(effort, /export function close\(\)/, "and for a chat switch")
	assert.match(drawer, /export function escape\(\)/, "the drawer answers for its group picker")
	assert.match(drawer, /if \(!group_picking\) return false/, "…and only that comes first in the App's ladder")
	// **The chat's own settings screen**, which stands over the chat itself:
	// its delete's confirm is put away first, and the screen only after it.
	const settings = read("./ChatSettings.svelte")
	assert.match(settings, /export function escape\(\)/, "the settings screen answers too")
	assert.match(
		settings,
		/if \(effort\?\.escape\(\)\) return true[\s\S]*?if \(!confirming\) return false[\s\S]*?confirming = false[\s\S]*?return true/,
		"its effort menu, then its confirm, the screen after"
	)
	assert.match(settings, /export function click_away\(e\)/, "and for a click elsewhere")
	assert.match(src, /if \(settings\?\.escape\(\)\) return/, "and the App asks it before anything else")
	const hooks = (text) => (text.match(/^\s*<svelte:window/gm) ?? []).length
	assert.equal(
		hooks(src) +
			hooks(head) +
			hooks(drawer) +
			hooks(log) +
			hooks(composer) +
			hooks(read("./Wait.svelte")) +
			hooks(effort),
		1,
		"and exactly one window hook stands in the app (a comment naming it is not one)"
	)
})

test("the App binds the instances it calls", () => {
	// §2 trap 1's other half: a child's `export function` is reachable only
	// through its instance, and a `?.` on an unbound name is silence, not a
	// crash — no test, no console, nothing. The split cut the header out of the
	// App and left it called (`escape`, `click_away`, `close_menus`) with
	// nothing behind it, so both of the header's menus outlived a click
	// anywhere, a chat switch and Escape. Every component the App talks to
	// through an instance has to be bound to one.
	const called = new Set([...src.matchAll(/(?:^|[\s(])([a-z_]+)\?\./gm)].map((m) => m[1]))
	let bound = 0
	for (const [, Comp] of src.matchAll(/import (\w+) from "\.\/\w+\.svelte"/g)) {
		const handle = Comp.toLowerCase()
		if (!called.has(handle)) continue
		bound++
		assert.match(
			src,
			new RegExp(`<${Comp}[\\s\\S]{0,400}?bind:this=\\{${handle}\\}`),
			`the App calls \`${handle}?.…\`, so <${Comp}> has to be bound to it`
		)
	}
	assert.ok(bound >= 3, `the App calls its children through instances (found ${bound})`)
})

test("a refusal is said once, where the act was — in the menu or in the bar", () => {
	assert.match(src, /const refused = await send_again\(msg\)/)
	assert.match(src, /if \(refused\) menu_said = refused/, "a refused send again is said in the menu")
	assert.match(src, /const refused = msg\.ghost \? drop_owed\(msg\) : await delete_message\(msg\)/)
	assert.match(src, /if \(refused\) \{\s*sel_said = refused\s*return\s*\}/, "and a refused drop in the bar keeps the mode")
	assert.match(src, /menu_said = COPY_REFUSED/, "a refused clipboard is said — one sentence (cut 5)")
	assert.match(head, /\{COPY_REFUSED\}/, "…and the header's own note reads the same constant")
	assert.match(read("./lib/acts.js"), /export const COPY_REFUSED = "Couldn't copy, select it by hand\."/, "one home, beside STILL")
	assert.match(head, /<RefusalMark said=\{said\} \/>/, "the bar's refusal is the mark")
	const mark = read("./RefusalMark.svelte")
	assert.match(mark, /title=\{said\}/, "a refusal's sentence is its mark's title")
	assert.match(mark, /aria-label=\{said\}/, "…and its name")
	assert.match(mark, /\{#if open\}/, "a tap brings the words themselves")
	assert.ok(
		!/said\) say\(/.test(src) && !/class="said"/.test(src),
		"the old line's transient sentence is gone with the line"
	)
})

// ── selectability, and the stylesheet ──────────────────────────────────

test("nothing about a message is unhideable text: the bubble is selectable prose", () => {
	// The human's own "ii": a drag still selects text and a long-press on prose
	// is still the platform's. No rule may take the selection away.
	for (const rule_text of [scss, read("./UserMessage.svelte"), read("./AssistantMessage.svelte"), slot]) {
		assert.ok(!/user-select\s*:/.test(rule_text), "no user-select in the message band")
	}
})

test("the line under every message is gone — from the flow and from the sheet", () => {
	assert.ok(!/msg-line/.test(scss), "no `.msg-line` rule anywhere")
	assert.ok(!/MsgLine/.test(src + user + assistant), "no component imports it")
	assert.ok(!/\.acts\b/.test(rule(scss, ".msg")), "and the in-flow acts row is gone with it")
	const gutter_css = rule(scss, ".msg .gutter-act")
	assert.match(gutter_css, /position: absolute/, "the gutter mark costs the block's flow nothing")
	assert.match(gutter_css, /opacity: 0;/, "quiet until the hand comes")
	assert.match(
		rule(scss, ".msg:hover .gutter-act,\n.msg:focus-within .gutter-act"),
		/opacity: 0\.6/,
		"and under the hand it comes to"
	)
	// **The mark hugs the message's own block** (the owner's ruling, 2026-10-04:
	// *shouldn't it show Next to the user's message so if message is on left side it
	// shows on top right corner + 10 x px and vice versa*): `100%` is the block's own
	// edge, `+ 0.6rem` the ~10px the owner drew, and the sides name the **row's own
	// shape** — a block that hugs the row's left wears the mark on its right, one
	// that hugs the row's right on its left. `top: -0.35rem` is the message's own
	// `gap`: the mark's box stops at the facts line above it, which stands in the
	// mark's own column (the clock is right-aligned above my bubble and left-aligned
	// under theirs), so it never covers the clock.
	assert.match(
		rule(
			scss,
			".msg.user.other > .band > .gutter-act,\n.msg.assistant.participant > .plate > .gutter-act"
		),
		/top: -0\.35rem;\n\tleft: calc\(100% \+ 0\.6rem\);/,
		"a left-hand block wears the mark on its right, 10px out, under the facts line"
	)
	assert.match(
		rule(scss, ".msg.user.mine > .band > .gutter-act,\n.msg.user.mine > .edit-box > .gutter-act"),
		/top: -0\.35rem;\n\tright: calc\(100% \+ 0\.6rem\);/,
		"…and a right-hand block — my words, and the editor while it is open — on its left"
	)
	// **The rows with nothing beside the block** — her 1:1 document, whose plate is
	// the row's whole width, and a row with no block at all (her wordless answer,
	// and a message handed in with neither words nor files) — keep the mark where it
	// has always stood for them: the outer gutter, straddling the row's top edge
	// (nothing of the message stands at its x there), and the row's **free corner**
	// under the width where that gutter runs out.
	assert.match(
		rule(scss, ".msg > .gutter-act,\n.msg.assistant:not(.participant) > .plate > .gutter-act"),
		/top: -0\.875rem;\n\tright: -2\.25rem;/,
		"the outer gutter, where there is nothing beside the block"
	)
	// …and **the width query places nothing else** (the owner's rule holds at every
	// width): a block with a lane of its own never asks the window how wide it is.
	const narrow = rule(scss, "@media (max-width: 68rem)")
	assert.ok(!/\btop:/.test(narrow), "the width block decides no vertical placement")
	assert.ok(
		!/\.band > \.gutter-act|participant > \.plate > \.gutter-act/.test(narrow),
		"no hugging mark is placed by the width"
	)
	assert.match(
		narrow,
		/\.msg\.user\.mine > \.gutter-act \{\n\t\tright: auto;\n\t\tleft: 0\.6rem;/,
		"mine's free corner is the row's left — the side its own facts do not stand on"
	)
	assert.match(
		narrow,
		/\.msg\.assistant > \.gutter-act,\n\t\.msg\.assistant:not\(\.participant\) > \.plate > \.gutter-act \{\n\t\tright: 0\.6rem;/,
		"and hers the row's right, where the head's clock and her prose begin"
	)
	// …and the editor at ≤40rem, where its own cap makes the box *the row*: there is
	// no lane beside it, so the mark stands in the box's own top corner rather than
	// hanging off the pane, where the scroller's padding box would cut it away.
	assert.match(
		scss,
		/@media \(max-width: 40rem\) \{\n\t\.msg\.user\.mine > \.edit-box > \.gutter-act \{\n\t\tright: auto;\n\t\tleft: 0\.6rem;/,
		"the editor's own width has no lane beside it at ≤40rem"
	)
	// **A desk keeps the mark at every width.** A finger has no hover anywhere to
	// find it with — the header's selection mode is its road — so only a machine
	// with no hovering pointer at all goes without (`any-hover`).
	assert.match(
		rule(scss, "@media (any-hover: none)"),
		/\.msg \.gutter-act \{\n\t\tdisplay: none;/,
		"a finger, with no hover to find the mark with, gets no mark"
	)
	// …and a picked message wears the island's own light on its **own block**, not
	// on the lane (the owner's ask, 2026-10-04: *could we style the message
	// selection a little nicer*) — the whole rule, and why, is pinned where the
	// selection is (`selection.test.js`, "a picked message wears the light on its
	// own block, not on the lane").
	assert.match(
		rule(scss, ".msg.picked > .band,\n.msg.picked > .plate"),
		/outline: 1px solid color-mix/,
		"the box hugs the message's own block"
	)
})

// ── the empty state: the shapes, and not one word ──────────────────────

test("a new chat's screen carries no sentence, and needs no name", () => {
	// **The only words are the conversation's** (`docs/ui/plan.md` §The chat's
	// own silence): the threshold is the drawn answer shapes, so the sentence
	// that named the box there — and the derived name it needed — are gone.
	assert.ok(!/Ask \{called\} anything/.test(markup(log)), "the invitation sentence is gone")
	assert.match(markup(log), /class="answer-shapes"/, "the shapes are what stands")
})

// ── the composer: a failed chip is not a silent omission ────────────────

test("a send says what it left behind, and never holds the words for a file", () => {
	// The composer's own (`Composer.svelte`): the words and the tray are one
	// component's, with `sendable` (`lib/attach.js`) the one guard over both.
	// What a paste *is* comes from the same file (`pasted`, and the household
	// rule behind it), so a long paste and a file cannot drift apart.
	assert.match(composer, /import \{[^}]*left_behind[^}]*sendable[^}]*\} from "\.\/lib\/attach\.js"/)
	assert.match(composer, /pasted\(read_clipboard\(e\.clipboardData\)/)
	assert.match(composer, /const left = left_behind\(\$attachments\)/)
	assert.match(composer, /Sent without \{tray_note\.join\(", "\)\}/)
	assert.match(composer, /disabled=\{!can_send\}/, "the mark reads the one guard")
	assert.match(composer, /if \(!can_send\) return/, "…and so does the handler behind it")
	assert.match(scss, /\.tray-note \{\n\t\tmargin: 0;/)
})

// ── it all still compiles ───────────────────────────────────────────────

test("every touched component still compiles, marks and all", () => {
	for (const [name, text] of [
		["App.svelte", src],
		["Wait.svelte", read("./Wait.svelte")],
		["Composer.svelte", composer],
		["Log.svelte", log],
		["Header.svelte", head],
		["Sidebar.svelte", drawer],
		["AssistantMessage.svelte", assistant],
		["Work.svelte", read("./Work.svelte")],
		["UserMessage.svelte", user],
		["MsgSlot.svelte", slot],
		["GutterAct.svelte", gutter],
		["MsgMenu.svelte", menu],
		["RefusalMark.svelte", read("./RefusalMark.svelte")],
		["ActIcon.svelte", icon],
		["ChatSettings.svelte", read("./ChatSettings.svelte")],
		["Members.svelte", read("./Members.svelte")],
		["NewGroup.svelte", read("./NewGroup.svelte")],
		["PeopleMark.svelte", read("./PeopleMark.svelte")],
		["FaceStack.svelte", chips],
	]) {
		const { warnings } = compile(text, { generate: "dom", filename: name })
		assert.deepEqual(warnings.map((w) => `${w.code}: ${w.message}`), [], name)
	}
})
