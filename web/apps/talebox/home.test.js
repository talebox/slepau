/**
 * **Home with no box** (docs/offline.md): the one screen that must not invent
 * a household out of a failed read.
 *
 * The strips are capability-gated and silent when refused (`Home.svelte`'s
 * header). Offline is the core's own `503` (`@utils/network`'s `is_offline`),
 * and before this split it landed in the same bucket as a 502: the safety
 * strip said *Can't tell whether …* and the family strip — built from the
 * `UNREACHABLE` symbol as if it were a doc — printed **one box, on its own**
 * and **Just you, so far** for a family whose box was never asked. Offline is
 * a standing state on the machine's hue, so no strip speaks for it, and the
 * family line exists only where a real payload does.
 *
 * Read as text, like `desk.test.js`; the Svelte compiler closes the loop.
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"
import { attach_row } from "./cue.js"

const src = readFileSync(new URL("./Home.svelte", import.meta.url), "utf8")
/** **The one owner of the attach/detach pair and its claim**
 *  (`@stores/screen_door`) — home, rilti's corner and bar, and the card. */
const HOLD = readFileSync(new URL("../../common/stores/screen_door.js", import.meta.url), "utf8")
/** **The room under *you*** — one component, both pages (`Screens.svelte`). */
const SLOT = readFileSync(new URL("./Screens.svelte", import.meta.url), "utf8")
/** **The room's row** — a component of its own since 4a (`docs/ui/rilti.dedup.md`
 *  §3, a *location* change): a cell about the row's markup or its ink reads it
 *  here, and the behaviour it pins is the same one. */
const ROW = readFileSync(new URL("./ScreenRow.svelte", import.meta.url), "utf8")
/** the row's own questions — *is there something on it*, *which channel*, *which
 *  press* — are `cue.js`'s, beside `active_of` */
/** **The barrel and its four subjects, as one text** — the cells below hold where
 *  a rule is written (`press_of`'s one glyph), and the split moved the file. */
const CUE = ["./cue.js", "./cue_acts.js", "./cue_read.js", "./cue_age.js", "./cue_said.js"]
	.map((path) => readFileSync(new URL(path, import.meta.url), "utf8"))
	.join("\n")

test("the strips' fetch tells offline from refused and from unreachable", () => {
	assert.match(src, /import \{ fetchE, is_offline \} from "@utils\/network"/)
	// Three answers, three markers: a 4xx is silence, the core's 503 is
	// OFFLINE, anything else is UNREACHABLE.
	assert.match(
		src,
		/is_offline\(e\) \? OFFLINE : \/\^4\\d\\d\/\.test\(String\(e\)\) \? undefined : UNREACHABLE/,
	)
	assert.match(src, /const OFFLINE = Symbol\("offline"\)/)
})

test("offline is never dressed as a service that won't say", () => {
	// `Safety down` (UNKNOWN: *Can't tell whether …*) belongs to a service
	// that is there and won't answer — a 502. Offline renders nothing.
	assert.match(src, /\$: safety_down = safety === UNREACHABLE;/)
	assert.match(
		src,
		/\$: safety_answer =\s*safety && safety !== UNREACHABLE && safety !== OFFLINE \? safety : undefined;/,
	)
	assert.match(src, /\{:else if safety_answer\}/)
	assert.ok(!/\{:else if safety\}/.test(src), "no symbol reaches <Safety>")
})

test("a household is only a household when a doc answered", () => {
	// The symbol-as-doc bug: `!doc ? …` let UNREACHABLE/OFFLINE through, and
	// every `doc.people`/`doc.nodes` read answered undefined honestly enough
	// to build "one box, on its own" and "Just you, so far" out of nothing.
	assert.match(src, /\$: family =\s*!doc \|\| typeof doc !== "object"\s*\? undefined/)
	// …so the strip's own words can only be reached from a real payload.
	const family = src.slice(src.indexOf("$: family ="), src.indexOf("/** How many faces fit"))
	assert.ok(!/Symbol/.test(family))
})

test("no conflict badge is invented from an absent box either", () => {
	assert.match(
		src,
		/\$: conflicts =\s*inbox === UNREACHABLE \|\| inbox === OFFLINE \? 0 : \(inbox\?\.copies \?\? 0\)/,
	)
})

