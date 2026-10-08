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
const lyra = readFileSync(new URL("./LyraMark.svelte", import.meta.url), "utf8")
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

test("the drawer's head is the two destinations, mark and word", () => {
	// The owner's ruling: the switcher is the drawer's own head — `People |
	// Lyra`, the list column's top on a desk, and the list's floor on a phone
	// (the pointer decides, never the width). The two words are a
	// **destination**, the drawer's own surface, not the chat's
	// (`docs/ui/plan.md` §The chat's own silence: a deliberately opened surface
	// may name its items) — and each wears its mark (the owner's ask,
	// 2026-09-28: *can we also have these icons on the desktop — why isn't that
	// the same component?* It is this one; what kept them off a desk was one
	// `display: none` for a fine pointer). The marks stand wherever the strip
	// stands, and there is no icon rail.
	assert.match(swap, /class="swap-word">People</)
	assert.match(swap, /class="swap-word">\{box\}</)
	assert.match(swap, /class="swap-btn lyra"/)
	assert.match(swap, /<PeopleMark size=\{20\} \/>/, "the people mark is drawn beside its word")
	assert.match(swap, /<LyraMark size=\{20\} \/>/, "and hers beside hers — on every device")
	// **Nothing in the head is hidden by the pointer** — read off the sheet, not
	// the words: the docstring above cites the rule that used to do it.
	const sheet = switcher.slice(switcher.indexOf("<style>"))
	assert.ok(!/display: none/.test(sheet), "no mark is hidden on a desk")
	assert.ok(!/rail/.test(swap), "no rail is drawn")
	assert.match(
		switcher,
		/@media \(pointer: coarse\) \{/,
		"the thumb line's own edge and halves — placement, never the marks"
	)
	assert.ok(
		!/max-width/.test(switcher),
		"and the switcher's own sheet asks the width nothing"
	)
	// **The thumb line breathes** (owner, 2026-10-06: *for phone only lets have
	// this People | Lyra row breathe a bit more (more vertical space)*): the
	// coarse-pointer branch pays the house's own touch floor — the 1rem word
	// (below) and 2 × 0.95rem ≈ 46px, above the floor the machine's hitbox asks
	// for (`common/comps/Machine.svelte`'s `max(44px, var(--gear-notch-*))`)
	// — where a desk keeps the 0.5rem its own head wears.
	assert.match(
		switcher,
		/\.swap-btn \{[\s\S]{0,900}?padding-top: 0\.95rem;[\s\S]{0,80}?padding-bottom: 0\.95rem;/,
		"the phone's bar pays the thumb"
	)
	assert.match(switcher, /padding: 0\.5rem 0\.4rem;/, "and a desk keeps the row it has")
	// **The thumb's word is the bigger one** (owner, 2026-10-07: *make People |
	// Lyra on the bottom, when phone/touch, have a bigger font*), and the
	// destination in force wears a ground at both placements (*a slightly more
	// pronounced background when selected*) — the tint itself is the sheet's to
	// choose, the ground is the ruling.
	assert.match(
		switcher,
		/@media \(pointer: coarse\) \{[\s\S]*?font-size: 1rem;/,
		"a thumb reads the bigger word"
	)
	const lit = switcher.slice(switcher.indexOf(".swap-btn.on {"))
	assert.match(lit.slice(0, 400), /background: (?!none)/, "the lit half wears a ground")
	// **And on a desk that ground climbs into the serration** (owner, 2026-10-07:
	// *when on top/no phone can we have the background go UP into the serration*):
	// the climb is paid exactly where the aside pays the intrusion — the strip is
	// pulled up by the same arithmetic the `.serration-pad` pads it with — so a
	// phone (an aside wearing no `.serration-pad`) is untouched.
	assert.match(
		switcher,
		/:global\(\.serration-pad\) \.swap \{[^}]*?margin-top: calc\(-1 \* var\(--swap-up\)\)/,
		"the drawer's head climbs into the serration on a desk"
	)
})

test("her mark is drawn in ink, never a plate of its own", () => {
	// The owner's ask, 2026-09-28: *can we make lyra's icon not be filled with a
	// color.* A fill is a colour that stands still while the row around it moves —
	// hover, the lit state, being dimmed all reach a mark drawn in `currentColor`,
	// and none of them reached a teal plate. So the mark is the lyre itself, in the
	// house's own stroke vocabulary — `PeopleMark.svelte`'s 24-box and 1.7, the
	// hand beside her in the drawer's head.
	assert.match(lyra, /viewBox="0 0 24 24"/, "the house's own box")
	assert.match(lyra, /stroke="currentColor"/, "the ink it stands in, never a hue of its own")
	assert.match(lyra, /stroke-width="1\.7"/, "the house's weight")
	assert.ok(!/\.disc\b|fill: oklch/.test(lyra), "no plate and no paint left to fill")
	// A drawing, never a name: `aria-hidden`, and every caller keeps her name
	// beside it (`Switcher.svelte`, `ConvRow.svelte`, the fresh-thread row).
	assert.match(lyra, /aria-hidden="true"/)
})

test("a room's row wears all of its people, a person's their own face", () => {
	// The owner's ask, 2026-09-28: *how can we make the icon on the left panel
	// show that it's a group chat — actually show all the participants icons … in
	// a way that won't read as too small or busy.* So the discs stay at their own
	// size and overlap — never shrunk into a mosaic nobody can read — a room of
	// several says how many more past the third, and the stack is **one
	// component** the header's line wears too (`FaceStack.svelte`; the header
	// hands it `size={18}`). A pair is not a row of its own
	// (`lib/rooms.js::people_rows`: it stands as the person's row), so a stack in
	// the drawer is a group by construction.
	assert.match(row, /import FaceStack from "@comps\/FaceStack\.svelte"/, "the stack is one component")
	assert.match(
		conv_row,
		/\{:else if faces\.length\}\n\t\t<FaceStack \{faces\} last=\{conv\.last\?\.author\} \/>/,
		"the row draws the room's people, led by whoever spoke last"
	)
	assert.ok(!/export let who|export let photo/.test(conv_row), "the first person alone is not the row's face")
	assert.match(
		list,
		/faces=\{faces_of\(others\(r\.conv\.members, \$me\$\), \$people\$\.list\)\}/,
		"and they are the room's members, in the box's order"
	)
	const stack = readFileSync(new URL("../../common/comps/FaceStack.svelte", import.meta.url), "utf8")
	assert.match(stack, /export let size = 22/, "a row's discs are a row's own size")
	assert.match(stack, /export let most = 3/, "a drawer row's leading slot holds three")
	// **Whoever spoke last leads** (the owner's ask, 2026-09-28: *order top/bottom
	// by whoever messaged last, animating their position when a new message is
	// sent and the order changes*): the order is the lib rule's, taken **before**
	// the count, so the freshest voice is always one of the discs drawn — and the
	// move is animated by `animate:flip`, which is the whole point of the ask.
	assert.match(stack, /import \{ flip \} from "svelte\/animate"/)
	assert.match(stack, /\$: order = spoken_last\(faces, last\)/, "the rule, once")
	assert.match(stack, /order\.slice\(0, most\)/, "the count comes off the order")
	assert.match(stack, /animate:flip=\{\{ duration: \d+ \}\}/, "a face slides to its new place")
	assert.match(stack, /style=\{`z-index:\$\{shown\.length - i\}`\}/, "and the freshest paints whole")
	// **A tighter stack, by margin alone** (the owner's ask: *stack them a bit
	// more*): a `gap` on the row fought the discs' own pull and left them barely
	// touching.
	assert.match(stack, /margin-left: -0\.5rem/, "a disc pulls under its neighbour")
	assert.ok(!/gap:/.test(template(stack)), "and no gap eats the pull")
	assert.match(stack, /\+\{rest\}/, "past the slot, a count")
	assert.ok(!/<button|on:click/.test(template(stack)), "a mark, never a door")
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

test("the box's answering state is the strip's spinner, and its one word is the box's own", () => {
	// **The pending turn's mark moved out of a dots bubble into the answer's own
	// strip** (`Work.svelte` — the owner's ask of 2026-09-28: *one expandable row
	// with the spinner*). What stands there is a spinner, one word for what she is
	// doing (`{word}`: a tool's name while a call runs, `processing` until the
	// model's own thinking arrives and `thinking` while it does — the box's kind
	// of word, the way a chat's title is), and numbers — and never a sentence the
	// UI wrote. Her thinking is only ever behind a tap.
	const work = readFileSync(new URL("./Work.svelte", import.meta.url), "utf8")
	/** Every run of literal text in a template — the words the UI itself would
	 *  say, expressions and comments out of the way. */
	const literal = (t) =>
		[...t.replace(/<!--[\s\S]*?-->/g, "").replace(/\{[^{}]*\}/g, "").matchAll(/>([^<>]+)</g)]
			.map((m) => m[1].trim())
			.filter((s) => /[A-Za-z]{2,}/.test(s))
	assert.deepEqual(literal(template(work)), [], "no sentence stands in the strip")
	assert.match(work, /<span class="doing">\{word\}<\/span>/, "what she is doing is named by the box's own word")
	assert.match(work, /class="facts">\{facts\.join\(" · "\)\}/, "…and the rest of the line is numbers")
	// **Motion says coming** (the owner's report: *I can't really see any spinner
	// next to her icon while she's reasoning (it just looks like a circle)*): the
	// strip's live mark is the house's own spinner, turning — the same mark a
	// call's row wears in the opened ledger.
	assert.match(work, /<span class="spinner" aria-hidden="true" \/>/, "the live mark is a spinner")
	assert.ok(!/class="dots"/.test(assistant), "the dots bubble is gone with it")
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
