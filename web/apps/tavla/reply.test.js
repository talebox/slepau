/**
 * **The reply** — the rule (`lib/reply.js`), the jump (`lib/jump.js`) and the
 * drawings that read them (`MsgSlot.svelte`'s bar, `Composer.svelte`'s chip),
 * held to the owner's ruling: *the whole point IS the tap to jump*. A reply is
 * a **reference, never a copy** — the bar names the message that was answered
 * and the tap lands on it; a long quoted message is never trimmed, the drawing
 * clamps (`ellipsis`).
 *
 * The box's four wire facts are pinned here too: `reply` is **absent** on a
 * message that answers nothing; when present it is `{node, gone, author,
 * preview}` with `author` a display name (`Lyra` for the box); `preview` may be
 * empty and the bar must still draw and still jump; `gone: true` means the
 * target is not in this transcript — the same bar, its words in the
 * `title`/`aria-label`, no tap.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

import {
	PICTURE,
	REPLY_DROP,
	REPLY_GONE,
	REPLY_GOTO,
	REPLY_SAID,
	REPLY_WORD,
	preview_of,
	readable_markdown,
	ref_of,
	reply_of,
	reply_said,
} from "./lib/reply.js"
import { acts_of } from "./lib/acts.js"
import { selection_acts } from "./lib/selection.js"
import { LIT, LIT_MS, jumping, mark_jump, to_node } from "./lib/jump.js"

const read = (name) => readFileSync(new URL(name, import.meta.url), "utf8")
const slot = read("./MsgSlot.svelte")
const composer = read("./Composer.svelte")
const icon = read("./ActIcon.svelte")
const user = read("./UserMessage.svelte")
const assistant = read("./AssistantMessage.svelte")
const log = read("./Log.svelte")
const jump = read("./lib/jump.js")
const scss = read("./index.scss")
const acts_src = read("./lib/acts.js")
const app = read("./App.svelte")

/** Source with runs of whitespace flattened: a rule read across a line break. */
const flat = (text) => text.replace(/\s+/g, " ")

const template = (s) =>
	s.slice(s.lastIndexOf("</script>") + "</script>".length).split("<style>")[0]
const markup = (s) => template(s)

const user_msg = (fields) => ({ role: "user", content: "morning", node: "n1", ...fields })

// ── the rule (`lib/reply.js`) ────────────────────────────────────────────

test("a message that answers nothing carries no reply — the key is absent, not null", () => {
	// Fact 1: `reply` is absent like `parts`, never present-with-nulls.
	assert.equal(reply_of(user_msg({})), null, "no reply key at all")
	assert.equal(reply_of(user_msg({ reply: null })), null)
	assert.equal(reply_of(undefined), null)
	// …and a `reply` with no address points nowhere, so it is not drawn either.
	assert.equal(reply_of(user_msg({ reply: { gone: false, author: "sara" } })), null)
	const real = { node: "bafoj", gone: false, author: "sara", preview: "the lake one is from 2019" }
	assert.deepEqual(reply_of(user_msg({ reply: real })), real, "read as it arrives, whole")
})

test("the reference a tap builds is the shape the box hands back", () => {
	const u = ref_of(user_msg({ node: "n2", author: "sara", content: "the lake one\nis from 2019" }))
	assert.deepEqual(u, {
		node: "n2",
		gone: false,
		author: "sara",
		preview: "is from 2019",
	})
	// The box's own answer is signed with the name it answers to, never the
	// model's `name` (`stamp_said`'s rule, the same here).
	assert.equal(
		ref_of({ role: "assistant", node: "n3", name: "household-big", content: "hi" }, {
			assistant_name: "Lyra",
		}).author,
		"Lyra"
	)
	assert.equal(ref_of(user_msg({ node: undefined })), null, "a live ghost has nothing to point at")
	assert.equal(ref_of(undefined), null)
})

