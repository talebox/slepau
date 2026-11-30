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

import { act_of, cast_door_of, row_of } from "./cue.js"
import { ask_of } from "./cast.js"

/** A list a press may load, and the row a press is made against. */
const SESSION = { kind: "album", key: "k", items: [{ id: "r1" }], index: 0 }
const ROW = row_of({ at: 1, by: "hand", bed: { kind: "album", source: "k", index: 0, playing: true, at: 1 } })

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")

const CAST = read("./ScreensPanel.svelte")
/** **The one row** (`docs/ui/rilti.dedup.md` §3, the owner's *bar too*): the
 *  picker's card and rilti's strip are drawn here now, so a cell about their
 *  markup reads this file. */
const CARD = read("./ScreenRow.svelte")
const HAND = read("../../common/stores/hand.js")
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

test("the card and the picker speak one ask body, built once", () => {
	// **§7.12's five fields are one body.** The page's own press (`ask_cast`,
	// `cast.js`) and the record's own nomination (`nominate`, `@stores/hand.js`)
	// hand the box the same ask: `ask_of` is that body, and both write it to
	// their own store. A field added on one side alone would make the card and
	// the picker speak different bodies, and the box matches a body.
	assert.match(DOOR, /export function ask_of\(\{ record = "", kind = "", title = "", session = null \} = \{\}\)/)
	const one = ask_of({ record: 7, session: "s2" })
	assert.deepEqual(Object.keys(one), ["record", "kind", "title", "session", "at"])
	assert.equal(one.record, "7", "a record id is the string the wire carries")
	assert.equal(one.kind, "", "…and an unbound field is empty, not undefined")
	assert.equal(one.title, "")
	assert.equal(one.session, "s2")
	assert.ok(one.at > 0, "the page's own clock stamps the ask")
	assert.equal(ask_of({}), null, "nothing to bind asks nothing")
	assert.equal(ask_of({ kind: "image", title: "t" }), null, "…even with a kind and a title")
	// **the picker spends that builder** — `nominate` never grows a second body
	assert.match(HAND, /import \{ ask_of, door\$ \} from "\.\.\/\.\.\/apps\/talebox\/cast\.js"/)
	assert.match(HAND, /const nom = ask_of\(\{ record, kind, title, session \}\)/)
	assert.doesNotMatch(HAND, /record: String\(record\)/, "the nomination's fields are `ask_of`'s, not its own")
})

test("a hand that has not been named yet has no door, and its own row is never a screen", () => {
	// **the predicate, evaluated** — the owner's rule (*"skip drawing the cast glyph
	// on the hand if there's no screens available"*) is `cast_door_of`'s, and this
	// cell asks it the two questions the UI's filters cannot answer while the boot
	// has not settled `@stores/pose::device$` (`""` until it does):
	//
	// - **a hand with no name**: `me` is the row to drop, and an empty `me` drops
	//   nothing — this page's own row would read as *another* screen, and a press at
	//   it claims the body that pressed it. `@stores/screen_door::marks_of` keeps
	//   the same guard for the same reason.
	// - **the hand's own number, the only one in the house**: one row, and it is
	//   this device's — no door, because a hand is not a screen to itself.
	const now = Date.now()
	const mine = { device: "porog", at: now }
	const other = { device: "kitchen", at: now }
	assert.equal(cast_door_of([mine], { me: "", now }), "", "a nameless hand is offered nothing")
	assert.equal(cast_door_of([mine, other], { me: "", now }), "", "…not even where a real door stands")
	// once the name is known, the same list answers the one rule
	assert.equal(cast_door_of([mine], { me: "porog", now }), "", "the hand is never its own destination")
	assert.equal(cast_door_of([mine, other], { me: "porog", now }), "Cast to a screen")
	// **a stale screen is not a screen** (`fresh_rows`, `cue_age.js::up`: a row is
	// as old as the box's own `age_ms` plus the time this page has held it)
	assert.equal(
		cast_door_of([{ device: "kitchen", at: now, age_ms: 10 * 60_000 }], { me: "porog", now }),
		"",
		"a screen that went quiet is no place to cast to",
	)
	// **the guard is before the fold, in the one predicate**: a second count of the
	// screens is a second thing that can drift (`hand.js::tell_door` is the only
	// writer of `door$`, and `Screens.svelte`'s palm row reads it)
	assert.match(CUE, /const who = String\(me \?\? ""\)\s*\n\s*if \(!who\) return ""/)
})

