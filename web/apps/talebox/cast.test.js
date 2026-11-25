/**
 * **A page owns its press** (`docs/vidni.md` §7.12, §7.13) — the owner's third
 * finding, resettled:
 *
 * > why are there 2 buttons doing the same thing … can't possibly have this
 * > screencast button on the bottom right all the time its hiding a lot of other
 * > actually useful UI on every slepau, like send button in Tavla
 *
 * So the floating disc is gone, and **a page that is a record presses for
 * itself**: kurji's inspector (a picture, a film, a document, a sound) and
 * chunk's editor (the note) each carry one quiet button in their own action row
 * that binds `{record, kind, title}` and hands it to the shell (`cast.js`). The
 * card that remains is the questions a page's press cannot answer, and it lives
 * in the machine's corner, opened by the sound slot — not fixed over every
 * island.
 *
 * The pure rules are `stage.js::cast_of` and `cue.js::strip_of_bar`; these are
 * the *reachability* ones, and a component's source is the seam this tree
 * already uses for that (`tavla/voices.test.js`): a `.svelte` has no unit-test
 * host here, and a button that only exists in a note about the design is the
 * exact failure §7.12 was asked to end.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { existsSync, readFileSync } from "node:fs"
import { room_source } from "../../common/stores/room_source.js"

import { act_of, row_of } from "./cue.js"

/** A list a press may load, and the row a press is made against. */
const SESSION = { kind: "album", key: "k", items: [{ id: "r1" }], index: 0 }
const ROW = row_of({ at: 1, by: "hand", bed: { kind: "album", source: "k", index: 0, playing: true, at: 1 } })

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")

const CAST = read("./Cast.svelte")
const DOOR = read("./cast.js")
const STAGE = read("./stage.js")
/** **The barrel and its four subjects, as one text** — a cell below holds a
 *  *rule* (`cue.js::active_of`, `strip_of_bar`), and the split moved which file
 *  writes the rule, never what it says. */
const CUE = ["./cue.js", "./cue_acts.js", "./cue_read.js", "./cue_age.js", "./cue_said.js"].map(read).join("\n")
/** **The room's source as one text** (`room_source`): a cell that reads
 *  `screens.js` reads the device's half, the hand's, the wire's door and the
 *  lists — the split moved which file writes a rule, never what it says. */
const SCREENS = room_source()
const BAR = read("../../common/stores/bar.js")
/** **The one owner of attach/detach and its claim** — home, rilti's bar and this
 *  card all press through it (`@stores/screen_door`). */
const HOLD = read("../../common/stores/screen_door.js")
/** rilti's bar: the third surface that says a screen's state in words. */
const RILTI_BAR = read("../rilti/Bar.svelte")
const SHELL = read("./Shell.svelte")
const HOME = read("./Home.svelte")
/** **The room under *you*** — the one component both pages mount (`Screens.svelte`),
 *  and where the pill, its screen and its place now live. */
const SLOT = read("./Screens.svelte")
const PILL = read("../../common/comps/SoundPill.svelte")
const CURRI = read("../kurji/Details.svelte")
const INSPECTOR = read("../kurji/Inspector.svelte")
const NOTE_PAGE = read("../chunk/pages/Edit.svelte")
const ALBUMS = read("../kurji/Albums.svelte")
const STAGE_TEST = read("./stage.test.js")
const FED = read("../auth/Federation.svelte")

test("no page presses on the hand's behalf any more — the disc and its mechanics are gone", () => {
	// the bottom-right act, its long-press, its witnesses and its two-store
	// machinery: every one of them is deleted, not dead in the tree
	// the card is a box in the machine's corner, not a fixed disc over every island
	assert.doesNotMatch(CAST, /position:\s*fixed/, "the card is not pinned over the page")
	assert.doesNotMatch(CAST, /act_down|act_up|act_press|pressed_long|data-cast-subject/, "no disc, no hold")
	assert.doesNotMatch(CAST, /class="act"/, "the disc itself is gone")
	assert.doesNotMatch(CAST, /data-cast-subject/, "the corner's subject witnesses are gone")
	assert.doesNotMatch(CAST, /position:\s*fixed[\s\S]*?bottom:/, "the card is not pinned bottom-right")
	assert.equal(existsSync(new URL("../../common/stores/subject.js", import.meta.url)), false)
	assert.equal(existsSync(new URL("./CastSubject.svelte", import.meta.url)), false)
	// …and the pure cells that existed only for it
	assert.doesNotMatch(STAGE, /subject_of|subject_act/)
	assert.doesNotMatch(STAGE_TEST, /subject_of|subject_act/)
	// no surface publishes a claim for a floating act to read
	for (const [name, source] of [
		["kurji's viewer", CURRI],
		["kurji's albums", ALBUMS],
		["chunk's note page", NOTE_PAGE],
	]) {
		assert.doesNotMatch(source, /stores\/subject|publish_subject|drop_subject/, name)
	}
})