test("the preview is one line of the target, never trimmed", () => {
	// Fact 3: `preview` may be empty; the drawing clamps, the rule never does.
	assert.equal(preview_of("a\n\n  b  \n"), "b", "the last non-empty line, trimmed")
	assert.equal(preview_of("one line"), "one line")
	assert.equal(preview_of(""), "")
	assert.equal(preview_of(undefined), "")
	assert.equal(preview_of("x".repeat(500)), "x".repeat(500), "no width lives in the rule")
})

test("a preview says what a person reads, not the markdown that drew it", () => {
	// The owner's reports: a reply bar quoting an image embed showed
	// `![young woman …](/kurji/ragil_hurur_sojif_ju…` — a URL cut mid-path — and
	// the notification and the chat list row showed `**`. The table below is the
	// box's own (`conversation/view.rs::readable_markdown`'s cell), said again.
	assert.equal(
		preview_of("![a young woman leaning back in a chair](/kurji/ragil_hurur_sojif_ju)"),
		"a young woman leaning back in a chair",
		"a picture says its own alt words",
	)
	assert.equal(preview_of("![](/kurji/ragil)"), PICTURE, "an alt-less picture says so")
	assert.equal(preview_of("see [the docs](/docs) now"), "see the docs now", "a link says its text")
	assert.equal(
		preview_of("look at this ![a bare tree](/kurji/abc)"),
		"look at this a bare tree",
		"markdown beside the words keeps them",
	)
	// Every other marker is gone, its words kept.
	assert.equal(preview_of("**bold** and *em*"), "bold and em")
	assert.equal(preview_of("__bold__ and _em_"), "bold and em")
	assert.equal(preview_of("a `code` word"), "a code word")
	assert.equal(preview_of("# a heading"), "a heading")
	assert.equal(preview_of("## deeper"), "deeper")
	assert.equal(preview_of("- a bullet"), "a bullet")
	assert.equal(preview_of("1. a number"), "a number")
	assert.equal(preview_of("> a quote"), "a quote")
	assert.equal(preview_of("**bold** in [a link](/x)"), "bold in a link")
	assert.equal(preview_of("one   two   three"), "one two three", "whitespace collapses")
	assert.equal(readable_markdown("one   two\n\nthree"), "one two three", "the whole reads as one line")
	// Nothing invented: a marker with no word boundary behind it is prose.
	assert.equal(preview_of("#talebox shipped"), "#talebox shipped")
	assert.equal(preview_of("snake_case stays"), "snake_case stays")
	assert.equal(preview_of("2 * 3 * 4"), "2 * 3 * 4")
	assert.equal(preview_of("a -5 deficit"), "a -5 deficit")
	// The same rule reads the box's own preview and the reference a tap builds.
	const tapped = ref_of({ node: "n", role: "user", name: "sara", content: "![](/kurji/a)" })
	assert.equal(tapped.preview, PICTURE)
	const file_only = ref_of({
		node: "n",
		role: "user",
		name: "sara",
		content: "",
		attachments: [{ id: "hobab_dabab_kizuz_bogab", name: "cat.png" }],
	})
	assert.equal(file_only.preview, "cat.png", "a message that said nothing names its file")
})

