/**
 * **The message's own line** — the actions model's rules (`lib/acts.js`) and
 * the one drawing of them (`MsgLine.svelte`), held to both its promises:
 *
 * - a message's line is *inside* the message, at every message's foot, in
 *   every state — so no state of it can cover a word (`hover-box`'s strip lay
 *   over the box's last line) or stand between two messages (`meta-static`'s
 *   row of glyphs on a phone);
 * - it is drawn without a hover and sized for a hand — 28px for a desk
 *   pointer, 44 for a thumb — because the actions existed all along and
 *   nobody could find them;
 * - it offers *words* (`Copy`, `Retry`, `Edit`, `Delete`) rather than the
 *   three glyphs nobody could read, and it keeps its shape between states:
 *   an act refused right now is drawn `off`, not dropped;
 * - and the one state that has to outlive a pending answer settling into its
 *   saved node (`turns.rs` rekeys it; the `<article>` is rebuilt) is held
 *   above the log in `App.svelte`, not in the message.
 *
 * Plus the refusals the model is honest about: a drop the box refuses mid-turn
 * (409 "Still answering" — `ends.rs`) and a clipboard that says no are both
 * said in the line, never swallowed.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

import {
	STILL,
	acts_of,
	line_state,
	refusal_of,
	refusal_text,
	side_of,
	stamp_said,
} from "./lib/acts.js"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const src = read("./App.svelte")
const assistant = read("./AssistantMessage.svelte")
const user = read("./UserMessage.svelte")
const line = read("./MsgLine.svelte")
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

/** Everything from the line's own rule on: the rules that are *about* it. */
const line_css = scss.slice(scss.indexOf(".msg .msg-line {"))

const msg = (fields) => ({ role: "user", content: "morning — are we bringing the amp?", node: "n1", ...fields })

// ── the rule (`lib/acts.js`) ────────────────────────────────────────────

test("a line follows its bubble's side; the box's own words are the column's", () => {
	assert.equal(side_of(msg({}), { in_room: true, mine: true }), "right", "mine on the right")
	assert.equal(side_of(msg({ author: "bob" }), { in_room: true, mine: false }), "left", "theirs on the left")
	assert.equal(side_of(msg({}), {}), "right", "a one-to-one is all mine")
	assert.equal(
		side_of(msg({ role: "assistant", name: "Lyra" }), { in_room: true, mine: false }),
		"right",
		"the box's line keeps the document column's edge, in a room like anywhere else"
	)
})

test("a ghost's line says where the message stands, and only a ghost's does", () => {
	assert.equal(line_state(msg({ ghost: true, queued: true })), "Waiting to send.")
	assert.equal(line_state(msg({ ghost: true, failed: true })), "Didn't send.")
	assert.equal(line_state(msg({ ghost: true })), null, "on the wire the bubble's pulse says it")
	assert.equal(line_state(msg({})), null, "a saved message's state is its time")
})

test("the acts are the message's own, in one order, whoever is looking", () => {
	const ids = (list) => list.map((a) => a.id)
	assert.deepEqual(ids(acts_of(msg({}), { mine: true })), ["copy", "edit", "delete"])
	assert.deepEqual(
		ids(acts_of(msg({ role: "assistant", name: "Lyra" }), {})),
		["copy", "retry", "delete"]
	)
	assert.deepEqual(
		ids(acts_of(msg({ role: "assistant", content: "" }), {})),
		["retry", "delete"],
		"nothing said yet is nothing to copy — the stamp stays, for the drop"
	)
	assert.deepEqual(ids(acts_of(msg({ ghost: true, queued: true }), { mine: true })), ["copy"])
	assert.deepEqual(
		ids(acts_of(msg({ ghost: true, content: "" }), { mine: true })),
		[],
		"a ghost with no words has nothing to ask for — no stamp, so no lie"
	)
})

test("a room forks nothing, and drops only what is yours", () => {
	// Retry and edit are the assistant-chat's (`docs/tavla.md` §2): forking a
	// room for everyone is a shared history rewrite.
	assert.deepEqual(
		acts_of(msg({ role: "assistant", name: "Lyra" }), { in_room: true }).map((a) => a.id),
		["copy"],
		"the box's answer in a room: read it, or copy it"
	)
	assert.deepEqual(
		acts_of(msg({ author: "bob" }), { in_room: true, mine: false }).map((a) => a.id),
		["copy"],
		"somebody else's words are not yours to take out"
	)
	assert.deepEqual(
		acts_of(msg({}), { in_room: true, mine: true }).map((a) => a.id),
		["copy", "delete"],
		"your own line, in a room"
	)
})

