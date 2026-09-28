/**
 * **The chat's own settings screen** (`ChatSettings.svelte`), **the drawer's
 * group door** (`NewGroup.svelte`, `Sidebar.svelte`) and the ticks they share
 * (`Members.svelte`) — the owner's ruling of 2026-09-28: the header's `+`
 * ("Who's in this chat") goes, and what it did lives on a screen of the chat's
 * own, reached from the header's `⋯` menu; a group is *started* by picking
 * people, from a row at the People tab's floor.
 *
 * **A click has to paint.** The lesson `picker.test.js` held before this file
 * still stands, and it lives on the component that draws the ticks
 * (`Members.svelte`): the rows read `chosen.includes(name)` in the markup, and
 * they are written that way for a reason this file exists to hold —
 *
 *     const has = (user) => chosen.includes(user)
 *     … class:chosen={has(person.user)}  {#if has(person.user)}✓{/if}
 *
 * — which reads better and is a *bug*. Svelte's compiler tracks the variables
 * an expression *names*; a closure's body is not one of them, so every one of
 * those updates was guarded on `people` alone. Clicking a name changed the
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

const read = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8")
const markup = (s) => s.slice(s.lastIndexOf("</script>") + "</script>".length).split("<style>")[0]

const members = read("./Members.svelte")
const settings = read("./ChatSettings.svelte")
const group = read("./NewGroup.svelte")
const chips = read("./RoomChips.svelte")
const head = read("./Header.svelte")
const drawer = read("./Sidebar.svelte")
const app = read("./App.svelte")

/** The compiler's answer for one bundled component, asserted clean. */
const built = (name) => {
	const { js, warnings } = compile(read(name), { generate: "dom", filename: name })
	assert.deepEqual(warnings.map((w) => `${w.code}: ${w.message}`), [], `${name} compiles clean`)
	return js.code
}

// ── the ticks (`Members.svelte`) ───────────────────────────────────────

