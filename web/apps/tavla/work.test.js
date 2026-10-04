/**
 * **Her work, as one line** (`lib/work.js`, `Work.svelte`) — the owner's ask of
 * 2026-09-28: *tool calls should be shown in the UI inside any thinking* … *the
 * final shape should be one expandable row with the spinner*, and *reasoning
 * should be shown only when asked/clicked/tapped* — unmoved. What the owner
 * asked for on 2026-10-04 is that an **opened** ledger keep up with her: the
 * newest thought follows its own words while the turn is pending.
 *
 * What the cells pin: a call is not a second kind of event (so the ledger keeps
 * her own order, thinking and calls together), the strip's own words are the
 * box's (its name for the call running) and its facts are numbers, the closed
 * strip wears no plate on purpose, and the length it reports is the box's own
 * arithmetic — never a device's clock.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { detail_of, doing_of, has_work, label_of, ledger_of, line_of, spent_text, tools_of } from "./lib/work.js"

const read = (p) => readFileSync(new URL(p, import.meta.url), "utf8")
const scss = read("./index.scss")
const src = read("./App.svelte")
const log = read("./Log.svelte")
const assistant = read("./AssistantMessage.svelte")
const work = read("./Work.svelte")
const views = read("./store/views.js")

const msg = (o = {}) => ({ role: "assistant", parts: [], ...o })
const thought = (text) => ({ kind: "reasoning", text })
const tools = (...names) => ({
	kind: "tools",
	tools: names.map((name, i) => ({ id: `c${i}`, name, arguments: "{}", done: true })),
})

test("the ledger keeps her own order: a thought, the calls it led to, the next thought", () => {
	// A call is *just the model doing stuff before giving you a final answer*
	// (the owner's own words), so thinking and calls are one list in arrival
	// order — never two piles, and never the last round hoisted to the top.
	const m = msg({
		parts: [
			thought("where am I?"),
			tools("system_info"),
			thought("right — the weather"),
			tools("weather", "get_current_time"),
			{ kind: "text", text: "It's 58°F." },
		],
	})
	assert.deepEqual(
		ledger_of(m).map((i) => (i.kind === "thought" ? `thought:${i.text}` : `tool:${i.tool.name}`)),
		["thought:where am I?", "tool:system_info", "thought:right — the weather", "tool:weather", "tool:get_current_time"]
	)
	// Her words are not work: they stand in the flow (`AssistantMessage.svelte`).
	assert.equal(ledger_of(m).some((i) => i.kind === "text"), false)
	assert.deepEqual(tools_of(m).map((t) => t.name), ["system_info", "weather", "get_current_time"])
})

test("no work, no strip — and a turn in flight always has one", () => {
	// Thinking off, a plain reply: nothing to fold, and the answer stands alone.
	assert.equal(has_work(msg({ parts: [{ kind: "text", text: "hi" }] })), false)
	assert.equal(has_work(msg({ parts: [thought("hmm"), tools("weather")] })), true)
	// The strip is the one live mark of an answer that has not landed: a turn in
	// flight shows it before the first part arrives, where the dots bubble used
	// to stand (`silence.test.js` pins the marks).
	assert.equal(has_work(msg({ pending: true })), true)
})

test("the strip's own words are the box's, and the rest of the line is numbers", () => {
	// The running call is named by the box's own name for it (`label_of`), which
	// is the box's word the way a chat's title is — the UI writes no sentence.
	assert.equal(label_of("get_current_time"), "current time")
	assert.equal(label_of("gen_image"), "an image")
	assert.equal(label_of("some_new_tool"), "some new tool", "a tool the box grew still names itself")
	assert.equal(label_of(""), "")

	// How long, how many calls: numbers. No number is better than a false one —
	// a turn this device did not watch says its count alone.
	assert.equal(spent_text(0), "")
	assert.equal(spent_text(12), "12s")
	assert.equal(spent_text(60), "1m")
	assert.equal(spent_text(80), "1m 20s")
	assert.equal(spent_text(3600), "1h")
	assert.equal(spent_text(3900), "1h 5m")
	const l = line_of(msg({ parts: [tools("weather")], took: 12 }))
	assert.deepEqual({ count: l.count, took: l.took }, { count: 1, took: 12 })
	assert.equal(line_of(msg({ parts: [] })).took, 0, "a length this device never saw is no length")
})

test("while she is thinking the strip says so — and a call names itself while one runs", () => {
	// **The one stretch with nothing else in it** (the owner's ask, 2026-10-04:
	// *put something here like thinking so the user has something other than the
	// tiny spinner to tap while she's thinking* — refined the same day: *maybe it
	// should say `processing` instead of thinking (when we haven't received any
	// reasoning yet from the model no)*). From the send to the first token there
	// is neither her words nor a call to look at, so the word says only that the
	// box is working (`processing` — thinking `off` is a rung, and that turn
	// never thinks); once the model's own reasoning is arriving, the word is
	// `thinking`, the thing a reader can then open and read. A running call names
	// itself, as it always did.
	const running = { kind: "tools", tools: [{ id: "c0", name: "weather", arguments: "{}", done: false }] }
	assert.equal(doing_of(msg({ pending: true })), "processing")
	assert.equal(
		doing_of(msg({ pending: true, parts: [{ kind: "reasoning", text: "" }] })),
		"processing",
		"a blank chunk is no thought yet"
	)
	assert.equal(doing_of(msg({ pending: true, parts: [thought("where am I?")] })), "thinking")
	assert.equal(doing_of(msg({ pending: true, parts: [running] })), "weather")
	// Her own words on screen end it: the answer is what a person reads then, and
	// the strip goes back to being the mark on her work.
	assert.equal(doing_of(msg({ pending: true, content: "It's 58°F." })), "")
	assert.equal(doing_of(msg({ parts: [thought("hmm")] })), "", "a settled answer claims nothing")
	assert.match(work, /\$: word = doing_of\(msg\)/, "the drawing asks the rule, it never decides it")
})

test("a call's row carries one fact from its arguments, never the JSON", () => {
	// The raw call is one tap further down (`Work.svelte`'s `.raw`): the row's
	// own dim fact is the word that says *what for*.
	assert.equal(
		detail_of({ name: "weather", arguments: '{"location":"West Haven, CT","forecast_days":3}' }),
		"West Haven, CT"
	)
	assert.equal(
		detail_of({ name: "get_current_time", arguments: '{"timezone_name":"UTC"}' }),
		"UTC"
	)
	// A tool the box grew with no name of its own: the first string it was
	// handed, whitespace flattened — or nothing at all, never `{}`.
	assert.equal(detail_of({ name: "some_new_tool", arguments: '{"q":"a b\\nc"}' }), "a b c")
	assert.equal(detail_of({ name: "system_info", arguments: "{}" }), "")
	assert.equal(detail_of({ name: "weather", arguments: "not json" }), "")
	assert.equal(detail_of({ name: "weather" }), "", "a call whose arguments have not streamed yet says nothing")
})

test("the closed strip wears no plate: lower opacity, on purpose", () => {
	// The owner's ask: *the way that reasoning strip doesn't nag is taking off
	// that background*. The strip is a line of ink on the wall; the **opened**
	// ledger is the one thing here with a ground, because raw thinking over a
	// wall is a smudge.
	const strip = scss.slice(scss.indexOf(".work-strip {"), scss.indexOf(".facts {"))
	assert.match(strip, /background: none;/, "no plate under the closed strip")
	assert.match(strip, /border: none;/)
	assert.match(strip, /opacity: 0\.5;/, "quiet until a hand comes")
	assert.match(strip, /&:hover,\n\t&:focus-visible \{\n\t\topacity: 1;/, "…and full ink under the hand")
	assert.match(
		scss,
		/\.work\.open \.work-strip \{\n\topacity: 1;/,
		"…and while the ledger it opened stands open"
	)
	assert.match(assistant, /<Work msg=\{msg\} mark=\{!owes_name\} open=\{work_open\} on_toggle=\{on_work\} \/>/)
	assert.ok(!/class="reasoning"/.test(assistant), "the reasoning disclosure has one home now")
	assert.ok(!/class="tool\b/.test(assistant), "and so has a call's row")
})

test("the fold is held where a settle cannot close it, and the length is the box's own", () => {
	// The settle rekeys the answer and the `<article>` is rebuilt (`turns.rs`),
	// so the open state is held above the log by the answer's **node key**,
	// exactly as the acts menu is (`App.svelte::menu_key`). A ledger that shut
	// under the hand *while she was still working* would be the one moment it
	// matters. The key, never a place: a windowed log re-numbers its rows.
	assert.match(src, /let work_keys = new Set\(\)/)
	assert.match(src, /work_in !== \$current_id/)
	assert.match(log, /work_open=\{work_keys\.has\(key\)\}/)
	assert.match(log, /on_work=\{\(\) => on_work\(key\)\}/)
	assert.match(work, /export let open = false/, "the strip is told whether it stands open, it never decides")
	assert.ok(!/open = (!open|true)/.test(work), "…so her thinking is never drawn unasked")

	// The seconds are the box's two stamps subtracted (`pending.at` when the
	// answer began, the saved `at` when it landed) — **no device's clock is ever
	// in the number**, and a turn nobody watched reports none.
	const watcher = views.slice(views.indexOf("const watched = new Map()"), views.indexOf("// Offline sends"))
	const arithmetic = watcher.slice(watcher.indexOf("const took ="), watcher.indexOf("w.took.set"))
	assert.match(arithmetic, /const took = answer\.at - w\.start/, "the length is two box stamps subtracted")
	assert.ok(!/Date\.now\(\)|performance\.now\(\)/.test(arithmetic), "the length is never the device's arithmetic")
	assert.match(watcher, /w\.start = \$t\.pending\.at/)
	assert.match(watcher, /took: w\.took\.get\(m\.node\)/)
})

test("the gear's two ticks are a send and a landing — never a turn in flight", () => {
	// The owner's ask, 2026-09-28: *can we not have the gear running constantly
	// while lyra is answering, just 1 tick at message send, and 1 tick on lyra
	// finished replying* — and its rider: *don't tick the gear for seen
	// req/responses — the user didn't actually do anything other than open the
	// chat*. The gear's tick contract counts a **resource ping** as a remote
	// save (`common/stores/socket.ts`), and while she answers the box pings
	// `conversations/<id>` ~4/s to say *pending grew* (`turns.rs::ping`). So
	// every per-conversation ping is this island's homework, and the two ticks
	// that remain are the two a person would name: **the send** (a write, which
	// `@utils/network` reports by itself) and **her answer landing** (the
	// finishing save pings the bare `conversations` — the drawer's resource —
	// which this rule leaves alone).
	assert.match(
		views,
		/socket\.quiet_resources = \["conversations\/"\]/,
		"the turn's own streaming pings are quiet"
	)
	assert.ok(!/sent\.set\(|sent\b.*ms: Date\.now/.test(views), "and the strip keeps no mark for the send")

	// **Beside her icon: motion says coming** (the owner's report: *I can't
	// really see any spinner next to her icon while she's reasoning — it just
	// looks like a circle*). The live mark is the house's spinner; her `✓` beats
	// once as it lands, and only on the device that watched it land — a reload,
	// a chat opened later, a scroll back tick nothing (`store/views.js::landed`).
	assert.match(work, /<span class="spinner" aria-hidden="true" \/>/)
	assert.match(scss.slice(scss.indexOf(".spinner {")), /animation: spin 0\.7s linear infinite;/)
	assert.match(work, /import \{ landed \} from "\.\/store\.js"/)
	assert.match(work, /class:tick=\{just_landed\}/, "the `✓` beats only when it just landed")
	assert.match(work, /\$landed\.node === msg\.node && Date\.now\(\) - \$landed\.ms < TICK_MS/)
	assert.match(scss, /@keyframes tick \{\n\tfrom \{\n\t\ttransform: scale\(0\.55\);/, "a beat is a scale, never an opacity that would stick")
	assert.match(
		views.slice(views.indexOf("const watched = new Map()"), views.indexOf("// Offline sends")),
		/landed\.set\(\{ node: answer\.node, ms: Date\.now\(\) \}\)/,
		"…and the store sets it where a settle is seen"
	)
	assert.match(read("./store.js"), /\blanded,/, "the facade hands it out")
})

test("a folded ledger is not drawn, and not even walked", () => {
	// The owner's question: *is the reasoning being loaded/updated in the DOM
	// even with the reasoning folded?* — no. Closed, the ledger's markup is not
	// rendered at all (nothing of her thinking is in the DOM), and its items are
	// not even built: `ledger_of` runs on the frame the fold opens, and the
	// strip's own gate scans the parts instead of collecting them. The *data* is
	// the view's, whole and live, folded or not — folding is the drawing's.
	//
	// And the fold is the page's, by the message's place in the log, because the
	// settle rebuilds the `<article>`: nothing here decides *whether* it is open
	// (the owner's ruling of 2026-09-28 stands — *shown only when
	// asked/clicked/tapped*), which is also why the follow below never opens it.
	assert.match(work, /\{#if open && ledger\.length\}/, "closed, the ledger is not in the DOM")
	assert.match(work, /\$: ledger = open \? ledger_of\(msg\) : \[\]/, "…and its items are not walked")
	assert.match(
		read("./lib/work.js"),
		/export function has_work\(msg\) \{\n\tif \(msg\.pending\) return true\n\treturn \(msg\.parts \|\| \[\]\)\.some\(/,
		"the strip's gate scans, never builds"
	)
})

test("an opened ledger follows her while she is still thinking — and only then", () => {
	// The owner's ask (2026-10-04): *when tapped the reasoning didn't follow the
	// latest update / it didn't scroll with her*. A thought box is capped (16rem)
	// and scrolls inside itself, so a long reasoning showed its start: the newest
	// words — the ones she is saying now — were the ones under the fold.
	assert.match(
		work,
		/use:follow=\{msg\.pending && i === ledger\.length - 1\}/,
		"the last thought, and only while she is thinking"
	)
	assert.match(work, /if \(now\) node\.scrollTop = node\.scrollHeight/, "…riding its own bottom")
	assert.match(
		work,
		/seen\.observe\(node, \{ childList: true, characterData: true, subtree: true \}\)/,
		"watching the text the way the log's own autoscroll watches the log"
	)
	assert.match(scss, /\.thought \{\n\t\tmax-height: 16rem;\n\t\toverflow: auto;/, "a box that has to scroll")
	// It changes nothing about whether the ledger is drawn: no second state
	// decides the fold (a tap opens it, the page holds it), and the strip's own
	// click is still the page's toggle.
	assert.ok(!/\$: shown/.test(work), "the follow never opens the fold")
	assert.match(work, /on:click=\{on_toggle\}/, "the strip's tap is the page's")
})

test("the clock and her work share one row — the ledger wraps under the two", () => {
	// The owner's ask, 2026-09-28: *fold the clock on the left side so it sits on
	// the same row as the thinking and lyra's icon*.
	assert.match(
		assistant,
		/<div class="head">[\s\S]*?<MsgSlot [^>]*\/>[\s\S]*?<Work [^>]*\/>\s*<\/div>/,
		"who and when, then her work, inside the one row"
	)
	assert.match(
		scss,
		/&\.assistant \.head \{\n\t\tdisplay: flex;\n\t\tflex-wrap: wrap;/,
		"wrapping is what lets the opened ledger take a line of its own"
	)
	assert.match(
		scss,
		/&\.assistant \.head \{[\s\S]*?\.ledger \{\n\t\t\tflex: 1 0 100%;/,
		"…the full width of the row, never a column of it"
	)
	// The wrapper the work stands in draws no box: a box between the strip and
	// its ledger would be a plate nobody asked for, and it would stop the wrap.
	assert.match(scss, /The work block draws no box of its own[\s\S]*?\n\tdisplay: contents;/)
})