test("a finished item's retirement is the sound's timer, never home's", () => {
	// Home is an island: a crossing destroys it (`@stores/islands`) while a
	// `setTimeout` it armed is not destroyed with it. Six seconds after a voice
	// note played out, home's timer called `sound_stop()` — on whatever the
	// *next* island had started, so a record pressed in rilti had its `src`
	// cleared and its pill vanish mid-track. The store owns the timer now
	// (`@stores/sound::retire`), and any transport press cancels it.
	assert.match(
		src,
		/import \{[^}]*\bretire as sound_retire\b[^}]*\} from "@stores\/sound"/,
		"home arms the store's retirement",
	)
	assert.match(src, /\$: if \(finished\) sound_retire\(\);/, "…and only while an item is finished")
	assert.doesNotMatch(src, /setTimeout\(/, "home owns no timer")
	assert.doesNotMatch(src, /\bretiring\b/, "…and none to clear")
})

/** A picker's row as `@stores/screens::screens$` hands it over: its `device`, the
 *  name a hand gave it (§7.4), and its state — enough for `cue.js::active_of`,
 *  which is the one place "is it making a sound" is answered. */
const up_row = (device, name = "", groups = {}) => ({
	device,
	name,
	at: 1_700_000_000_000,
	...groups,
})
const playing = (device, name = "") =>
	up_row(device, name, { bed: { kind: "audio", record: "tadok_lifap", playing: true } })
const paused = (device, name = "") =>
	up_row(device, name, { bed: { kind: "audio", record: "tadok_lifap", playing: false } })

/**
 * **The attach row** — the owner's door on the page where the music plays: *"when
 * there's a screen available shouldn't the player in rilti have a button to
 * attach to it, or … a row under the identity here that allows me to attach?"* —
 * narrowed the same day to *"only IF there's something actually playing on any of
 * those devices"*, then widened again (2026-12-03: *"always be there if there's
 * any screen (active or inactive) as long as the player is open"*). The words,
 * the count and the press are `cue.js::attach_row`'s; these cells are what home
 * draws and what a press does.
 */
test("every screen is a door under *you*, and a house with none gets no row", () => {
	// no screen — no row: a line about nothing is a line spent
	assert.equal(attach_row([], ""), null, "no screens, no row")
	// a passive screen is where the next press plays, so it is a door like any
	// other (the owner, 2026-12-03) — the `active_of` filter is why the button
	// vanished whenever nothing was audible
	assert.deepEqual(attach_row([paused("porog", "Porch")], ""), {
		say: "Cast to Porch",
		act: "attach",
		device: "porog",
		control: null,
	})

	// 1 active — the screen's own name (§7.4), falling back to its id the way the
	// card and the bar name one (`name_of`, `@stores/bar`), the press is that
	// device's, and the row carries that screen's own transport beside it
	// (`cue.js::control_of`): pause it, without attaching.
	assert.deepEqual(attach_row([playing("kitchen", "Kitchen")], ""), {
		say: "Cast to Kitchen",
		act: "attach",
		device: "kitchen",
		control: { say: "Pause", act: "bed" },
	})
	assert.equal(attach_row([playing("kitchen")], "").say, "Cast to kitchen")

	// …and a passive screen standing beside it is not a second press: two screens
	// are one question (`act: "card"`), asked by the one picker this house has
	assert.deepEqual(attach_row([paused("porog", "Porch"), playing("kitchen", "Kitchen")], ""), {
		say: "2 screens",
		act: "card",
		device: "",
		control: null,
	})
})

test("several screens are one row and the card's list, never home's second list", () => {
	// the owner's control *outside* attachment ("pause music playing upstairs")
	// needs a press per screen — and a press per screen is the card's picker, which
	// already has one. Home says how many are playing and opens it.
	const two = attach_row(
		[
			playing("kitchen", "Kitchen"),
			up_row("hall", "Hall", {
				bed: { kind: "audio", record: "tadok_lifap", playing: false },
				show: { record: "film_rekad", kind: "video", playing: true },
			}),
		],
		"",
	)
	assert.deepEqual(two, { say: "2 screens", act: "card", device: "", control: null })
})

test("a screen playing a film is paused by the film's own toggle, not the bed's", () => {
	// `bar_toggle`'s rule, at a screen nobody is attached to (§7.3): the bed is
	// paused under a film and its `pause` cannot act
	const film = up_row("hall", "Hall", {
		bed: { kind: "audio", record: "tadok_lifap", playing: false },
		show: { record: "film_rekad", kind: "video", playing: true },
	})
	assert.deepEqual(attach_row([film], "").control, { say: "Pause", act: "film" })
})