test("what the chip and the bar say, and whether the bar is a tap target", () => {
	const live = reply_said({ node: "n", author: "sara", preview: "the lake one" })
	assert.deepEqual(live, {
		node: "n",
		author: "sara",
		preview: "the lake one",
		gone: false,
		tap: true,
		box: false,
		said: REPLY_GOTO,
		label: "Replying to sara",
	})
	// The box's own answer wears her mark: the author is the name she answers to.
	assert.equal(
		reply_said({ node: "n", author: "Lyra" }, { assistant_name: "Lyra" }).box,
		true,
		"Lyra is the box"
	)
	assert.equal(
		reply_said({ node: "n", author: "sara" }, { assistant_name: "Lyra" }).box,
		false,
		"a person is not"
	)
	// Fact 3: an empty preview still draws the bar, and it still jumps.
	const blank = reply_said({ node: "n", author: "sara", preview: "" })
	assert.equal(blank.tap, true, "the jump is the point, not the text")
	assert.equal(blank.preview, "")
	assert.equal(blank.said, REPLY_GOTO, "no placeholder word is invented for the preview")
	// Fact 4: gone is the same bar, said in its own name, and not a tap.
	const gone = reply_said({ node: "n", gone: true, author: null, preview: null })
	assert.deepEqual(gone, {
		node: "n",
		author: "",
		preview: "",
		gone: true,
		tap: false,
		box: false,
		said: REPLY_GONE,
		label: REPLY_GONE,
	})
	assert.equal(reply_said(null), null, "nothing to point at is said by saying nothing")
	assert.equal(reply_said({ gone: true }), null, "a gone reply with no node points nowhere")
})

test("the act is offered wherever there is something to point at", () => {
	const ids = (list) => list.map((a) => a.id)
	assert.deepEqual(ids(acts_of(user_msg({}), { mine: true })), ["copy", "reply", "edit", "delete"])
	// **A message with files and no words is still something to answer**: a target
	// that said nothing previews its first file's name, both here (`ref_of`) and
	// in the box (`conversation/view.rs::preview_of`). A picture of mine in a room
	// used to offer `Delete` alone.
	const picture = { content: "", attachments: [{ name: "the lake.png" }] }
	assert.deepEqual(
		ids(acts_of(user_msg(picture), { in_room: true, mine: true })),
		["reply", "delete"],
		"a file is something to point at"
	)
	// …and nothing said and nothing attached points at nothing: the one state a
	// message of mine offers `Delete` alone (the owner's report, 2026-10-07).
	const nothing = { content: "", attachments: [] }
	assert.deepEqual(
		ids(acts_of(user_msg(nothing), { in_room: true, mine: true })),
		["delete"],
		"no words and no file: nothing to answer"
	)
	assert.deepEqual(
		ids(acts_of({ role: "assistant", name: "Lyra", content: "hi", node: "n" }, {})),
		["copy", "reply", "retry", "delete"],
		"the box's own answer can be answered"
	)
	assert.deepEqual(
		ids(acts_of(user_msg({ author: "bob" }), { in_room: true, mine: false })),
		["copy", "reply"],
		"in a room, somebody else's words are something to answer"
	)
	assert.deepEqual(
		ids(acts_of(user_msg({ ghost: true, queued: true, node: undefined }), { mine: true })),
		["copy"],
		"a live ghost has no node — there is nothing to reply to"
	)
	assert.deepEqual(
		ids(acts_of(user_msg({ role: "assistant", content: "" }), {})),
		["retry", "delete"],
		"nothing said is nothing to answer"
	)
	const reply = acts_of(user_msg({}), { mine: true }).find((a) => a.id === "reply")
	assert.equal(reply.word, REPLY_WORD)
	assert.equal(reply.said, REPLY_SAID, "the words are the rule's, the mark is ActIcon's")
	// A single picked message is its own message (`lib/selection.js`): it
	// carries Reply exactly as that message does.
	assert.deepEqual(
		ids(selection_acts([user_msg({})], { mine: () => true })),
		["copy", "reply", "edit", "delete"]
	)
})

// ── the jump (`lib/jump.js`) ─────────────────────────────────────────────

