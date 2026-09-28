/**
 * The people picker's rows (`docs/tavla.md` §9 step 4).
 *
 * **A click has to paint.** The rows read `chosen.includes(name)` in the
 * markup, and they are written that way for a reason this file exists to hold:
 * they used to reach the list through a helper —
 *
 *     const has = (user) => chosen.includes(user)
 *     … class:chosen={has(person.user)}  {#if has(person.user)}✓{/if}
 *
 * — which reads better and is a *bug*. Svelte's compiler tracks the variables
 * an expression *names*; a closure's body is not one of them, so every one of
 * those updates was guarded on `others` alone. Clicking a name changed the
 * state and repainted nothing: no tick, no shade, no pressed state — a row
 * that looked dead. The owner's report, clicking their own name in the list.
 *
 * The compiled guard is what is pinned here, because that is where the bug
 * lived: source that *looks* reactive was not.
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const src = readFileSync(new URL("./Picker.svelte", import.meta.url), "utf8")

/** The compiler's answer for the bundled component. */
const built = () => {
	const { js, warnings } = compile(src, { generate: "dom", filename: "Picker.svelte" })
	assert.deepEqual(
		warnings.map((w) => `${w.code}: ${w.message}`),
		[],
		"the picker compiles clean"
	)
	return js.code
}