test("the row is the door, and the let-go is the bar's own last control", () => {
	// The owner's model (2026-11-27): **pressing anything outside the row's one
	// transport attaches**, and the screen this hand is on draws the bar with the
	// let-go at its right end. Both presses are the one hold's
	// (`@stores/screen_door`): a take claims and attaches, a let-go gives the claim
	// back — the claim is what writes `remote$`, so attach without it would leave
	// this page drawing its own song while the row said *On …*.
	assert.match(SLOT, /const hold = screen_door\(\)/)
	// **the door's press still lands in the one hold** — the row says `take`, the room
	// takes the device its item is on, and the screen this hand is on (`here`) is not
	// a door at all (4a, a *location* change; §3's one list)
	assert.match(SLOT, /on:take=\{\(\) => hold\.take\(row\.device\)\}/, "the row's door is the attach");
	assert.match(ROW, /dispatch\("take"\)/, "…and the row's door says it");
	// the release is the room's own press, **the screen mark at the row's end**
	// (the owner, 2026-11-29): the head hands it to `ScreenRow` as `door`, the row
	// draws it in the accent after the transports and dispatches `door`, and the room
	// answers with the one hold — a *location* change, the press is the same
	// **one word, one press** (4c): `cast` and `let_go` were two props the caller kept
	// exclusive — a sentence row had to be handed `let_go` where a reading got `cast`,
	// and a screen at its gear got neither, so it had no release at all. Now the head's
	// door is `head_door` in every shape, and the row answers with the one verb
	assert.match(SLOT, /door: here \? head_door : "",/)
	assert.doesNotMatch(SLOT, /cast=\{here|let_go=\{here/)
	assert.match(SLOT, /on:door=\{\(\) => \(pose === "quiet" \? let_go_here\(\) : hold\.leave\(\)\)\}/)
	assert.match(ROW, /dispatch\("door"\)/, "…and the row's one door says it")
	assert.match(SLOT, /\$: head_door = \$bar\.transport\s*\n\t*\? "Let go"/, "the release says the act, not the screen")
	assert.match(SLOT, /"Let go and play here"\s*\n\t*: "Let go"/, "…and a quiet screen keeps the press that also resumes the palm")
	// **the word went into the press's own name** (4c): the worded `let_go` was a second
	// look for a control the row already draws, so the release is the same glyph in
	// every shape and its word is its accessible name and its tooltip
	assert.match(ROW, /aria-label=\{row\.door\}/, "the word is drawn where it is read, not only where it is seen")
	assert.doesNotMatch(ROW, /class="word"/)
	assert.match(
		HOLD,
		/const press = \(act, device = ""\) => \{\s*if \(act === "detach"\) return leave\(\);\s*if \(act === "attach"\) return take\(device\);/,
	)
	assert.match(HOLD, /const leave = \(\) => \{\s*let_go\(\);\s*detach\(\);/)
	assert.match(HOLD, /if \(!cast\) refresh_screens\(\);\s*\n\s*release = claim\(device\);\s*\n\s*if \(carry\) hand_over\(device\);\s*\n\s*attach\(device\);/)
	// **…and it carries only where the press does not bring its own body** (0c)
	assert.match(HOLD, /const take = \(device, \{ carry = true, cast = false \} = \{\}\)/)
	// **and the take is the *arrival*** ([`hand_over`]): a press at the screen this
	// hand is already on is no press at all — a surface that mounts with an
	// attachment standing would otherwise pause a palm that never left
	assert.ok(HOLD.includes('if (String(get(attached$) ?? "") === String(device)) return;'))
})

test("the room is one component under *you*, and home draws only what is on", () => {
	const strips = src.slice(src.indexOf('<div class="strips">'))
	const identity = strips.indexOf("<Identity />")
	const room = strips.indexOf("<Screens />")
	assert.ok(identity > -1 && room > identity, "the room stands under *you*");
	// **home is the launcher's narrower list** (the owner: *"For Home we show only
	// active screens"*): the component takes `all` for the corner, and home passes
	// nothing — so a screen holding nothing is a name only in the launcher
	assert.doesNotMatch(src, /<Screens\s+all/, "home does not draw the quiet screens")
	assert.match(SLOT, /export let all = false/)
	// **one filter, asked of the row** — and the screen this hand is on is kept even
	// when it holds nothing, which home's *what is on* would otherwise drop the
	// moment it went quiet under the hand
	assert.match(SLOT, /\(all \|\| holds_of\(row\) \|\| String\(row\.device\) === attached\)/)
	// home re-spells neither the window nor the kinds: the list is the box's
	assert.doesNotMatch(src, /BED_KINDS|IMAGE_KINDS|exclusive_of|Date\.now\(\)/, "home spells no clock and no kind table")
})

test("the row's two presses: the row attaches, the transport is that screen's", () => {
	// **the row's one control** (the owner: *"only a pressable pause/play button as
	// a simple crucial control (nothing but this play pause button is pressable)"*):
	// it is the *screen's* transport — sent at that device with the row it was read
	// off, so a pause lands at the second the row names — and it neither claims nor
	// attaches anything. **The glyph's verb is the fold's** (`cue.js::press_of_row`,
	// the one `@stores/press::press_act` decides; 4b's predecessor): the room spells
	// the decision at the row's device, and a row's ends take the same road.
	assert.match(CUE, /export function press_of\(row\)/)
	assert.match(CUE, /export function press_of_row\(row, verb, \{ of = 0 \} = \{\}\)/)
	assert.match(CUE, /export function press_of\(row\)[\s\S]{0,240}?return \{ verb: "present_toggle", film: true \}/)
	assert.match(CUE, /return \{ verb: active_of\(row\) \? "pause" : "play", film: false \}/)
	assert.match(SLOT, /const act = press_of_row\(row, verb, \{ of: of_of\(row\) \}\);\s*\n?\s*if \(!act\) return Promise\.resolve\(\);/)
	assert.match(SLOT, /const send = \(name, extra = \{\}\) => cast\(row\.device, name, \{ row, \.\.\.extra \}\)/)
	// **a press cannot cast**: the hand's own sound is not sent to the screen by
	// aiming at the row, which is the card's job and the card's alone
	const press = SLOT.slice(SLOT.indexOf("function press(row, verb)"), SLOT.indexOf("</script>"))
	assert.doesNotMatch(press, /\battach\(|\bclaim\(|send_current|send_named/)
	// **everything a detached row draws falls through to its door**: the wave, the
	// words and the readings are ink over it, and only the glyphs stand above — the
	// row's rules moved with its markup (4a, a *location* change). **On the head and
	// on this hand's own sound there is no body door**, so there the wave is a seeker
	// (the owner, 2026-11-30: *"the hand row should have full control over seek"*);
	// the rule is scoped to `doored`, which only `attach` sets.
	const row_css = ROW.slice(ROW.indexOf("<style>"), ROW.indexOf("</style>"))
	assert.match(
		row_css,
		/\.screen\.doored \.wave \{[^}]*pointer-events: none/,
	)
	assert.match(ROW, /class:doored=\{!!row\.attach\}/)
	assert.match(row_css, /\.go \{[^}]*z-index: 2/)
})

test("a guest door mounts no room: the list is the shell's", () => {
	// `door` is the page served without the shell (`home.js`): there is no card to
	// open and no screen to hear — and `@utils/base`'s rule is that a guest door
	// drags no store and no websocket along with it, which is why the room is a
	// component that reads `@stores/screens` and home mounts it only in its own
	// signed-in branch.
	const else_at = src.indexOf("{:else}", src.indexOf("{#if door}"))
	assert.ok(else_at > -1, "home still branches on `door`")
	assert.ok(src.indexOf("<Screens />") > else_at, "the room is in the signed-in branch")
	assert.match(SLOT, /import \{[^}]*screens\$[^}]*\} from "@stores\/screens"/)
})

test("a row is two lines and a thumb's height", () => {
	// **one line of facts per line**: a title and the line under it ellipsis rather
	// than wrap, so a screen's name cannot push the rows under it around; and the
	// row's top is `44px` — the house's tap target (`kurji/Player`, `kurji/Scrub`),
	// which is what this row is on a phone.
	const css = ROW.slice(ROW.indexOf("<style>"), ROW.indexOf("</style>"))
	assert.match(css, /\.top \{[^}]*min-height: 44px/)
	assert.match(css, /\.what strong \{[^}]*white-space: nowrap/)
	assert.match(css, /\.what strong \{[^}]*text-overflow: ellipsis/)
	// **one card in every state** (4c): a screen holding nothing is told apart by its
	// words and its dimmed glyphs, not by a dimmer box — `.screen.idle` was the second
	// of the row's four shapes, and its `opacity: 0.72` went with the shape
	assert.doesNotMatch(css, /\.screen\.(idle|pose)\b/, "one row, so one card's rules")
	// …but it is still a row (the owner: *"this row of screen seems… invisible with
	// just an id and no background?"*): the capsule and a hairline, never a bare name
	// dropped on the corner's own ground
	assert.match(css, /\.screen \{[^}]*border: 1px solid var\(--border\)/, "a row is a card, not a faded wash");
})

test("home still compiles clean", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "./Home.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => `${w.code}: ${w.message}`).join("; "),
	)
})