test("the shell sends the page's record — to the screen this hand is on, else the picker on it", () => {
	assert.match(CAST, /import \{ ask\$, card\$, close_card, last_screen\$, open_card \} from "\.\/cast\.js"/)
	// **the ask is answered from the subscription, never from a `$:`** — a store
	// written inside a component's own update pass is invisible to that component
	// (`svelte`'s `update()` throws the dirty array away the line after
	// `$$.update()` runs, and `make_dirty` only queues a component whose array is
	// still `[-1]`), so answering it there opened a card nothing would draw: the
	// box took the cast and no card and no picker appeared (2026-11-26). `$:` derives;
	// the side effect belongs to the notification that caused it.
	assert.match(CAST, /ask\$\.subscribe\(\(want\) => \{/)
	assert.match(CAST, /if \(!want \|\| !popup \|\| want === seen_ask\) return;/)
	assert.match(CAST, /seen_ask = want;\s*\n\s*cast_asked\(want\);/)
	assert.match(CAST, /stop_ask\(\)/, "the subscription is the component's to release")
	assert.doesNotMatch(CAST, /\$: if \(popup && \$ask\$/, "a press is not a derivation")
	assert.match(CAST, /async function cast_asked\(want\)/)
	// one press, no question when the room answers where; the picker on the record
	// when it does not — the same rule §7.12 gave the corner act
	// **the destination is the room's answer, in one order** (§7.12, the owner:
	// *"next cast asks again … ≥2 available screens remember"*): the hand's own
	// attachment, else the one fresh screen, else the screen this page sent to last
	// while it is still fresh ([`last_screen$`]). **The panel's own pick is a view,
	// not a route**: a second `ScreensPanel` mounts on `apps/auth/Account.svelte`, so
	// `device` routed a page's Cast to whatever that instance last looked at.
	assert.match(CAST, /const destined = \(\) => \{\s*\n\t*const here = String\(get\(attached\$\) \?\? ""\);/)
	assert.match(CAST, /const marks = marks_of\(get\(screens\$\) \?\? \[\], ""\)/)
	assert.match(CAST, /const was = String\(get\(last_screen\$\) \?\? ""\)/)
	assert.doesNotMatch(CAST, /const target = device \|\| on \|\| ""/, "a view is not a destination")
	assert.match(CAST, /const target = destined\(\);/)
	// **the memory is page-session** (§7.12): a plain writable beside the ask, no
	// `localStorage` and nothing on the wire — a reloaded hand asks again — and it
	// is cleared the moment that device leaves the picker's freshness window
	assert.match(DOOR, /export const last_screen\$ = writable\(""\)/)
	assert.match(CAST, /const forget_sent = \(\) => \{/)
	assert.match(CAST, /if \(\(get\(screens\$\) \?\? \[\]\)\.some\(\(row\) => String\(row\?\.device \?\? ""\) === was\)\) return;/)
	assert.match(CAST, /last_screen\$\.set\(String\(target \?\? ""\)\);/, "a cast remembers where it went")
	assert.match(CAST, /last_screen\$\.set\(String\(row\.device\)\);/, "…and a pick is a destination too")
	assert.match(CAST, /hold\.take\(target, \{ carry: rides\(want\.kind, want\.session\), cast: true \}\);\s*const ok = await send_named\(want, target\)/)
	assert.match(CAST, /open_card\(\);\s*nominate\(want\);\s*refresh_screens\(\)/)
	// the verb is `cast_of`'s / a `load` for a session — never a second decision
	assert.match(CAST, /function send_named\(want, target\)/)
	assert.match(CAST, /if \(want\.session\) return write\(target, "load", \{ session: want\.session \}\)/)
	assert.match(CAST, /const act = cast_of\(want\.kind\)\.act/)
	assert.match(CAST, /write\(target, "present", \{ present: want\.record, kind: want\.kind \}\)/)
	// the nomination is spent by the press that used it
	assert.match(CAST, /send_named\(want, row\.device\)\.then\(\(ok\) => ok && drop_nomination\(\)\)/)
	assert.match(CAST, /data-cast-nomination/)
})

test("a cast that names a body makes that screen the hand's — `load`, a `play` naming a record, `present`", () => {
	// **the owner's fork 1**: *"a cast to a screen makes it the screen you're on"* —
	// the attachment is what gives a picture the same destination memory a song has
	// (§7.2: `attach`/`detach` are not verbs, the attachment is the hand's own page
	// state). **Three spellings and no fourth**: a `load` names a list, a `play` that
	// carries a record names a body, a `present` names what is up over it — and a
	// `stop` is the one that gives it back.
	assert.match(SCREENS, /if \(verb === "load" \|\| \(verb === "play" && want\.record\) \|\| verb === "present"\) \{/)
	assert.match(SCREENS, /\} else if \(verb === "stop"\) \{/, "a stop is the screen going home, so the hand lets go")
})

test("the card's Skip names the list's length, the way the bar's own arrow does", () => {
	// **a list is not a ring** (§7.2's act table, §7.9): `skip` is the next index,
	// and at the last item there is no next — the act named a place no item holds
	// and the room drew `unknown` where a track was playing. `cue.js::act_of`
	// refuses the step when the presser says how long the list is (and only then:
	// a press that has not resolved the list still names the step it always did);
	// the one presser that can say it holds the bar, and `$bar.of` is *2 of 9*.
	// The card's Skip is the bar's own next control, so it passes the same bound —
	// `press_of_row`'s fold, with the length the page resolved (`of_of`).
	assert.match(CAST, /on:click=\{\(\) => press_row\(row\.row, "skip"\)\}/)
	assert.match(CAST, /const of_of = \(row\) => Number\(written\[row\.device\]\?\.of\) \|\| 0/)
	assert.match(CAST, /press_of_row\(row, verb, \{ of: of_of\(row\) \}\)/)
	assert.match(CAST, /send\("skip", \{ index: act\.index, of: of_of\(row\) \}\)/)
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
		SHELL.indexOf("</div>", SHELL.indexOf("<ScreensPanel />", SHELL.indexOf('class="corner-stack"'))),
	)
	assert.match(stack, /<Identity \/>/)
	assert.match(stack, /<ScreensPanel \/>/)
	assert.ok(
		stack.indexOf("<Identity />") < stack.indexOf("<ScreensPanel />"),
		"the panel hangs under the identity card",
	)
	// **opened by the sound slot** — `@comps/SoundPill`'s body dispatches `open`
	// for the bands that have no other press (a chat's row, a note's embed), and
	// the room's own sound row hands its press to the card from the row's own
	// **door** (`ScreenRow`, `cue.js::cast_door_of`). **The pill's cast button is
	// gone** (2026-11-28, the audit): no caller passed `cast`, so it was a glyph
	// nothing could reach, and the room's card is `ScreenRow`'s. **The room's own
	// row no longer hands its element on** (`open` is gone from `ScreenRow`): the
	// cast glyph is its one way in, and the element it used to carry
	// (`{el: root}`) is read by nothing (`Shell.svelte`'s `open_overlay` takes no
	// event), so a hand that presses the sound out of habit presses the glyph.
	assert.match(PILL, /export let open = ""/)
	assert.doesNotMatch(PILL, /export let cast|\{#if cast\}/)
	assert.match(PILL, /on:click=\{\(\) => dispatch\("open", \{ el: root \}\)\}/)
	assert.doesNotMatch(SLOT, /\bopen=|on:open=/, "the room's own row has no element door")
	assert.match(SLOT, /on:door=\{toggle_card\}/, "the hand's own pill hands its press to the card")
	// **a door exists only if it can act** (`cue.js::cast_door_of`): the room's own
	// row wears the glyph only while another screen is up (attached or not — an
	// attached hand's press says *put this there instead*), and the pill draws no
	// button for an empty word
	assert.match(SLOT, /door: \$door\$/)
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
	assert.match(SLOT, /\$: head_words = \{[\s\S]{0,160}?strong: screen_name, faint: head_said/, "a pose's name over its one sentence")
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
	assert.match(CAST, /shown_said\(row\)/)
	assert.doesNotMatch(CAST, /row\.bed\?\.playing \? "playing"|const shown = \(row\)/)
})

test("a pick attaches; only a nomination or the card's own Cast sends", () => {
	// **the owner's default** (2026-12: *"the default should be attaching NOT sending
	// what's currently playing on the hand there"*): picking a screen used to attach
	// *and* `send_current()`, so choosing a screen took over whatever was playing on
	// it. A pick is now attach-only; what lands on the screen is either a record a
	// page nominated (`ask_cast`, the person naming the thing) or the panel's own
	// `Cast` press on a row.
	assert.match(CAST, /function pick\(row\)/)
	assert.match(CAST, /if \(want\) send_named\(want, row\.device\)\.then\(\(ok\) => ok && drop_nomination\(\)\);/)
	const pick = CAST.slice(CAST.indexOf("function pick("), CAST.indexOf("function let_go("))
	// **a press with its own body carries nothing** (`screen_door::take`'s `carry`,
	// `carry`): the record this press sends is the one the screen gets, so the handover's
	// `play` would be overwritten — except a `present`, which rides over the bed.
	assert.match(pick, /hold\.take\(row\.device, \{ carry: /)
	assert.match(pick, /const want = \$nomination\$;\s*\n\s*hold\.take\(row\.device/s, "the press is read before it takes")
	// **a bare pick writes no bed or show act of the panel's** — the rule stands.
	// What changed under it is `hand.js::hand_over`: a press that arrives with the
	// palm *playing* brings that body along (a `play` and a `seek`), because the door
	// is the arrival and `attach` alone left the song stopped at both ends. That is
	// the palm moving, not the pick casting — the nomination is still the only record
	// the panel sends for.
	assert.doesNotMatch(pick, /send_current|send_named\(want\)|write\(\s*row\.device,\s*"(play|load|present)"/, "a bare pick writes no bed or show act")
	// **the one door that still sends is the panel's own Cast** (§7.13's row 2): it
	// sends what the hand holds — the queue as a session, else the record with
	// `cast_of(kind).act`'s verb — and `data-cast-present` is gone, because the
	// same offer written twice was the whole of §7.12
	assert.match(CAST, /function send_current\(row\)/)
	assert.match(CAST, /on:click=\{\(\) => send_current\(row\.row\)\}/)
	assert.doesNotMatch(CAST, /present_here|data-cast-present/)
	const cast = CAST.slice(CAST.indexOf("function send_current("), CAST.indexOf("function dismiss("))
	assert.match(cast, /if \(want === "load"\) return write\(row\.device, "load", \{ session \}\)/)
	assert.match(cast, /if \(want === "play"\) return write\(row\.device, "play"/)
	assert.match(cast, /write\(row\.device, "present"/)
	// **the press brings its own body**: nothing is handed over for a play/load,
	// and a present — a show *over* the bed — keeps the palm's handover
	assert.match(cast, /hold\.take\(row\.device, \{ carry: want === "present", cast: true \}\)/)
	// **the fold says which body it is, once**: the queue when the element really
	// is on the queue's own item (`Bar.svelte`'s `on_queue`), else the record's kind
	assert.match(CAST, /\$: on_queue = in_queue \|\| \(!held && !!session\)/)
	assert.match(CAST, /\$: cast_act = on_queue \? "load" : held \? cast_of\(cast_kind\)\.act : null/)
	assert.match(CAST, /\$: cast_kind = \$sound\.kind \|\| "audio"/)
	// **the palm's body is handed over only where a body can move** (§7.2) — and it
	// is the guard's own cell, not a second spelling in the press
	assert.match(HAND, /if \(cast_of\(held\.kind \|\| "audio"\)\.act !== "play"\) return Promise\.resolve\(\)/, "a film is not handed to a bed")
	assert.match(HAND, /if \(active_of\(row\)\) return Promise\.resolve\(\)/, "nor to a screen that is already playing")
	// and a pick's hold claims (and `@stores/screens::claim` is what publishes
	// `remote$`, where `strip` and the row's transport read their truth) — one
	// owner for that pair, not a third spelling of it here
	assert.match(CAST, /const hold = screen_door\(\)/)
	assert.match(
		HOLD,
		/const take = \(device, \{ carry = true, cast = false \} = \{\}\) => \{[\s\S]{0,160}?if \(!cast\) refresh_screens\(\);[\s\S]{0,80}?release = claim\(device\);[\s\S]{0,80}?if \(carry\) hand_over\(device\);[\s\S]{0,20}?attach\(device\);/,
	)
	// **the row's own transport is `press_of`'s**, not a second reading of the bed:
	// a film's toggle is the film's, a bed's is its pause/play
	assert.match(CAST, /const press = press_of\(row\)/)
	assert.doesNotMatch(CAST, /function toggle_remote\(\)/)
	// **the write names the screen it is about**: every press passes the row's
	// device, and a failed write is said (`write` is the one road)
	assert.match(CAST, /async function write\(target, verb, extra = \{\}\) \{\s*if \(!target\) return false/)
	assert.match(CAST, /async function write\(target, verb, extra = \{\}\)[\s\S]*?await cast\(target, verb, extra\)/)
})

test("a screen's row carries its own transport, and attaching is not the way to reach it", () => {
	// **the owner's control outside attachment** (2026-12: *"say I want to pause
	// music playing upstairs without attaching"*): a row gets a control press that
	// acts at that device — `cue.js::press_of`'s one glyph, a film's own toggle or
	// the bed's pause/play — and never claims or attaches
	assert.match(CAST, /import \{[^}]*\bcontrol_of\b[^}]*\} from "\.\/cue\.js"/)
	assert.match(CAST, /\{#if press_of\(row\.row\)\}/)
	assert.match(CAST, /data-cast-control=\{control_of\(row\.row\)\?\.act \?\? ""\}/)
	assert.match(CAST, /on:click=\{\(\) => control_screen\(row\.row\)\}/)
	const control = CAST.slice(CAST.indexOf("function control_screen("), CAST.indexOf("function press_row("))
	assert.match(control, /const press = press_of\(row\)/)
	assert.match(control, /write\(row\.device, press\.verb, \{ row \}\)/)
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

test("the panel reads the bar's facts, not a third copy of the echo", () => {
	// the same derivation the sound slot draws — attached the echo, detached the
	// element — and the panel's own strip for the screen this hand is on is a fold
	// of it (`cue.js::strip_of_bar`)
	assert.match(CAST, /import \{ bar\$ as bar \} from "@stores\/bar"/)
	assert.match(CAST, /\$: strip = strip_of_bar\(\$bar\)/)
	assert.match(CAST, /import \{[^}]*\bstrip_of_bar\b[^}]*\} from "\.\/cue\.js"/s)
	assert.match(CAST, /import \{[^}]*\bclaim_said\b[^}]*\} from "\.\/cue\.js"/s)
	// **one fold for the three sentences** (§7.4, §7.14): the panel's status line
	// and the room's own strip read `cue.js::claim_said`, so a screen cannot be
	// *held by ruben* in one place and *another hand took it* in the other
	assert.match(CAST, /\$: claim = \$claimed\$ && String\(\$claimed\$\.device \?\? ""\) === on \? \$claimed\$ : null/)
	assert.match(CAST, /\$: status = claim_said\(claim\)/)
	// the dismiss press is that screen's own row's rule, not the claim's stage
	assert.match(CAST, /dismissable_of\(row\.row\)/)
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
	// …and the act in flight is drawn where the card is now — `ScreenRow`'s `panel`
	// shape — with the panel handing it the claim's own word (`bar too`, the owner's
	// word on `docs/ui/rilti.dedup.md` §5): one hook, one meaning, one drawing.
	assert.match(CAST, /pending: claim\?\.pending \?\? null/)
	assert.match(CARD, /data-cast-pending=\{row\.pending\?\.verb \?\? ""\}/)
})

test("the card's two rows: the loud channel, then the faint one", () => {
	// **§12.8, B6**: five facts in one wrapped paragraph were unreadable at 374 px.
	// Two rows now — the loud channel (the screen's name, its clock, its place) and
	// the faint one (the state word and the phrase) — and **every `data-cast-*`
	// span keeps its name**, so the vidni lane reads the same hooks. **The card is
	// `ScreenRow`'s `panel` shape now** (the owner's *bar too*): the markup moved, the
	// hooks did not, and this cell reads it where it is drawn.
	const start = CARD.indexOf('class="echo"');
	const strip = CARD.slice(start, CARD.indexOf("</p>", start));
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
	assert.match(CARD.slice(CARD.indexOf("<style>")), /\.echo \.row \{[^}]*display: flex/s, "a row wraps inside itself");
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
	assert.match(CAST, /row\.film/)
	assert.match(CAST, /on:click=\{\(\) => film_step\(row\.row, -10\)\}/)
	assert.match(CAST, /function film_step\(row, seconds\)/)
	assert.match(CAST, /write\(row\.device, "present_step", \{ row, position: seconds \}\)/)
	// the film's toggle is the film's: `press_of`'s verb (`present_toggle`), which
	// `control_screen` hands to the store — never a second `bar.film` test in a click
	assert.match(CAST, /const press = press_of\(row\)/)
	assert.match(CAST, /write\(row\.device, press\.verb, \{ row \}\)/)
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
	// confirmation; only a screen's name re-opens it — and the inline panel has no
	// card to close (`mode="panel"`), so the pick only attaches there.
	assert.match(CAST, /if \(popup\) \{\s*close_card\(\);\s*if \(naming\) open_card\(\);\s*\}/)
	assert.doesNotMatch(CAST, /releasing = claim\(next\);\s*open_card\(\);/)
	// **the panel and the popup are one component** — a prop decides the density,
	// and the rows read the same stores (`@stores/screens`, `@stores/bar`).
	assert.match(CAST, /export let mode = "popup"/)
	assert.match(CAST, /\$: popup = mode !== "panel"/)
	assert.match(CAST, /data-screens-mode=\{mode\}/)
	assert.match(CAST, /\$: roster = \(\$screens\$ \?\? \[\]\)\.filter\(\(row\) => row\?\.device\)/)
	// …and **the inactive row is a screen holding nothing**, dimmer — the one word
	// the box's wire leaves this page (there is no device directory to list)
	assert.match(CAST, /class:idle=\{!holds_of\(row\.row\)\}/)
	assert.match(CAST, /the durable `devices` table of #290/)
	assert.match(CAST, /has no socket resource/)
	// **never an id on the glass** (§7.13): the words are the folds' — the record's
	// resolved title (`screens_list.js::row_words`), the bar's strip, the state and
	// home sentences — and the name is the one a hand gave it (`row.name`); the
	// device id is only the row's key and the door's accessible name
	assert.match(CAST, /name: String\(row\.name \|\| ""\)/)
	assert.match(CAST, /const live_title = String\(live\?\.title \|\| ""\)/)
	assert.match(CAST, /live_title !== String\(row\.device\) && live_title !== String\(row\.name \|\| ""\)/)
	assert.match(CAST, /present_said_of\(row\.show, \{ transport: true, holds: bed_holds \}\)/)
	// **the row's second is the row's own** (the fix after the panel landed): a still
	// draws none, a moving row draws its position off the page's tick, and the pair
	// is the strip's — the panel read `.position`/`.duration` off a number and drew
	// `0:00 / 0:00` for every detached row
	assert.match(CAST, /clock: String\(live\?\.clock \|\| \(at == null \? "" : clock\(at\)\)\)/)
	assert.doesNotMatch(CAST, /words_of\(/, "a row does not draw the tier's placeholder word")
	// **the picker's door says what it attaches to** (the row's only press, now
	// `ScreenRow`'s `panel` shape): the panel hands the word, the row draws it.
	assert.match(CAST, /attach: `Cast to \$\{row\.name \|\| row\.device\}`/)
	assert.match(CARD, /aria-label=\{row\.attach\}/)
	// **one act, one word** (`Cast` everywhere the pages already say it), and the
	// sentence after it is `cast_of().said`, with no kind in brackets
	assert.doesNotMatch(CAST, />Present</)
	assert.doesNotMatch(CAST, />Play this</)
	assert.doesNotMatch(CAST, /data-cast-nomination-kind/)
	assert.match(CAST, /Cast <span class="title" data-cast-nomination-title/)
	// **a disabled press that cannot act is not drawn** (§7.13)
	assert.doesNotMatch(CAST, /disabled=\{busy \|\| !claim\?\.session\}/)
	assert.match(CAST, /\{#if claim\?\.session && !claim\?\.quiet\}[\s\S]{0,300}?<button data-cast-take/)
	assert.match(CAST, /\{#if holds_of\(row\.row\) && !\(row\.here && claim\?\.quiet\)\}[\s\S]{0,300}?data-cast-release/, "a quiet screen hears no release")
	// **no press is folded behind a disclosure**: the rare acts fit the
	// card's own width, so the quiet press bought a second press for nothing and
	// is gone (`docs/vidni.md` §7.13's row 3)
	assert.doesNotMatch(CAST, /data-cast-more|<details/)
	assert.match(CAST, /data-cast-detach on:click=\{let_go\} disabled=\{busy\}>Let go</)
	// **the pin says what it is, and it is the screen's own truth** (§7.5) — the
	// owner: *"the pin specifically doesn't seem like it works at all. All I see is
	// always pin to gear (even if music is playing or an image is being shown)"*.
	// The press read only what the *hand* held, and an attached hand holds nothing
	// by definition (its body moved or was paused), so it said `Pin to the gear` at
	// every screen. Now: the row says **what the screen rests on today**, one press
	// makes **what it is showing now** its rest (`pin_of`), and the gear is the
	// other press — never the fallback for an empty hand.
	assert.match(CAST, /rest: rest_of\(row\.idle\)/)
	assert.match(CAST, /pin_words: pin \? rest_of\(pin\) : ""/)
	assert.match(CAST, /function pin_of\(row\) \{/)
	assert.match(CAST, /data-cast-rest=\{row\.rest\}>rests on: \{row\.rest\}/)
	assert.match(CAST, /\{#if row\.pin\}[\s\S]{0,400}?Pin to \{row\.pin_words\}/, "the press says what it would change it to")
	assert.match(CAST, /\{#if row\.rest !== "the gear"\}[\s\S]{0,400}?Pin to the gear/, "the gear is a second, explicit choice")
	// **and pinning is not a move**: it claims nothing and attaches nothing — a
	// configuration act at a screen, the class of the `present` claim deleted in
	// `ea89ee0d`
	const pin = CAST.slice(CAST.indexOf("async function pin_screen("), CAST.indexOf("function release_home("))
	assert.match(pin, /await write\(row\.device, "pin", \{ home \}\)/)
	assert.doesNotMatch(pin, /hold\.take\(|drop_nomination\(/, "a pin spends no nomination and takes no hold")
	// and the family page's `Pins` is a different idea entirely — it is a copy list
	assert.match(FED, /<summary><b>Extra copies<\/b><\/summary>/)
	assert.match(FED, /<summary><b>Extra copies<\/b><\/summary>/)
	assert.doesNotMatch(FED, /<summary><b>Pins<\/b>/)
	// **the card has a real height budget** (the audit's 390×844): the stack ends
	// at the bottom edge, and the picker can shrink into it and scroll
	assert.match(SHELL, /bottom: calc\(env\(safe-area-inset-bottom, 0px\) \+ 0\.75em\)/)
	assert.match(CAST, /min-height: 0;/)
})

test("Stop is Release: one press empties the screen, and letting go is its own", () => {
	// **the two presses wrote byte-identical groups** (`cue_acts.js:249-251`): a
	// `stop` and a `release` are the same act, and the only difference is the
	// hand's — `cast`'s `if (verb === "stop") detach()` (`hand.js`). `Detach`
	// stands right beside it, so `Stop` was a duplicate with a silence attached:
	// it is deleted and the press that stays says what it does — `Empty it` —
	// with detaching left to `Let go`, where it is explicit.
	assert.doesNotMatch(CAST, /data-cast-stop|function stop\(row\)/)
	assert.match(CAST, /data-cast-release[\s\S]{0,160}?Empty it/, "the release press is named for what it does")
	assert.match(CAST, /function release_home\(row\) \{\s*\n\s*return write\(row\.device, "release"\)/)
	// the wire's two words are still one act (`cue_acts.js`), and the design note
	// in `queue.js` asked for exactly this press
	assert.match(CUE, /case "stop":\s*\n\s*case "release":/)
	assert.match(CAST, /data-cast-detach on:click=\{let_go\}/, "letting go is its own press")
	assert.match(read("../../common/stores/queue.js"), /the panel's duplicate press is gone/)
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

test("a row's second is the row's own: a still draws none, and the pair is the strip's", () => {
	// the panel's rows answer with the room's rule (`cue.js::screen_at` + `clock`,
	// §7.3): a still is words and draws no clock, a moving screen draws its own
	// position on the page's tick, and the **pair** (`m:ss / m:ss`) belongs to the
	// bar's strip alone — the panel drew `0:00 / 0:00` for every detached row
	// because it read `.position`/`.duration` off a number
	assert.match(CAST, /clock: String\(live\?\.clock \|\| \(at == null \? "" : clock\(at\)\)\)/)
	assert.doesNotMatch(CAST, /clock_of\(at\./, "a second is never read off an object that is not one")
	assert.match(CAST, /clock: String\(live\?\.clock/, "the strip keeps the one pair the panel may draw")
})