test("an act refused right now is drawn off, not dropped: the row keeps its shape", () => {
	const busy = acts_of(msg({}), { mine: true, busy: true })
	assert.deepEqual(busy.map((a) => a.id), ["copy", "edit", "delete"], "same acts, same order")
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

test("the stamp names the message it opens, and a room's box by the name it answers to", () => {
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

// ── the drawing (`MsgLine.svelte`) ──────────────────────────────────────

test("one line, drawn by both message components, in every state", () => {
	assert.match(assistant, /import MsgLine from "\.\/MsgLine\.svelte"/)
	assert.match(user, /import MsgLine from "\.\/MsgLine\.svelte"/)
	assert.match(assistant, /<MsgLine \{msg\} \{acts\} \{on_acts\} \/>/)
	assert.match(user, /<MsgLine \{msg\} \{mine\} \{acts\} \{on_acts\} on_edit=\{start_edit\} \/>/)

	// The row used to be gated: `{#if !msg.pending && (!$busy || !last)}` — or
	// it stood only under a hand. Nothing may gate it now: the same line in
	// every state is the model.
	assert.ok(!/\{msg\.pending\}/.test(markup(assistant)), "the line is not hidden while pending")
	assert.ok(!/export let last/.test(assistant), "the last-message special case is gone")
	assert.ok(!/\.meta|\.actions/.test(markup(assistant) + markup(user)), "the old strip is gone")

	// A ghost and a saved message are one drawing, not two: the state moved
	// onto the line (`line_state`), and the two branches collapsed.
	assert.ok(!/\{:else if msg\.ghost\}/.test(user), "one branch for a ghost and a saved message")
	assert.match(user, /class:sending=\{msg\.ghost && !msg\.queued && !msg\.failed\}/)
})

test("the stamp is a real button, named, with its openness said", () => {
	assert.match(line, /class="stamp"/)
	assert.match(line, /aria-expanded=\{acts\}/, "a stamp that is open says so")
	assert.match(line, /aria-label=\{stamp_said\(msg, \{/, "and it names the message, not just itself")
	assert.match(line, /title="Message actions"/)
	assert.match(line, /<button[\s\S]*?on:click=\{toggle\}/, "the stamp is what opens the line")
	assert.ok(!/>[⧉↻✎✕]</.test(line), "no bare glyph stands for an action any more")
})

test("the acts are words, and the line says what just happened", () => {
	assert.match(line, /\{#each items as act \(act\.id\)\}/)
	assert.match(line, /\{act\.word\}<\/button>/)
	assert.match(line, /disabled=\{act\.off\}/, "an act refused now is drawn off")
	assert.match(line, /title=\{act\.off && act\.why \? act\.why : act\.said\}/, "with its reason")
	assert.match(line, /class="said" class:bad=\{said\.bad\} aria-live="polite"/, "a refusal is heard")
	assert.match(line, /Couldn't copy, select it by hand\./, "a refused clipboard is said")
	assert.match(
		line,
		/\$: if \(!acts && said\) say\(null\)/,
		"and what the line said goes with the open line: a refusal never lingers"
	)
	assert.match(line, /line_state|state\b/, "the ghost's state stands on the line")
	// A refused drop is the box's sentence, said where the act was — not
	// swallowed by a `disabled` button (`store.js`'s `delete_message`).
	assert.match(line, /const refused = await delete_message\(msg\)/)
	assert.match(line, /if \(refused\) say\(refused, true\)/)
})

test("the one state that must outlive a settle is held above the log", () => {
	assert.match(src, /let acts_at = null/, "App holds it, by the message's place in the log")
	assert.match(src, /acts=\{acts_at === i\}/, "and hands it down by that place")
	assert.equal(
		(src.match(/on_acts=\{\(open\) => \(acts_at = open \? i : null\)\}/g) ?? []).length,
		2,
		"both message components are told back the state they should be"
	)
	assert.match(src, /if \(acts_in !== \$current_id\)/, "another conversation closes it")
	assert.match(src, /closest\?\.\("\.msg \.msg-line"\)/, "a click outside the line puts it away")
	assert.match(src, /else if \(acts_at !== null\) acts_at = null/, "and so does Escape")
	assert.ok(
		!/acts_at/.test(assistant) && !/acts_at/.test(user),
		"no message keeps the state itself — the pending→saved swap rebuilds it"
	)
})

// ── the stylesheet ──────────────────────────────────────────────────────

test("the line is in the flow: it can cover no word and stand between no two messages", () => {
	const body = rule(scss, ".msg .msg-line")
	assert.match(body, /display: flex/)
	assert.match(body, /align-self: flex-end/)
	assert.ok(!/position: absolute/.test(body), "an overlay is exactly what it must not be")
	assert.ok(!/pointer-events:\s*none/.test(body), "and it is never unhittable")
	assert.match(
		body,
		/&\.left \{\n\t\talign-self: flex-start;\n\t\tflex-direction: row-reverse;/,
		"somebody else's line follows their bubble"
	)
	assert.ok(!/\.msg \.meta/.test(scss), "the hung corner is gone")
	assert.ok(!/min-width: 9\.75rem/.test(scss), "so is the widened short bubble it needed")
})

test("it is drawn without a hover, and a hand gets a box to hit", () => {
	const body = rule(scss, ".msg .msg-line")
	const stamp = rule(body, "\t.stamp")
	// Drawn, not revealed: the complaint that started this was that nobody
	// knew the actions were there. No `opacity: 0`, no `pointer-events: none`
	// — a quiet stamp, sized for the hand.
	assert.ok(!/opacity: 0;/.test(stamp), "the stamp is visible without a hover")
	assert.match(stamp, /opacity: 0\.7;/, "quiet, but drawn")
	assert.match(stamp, /width: 1\.75rem;/)
	assert.match(stamp, /height: 1\.75rem;/, "~28px for a desk pointer")
	const coarse = rule(body, "\t@media (pointer: coarse)")
	assert.match(coarse, /min-height: 2\.75rem/, "44px of line for a thumb")
	assert.match(rule(coarse, "\t\t.stamp"), /width: 2\.75rem;/, "and a 44px stamp")
	assert.match(rule(coarse, "\t\t.act"), /min-height: 2\.75rem;/)
	assert.match(
		rule(coarse, "\t\t.said"),
		/flex-basis: 100%/,
		"a refusal takes its own row rather than wrapping the acts under it"
	)
	// Hover brightens; it never reveals (there is nothing to reveal).
	assert.match(rule(line_css, ".msg:hover .msg-line,\n.msg:focus-within .msg-line"), /opacity: 1/)
})

test("a thumb sees the time — a hover-only fact would be missing there", () => {
	const body = rule(scss, ".msg .msg-line")
	assert.match(rule(body, "\t.at"), /opacity: 0;/, "a desk's time waits for the hand")
	assert.match(
		rule(line_css, "@media (hover: none)"),
		/\.at \{\n\t\topacity: 0\.8;/,
		"and stands for the thumb that is already there"
	)
})

// ── the empty state: the shapes, and not one word ──────────────────────

test("a new chat's screen carries no sentence, and needs no name", () => {
	// **The only words are the conversation's** (`docs/ui/plan.md` §The chat's
	// own silence): the threshold is the drawn answer shapes, so the sentence
	// that named the box there — and the derived name it needed — are gone.
	assert.ok(!/Ask \{called\} anything/.test(markup(src)), "the invitation sentence is gone")
	assert.ok(!/user_settings/.test(src), "…and the name it was built from")
	assert.match(markup(src), /class="answer-shapes"/, "the shapes are what stands")
})

// ── the composer: a failed chip is not a silent omission ────────────────

test("a send says what it left behind, and never holds the words for a file", () => {
	assert.match(src, /import \{ left_behind \} from "\.\/lib\/attach\.js"/)
	assert.match(src, /const left = left_behind\(\$attachments\)/)
	assert.match(src, /Sent without \{tray_note\.join\(", "\)\}/)
	assert.match(src, /if \(sent\?\.ok \|\| sent\?\.queued\)/, "a send that went, or is queued")
	assert.match(rule(scss, "footer"), /\.tray-note \{\n\t\tmargin: 0;/)
})

// ── it all still compiles ───────────────────────────────────────────────

test("every touched component still compiles, line and all", () => {
	for (const [name, text] of [
		["App.svelte", src],
		["AssistantMessage.svelte", assistant],
		["UserMessage.svelte", user],
		["MsgLine.svelte", line],
	]) {
		const { warnings } = compile(text, { generate: "dom", filename: name })
		assert.deepEqual(warnings.map((w) => `${w.code}: ${w.message}`), [], name)
	}
})
