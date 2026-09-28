/**
 * The chat's own silence (`docs/ui/plan.md` §The chat's own silence).
 *
 * **In tavla the only words on screen are the conversation itself**: people's
 * names, a chat's title, the last line, numbers. State, feedback and acts are
 * mark, shape, colour, motion — a mark a person reads without reading. This
 * file pins the places that used to talk and now don't, so a later pass that
 * re-adds a sentence has to delete a test to do it.
 *
 * What stays, on purpose: a surface's head and a field's label (a deliberately
 * opened surface may name its items), any menu, the effort mark's level word
 * (the owner's own call), and every failure's words — a failure is never silent.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const src = readFileSync(new URL("./App.svelte", import.meta.url), "utf8")
const drawer = readFileSync(new URL("./Sidebar.svelte", import.meta.url), "utf8")
const row = readFileSync(new URL("./ConvRow.svelte", import.meta.url), "utf8")
const switcher = readFileSync(new URL("./Switcher.svelte", import.meta.url), "utf8")
const wait = readFileSync(new URL("./Wait.svelte", import.meta.url), "utf8")
const composer = readFileSync(new URL("./Composer.svelte", import.meta.url), "utf8")
const log = readFileSync(new URL("./Log.svelte", import.meta.url), "utf8")
const head = readFileSync(new URL("./Header.svelte", import.meta.url), "utf8")
const settings = readFileSync(new URL("./ChatSettings.svelte", import.meta.url), "utf8")
const members = readFileSync(new URL("./Members.svelte", import.meta.url), "utf8")
const user = readFileSync(new URL("./UserMessage.svelte", import.meta.url), "utf8")
const assistant = readFileSync(new URL("./AssistantMessage.svelte", import.meta.url), "utf8")
const slot = readFileSync(new URL("./MsgSlot.svelte", import.meta.url), "utf8")
const gutter = readFileSync(new URL("./GutterAct.svelte", import.meta.url), "utf8")
const menu = readFileSync(new URL("./MsgMenu.svelte", import.meta.url), "utf8")
const acts = readFileSync(new URL("./lib/acts.js", import.meta.url), "utf8")

/** The template only — the scripts and the stylesheet out of the way. */
const template = (s) =>
	s.slice(s.lastIndexOf("</script>") + "</script>".length).split("<style>")[0]

/** The App's own template — the standing tests below read this. */
const markup = template(src)

/** The drawer's own template — the list and its rows (`Sidebar.svelte`). */
const list = template(drawer)

/** The drawer's row component — where a chat row is drawn now (`ConvRow.svelte`). */
const conv_row = template(row)

/** The drawer's head, the two destinations (`Switcher.svelte`). */
const swap = template(switcher)

test("a chat list carries dates, not day words and not \"ago\"", () => {
	// The drawer's own (`Sidebar.svelte`), which is where the rows stand — and
	// `ConvRow.svelte`, which is where a chat row is drawn.
	assert.ok(!/conv-group/.test(drawer + row), "no TODAY/YESTERDAY headings anywhere")
	assert.ok(!/"Today"/.test(drawer + row), "and no day label left to draw")
	// The row's own stamp is the date the pure rule answers, and the message
	// band's relative phrase (`PassedSince`) is not this file's any more — it is
	// the next pass and it is painted there. Cut 7: both sites read the one
	// `lib/time.js::when`.
	assert.match(row, /\$: at = row\.at \? when\(row\.at\) : null/, "the row's instant is the one rule")
	assert.match(conv_row, /\{at\.text\}/, "the row shows a date")
	assert.match(list, /\{@const at = when\(hit\.at\)\}/, "…and so does a search hit")
	assert.ok(!/PassedSince/.test(drawer + row), "the relative phrase left the drawer")
})