test("each record's own page carries one pressed button, and it binds its own record", () => {
	// **kurji's inspector** — a picture, a film, a document, a sound: the
	// action row's one button names the record the viewer is showing
	// **the door comes with the press** (`cue.js::cast_door_of`): the record's
	// button is disabled when there is no screen to cast to, so the page imports
	// the one word the room keeps (`@stores/talebox/cast.js::door$`)
	assert.match(INSPECTOR, /import \{ ask_cast, door\$ \} from "\.\.\/talebox\/cast\.js"/)
	assert.match(INSPECTOR, /disabled=\{!ready \|\| !media\?\.id \|\| !\$door\$\}/)
	// **the door is derived off the roster alone** (the owner, after casting a
	// picture from this very page: *"the cast button of the inspector grays out
	// forever afterwards making me unable to cast anything else"*): the hand's
	// attachment is not an input of the fold, and no press pokes the word —
	// `hand.js::tell_door` runs on every roster push, so the store cannot stick
	assert.match(CUE, /export function cast_door_of\(rows, \{ me = "", now = Date\.now\(\) \} = \{\}\)/)
	assert.match(SCREENS, /door\$\.set\(cast_door_of\(rows, \{ me: get\(device\$\) \}\)\)/)
	assert.doesNotMatch(SCREENS, /cast_door_of\(rows, \{[^}]*attached/)
	assert.doesNotMatch(SCREENS, /attached\$\.subscribe\(\(\) => tell_door/)
	assert.match(INSPECTOR, /import \{ cast_of \} from "\.\.\/talebox\/stage\.js"/)
	assert.match(INSPECTOR, /data-cast-page/)
	assert.match(INSPECTOR, /data-cast-record=\{media\?\.id \?\? ""\}/)
	assert.match(INSPECTOR, /data-cast-act=\{deed\.act\}/)
	assert.match(INSPECTOR, /data-cast-said=\{deed\.said\}/)
	assert.match(INSPECTOR, /ask_cast\(\{ record: media\.id, kind, title: media\.name \?\? "" \}\)/)
	// the verb and the sentence are `stage.js`'s, never a second wording
	assert.match(INSPECTOR, /\$: kind = kind_of\(media\)/)
	assert.match(INSPECTOR, /\$: deed = cast_of\(kind\)/)

	// **chunk's editor** — a note, in the column of square icon doors: the
	// owner's earlier note about the white pill among square icons
	assert.match(NOTE_PAGE, /import \{ ask_cast, door\$ \} from "\.\.\/\.\.\/talebox\/cast\.js"/)
	assert.match(NOTE_PAGE, /disabled=\{!\$door\$\}/)
	assert.match(NOTE_PAGE, /import \{ cast_of \} from "\.\.\/\.\.\/talebox\/stage\.js"/)
	assert.match(NOTE_PAGE, /data-cast-page/)
	assert.match(NOTE_PAGE, /data-cast-record=\{_id\}/)
	assert.match(NOTE_PAGE, /data-cast-kind=\{NOTE\}/)
	assert.match(
		NOTE_PAGE,
		/class="action icon"[\s\S]{0,600}?data-cast-page/,
		"the note's press is one of the editor's square doors",
	)
	assert.match(NOTE_PAGE, /\$: note_deed = cast_of\(NOTE\)/)

	// **the ask is the one door** (§7.12): a record with no id and no session
	// asks for nothing, and nothing here decides the verb
	assert.match(DOOR, /export const ask\$ = writable\(null\)/)
	assert.match(DOOR, /export function ask_cast\(\{ record = "", kind = "", title = "", session = null \} = \{\}\)/)
	assert.match(DOOR, /if \(!record && !session\) return null/)
	assert.doesNotMatch(DOOR, /\bcast\(|db\.|subscribeTo/, "the ask is local until the shell sends it")
})

test("the shell sends the page's record — to the screen this hand is on, else the picker on it", () => {
	assert.match(CAST, /import \{ ask\$, card\$, close_card, open_card, toggle_card \} from "\.\/cast\.js"/)
	assert.match(CAST, /if \(\$ask\$ && \$ask\$ !== seen_ask\)/)
	assert.match(CAST, /async function cast_asked\(want\)/)
	// one press, no question when the hand has a screen; the picker on the record
	// when it does not — the same rule §7.12 gave the corner act
	// **the screen this hand is ON is the answer to "where to?"** (the owner,
	// 2026-11-27: *"i attached but a cast button in kurji still asking where to?"*):
	// the target is the card's own pick, else the hand's attachment — and the press
	// claims it through the page's one hold, as a pick does
	assert.match(CAST, /const target = device \|\| \$attached\$ \|\| ""/)
	assert.match(CAST, /hold\.take\(target\);\s*const ok = await send_named\(want\)/)
	assert.match(CAST, /open_card\(\);\s*nominate\(want\);\s*refresh_screens\(\)/)
	// the verb is `cast_of`'s / a `load` for a session — never a second decision
	assert.match(CAST, /function send_named\(want\)/)
	assert.match(CAST, /if \(want\.session\) return send\("load", \{ session: want\.session \}\)/)
	assert.match(CAST, /const act = cast_of\(want\.kind\)\.act/)
	assert.match(CAST, /send\("present", \{ present: want\.record, kind: want\.kind \}\)/)
	// the nomination is spent by the press that used it
	assert.match(CAST, /send_named\(want\)\.then\(\(ok\) => ok && drop_nomination\(\)\)/)
	assert.match(CAST, /data-cast-nomination/)
})

test("the card's Skip names the list's length, the way the bar's own arrow does", () => {
	// **a list is not a ring** (§7.2's act table, §7.9): `skip` is the next index,
	// and at the last item there is no next — the act named a place no item holds
	// and the room drew `unknown` where a track was playing. `cue.js::act_of`
	// refuses the step when the presser says how long the list is (and only then:
	// a press that has not resolved the list still names the step it always did);
	// the one presser that can say it holds the bar, and `$bar.of` is *2 of 9*.
	// The card's Skip is the bar's own next control, so it passes the same bound.
	assert.match(CAST, /on:click=\{\(\) => send\("skip", \{ of: \$bar\.of \}\)\}/)
	// **the bar's own arrow is the same bound, chosen by the fold** (`press.js`):
	// the index it names is the one the fold decided and the length still rides
	// beside it, so a step past the end is refused for this presser too
	assert.match(SCREENS, /cast\(bar\.device, "skip", \{ index: act\.index, of: bar\.of \}\)/, "the bar's own arrow resolves it too")
	assert.doesNotMatch(CAST, /send\("skip"\)/, "no Skip that leaves the list's bound at home")
})

test("the card lives in the machine's corner, and the sound slot is its door", () => {
	// **in `Shell.svelte`'s `.corner-stack`**, under the identity card
	const stack = SHELL.slice(
		SHELL.indexOf('class="corner-stack"'),
		SHELL.indexOf("</div>", SHELL.indexOf("<Cast />", SHELL.indexOf('class="corner-stack"'))),
	)
	assert.match(stack, /<Identity \/>/)
	assert.match(stack, /<Cast \/>/)
	assert.ok(
		stack.indexOf("<Identity />") < stack.indexOf("<Cast />"),
		"the card hangs under the identity card",
	)
	// **opened by the sound slot** — `@comps/SoundPill`'s body dispatches `open`
	// for the bands that have no other press (a chat's row, a note's embed), and
	// the room's own sound row hands its press to the card from the pill's own
	// **cast door** (`SoundPill`'s `cast`, left of ⏮) — the strip that said *this
	// hand* and *Cast* in a word is gone (the owner, 2026-12-03: *remove the row
	// that says this hand + cast button and instead put the cast button on the left
	// side of the controls like we did in rilti's player*). **The room's own row no
	// longer hands its element on** (`open` is gone from `ScreenRow`): the cast glyph
	// is its one way in, and the element it used to carry (`{el: root}`) is read by
	// nothing (`Shell.svelte`'s `open_overlay` takes no event), so a hand that presses
	// the sound out of habit presses the glyph.
	assert.match(PILL, /export let open = ""/)
	assert.match(PILL, /export let cast = ""/)
	assert.match(PILL, /on:click=\{\(\) => dispatch\("open", \{ el: root \}\)\}/)
	assert.doesNotMatch(SLOT, /\bopen=|on:open=/, "the room's own row has no element door")
	assert.match(SLOT, /on:cast=\{toggle_card\}/, "the hand's own pill hands its press to the card")
	// **a door exists only if it can act** (`cue.js::cast_door_of`): the room's own
	// row wears the glyph only while another screen is up (attached or not — an
	// attached hand's press says *put this there instead*), and the pill draws no
	// button for an empty word
	assert.match(SLOT, /cast=\{\$door\$\}/)
	assert.match(PILL, /\{#if cast\}/)
	assert.match(SHELL, /<Screens\b/, "the launcher's corner mounts the room")
	assert.match(HOME, /<Screens\b/, "…and home mounts the same one")
	// The slot stays a transport and a state: while attached its faint line leads
	// with the screen's name and then says where in it, and adds the one transport a
	// session has beyond play.
	assert.doesNotMatch(PILL, /export let screen = ""/, "the screen is the room's faint line, not the capsule's")
	assert.match(PILL, /export let place = ""/)
	assert.match(PILL, /export let skip = false/)
	// **which screen it is** is the head row's faint line, not a strip under it: a
	// name and an icon inside the bar pushed the let-go out of the row (the owner,
	// 2026-11-27), and the name leads the line it shares with the fold's facts
	// (4b, a *location* change: the room hands the door `screen_name`, and the
	// door leads the line with it — no surface joins it)
	assert.match(SLOT, /screen: screen_name/)
	assert.match(SLOT, /\$: head_line = head_words\.faint/)
	// **a film's next is its own +10 s** (`@stores/screens::bar_skip`) and the
	// place in a session rides the head's own second line (the door's `faint`); a list's
	// next is drawn only where there is one (§7.9 — a list is not a ring, and the
	// last item's arrow was a press that asked for nothing), and only at a row with
	// a transport to press at all
	assert.match(SLOT, /\$: head_skip = \$bar\.transport && \(\$bar\.film \|\| \$bar\.index \+ 1 < \$bar\.of\)/)
	// **no cast mark bolted onto it**: the pill grows no second control of its own
	assert.doesNotMatch(PILL, /data-cast/, "the slot names no cast witness")
})

test("the card's row asks one derivation of *playing*, and the attach row asks for a screen", () => {
	// one named place owns *is this screen making a sound* (`cue.js::active_of`),
	// and the three words are a fold of it (`cue.js::state_said`, which
	// `shown_said` and rilti's bar both read) — so a film is `playing` in both,
	// and no surface re-spells the kinds
	assert.match(CUE, /export function active_of\(row\)/)
	assert.match(CUE, /export const state_said = \(playing, held = 0\) =>/)
	assert.match(
		CUE,
		/export function shown_said\(row\) \{[\s\S]{0,240}?state_said\(active_of\(row\), Math\.max\(/,
	)
	// …and rilti's bar reads that same bar fold (`cue.js::strip_of_bar`), so it
	// spells no state of its own at all — the divergences this cell's sibling
	// (`apps/rilti/lane.test.js` and `apps/rilti/bar.test.js`) drives
	assert.match(RILTI_BAR, /strip_of_bar\(\$bar\)/)
	assert.doesNotMatch(RILTI_BAR, /state_said\(/)
	assert.doesNotMatch(RILTI_BAR, /"nothing playing"/, "the bar spells no fourth state")
	assert.match(CUE, /export function attach_row\(rows, attached = ""\)/)
	// **the door is not a question about playing** (the owner, 2026-12-03: *the
	// casting button always be there if there's any screen (active or inactive)*):
	// `attach_row` offers every screen the picker holds, and `active_of` decides
	// only what rides beside it (`control_of`) and whether the corner's mark
	// breathes
	assert.match(CUE, /\.filter\(\(row\) => row\?\.device\)/)

	assert.doesNotMatch(HOME, /BED_KINDS|IMAGE_KINDS|exclusive_of/, "home spells no kind table")
	// **a picker's row asks that same question** (the owner: *"active are the ones
	// actually playing some form of audio"*): a screen whose *film* was playing read
	// `nothing playing`, because the words came off the bed alone — a film's sound
	// and clock are its own `show` group (§7.3)
	assert.match(CAST, /const shown = shown_said;/)
	assert.doesNotMatch(CAST, /row\.bed\?\.playing \? "playing"|const shown = \(row\)/)
})

test("a pick attaches; only a nomination or the card's own Cast sends", () => {
	// **the owner's default** (2026-12: *"the default should be attaching NOT sending
	// what's currently playing on the hand there"*): picking a screen used to attach
	// *and* `send_current()`, so choosing a screen took over whatever was playing on
	// it. A pick is now attach-only; what lands on the screen is either a record a
	// page nominated (`ask_cast`, the person naming the thing) or the card's own
	// `Cast` press on row 2.
	assert.match(CAST, /function pick\(next, \{ ask_name = true, stay = false \} = \{\}\)/)
	assert.match(CAST, /if \(want\) send_named\(want\)\.then\(\(ok\) => ok && drop_nomination\(\)\);/)
	const pick = CAST.slice(CAST.indexOf("function pick("), CAST.indexOf("function control_screen("))
	assert.match(pick, /hold\.take\(next\);/)
	assert.doesNotMatch(pick, /send_current|send\(\s*"(play|load|present)"/, "a bare pick writes no bed or show act")
	// the two doors that still send are the card's own: the record it holds
	assert.match(CAST, /function send_current\(\)/)
	assert.match(CAST, /on:click=\{send_current\}/)
	assert.match(CAST, /on:click=\{present_here\}/)
	// and a pick's transport still acts at the device: the pick's hold claims (and
	// `@stores/screens::claim` is what publishes `remote$`, where `strip` and the
	// card's pause/play read their truth) — one owner for that pair, not a third
	// spelling of it here
	assert.match(CAST, /const hold = screen_door\(\)/)
	assert.match(
		HOLD,
		/const take = \(device\) => \{[\s\S]{0,160}?release = claim\(device\);[\s\S]{0,40}?attach\(device\);/,
	)
	assert.match(CAST, /function toggle_remote\(\) \{\s*return send\(strip\?\.playing \? "pause" : "play"\);/)
	// **the write and the hold name one screen**: the card's pick, else the hand's
	// attachment — `send` returning early on an empty pick was the cast that showed
	// nothing after attaching
	assert.match(CAST, /async function send\(verb, extra = \{\}\) \{\s*const target = device \|\| \$attached\$ \|\| ""/)
	assert.match(CAST, /async function send\(verb, extra = \{\}\)[\s\S]*?await cast\(target, verb, extra\)/)
})

test("a screen's row carries its own transport, and attaching is not the way to reach it", () => {
	// **the owner's control outside attachment** (2026-12: *"say I want to pause
	// music playing upstairs without attaching"*): an *active* row in the picker gets
	// a pause press that acts at that device — a film's own toggle, else the bed's
	// pause — and never claims or attaches
	assert.match(CAST, /import \{[^}]*\bcontrol_of\b[^}]*\} from "\.\/cue\.js"/)
	assert.match(CAST, /\{#if control_of\(row\)\}/)
	assert.match(CAST, /data-cast-control=\{control_of\(row\)\.act\}/)
	assert.match(CAST, /on:click=\{\(\) => control_screen\(row\)\}/)
	const control = CAST.slice(CAST.indexOf("function control_screen("), CAST.indexOf("function pin_screen("))
	assert.match(control, /cast\(row\.device, "present_toggle", \{ row \}\)/)
	assert.match(control, /cast\(row\.device, "pause", \{ row \}\)/)
	assert.doesNotMatch(control, /\battach\(|\bclaim\(|send_current/, "no attach, no claim, no cast of the hand's own")
	// **passive rows get no transport**: `control_of` is `active_of`'s fold, and the
	// template asks it rather than asking `bed.playing` a second time
	assert.match(CUE, /export function control_of\(row\) \{\s*if \(!active_of\(row\)\) return null/)
	// **and the act carries the row it was read off** (`@stores/screens::press`'s
	// `opts.row`): a pause names the second the screen was at, and a film's toggle
	// finds a `show` to flip at all
	assert.match(
		SCREENS,
		/const row = opts\.row \?\? drawn_row\(rows_of\[device\] \?\? null, null, flight_of\(device\)\) \?\? null/,
		"the press is translated against the row as this hand draws it — its own act projected",
	)
	assert.match(SCREENS, /row: opts\.row \?\? null,/)
})

test("the card reads the bar's facts, not a third copy of the echo", () => {
	// the same derivation the sound slot draws — attached the echo, detached the
	// element — and the card's own strip is a fold of it (`cue.js::strip_of_bar`)
	assert.match(CAST, /import \{ bar\$ as bar \} from "@stores\/bar"/)
	assert.match(CAST, /\$: strip = strip_of_bar\(\$bar\)/)
	assert.match(
		CAST,
		/import \{ claim_said, control_of, dismissable_of, home_said_of, shown_said, strip_of_bar \} from "\.\/cue\.js"/
	)
	// **one fold for the three sentences** (§7.4, §7.14): the card's status line and
	// the room's own strip read `cue.js::claim_said`, so a screen cannot be *held by
	// ruben* in one place and *another hand took it* in the other
	assert.match(CAST, /\$: claim = \$claimed\$ && String\(\$claimed\$\.device \?\? ""\) === String\(device\) \? \$claimed\$ : null/)
	assert.match(CAST, /\$: status = claim_said\(claim\)/)
	assert.match(CUE, /export function claim_said\(claim\)/)
	assert.match(CUE, /export const TAKEN_SAID = "Another hand took the screen\."/)
	assert.match(CUE, /export function strip_of_bar\(bar\)/)
	assert.match(CUE, /if \(!bar\?\.remote\) return null/)
	// the bar carries the two facts the card's own lines need, off the row
	assert.match(BAR, /name: \$remote\.name \|\| \$remote\.device \|\| ""/)
	assert.match(BAR, /home: \$remote\.home \?\? "gear"/)
	assert.match(BAR, /error: \$remote\.error \?\? ""/)
	assert.match(SCREENS, /home: drawn\.idle,/)
	assert.match(SCREENS, /error: drawn\.error,/)
	// **the holder is another hand, never the reader** (§7.4): the row's `by` is
	// the hand's own device once it has pressed, and the card used to say "Held by
	// <me> — a press takes it over."
	assert.match(SCREENS, /const held_by = seen && contested\(seen\) && seen\.from !== mine_id/)
	// **no second clock on the card** (§7.2 has no mirror): the drift counter and
	// the corrections count are gone, and the act in flight is the claim's, derived
	// from the row's own clocks (`cue.js::pending_of`)
	assert.doesNotMatch(CAST, /data-cast-drift|data-cast-corrections|\$: drift =/)
	assert.match(CAST, /data-cast-pending=\{claim\?\.pending\?\.verb \?\? ""\}/)
})

test("the card's two rows: the loud channel, then the faint one", () => {
	// **§12.8, B6**: five facts in one wrapped paragraph were unreadable at 374 px.
	// Two rows now — the loud channel (the screen's name, its clock, its place) and
	// the faint one (the state word and the phrase) — and **every `data-cast-*`
	// span keeps its name**, so the vidni lane reads the same hooks.
	const start = CAST.indexOf('class="strip"');
	const strip = CAST.slice(start, CAST.indexOf("</p>", start));
	assert.equal((strip.match(/class="row"/g) ?? []).length, 2, "exactly two rows");
	for (const hook of [
		"data-cast-name",
		"data-cast-clock",
		"data-cast-place",
		"data-cast-what",
		"data-cast-over-said",
		"data-cast-error-said",
		"data-cast-home-said",
		"data-cast-title",
		"data-cast-sending",
	])
		assert.match(strip, new RegExp(hook), `the card keeps ${hook}`);
	// row 1 is the loud line, in the order a hand checks it: name, clock, place
	const first = strip.slice(0, strip.indexOf('class="row"', strip.indexOf('class="row"') + 1));
	assert.ok(first.indexOf("data-cast-name") < first.indexOf("data-cast-clock"));
	assert.ok(first.indexOf("data-cast-clock") < first.indexOf("data-cast-place"));
	// row 2 is the faint line: the state word, then what is up over the bed
	const second = strip.slice(strip.indexOf('class="row"', strip.indexOf('class="row"') + 1));
	assert.ok(second.indexOf("data-cast-what") < second.indexOf("data-cast-over-said"));
	assert.match(CAST.slice(CAST.indexOf("<style>")), /\.strip \.row \{[^}]*display: flex/s, "a row wraps inside itself");
});

test("pairing left the card for the family page, roster and all", () => {
	// **the card hands nothing to a television any more**
	assert.doesNotMatch(CAST, /data-cast-pair|data-cast-forget|approve_screen|forget_screen/)
	assert.doesNotMatch(CAST, /pair\.js|keys\.js/)
	// **the fed screen owns it**: the six-character field, the approve, the roster
	// and *Forget*, beside the invite link and the family record (§7.9)
	assert.match(FED, /import \{ clean_code, code_from_search, device_name, pair_payload \} from "\.\.\/talebox\/pair\.js"/)
	assert.match(FED, /import \{ hand_key, sign_with \} from "\.\.\/talebox\/keys\.js"/)
	assert.match(FED, /data-fed-pair-input/)
	assert.match(FED, /data-fed-pair-approve/)
	assert.match(FED, /data-fed-pair-said/)
	assert.match(FED, /async function approve_screen\(\)/)
	assert.match(FED, /pair_payload\(facts\.body\.device_pub, facts\.body\.name \?\? "", at\)/)
	assert.match(FED, /post\("\/auth\/user\/device\/forget", \{ device: target \}\)/)
	assert.match(FED, /async function forget_screen\(target\)/)
	// the roster: each paired screen's name, short form and admission
	assert.match(FED, /data-fed-screen=\{row\.device\}/)
	assert.match(FED, /data-fed-forget/)
	assert.match(FED, /\{row\.name\}/)
	assert.match(FED, /PassedSince epoch_seconds=\{row\.at \/ 1000\}/)
})

test("the card's top channel is its transport's, and one act has one word", () => {
	// **a film's transport and clock are the film's** (the surface audit,
	// 2026-11-27): the bar says which channel the transport belongs to, and the
	// card's row 1 presses the film's own — toggle and ±10 s — never the bed's
	// pause/skip/stop, which `screens.js::sync_element` holds paused under a film
	assert.match(BAR, /const film = presents && exclusive_of\(present_kind\)/)
	// **three questions, not one** (`bar.test.js` drives them): what the bar names,
	// whether there is anything to *press* (`transport`: a film's own clock or a
	// bed whose kind carries one — a still is words, and a slideshow's kind has no
	// clock), and the clock only while there is a transport (§12.1, B1). An idle
	// screen's stale `4:54` and a picture's phantom seek were both a bar
	// inheriting a clock it had no right to.
	assert.match(BAR, /const clocked = !bed_kind \|\| BED_KINDS\.includes\(bed_kind\) \|\| exclusive_of\(bed_kind\)/)
	// **a bed that names a list holds a body** even before its item is read (§7.2):
	// the bar says *not yet* (`unresolved`/`gone`) rather than *nothing*, so the
	// transport is the body it can **name**, and `blank` is the screen's true nothing.
	assert.match(BAR, /const holds = !!bed_body \|\| !!bed_list/)
	assert.match(BAR, /const transport = film \|\| \(!!bed_body && clocked\)/)
	// **`id` is the transport's record** (§12.0's last defect): a page's row marks
	// the song while a picture stands, and the `✕` acts on the presentation
	assert.match(BAR, /const id = film \? present : holds \? bed_body : ""/)
	assert.match(BAR, /const blank = !present && !holds/)
	assert.match(BAR, /const unresolved = list_state === UNRESOLVED/)
	assert.match(BAR, /const gone = list_state === GONE/)
	assert.match(BAR, /playing: transport && !!clock\.playing/)
	assert.match(BAR, /position: transport \? Number\(clock\.position\) \|\| 0 : 0/)
	// **the film's clock is a sample on this page's clock too** (`docs/vidni.md` §6):
	// `cue.js::row_at` turns the row's age into a page instant before it
	// extrapolates, never `show.sampled_at` (the device's own clock) against
	// `Date.now()` — and the room's own row draws the same arithmetic. **The row it
	// folds is the drawn one** (`cue.js::drawn_row`), which is the box's answer
	// while the roster is behind and the act on the glass while one is in flight —
	// and the published second is that number **held by the box's own sample**
	// (`hand.js::hold`, §7.1's hold: a pause is a word merged onto a sample, and
	// it must not carry the bar backwards)
	assert.match(SCREENS, /const bed_line = hold\(device, "bed", state, drawn, now\)/)
	assert.match(SCREENS, /const show_line = film \? hold\(device, "show", state, drawn, now\) : null/)
	assert.match(SCREENS, /position: bed_line\.held/)
	assert.match(SCREENS, /position: show_line \? show_line\.held : 0/)
	// **the word rides the same line as the second** (the owner's play/pause glitch):
	// an answer or an element's echo may not flip the glyph back
	assert.match(SCREENS, /playing: bed_line\.playing/)
	assert.match(SCREENS, /playing: show_line \? show_line\.playing : false/)
	assert.match(SCREENS, /const drawn = row_at\(row\?\.\[slot\], row, now\)/, "the hold reads the page's second")
	assert.match(read("../../apps/talebox/cue_age.js"), /export function row_at\(group, row, now = Date\.now\(\)\)/)
	assert.match(read("../../apps/talebox/cue_age.js"), /seen_at\(row, now\)/)
	assert.doesNotMatch(SCREENS, /bar_at\(null, show, Date\.now\(\)\)/, "never the device's stamp against the page's clock")
	assert.match(CAST, /\{#if \$bar\.film\}/)
	assert.match(CAST, /on:click=\{film_toggle\}/)
	assert.match(CAST, /present_toggle\(device\)/)
	assert.match(CAST, /present_step\(seconds, device\)/)
	// the sound slot's own play/pause and seek follow the same truth — and they are
	// the store's, read by both pages that draw the pill (§7.2, `screens.js`'s
	// `bar_toggle`/`bar_seek`: one translation, never two copies of which channel
	// a press belongs to). Since 2026-12-02 they are **the fold's**
	// (`press.js::press_act`): the bar spells the decision over a cue, and the
	// channel is the fold's `channel`, never a `bar.film` test here
	assert.match(SCREENS, /export const bar_toggle = \(\) => bar_act\("toggle"\)/)
	assert.match(SCREENS, /const act = press_act\(bar_state\(bar\), verb, opts\)/)
	assert.match(SCREENS, /if \(act\.channel === "film"\) return Promise\.resolve\(present_toggle\(bar\.device\)\)/)
	assert.match(SLOT, /import \{[^}]*\bbar_toggle\b[^}]*\} from "@stores\/screens"/, "the room reads the store's press")
	// **a pick closes the card** (§7.13): the bar it leaves behind is the
	// confirmation; only a screen's name and a pin's own `home:` line re-open it
	assert.match(CAST, /if \(naming \|\| stay\) open_card\(\);/)
	assert.doesNotMatch(CAST, /releasing = claim\(next\);\s*open_card\(\);/)
	// **one act, one word** (`Cast` everywhere the pages already say it), and the
	// sentence after it is `cast_of().said`, with no kind in brackets
	assert.doesNotMatch(CAST, />Present</)
	assert.doesNotMatch(CAST, />Play this</)
	assert.doesNotMatch(CAST, /data-cast-nomination-kind/)
	assert.match(CAST, /Cast <span class="title" data-cast-nomination-title/)
	// **a disabled press that cannot act is not drawn** (§7.13)
	assert.doesNotMatch(CAST, /disabled=\{busy \|\| !claim\?\.session\}/)
	assert.match(CAST, /\{#if claim\?\.session && !claim\?\.quiet\}[\s\S]{0,300}?<button data-cast-take/)
	assert.match(CAST, /\{#if !claim\?\.quiet\}[\s\S]{0,220}?data-cast-release/, "a quiet screen hears no release")
	// **two honest words for a pin** (§7.5): `Pin` could mean pin or un-pin,
	// and the family page's `Pins` is a different idea entirely — it says what it
	// is, an extra copy
	assert.match(CAST, /Pin to \{pin_words\}/)
	assert.match(FED, /<summary><b>Extra copies<\/b><\/summary>/)
	assert.doesNotMatch(FED, /<summary><b>Pins<\/b>/)
	// **the card has a real height budget** (the audit's 390×844): the stack ends
	// at the bottom edge, and the picker can shrink into it and scroll
	assert.match(SHELL, /bottom: calc\(env\(safe-area-inset-bottom, 0px\) \+ 0\.75em\)/)
	assert.match(CAST, /min-height: 0;/)
})

test("the machine and the home grow no cast chrome", () => {
	// §7.10.1's freeze: nothing joins the cast surface — no new verb, no second
	// picker, nothing on the gear or the room
	for (const path of ["../../common/comps/Machine.svelte", "../../common/comps/Gears.svelte", "./Home.svelte"]) {
		const source = read(path)
		assert.doesNotMatch(source, /Present\.svelte|nomination\$|subject\$/, path)
		assert.doesNotMatch(source, /data-cast-pin|data-cast-release|home_said_of/, path)
	}
	// and **the words a press may say are the closed list** — a slice that wants a
	// verb argues with this cell, because a verb is a diff of state and an act this
	// translator does not know asks for nothing (`cue.js::act_of`)
	assert.doesNotMatch(CUE, /export const VERBS/, "the verb list left the wire with the verbs")
	for (const verb of ["load", "play", "pause", "skip", "stop", "seek", "present", "dismiss", "name", "pose", "pin", "release"])
		assert.ok(act_of(verb, { at: 1, by: "hand", session: SESSION, row: ROW, record: "r", position: 2, name: "n", present: "p", pose: "hand", home: "gear" }), `${verb} is a word this build translates`)
	assert.equal(act_of("refused", { at: 1, by: "hand" }), null, "a refusal is not one of them")
})