test("a person's row repaints when the picked list changes", () => {
	const code = built()
	// The tick's own update: `{#if chosen.includes(person.user)}`.
	const guard = /if \(dirty & (\/\*[^)]*?\*\/ \d+)\) show_if = /.exec(code)
	assert.ok(guard, "the row's tick has its own update")
	assert.match(
		guard[1],
		/chosen/,
		"and `chosen` is one of the things it is recomputed for"
	)
	// The row's own update has to run at all, and the shade and the pressed
	// state have to be recomputed with it.
	assert.match(code, /dirty & \/\*chosen[^*]*\*\/ \d+\)/, "the rows update on `chosen`")
	assert.match(code, /toggle_class\(button, "chosen", \/\*chosen\*\/ ctx\[\d+\]\.includes\(/)
	assert.match(code, /button_aria_pressed_value = \/\*chosen\*\/ ctx\[\d+\]\.includes\(/)
})

test("the list itself says the list: no closure stands in for it", () => {
	// A helper called from the markup is invisible reactivity, however it is
	// spelled — the markup has to name the list it is reading.
	const markup = src.slice(0, src.indexOf("<style>"))
	assert.ok(
		!/class:chosen=\{\w+\(/.test(markup),
		"the row's shade reads the list directly"
	)
	assert.ok(
		!/\{#if \w+\(person\.user\)\}/.test(markup),
		"…and so does its tick"
	)
	assert.match(markup, /class:chosen=\{chosen\.includes\(person\.user\)\}/)
	assert.match(markup, /aria-pressed=\{chosen\.includes\(person\.user\)\}/)
	assert.match(markup, /\{#if chosen\.includes\(person\.user\)\}/)
})

test("the box's own row is a real button with its own state", () => {
	const markup = src.slice(0, src.indexOf("<style>"))
	// The box is a member like any other: one row, its own place, its own tick.
	assert.match(markup, /class:chosen=\{kept\}/)
	assert.match(markup, /aria-pressed=\{kept\}/)
	assert.match(markup, /on:click=\{\(\) => \{[\s\S]{0,80}?kept = !kept[\s\S]{0,80}?on_tick\?\.\(chosen, kept\)/)
	assert.match(markup, /\{#if kept\}<span class="tick">✓<\/span>\{\/if\}/)
	// …and a click reaches every row: no row is a label without a handler.
	assert.equal(
		(markup.match(/class="person"/g) ?? []).length,
		2,
		"the people's rows and the box's"
	)
	assert.equal(
		(markup.match(/on:click=\{\(\) => toggle\(person\.user\)\}/g) ?? []).length,
		1,
		"a person's row toggles"
	)
})

test("the panel edits the room you are in, and every tick is said", () => {
	// The owner's ruling: the picker has **one mode** — the room on screen — so
	// an empty room is not this panel's to make (`+ New group` and the fresh
	// mode are gone; a chat with a person begins at their row in the drawer,
	// and a group is a chat you add people to from its own header). The box is
	// a member as the room stands (`assistant_in`), and every tick reaches the
	// chat behind it (`on_tick` → `Sidebar.svelte`'s `arm_pick` → the pickup,
	// held for a room the box has not got yet).
	assert.match(src, /let kept = assistant_in/, "the room on screen keeps her as she stands")
	assert.match(
		src,
		/\$: idle = same_names\(chosen, picked\) && kept === assistant_in/,
		"the room as it stands is nothing to save"
	)
	assert.equal(
		(src.match(/on_tick\?\.\(chosen, kept\)/g) ?? []).length,
		2,
		"a person's tick and the box's own"
	)
	// The fresh mode's own props and rules are gone with it — and the panel
	// announces no state of its own as it opens (the room already stands).
	assert.ok(!/export let fresh/.test(src), "no fresh prop")
	assert.ok(!/picker_head/.test(src), "and no two-headed rule")
	assert.ok(!/onMount/.test(src), "and nothing to say before the first tick")
})

test("the panel has one mode — the ticks — and no doors to open", () => {
	const markup = src.slice(src.lastIndexOf("</script>") + "</script>".length, src.indexOf("<style>"))
	// The head is one rule for the one list (`lib/rooms.js`, `PICKER_HEAD`):
	// the room on screen is edited.
	assert.match(markup, /\{PICKER_HEAD\}/)
	// The drawer's own list is where a tap opens a chat now: the panel has no
	// doors, no `mode`, and no taps of its own beyond the ticks.
	assert.ok(!/mode=/.test(markup), "no mode prop is read")
	assert.ok(!/class="door/.test(markup), "and no door row stands here")
	assert.ok(!/on_pick|on_group/.test(src), "the drawer owns those taps")
})

test("you are never a row here", () => {
	// The picker's own contract: your name is filtered out of the roster, and
	// the picker is not how you leave a room of your own.
	assert.match(src, /p\.user !== me/)
	assert.match(src, /export let me = ""/)
})

// ── the panel's door, as a rule (`lib/picker.js`) ──────────────────────

const { gives_drawer, took_drawer } = await import("./lib/picker.js")

test("opening the panel from the header takes the drawer with it", () => {
	// The panel lives *in* the drawer: a shut drawer has to be opened for it,
	// and that is what `took` remembers — the sidebar hands both to the rule.
	assert.equal(took_drawer(false), true, "a shut drawer is one we opened")
	assert.equal(took_drawer(true), false, "a drawer already standing is nobody's to give back")
})

test("the drawer goes back with the panel — on a phone only", () => {
	assert.equal(gives_drawer(true, true), true, "a takeover opened for the panel goes with it")
	assert.equal(gives_drawer(true, false), false, "a drawer that was already standing stays")
	assert.equal(
		gives_drawer(false, true),
		false,
		"a wide drawer is a column beside the chat: dropping it would move the chat"
	)
})

test("the door hands the take over as the take", () => {
	// `open_picker(took)`. It used to be called `open_picker(null, took)` — a
	// first argument from the picker's two-mode days, left standing after the
	// modes went. `took` then arrived as `null`, `gives_drawer` answered false,
	// and the drawer never went back: on a **phone**, where the panel's ✕ is the
	// way home, closing it left the list in front of the chat (measured — the
	// room lane at 390, stuck at the first `+`).
	const app = readFileSync(new URL("./App.svelte", import.meta.url), "utf8")
	const drawer = readFileSync(new URL("./Sidebar.svelte", import.meta.url), "utf8")
	assert.match(app, /sidebar\?\.open_picker\(took\)/, "the take arrives as the take")
	assert.ok(!/open_picker\(null/.test(app + drawer), "and no stale argument rides in front of it")
	assert.match(drawer, /export function open_picker\(took = took_drawer\(\$sidebar_open\)\)/)
})

test("the ✕ is not a confirm: the pick the ticks held goes", () => {
	// The panel's live ticks hold a draft's room (`store/room.js`'s
	// `hold_room`), and closing the panel without confirming lets it go: the
	// rule is the store's own (`drop_pickup`), asked by the drawer's
	// `close_picker`. The fresh path's `stands_back` went with the fresh mode —
	// there is no room the ✕ could have made that the chat under it did not.
	const drawer = readFileSync(new URL("./Sidebar.svelte", import.meta.url), "utf8")
	assert.match(drawer, /function close_picker\(\) \{\n\t\tpicking = false\n\t\tdrop_pickup\(\)/)
	const store = readFileSync(new URL("./store/room.js", import.meta.url), "utf8")
	assert.match(store, /export function drop_pickup\(\)/, "and the rule is the store's own")
	const picker = readFileSync(new URL("./lib/picker.js", import.meta.url), "utf8")
	assert.ok(!/stands_back/.test(drawer + picker), "the fresh path's rule went with it")
})