test("the empty list is a pulse with its words in the title", () => {
	// One drawing, one rule (`Wait.svelte`, cut 6): the drawer's unanswered
	// list, a refused search and the log's not-yet-arrived transcript.
	assert.match(wait, /class="conv-wait"/, "the placeholder is drawn")
	assert.ok(!/Nothing yet/.test(wait), "and it does not say \"nothing yet\"")
	assert.match(wait, /title=\{unanswered\}/, "the not-yet-answered words are a title")
	assert.match(wait, /class:off=\{stopped\}/, "a box that cannot be reached stops it")
	assert.match(wait, /stopped = off \?\? \$socket_status\$/, "…by the socket's own word, or the caller's")
	assert.ok(/conv-wait\.off span/.test(wait), "…and the stillness is styled")
	assert.equal(
		(drawer.match(/<Wait/g) ?? []).length + (log.match(/<Wait/g) ?? []).length,
		3,
		"…and the one pulse is all three places the app waits"
	)
})

test("search says \"nothing matches\" as a mark, and never hides a refusal", () => {
	assert.ok(!/Nothing matches\.<\/p>/.test(list), "no sentence stands in the results")
	assert.match(list, /title="Nothing matches\."/, "the words are the mark's title")
	assert.match(list, /said="Couldn't search just now\."/, "a refused search keeps its words")
	assert.match(list, /class="conv-mark"/, "and the empty result is a struck magnifier")
})

test("Send and Stop are marks; their words are the title", () => {
	// The composer's own markup (`Composer.svelte`); the App only mounts it.
	const foot = template(composer)
	assert.ok(!/>\s*Send\s*</.test(foot), "no Send word")
	assert.ok(!/>Stop</.test(foot), "no Stop word")
	assert.match(foot, /title="Send"\s+aria-label="Send"/, "the paper plane says so in words")
	assert.match(foot, /title="Stop" aria-label="Stop"/, "and the square does too")
	assert.match(foot, /class="send-mark"/)
	assert.match(foot, /class="stop-mark"/)
	// The compose pencil is gone and nothing took its place: the list itself is
	// the people and the chats, and its own head is the switch between them.
	assert.ok(!/compose-btn/.test(drawer), "no compose mark stands over the list")
	assert.match(list, /<Switcher/, "and the drawer's head is the switcher")
})

test("the drawer's rows are named by their people, not by the topic title", () => {
	// `row.title` is the drawer's own (`store.js`'s `row_view` ←
	// `lib/rooms.js::tab_title`): a one-to-one by the person, the box's thread
	// by its own name in her tab, a room by its people. The box's topic title
	// stays where a person reads the chat itself — the header
	// (`current_title`) and the export.
	assert.match(conv_row, /\{row\.title\}/)
	assert.ok(!/\{conv\.title\}/.test(list + conv_row), "no row is named by the box's title")
	// The name field, where a name is given: on the chat's own settings screen
	// (`ChatSettings.svelte`) — the row's inline rename went with its pencil —
	// and its placeholder is the name the box holds, so an empty field reads the
	// room it is about (`room_title`: a group by its people).
	assert.match(settings, /placeholder=\{held\}/, "the field agrees with the room it sits in")
	assert.ok(!/conv_title/.test(drawer + src), "the drifted copy is gone")
})