test("a person's row repaints when the picked list changes", () => {
	const code = built("Members.svelte")
	// The tick's own update: `{#if chosen.includes(user)}`.
	const guard = /if \(dirty & (\/\*[^)]*?\*\/ \d+)\) show_if = /.exec(code)
	assert.ok(guard, "the row's tick has its own update")
	assert.match(guard[1], /chosen/, "and `chosen` is one of the things it is recomputed for")
	// The row's own update has to run at all, and the shade and the pressed
	// state have to be recomputed with it.
	assert.match(code, /dirty & \/\*chosen[^*]*\*\/ \d+\)/, "the rows update on `chosen`")
	assert.match(code, /toggle_class\(button, "chosen", \/\*chosen\*\/ ctx\[\d+\]\.includes\(/)
	assert.match(code, /button_aria_pressed_value = \/\*chosen\*\/ ctx\[\d+\]\.includes\(/)
})

test("the list itself says the list: no closure stands in for it", () => {
	// A helper called from the markup is invisible reactivity, however it is
	// spelled — the markup has to name the list it is reading.
	const body = markup(members)
	assert.ok(!/class:chosen=\{\w+\(/.test(body), "the row's shade reads the list directly")
	assert.ok(!/\{#if \w+\(user\)\}/.test(body), "…and so does its tick")
	assert.match(body, /class:chosen=\{chosen\.includes\(user\)\}/)
	assert.match(body, /aria-pressed=\{chosen\.includes\(user\)\}/)
	assert.match(body, /\{#if chosen\.includes\(user\)\}/)
})

test("the box's own row is a real button with its own state", () => {
	const body = markup(members)
	// The box is a member like any other: one row, its own place, its own tick.
	assert.match(body, /class:chosen=\{kept\}/)
	assert.match(body, /aria-pressed=\{kept\}/)
	assert.match(body, /on:click=\{\(\) => \(kept = !kept\)\}/)
	assert.match(body, /\{#if kept\}<span class="tick">✓<\/span>\{\/if\}/)
	// …and a click reaches every row: a person's toggles, the box's flips.
	assert.equal(
		(body.match(/class="person"/g) ?? []).length,
		2,
		"the people's rows and the box's"
	)
	assert.equal(
		(body.match(/on:click=\{\(\) => toggle\(user\)\}/g) ?? []).length,
		1,
		"a person's row toggles"
	)
	// The union of roster and room: a roster that has not answered must not
	// hide the people you are with (`lib/rooms.js::roster_of`).
	assert.match(body, /roster_of\(people\.list, members, me\)/)
})

test("you are never a row here", () => {
	// The contract both surfaces keep: your name is filtered out of the
	// roster, and neither is how you leave a room of your own.
	assert.match(members, /roster_of/)
	assert.match(members, /export let me = ""/)
	assert.match(read("./lib/rooms.js"), /user === me/)
})

// ── the `+` goes, everywhere ───────────────────────────────────────────

test("the header's `+` is gone and nothing grew back in its place", () => {
	// The owner's ruling: the small `+` ("Who's in this chat") goes from every
	// chat — in the box's own chat it never made sense, and in any chat the
	// settings screen is where the room's people are changed.
	assert.ok(!/class="add"/.test(chips + head), "no add button, in the chips or the header")
	assert.ok(!/on_add/.test(chips + head + app), "and no `on_add` prop survives anywhere")
	assert.ok(!/Who's in this chat\?/.test(chips + head + app + settings), "not even as a title")
	// The chips are a mark: no door on the title, none on the faces.
	assert.ok(!/<button/.test(chips), "the chips draw nothing clickable")
	assert.ok(!/on:click|on:keydown/.test(markup(chips)), "…and answer no tap")
	// The machinery the `+` needed went with it, rather than being re-pointed:
	// the panel that had to open the drawer for itself, and its rules.
	for (const gone of ["./Picker.svelte", "./lib/picker.js", "./picker.test.js"])
		assert.throws(() => read(gone), `${gone} is not a file any more`)
	assert.ok(!/took_drawer|gives_drawer|open_picker|open_room_picker/.test(app + drawer), "no take of the drawer")
	assert.ok(!/picking_busy|arm_pick|leave_picker|let picking\b/.test(drawer), "and no panel state in the drawer")
})

// ── the screen's door: `Settings`, first in the header's ⋯ menu ────────

test("the settings screen opens from the header's ⋯ menu, and only a chat that exists", () => {
	// The owner's own words: *we could add a settings button right here on this
	// dropdown* — the `⋯` menu that holds Select messages…/Download/Copy. The
	// item is first: the chat's own surface, ahead of the transcript's tools.
	assert.match(head, /import \{[^}]*open_settings[^}]*\} from "\.\/store\.js"/s, "the header holds the door")
	const opens = head.indexOf('{#if menu_open}')
	const menu = head.slice(opens, head.indexOf("Select messages…", opens))
	assert.match(menu, />Settings</, "the item is named, the way an opened menu may name its items")
	assert.ok(menu.length > 0 && !/Select messages/.test(menu), "and it stands first: the chat's own surface, ahead of its tools")
	// **The menu's own condition is the right one for it** (`exportable`:
	// `$current_id` and a transcript with at least one message): a room is
	// named, its people changed and its tombstone set once the box has it.
	const gate = head.indexOf("{#if exportable}")
	assert.ok(gate > -1 && gate < head.indexOf("Settings</button"), "the item stands inside `exportable`")
	assert.match(head, /close_menu\(\)\n\t+open_settings\(\)/, "…and it opens the store's screen")
	assert.match(read("./store/room.js"), /export const settings_open = writable\(false\)/)
})

// ── the screen: what it holds, and how it fails ────────────────────────

test("the screen edits the room you are in — never another, never a new one", () => {
	// The membership PATCH is `set_room`'s (`store/room.js`), the door the old
	// panel was the only writer of; a fresh group is the *other* flow's
	// (`start_room`, from the drawer's door). The screen must not start chats.
	assert.match(settings, /import \{[^}]*set_room[^}]*\} from "\.\/store\.js"/s)
	assert.ok(!/start_room/.test(settings), "the screen starts nothing")
	assert.match(settings, /await set_room\(id, chosen, kept\)/, "the people and her place, one PATCH")
	// The name is the second fact and its own door — only where a name is read
	// (`renamable`: a group, her own threads; never a direct channel).
	assert.match(settings, /rename_chat\(id, name_text\.trim\(\)\)/)
	// Delete is the store's tombstone, asked twice (`Delete chat` → the
	// question the drawer row used to ask → `Delete`/`Keep`).
	assert.match(settings, /await delete_chat\(\$current_id\)/)
	assert.match(settings, /Delete this chat\?/)
	assert.match(settings, />Delete</)
	assert.match(settings, />Keep</)
	// **A failure is never silent**: the box's own sentence, where the act was,
	// and the screen stays standing with it.
	assert.match(settings, /const refused = \(\) => get\(error\) \?\? /)
	assert.match(settings, /\{#if saying\}[\s\S]{0,200}\{saying\}/, "the sentence is drawn")
	assert.match(settings, /if \(!view\) \{\n\t\t\t\tsaying = refused\(\)/, "a refused PATCH says it here")
})

test("the name field is drawn exactly where a name is read", () => {
	// `lib/rooms.js::renamable` — a group, and her own threads; never a direct
	// channel, where the name is the person. The field's own gate is that rule,
	// read off the room on screen.
	assert.match(settings, /\$: named = renamable\(\$room\.members, \$me\$\)/)
	assert.match(settings, /\{#if named\}[\s\S]{0,400}bind:value=\{name_text\}/)
	assert.match(settings, /class="field-word">Name</, "the field is named for what it writes")
	assert.match(settings, /placeholder=\{held\}/, "and reads the name the box holds")
	// Nothing to save is no act: the button waits for a change.
	assert.match(settings, /disabled=\{saving \|\| !dirty\}/)
})

// ── the group door: the People tab's floor ─────────────────────────────

test("the group door is the People tab's floor, in her new-thread row's slot", () => {
	// The owner's refinement: `New group chat`, at the foot of People, in the
	// same `margin-top: auto` slot her fresh-thread row wears — one rule, both
	// floors — with a mark before the words and nothing else (no second line,
	// no time, no dot: there is no conversation to say them about).
	assert.equal(read("./lib/rooms.js").match(/NEW_GROUP = "([^"]+)"/)[1], "New group chat")
	assert.match(
		drawer,
		/:global\(main\.tavla\) \.sidebar \.conv-item\.new-thread,\n\t:global\(main\.tavla\) \.sidebar \.conv-item\.new-group \{\n\t\tmargin-top: auto;/,
		"one placement rule serves both floors (the drawer's own sheet)"
	)
	const body = markup(drawer)
	assert.match(body, /class:new-group=\{r\.group\}/, "the door has its own class beside `new-thread`")
	assert.match(body, /<PeopleMark size=\{22\} plus \/>/, "the mark is drawn, in the house's own vocabulary")
	// **Drawn, never a dingbat**: a typed `＋` renders as whatever the platform's
	// font feels like (the lesson in `kurji/Tabs.svelte`'s pencil comment).
	const mark = read("./PeopleMark.svelte")
	assert.match(mark, /viewBox="0 0 24 24"/, "the house's 24-box")
	assert.match(mark, /{size}/, "the same size the row's faces wear")
	assert.match(mark, /export let plus = false/, "one mark, two readings: the household, and one more")
	assert.ok(!/➕|＋|&#43;/.test(body + mark), "no dingbat, no entity standing in for a drawing")
	// The same mark means the same thing: the switcher's People button wears it.
	assert.match(read("./Switcher.svelte"), /<PeopleMark size=\{20\} \/>/)
	// The row is a door: a tap opens the small picker (`open_group`), and a
	// fresh row's three kinds are told apart in one place (`fresh_tap`).
	assert.match(drawer, /function fresh_tap\(r\) \{\n\t\tif \(r\.draft\) start_new\(\)\n\t\telse if \(r\.group\) open_group\(\)\n\t\telse pick_person\(r\.user\)/)
	assert.match(body, /on:click=\{\(\) => fresh_tap\(r\)\}/)
})

test("the picker behind the door starts a group, and nothing is saved before its send", () => {
	// A group is two people besides you or more (`group_ready`), so the confirm
	// waits for the second name; her place starts *in* (the fold's own default
	// for a room it does not know, `assistant_in`) and one tap says no.
	assert.match(group, /let kept = true/, "her place starts in — the fold's own default")
	assert.match(group, /disabled=\{!group_ready\(chosen\)\}/, "two besides you, or no start")
	assert.match(group, /on_start\?\.\(chosen, kept\)/, "the ticks are the confirm's")
	assert.match(markup(group), />\s*Start\s*</, "and the act is named, a surface a person opened")
	assert.match(group, /\{NEW_GROUP\}/, "the head is the door's own words")
	// The confirm is the *drawer's* act: a fresh draft of its own, then
	// `start_room` — which holds an unborn room for the first send to carry
	// (`store/room.js::hold_room`), the same road a person's fresh row takes.
	assert.match(
		drawer,
		/function start_group\(names, assistant\) \{\n\t\tclear_search\(\)\n\t\ton_leave\(\)\n\t\tnew_chat\(\)\n\t\tif \(\$phone\) enter_chat\(\)\n\t\tgroup_picking = false\n\t\tstart_room\(names, assistant\)/
	)
	// The picker's ✕ is not a start (nothing was held to let go), and a tab tap
	// or a query typed over it closes it the same way.
	assert.match(drawer, /on_close=\{close_group\}/)
	assert.match(drawer, /function close_group\(\) \{\n\t\tgroup_picking = false\n\t\}/)
})
