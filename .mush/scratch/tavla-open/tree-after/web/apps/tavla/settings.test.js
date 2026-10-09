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
 *
 * **Two rulings ride with the screen** (the owner's, 2026-09-28). The box is not
 * picked in the group flow — *Lyra shouldn't appear on the group chat creation*:
 * `NewGroup.svelte` passes `box={false}`, and her place is asked afterwards, on
 * the room's own settings screen, as the checkmark that says whether she answers
 * there. And a **direct channel's people are not a list to edit** — are not a
 * list at all: `lib/rooms.js::pair`'s two people are keyed person-to-person, so
 * there is nobody to add and nobody to remove, and the screen that would carry a
 * roster draws instead the one fact a pair can change, a checkmark reading
 * `Lyra answers` (`ChatSettings.svelte`).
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

test("the header says who in faces, never in words", () => {
	// The owner's ask, 2026-09-28: *in people<>people and group chats can we have
	// the lyra icon show up dim next to the ⋯ when she's participating instead of
	// next to all the other ppls icons* — and then, of the row those icons stand
	// in: *faces YES, usernames no on that header.* The faces stay (a name beside
	// them was a second spelling of what the title already says, and of what the
	// discs say at a glance); the words go, prop and all — and the row of faces
	// itself is **one component** (`FaceStack.svelte`), worn by the header's line
	// and by a drawer row's leading slot, so a group reads the same everywhere.
	const stack = read("../../common/comps/FaceStack.svelte")
	assert.match(stack, /export let faces = \[\]/, "the row is handed faces")
	assert.ok(!/export let names/.test(stack), "and no list of names")
	assert.ok(!/class="who"|\{names\}/.test(stack), "no line of them drawn, in markup or button")
	assert.match(
		markup(stack),
		/title=\{order\.map\(\(f\) => f\.user\)\.join\(", "\)\}/,
		"the faces name the people where a hover asks — in the order they are drawn"
	)
	// The header hands it nothing else, and its line's own discs are smaller than
	// a row's (`size={18}`, the header's plate): no name list is built there
	// either (`and_names`, `named_room` — that rule's one reader is a notice's
	// sentence, `lib/notices.js::words`).
	assert.match(
		markup(head),
		/<FaceStack \{faces\} last=\{last_author\} size=\{18\} most=\{4\} \/>/,
		"faces in, and the row's own last speaker with them"
	)
	assert.match(
		head,
		/\$: last_author = \$conversations\.find\(\(c\) => c\.id === \$current_id\)\?\.last\?\.author \?\? ""/,
		"the header's last speaker is the same word the drawer's rows read"
	)
	assert.ok(!/member_names|and_names|named_room/.test(head), "no words built for it")
	// **She is not one of the ppls icons**: she answers when named, so her lyre
	// stands in the header's right cluster, beside the `⋯` that holds the room's
	// settings, at 0.55 of the ink: present, not loud.
	// **Is this chat hers** is the gate both marks share (the owner's ask,
	// 2026-10-02: the emoji out of a group's name had been lifted into her
	// slot, which is a face for *her* chat and nobody else's), and the lyre
	// still stands where she participates and is not the room.
	assert.match(
		head,
		/\$: her_thread = box_thread\(\$room\.members, \$room\.assistant, \$me\$\)/,
		"the room's own rule says whether the chat is hers"
	)
	assert.match(
		head,
		/\$: lyra_here = \$room\.assistant && !!\$assistant_name && !her_thread/,
		"she stands where she participates and is not the room"
	)
	assert.match(
		markup(head),
		/\{#if lyra_here \|\| face\.face\}\n\t\t\t<span\n\t\t\t\tclass="lyra-here"/,
		"a mark, not a door — and the chat's own face in the slot where the chat is hers"
	)
	// The face is spliced off **her own chat's** title only (the owner's report,
	// 2026-10-02: a group's emoji had been lifted into her slot).
	assert.match(head, /\$: face = chat_face\(\$current_title, her_thread\)/)
	assert.match(markup(head), /<LyraMark size=\{18\} \/>/, "the same lyre every other row wears")
	assert.match(
		head,
		/title=\{face\.face \? \$current_title : `\$\{\$assistant_name\} answers here`\}[\s\S]*?aria-label=\{face\.face \? \$current_title : `\$\{\$assistant_name\} answers here`\}/,
		"and it says what it means, once for the eye and once for the ear — the chat's own name where it wears a face"
	)
	assert.match(
		head,
		/:global\(main\.tavla \.chat-area\) header \.lyra-here \{\n\t\tdisplay: flex;\n\t\talign-items: center;\n\t\topacity: 0\.55;/,
		"dim: present, not loud"
	)
})

test("the header's `+` is gone and nothing grew back in its place", () => {
	// The owner's ruling: the small `+` ("Who's in this chat") goes from every
	// chat — in the box's own chat it never made sense, and in any chat the
	// settings screen is where the room's people are changed.
	assert.ok(!/class="add"/.test(head), "no add button, in the header or anywhere")
	assert.ok(!/on_add/.test(head + app), "and no `on_add` prop survives anywhere")
	assert.ok(!/Who's in this chat\?/.test(head + app + settings), "not even as a title")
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
	// read off the room on screen — and **the field stands first** (the owner's
	// ask, 2026-09-28: *have the chat name edit in settings be at the top*): a
	// surface that names its items puts the thing you came to change ahead of its
	// lists.
	assert.match(settings, /\$: named = renamable\(\$room\.members, \$me\$\)/)
	assert.match(settings, /\{#if named\}[\s\S]{0,900}bind:value=\{name_text\}/)
	assert.ok(
		settings.indexOf("{#if named}") < settings.indexOf('class="answers"') &&
			settings.indexOf("{#if named}") < settings.indexOf("<Members"),
		"the field is the first thing the screen holds"
	)
	assert.match(settings, /class="field-word">Name</, "the field is named for what it writes")
	assert.match(settings, /placeholder=\{held\}/, "and reads the name the box holds")
	// Nothing to save is no act: the button waits for a change.
	assert.match(settings, /disabled=\{saving \|\| !dirty\}/)
})

// ── the two rulings the ticks carry ────────────────────────────────────

test("her place is a checkmark — never a row in the people's list", () => {
	// The owner's ruling, said first of a pair (2026-09-28) and then of a room:
	// *in the settings she should still show up as a checkmark instead of being
	// part of the participation list*. One control serves both kinds of chat — a
	// pair has no list at all (its people are keyed person-to-person,
	// `lib/rooms.js::pair`) and a room's list is its **people** — and its shape
	// is a setting's, never a person's: the house's own tick (`Members.svelte`'s,
	// `Header.svelte`'s) in a frame, with the words that say what it does
	// (`{name} answers`, her name from the config) beside it.
	assert.match(settings, /\$: direct = pair\(\$room\.members, \$me\$\)/, "the screen asks the pair rule")
	const body = markup(settings)
	const control = body.slice(body.indexOf("{#if $assistant_name}"), body.indexOf("{#if thinking_here}"))
	assert.ok(control.length > 0, "the checkmark stands under the list it is not part of")
	assert.match(control, /class="answers"/, "her place's own control")
	assert.match(control, /class:on=\{kept\}/)
	assert.match(control, /aria-pressed=\{kept\}/)
	assert.match(control, /on:click=\{\(\) => \(kept = !kept\)\}/)
	assert.match(control, /class="mark" aria-hidden="true">\{kept \? "✓" : ""\}/)
	assert.match(control, /class="words">\{\$assistant_name\} answers<\/span>/, "and the words say what it does")
	// Her name is the config's, never a second spelling, and a box nobody can name
	// gets no control at all (`Members.svelte`'s own rule).
	assert.match(control, /\{#if \$assistant_name\}/)
	// **The list is the people's** — the box is no row in it, whoever the chat is
	// with — and a pair draws no list at all.
	assert.match(body, /<Members[\s\S]*?box=\{false\}[\s\S]*?\/>/, "the roster is asked for no box row")
	assert.match(members, /\{#if assistant && box\}/, "…and the gate is the one that would draw it")
	assert.match(body, /\{#if !direct\}/, "a pair has no people to list")
	// Nothing makes a list untappable, and the ticks' own file knows about no pair:
	// the shape that read as a list is gone, not greyed.
	assert.ok(!/pick=|person held/.test(body + markup(members)), "no held rows anywhere")
	assert.ok(!/export let pick|export let held/.test(members))
	// The chat still saves through the same door, and the people it sends are the
	// room's own (`chosen` is untouched by this screen's branches) — so the one
	// `PATCH` cannot change who is in the chat (`store/room.js::set_room`).
	assert.match(settings, /let chosen = \[\.\.\.\$room\.others\]/)
	assert.match(settings, /await set_room\(id, chosen, kept\)/)
})

test("the group's door picks people, and the box is not among them", () => {
	// The owner's ruling, 2026-09-28: *Lyra shouldn't appear on the group chat
	// creation.* The flow picks **people** — a group is started by choosing who is
	// in it — and her place is asked afterwards, on the room's own settings
	// screen, as the checkmark that says whether she answers there.
	assert.match(markup(group), /<Members [^>]*box=\{false\}/, "the door asks for no box row")
	assert.match(members, /\{#if assistant && box\}/, "…and the gate is the one that draws it")
	assert.ok(!/bind:kept/.test(markup(group)), "her place is not this flow's to pick")
	// **A group is born without her** (the owner's ruling, 2026-09-28: *group
	// chats shouldn't be created with Lyra already in them*): the flow carries her
	// place out as a plain `false`, and the first send hands the box that word —
	// the box's own birth default is **in** (`ends::born_room`'s
	// `assistant.unwrap_or(true)`), so the word has to be said. Whether she answers
	// is asked afterwards, on the room's own settings screen, where the checkmark
	// stands among the room's own facts and not among its people.
	assert.match(group, /const kept = false/, "the room is the people's at its birth")
	assert.match(
		group,
		/on_start\?\.\(chosen, kept, name_text\)/,
		"the ticks are the confirm's, her place still carried, and the picker's own name with them"
	)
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
	// waits for the second name; **her place starts out** — `false`, said to the
	// box rather than left to its birth default (`assistant_in`'s fold reads an
	// unknown room as *in*, and `ends::born_room` mints one the same way) — and no
	// row here asks it (the settings screen's checkmark does).
	assert.match(group, /const kept = false/, "her place starts out, unpicked")
	assert.match(group, /disabled=\{!group_ready\(chosen\)\}/, "two besides you, or no start")
	assert.match(
		group,
		/on_start\?\.\(chosen, kept, name_text\)/,
		"the ticks are the confirm's, her place carried, and the picker's own name with them"
	)
	// **The room's own name** (the owner's ask, 2026-09-28: *group chat name*):
	// one field, optional, wearing `ChatSettings.svelte`'s own name field — the
	// box's own `maxlength` (`view::TITLE_MAX`), the house's quiet plate, the
	// focus amber. It stands *last*, just above the confirm: a name is what the
	// act makes, not something to pick. The box reads it where it mints the room
	// (`ends.rs::born_title`), which is why nothing here renames anything after.
	assert.match(markup(group), /placeholder="Group name"/, "the field says what it is for")
	assert.match(group, /\bmaxlength="80"/, "as long as the box's own name, and no longer")
	assert.match(group, /let name_text = ""/, "empty is the normal state: unnamed groups were the norm")
	assert.match(group, /bind:value=\{name_text\}/, "the field is the only thing that writes it")
	assert.match(group, /\.name:focus \{\n\t\tborder-color: var\(--focus-edge\);/, "the island's own hue, never a ring")
	assert.match(markup(group), /\{NEW_GROUP\}/, "and the act is named, a surface a person opened")
	// **The head asks the question, the button does the act** (the owner's words,
	// 2026-09-28): `Select members` over the roster, `New group chat` on the
	// confirm — the door's own name, said where it is done.
	assert.equal(read("./lib/rooms.js").match(/SELECT_MEMBERS = "([^"]+)"/)[1], "Select members")
	assert.match(group, /<h2>\{SELECT_MEMBERS\}<\/h2>/, "the head asks for the people")
	// The confirm is the *drawer's* act (pinned below): a fresh draft of its own,
	// then `start_room` — which holds an unborn room for the first send to carry
	// (`store/room.js::hold_room`), the same road a person's fresh row takes.
	//
	// **The way out is not in the picker** (the owner's ruling, 2026-09-28): the
	// ✕ at its top was a reach up the screen on a phone, so it is gone and **the
	// door's own row** says how to leave — `lib/rooms.js::EXIT_GROUP`, in the
	// door's own place, in the shape the door wore, a tap away from the thumb.
	assert.equal(read("./lib/rooms.js").match(/EXIT_GROUP = "([^"]+)"/)[1], "Exit new group chat")
	assert.ok(!/✕|class="close"/.test(markup(group)), "no ✕ stands in the picker")
	const list = markup(drawer)
	const picking = list.slice(list.indexOf("{#if group_picking}"), list.indexOf("{:else if searching"))
	assert.ok(picking.length > 0, "the exit is the picker's own sibling in the drawer's list")
	assert.match(
		picking,
		/class="conv-item fresh new-group active"/,
		"the shape the door wore — lit while the picker stands, the row that mode is entered and left by"
	)
	assert.match(picking, /<PeopleMark size=\{22\} plus \/>/, "the group's mark, unchanged")
	assert.match(picking, /\{EXIT_GROUP\}/, "and the words in `New group chat`'s place")
	assert.match(picking, /on:click=\{close_group\}/, "a tap closes it (nothing was held to let go)")
	assert.match(picking, /on:keydown=\{\(e\) => e\.key === "Enter" && close_group\(\)\}/)
	assert.ok(!/on_close/.test(markup(group) + picking), "and the picker keeps no close of its own")
	// **The exit stands where the door stands** (owner, 2026-10-06: *exit button
	// should always be where the new group chat button is*): a phone lifts `New
	// group chat` to the head (`pinned`, above), and the picker opens `pinned`
	// **off** — a list of people is read from its top — so the lift cannot come
	// from the nav and the row carries it itself, with the corner dodge the
	// lifted door wears (the crescent reaches the head row).
	assert.match(picking, /class:lifted=\{\$phone\}/, "the exit takes the door's own lift")
	assert.match(picking, /class:notch-clear=\{\$phone\}/, "and the crescent's dodge that comes with it")
	assert.match(
		drawer,
		/\.conv-item\.new-group\.lifted \{\n\t\torder: -1;\n\t\tmargin-top: 0;\n\t\ttop: 0;\n\t\tbottom: auto;/,
		"one rule lifts the door and the way out of it to the same head"
	)
	assert.match(
		drawer,
		/\$: pinned = \$phone && !searching && !group_picking/,
		"and the picker opens unpinned: it is why the lift is the row's own"
	)
	// A tab tap or a query typed over it closes the picker the same way, and the
	// new-draft road is untouched: the confirm is still the drawer's act.
	assert.match(drawer, /function close_group\(\) \{\n\t\tgroup_picking = false\n\t\}/)
	assert.match(
		drawer,
		/function start_group\(names, assistant, title\) \{\n\t\tclear_search\(\)\n\t\ton_leave\(\)\n\t\tnew_chat\(\)\n\t\tif \(\$phone\) enter_chat\(\)\n\t\tgroup_picking = false\n\t\tstart_room\(names, assistant, title\)/,
		"the confirm leaves for a fresh draft and hands the start the people, her place and the name"
	)
})