test("the jump lands on the node key, scrolls it in and lights it for a beat", async () => {
	const el = fake_el()
	let asked = null
	const root = {
		querySelector: (sel) => {
			asked = sel
			return sel === '.msg[data-node="bafoj"]' ? el : null
		},
	}
	assert.equal(await to_node("bafoj", { root, lit_ms: 0 }), el)
	assert.equal(asked, '.msg[data-node="bafoj"]', "the message the key names, and no other")
	assert.ok(el.scrolled, "brought into view")
	assert.ok(el.has(LIT), "wearing the jump's own light")
	assert.ok(!el.has("picked"), "and never the picked wash — that means *selected*")
	await beat(0)
	assert.ok(!el.has(LIT), "and it goes after a beat")
	assert.equal(await to_node("", { root }), null, "no key, no jump")
	// **A key no message wears does nothing and says nothing**: never a scroll to
	// a wrong message to look responsive — the bar already says it is gone, and
	// where the box refused the page the store has said its sentence.
	el.scrolled = 0
	assert.equal(await to_node("missing", { root }), null, "nowhere to land")
	assert.equal(el.scrolled, 0, "nothing was scrolled")
	assert.ok(!el.has(LIT), "and nothing was lit")
})

test("a key that is not drawn has its window asked for, and is landed on once it draws", async () => {
	// **A node key is an address, not a row**: where the log windows the read
	// (`store/views.js::drawn`), the message may simply not be in the DOM yet —
	// so the jump asks the store for the page around it (`open_around`), waits for
	// the drawing, and only then scrolls and lights. One caller, one place.
	const el = fake_el()
	let drawn = false
	const root = { querySelector: () => (drawn ? el : null) }
	const asked = []
	const frames = []
	const found = await to_node("bafoj", {
		root,
		lit_ms: 0,
		// The store's own answer: the page is merged, and the DOM has not drawn it yet.
		open: async (key) => {
			asked.push(key)
			return true
		},
		// …and the frame the drawing lands on.
		wait: async () => {
			frames.push(1)
			drawn = true
		},
	})
	assert.deepEqual(asked, ["bafoj"], "the key it was told to land on, and no other")
	assert.equal(found, el, "found once the window drew")
	assert.equal(frames.length, 1, "the frame the DOM was waited on")
	assert.ok(el.scrolled, "and then brought into view exactly as a drawn one")
	assert.ok(el.has(LIT), "and lit")
	await beat(0)
	// A window that never draws — the box refused, or the drawing never comes —
	// lands nowhere and says nothing here: the sentence is the store's.
	const never = await to_node("gone", {
		root: { querySelector: () => null },
		lit_ms: 0,
		open: async () => false,
		wait: async () => assert.fail("nothing is waited for when the answer is no"),
	})
	assert.equal(never, null, "nowhere to land")
	// …and a key that *is* drawn is never an ask: the page is not fetched for a
	// message already on screen.
	let opened = 0
	assert.equal(
		await to_node("bafoj", { root, lit_ms: 0, open: async () => (opened++, true) }),
		el,
		"found at once"
	)
	assert.equal(opened, 0, "and nothing was asked for")
})

test("a jump marks the log for its own beat, before it asks for a window", async () => {
	// **A landing is a scroll no hand made**: the log's sticky day label raises
	// itself on a scroll back and the tail's own rules read one as a hand, so the
	// jump marks the log for the span its landing takes (`mark_jump`/`jumping`) —
	// and marks it *before* the window is asked for, because the window opening can
	// itself clamp `scrollTop`, which is the same fake hand and happens first.
	const el = fake_el()
	const log_el = { dataset: {} }
	let drawn = false
	const root = { querySelector: (sel) => (sel === ".log" ? log_el : drawn ? el : null) }
	const seen = []
	const found = await to_node("bafoj", {
		root,
		lit_ms: 0,
		open: async (key) => {
			seen.push([key, jumping(log_el)])
			return true
		},
		wait: async () => {
			drawn = true
		},
	})
	assert.deepEqual(seen, [["bafoj", true]], "marked before the window was asked for")
	assert.equal(found, el)
	assert.ok(jumping(log_el), "and the beat still stands while the eye lands")
	assert.ok(!jumping(log_el, Date.now() + LIT_MS), "the beat is the light's own span: past it, nothing")
	await beat(0)
	// The drawn road is the same scroll, so it is marked the same way.
	const drawn_log = { dataset: {} }
	const hit = await to_node("bafoj", {
		root: { querySelector: (sel) => (sel === ".log" ? drawn_log : el) },
		lit_ms: 0,
	})
	assert.equal(hit, el)
	assert.ok(jumping(drawn_log), "a landing with no window in it is no hand either")
	// A root whose log element is a stub without a `dataset` — no log at all — is
	// nothing to mark, and nothing to throw over.
	const stub = { querySelector: (sel) => (sel === ".log" ? {} : null) }
	assert.equal(mark_jump(stub.querySelector(".log")), undefined, "no dataset, no write")
	assert.equal(jumping({}), false, "and a node with no dataset is not jumping")
	assert.equal(await to_node("n", { root: stub, lit_ms: 0 }), null, "nowhere to land, and no throw")
})