test("the drawer's head is the two destinations, in words", () => {
	// The owner's ruling: the switcher is the drawer's own head — `People |
	// Lyra`, the list column's top on a desk, and the list's floor on a phone
	// (the pointer decides, never the width). The two words are a
	// **destination**, the drawer's own surface, not the chat's
	// (`docs/ui/plan.md` §The chat's own silence: a deliberately opened surface
	// may name its items). The phone's bar keeps a small mark beside each word
	// for the thumb; the desk strip is the words alone, and there is no icon
	// rail.
	assert.match(swap, /class="swap-word">People</)
	assert.match(swap, /class="swap-word">\{box\}</)
	assert.match(swap, /class="swap-btn lyra"/)
	assert.ok(!/rail/.test(swap), "no rail is drawn")
	assert.match(
		switcher,
		/@media \(pointer: coarse\) \{/,
		"the marks stand on the thumb line alone — the touch line, no width in it"
	)
	assert.ok(
		!/max-width/.test(switcher),
		"and the switcher's own sheet asks the width nothing"
	)
})

test("the ticks' empty roster says nothing; its failure keeps its sentence", () => {
	// One drawing serves both surfaces that pick people (`Members.svelte`): the
	// chat's settings screen and the drawer's group picker.
	assert.ok(!/It's just you here/.test(members), "an empty roster is the shape of the answer")
	assert.match(members, /Couldn't load people just now\./, "a refused roster is never silent")
})

test("the chat's settings screen names its items, and its refusals say their sentence", () => {
	// A surface a person deliberately opened may name its items — the head, the
	// field's label, the acts — and `SETTINGS_HEAD` is the one spelling of the
	// head (`lib/rooms.js`). A failure is never silent: the box's own sentence
	// stands where the act was, and the screen stays with it.
	assert.match(settings, /\{SETTINGS_HEAD\}/, "the head is the rule's words")
	assert.match(settings, /class="field-word">Name</, "the field is named")
	assert.match(settings, />Save</, "the save is a word")
	assert.match(settings, />Delete chat</, "and so is the delete")
	assert.match(settings, /Delete this chat\?</, "with the question the row used to ask")
	assert.match(settings, /\{saying\}/, "a refusal's sentence is drawn, where the act was")
	assert.match(head, />Settings</, "and the header's menu names its one door")
})

// ── the message band: the pass after the drawer's ──────────────────────
// The band (`MsgLine`, the time under a message, `lib/acts.js`) was its own
// pass, as this file's head says — so its silences are pinned here too: a
// message carries its state as a mark, its acts behind the hand, and its
// time as a numeral. What a message *is* stands in no sentence.

test("a message's whole band stands in no sentence: state is a mark", () => {
	const band = [user, assistant, slot, gutter].map(template).join("\n")
	assert.ok(!/Waiting to send\.|Didn't send\./.test(band), "no state sentence stands in the flow")
	assert.match(slot, /title=\{state\.said\}/, "the state's words are the mark's title")
	assert.match(slot, /aria-label=\{state\.said\}/, "…and its aria-label")
	assert.match(acts, /said: "Didn't send\."/, "the sentences live in the rule, not the drawing")

	// The acts are marks; their words live in the titles and in the one
	// surface a person deliberately opens.
	assert.ok(
		!/>(Copy|Retry|Edit|Delete|Send again)</.test(band),
		"no act word stands under a message"
	)
	assert.match(gutter, /title=\{say\}/, "the gutter mark is named, not labelled")
	assert.match(menu, /class="word">\{act\.word\}<\/span>/, "the opened menu may name its items")
	assert.match(menu, /role="menu"/, "…and it is a menu, not the flow")
})

test("the box's answering state keeps the turn's dots as its mark, and no sentence", () => {
	// The pending bubble is the dots and nothing else: three pulsing spans, no
	// word beside them (`docs/ui/plan.md` §The chat's own silence).
	assert.match(
		assistant,
		/<div class="bubble pending"><span class="dots"><span \/><span \/><span \/><\/span><\/div>/
	)
	assert.ok(!/pending"><[^>]*>[^<]*[A-Za-z]{3,}/.test(assistant), "no sentence stands in the pending mark")
	assert.match(composer, /class="stop-mark" aria-hidden="true" \/>/, "and the composer's Stop is a square, not a word")
})

test("a failure is never silent: the mark, and the act that fixes it", () => {
	// A refused send's `!` states it (title/aria-label) and opens its own acts
	// (`lib/acts.js`: Send again / Delete) — the reachability finding, pinned.
	assert.match(acts, /word: "Send again"/)
	assert.match(acts, /said: "Send this message again"/)
	assert.match(acts, /said: "Drop it from the queue"/)
	assert.match(src, /const refused = await send_again\(msg\)/, "the act reaches the queue")
	assert.match(src, /const refused = msg\.ghost \? drop_owed\(msg\)/, "…and a ghost's drop is the device's own")
	assert.match(head, /<RefusalMark said=\{said\} \/>/, "a refusal in the bar is said")
	assert.match(menu, /<RefusalMark \{said\} \/>/, "a refusal in the menu is said")
	assert.match(readFileSync(new URL("./RefusalMark.svelte", import.meta.url), "utf8"), /title=\{said\}/, "as a red mark whose sentence is a hover/tap away")
})