test("the light is the jump's own, and a picked one keeps its pick", async () => {
	const el = fake_el()
	el.classList.add("picked")
	const root = { querySelector: () => el }
	await to_node("n", { root, lit_ms: 0 })
	assert.ok(el.has("picked"), "a message already picked is not un-picked by the light")
	assert.ok(el.has(LIT), "and wears the jump's light beside its pick — two facts, both true")
	await beat(0)
	assert.ok(el.has("picked"), "the pick outlives the beat")
	assert.ok(!el.has(LIT), "and the pointer does not")
	// **The class, never a copy of the rule, and the row is where it lands**: the
	// picked wash means *selected* and lands on a message's `.band`/`.plate` —
	// which a wordless answer has not and a picture-only message has not either —
	// so a jump's light has to land on the row itself, the one landmark every
	// message has.
	assert.match(scss, /\.msg\.jumped \{/)
	assert.ok(!/^\s*\.msg\.jumped > \./m.test(scss), "on the row, never one of the row's blocks")
	assert.notEqual(LIT, "picked", "its own name, not the wash's")
	assert.match(jump, /el\.classList\?\.add\(LIT\)/, "and `to_node` adds exactly it")
	assert.match(jump, /setTimeout\(\(\) => el\.classList\?\.remove\(LIT\), lit_ms\)/, "for the beat, no longer")
	assert.ok(!/classList\?\.add\("picked"\)/.test(jump), "and never the picked wash")
})

test("the seam says a node key is an address, and the window it opens lands the eye", () => {
	// The contract, in the function's own words: when the log is windowed, this
	// is the one caller that must open a window around the key it lands on —
	// so the window is a change here, never in the bar.
	assert.match(jump, /A node key is a first-class address/)
	assert.match(jump, /When the log is windowed, this is the one caller/)
	assert.match(jump, /open a window around the key it is told to land on/)
	assert.match(jump, /the store's `open_around`\)/, "and it names the opener it is handed")
	assert.ok(!/Nothing is windowed today/.test(jump), "the window is not still to come")
	assert.equal(typeof LIT_MS, "number")
	// The log renders every drawn message by its key, and the message's own
	// element carries it: the address is in the DOM for whatever is drawn, and a
	// key the log does not draw is the one the jump asks a window for.
	assert.match(log, /\{#each \$drawn as msg, i \(key_of\(msg\)\)\}/)
	assert.match(log, /carries\s+the key as `data-node`/, "the log's own note names the address")
	assert.match(user, /data-node=\{msg\.node \?\? ""\}/)
	assert.match(assistant, /data-node=\{msg\.node \?\? ""\}/)
})

test("the jump queries the key, never an index, and scrolls the element itself", () => {
	// **A key, not `data-at` or the loop's place**: a key survives a re-slice of
	// the list (a settle, a drop) and an index does not — so the query names the
	// node attribute, and nothing walks the children by position. (The words are
	// read off the code, comments out of the way.)
	const jump_code = jump
		.replace(/\/\*[\s\S]*?\*\//g, "")
		.replace(/^\s*\/\/.*$/gm, "")
	assert.match(jump_code, /querySelector\(`\.msg\[data-node="\$\{key\}"\]`\)/)
	assert.ok(!/data-at/.test(jump_code), "not the timestamp")
	assert.ok(
		!/nth-child|children\[|querySelectorAll/.test(jump_code),
		"never an index or a walk"
	)
	// **The element's own scroll**, never the log's autoscroll state: the seam is
	// independent of whatever parked the log where it was.
	assert.match(jump_code, /el\.scrollIntoView\?\.\(\{ block: "center"/)
	assert.ok(!/autoscroll/.test(jump_code), "it owes the log's own scrolling nothing")
	// …and the log's note says the same: the key is the address, the index is not.
	assert.match(log, /never `data-at` or the loop's `i`/)
})

test("the jump's expander takes one step, and never more", async () => {
	// **The landing lifts the fold by the same tap a reader's first hand makes**
	// (`lib/long.js::step_to`, the step a first tap asks for): one step up, so the words
	// land a screenful at a time
	// and the reader keeps doubling from there — a leap to the whole body would be a
	// step no tap makes. The App's expander steps a row only from the fold and never
	// collapses: a landing must not fold a row the reader had opened.
	assert.match(
		flat(app),
		/function expand_node\(key\) { if \(!key \|\| step_of\(long_steps, key\) > 0\) return long_steps = step_to\(long_steps, key, 1\) }/
	)
	// …and the reason is in the seam's own words, beside the one step it asks for.
	assert.match(jump, /One step, and never more/)

	// `to_node` asks the expander **exactly once**, however long it waits for the
	// drawing: a landing is one step, not a walk to the whole body.
	const el = fake_el()
	const root = { querySelector: () => el }
	const asked = []
	await to_node("n", { root, lit_ms: 0, expand: (key) => asked.push(key), wait: async () => {} })
	assert.deepEqual(asked, ["n"], "one ask, and so one step")
})

/** A stand-in element: the two things `to_node` touches, recorded. */
function fake_el() {
	const classes = new Set()
	const el = {
		scrolled: 0,
		scrollIntoView(opts) {
			el.scrolled = opts
		},
		classList: {
			contains: (c) => classes.has(c),
			add: (c) => classes.add(c),
			remove: (c) => classes.delete(c),
		},
		has: (c) => classes.has(c),
	}
	return el
}

const beat = (ms) => new Promise((r) => setTimeout(r, ms))

// ── the drawings ─────────────────────────────────────────────────────────

test("the bar is drawn, named, and only a live one taps", () => {
	assert.match(slot, /import \{ face_of \} from "\.\/lib\/rooms\.js"/)
	assert.match(slot, /import \{ reply_of, reply_said \} from "\.\/lib\/reply\.js"/)
	assert.match(slot, /import \{ to_node \} from "\.\/lib\/jump\.js"/)
	assert.match(
		slot,
		/\$: bar = reply_said\(reply_of\(msg\), \{ assistant_name: \$assistant_name \}\)/,
		"the rule, once, over the box's own reply"
	)
	// The bar's own place is the owner's to rule on (it moved from above the facts
	// row to directly above the body on 2026-10-07) and the suite pins no order:
	// what it holds is that the rule is read once and the shape follows `tap`.
	// A live bar is a button whose whole row is the target; a gone one is a span
	// that taps nothing and says so in its name.
	assert.match(
		slot,
		/<button\n\t\t\tclass="reply-bar"\n\t\t\ttitle=\{bar\.said\}\n\t\t\taria-label=\{bar\.said\}\n\t\t\ton:click=\{\(\) => to_node\(bar\.node, \{ open: open_window, expand \}\)\}/,
		"the whole row lands on the node it names — and a key that is not drawn has its page asked for"
	)
	assert.match(slot, /import \{ assistant_name, open_window, people\$ \} from "\.\/store\.js"/, "the store's own opener")
	assert.match(
		slot,
		/<span class="reply-bar gone" title=\{bar\.said\} aria-label=\{bar\.said\} role="img">/,
		"a gone bar is named, not tappable"
	)
	assert.match(slot, /\{#if bar\.tap\}[\s\S]*?\{:else\}[\s\S]*?class="reply-bar gone"/, "tap decides the shape")
	assert.match(slot, /<span class="preview">\{bar\.preview\}<\/span>/, "one line of the target")
	assert.match(slot, /<span>\{bar\.author\}<\/span>/, "and the author's name")
	assert.match(slot, /\{#if bar\.box\}\n\t\t\t\t\t<LyraMark size=\{13\} \/>/, "the box's own mark")
	assert.match(slot, /<UserImg size=\{13\} user=\{bar_face\.user\} photo=\{bar_face\.photo\} \/>/, "a person's disc")

	// The words live in the rule and in the name — never a sentence in the flow.
	const drawn = markup(slot)
	assert.ok(!drawn.includes(REPLY_GONE) && !drawn.includes(REPLY_GOTO), "the sentences are the name's")
	assert.match(acts_src, /id: "reply", word: REPLY_WORD, said: REPLY_SAID/)
})

test("the chip above the input is the bar's twin, and the × gives it up", () => {
	assert.match(composer, /import \{ REPLY_DROP, ref_of, reply_said \} from "\.\/lib\/reply\.js"/)
	assert.match(
		composer,
		/export function reply\(msg\) \{\n\t\tpending = ref_of\(msg, \{ assistant_name: \$assistant_name \}\)\n\t\}/,
		"the App's handle: answer this message"
	)
	assert.match(
		composer,
		/\$: chip = pending \? reply_said\(pending, \{ assistant_name: \$assistant_name \}\) : null/
	)
	assert.match(composer, /\{#if chip\}[\s\S]*?class="reply-chip"[\s\S]*?class="preview">\{chip\.preview\}/)
	assert.match(composer, /title=\{REPLY_DROP\} aria-label=\{REPLY_DROP\} on:click=\{drop_reply\}/, "the × is named")
	// It rides the send as the key, and dies with the chat exactly like the draft.
	assert.match(composer, /const answers = pending\?\.node \?\? null/)
	assert.match(composer, /const sent = await send\(text, answers\)/)
	assert.match(composer, /export function drop\(\) \{[\s\S]*?pending = null/, "the chip dies with the draft")
	// The App routes the act to the composer's handle, both doors.
	const app = read("./App.svelte")
	assert.match(app, /composer\?\.reply\(msg\)/, "the menu's Reply")
	assert.match(app, /composer\?\.reply\(msgs\[0\]\)/, "and a single picked message's")
})

test("the mark and the stylesheet: the glyph, the bar, the chip", () => {
	assert.match(icon, /id === "reply"/, "the act's mark")
	// The bar ellipsizes — the clamp is the drawing's, the words are never cut.
	const bar = rule(scss, ".msg .reply-bar")
	assert.match(bar, /text-overflow|min-width: 0/, "the bar clamps with CSS")
	assert.match(rule(scss, ".msg .reply-bar .preview"), /text-overflow: ellipsis/)
	assert.match(bar, /border-left: 2px solid/, "a quote's own edge")
	assert.match(rule(scss, ".msg .reply-bar.gone"), /cursor: default/, "the gone bar is not a target")
	assert.match(
		rule(scss, ".reply-chip .preview"),
		/text-overflow: ellipsis/,
		"the chip clamps too"
	)

	// Every component touched still compiles with no warnings.
	for (const [name, text] of [
		["MsgSlot.svelte", slot],
		["Composer.svelte", composer],
		["UserMessage.svelte", user],
		["AssistantMessage.svelte", assistant],
		["ActIcon.svelte", icon],
	]) {
		const { warnings } = compile(text, { generate: "dom", filename: name })
		assert.deepEqual(warnings.map((w) => `${w.code}: ${w.message}`), [], name)
	}
})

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
