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
 * those devices"*. The words, the count and the press are `cue.js::attach_row`'s;
 * these cells are what home draws and what a press does.
 */
test("a screen that is *playing* gets a row under *you*, and a quiet house gets none", () => {
	// 0 active — no row at all. A passive screen (paused, or a still posing as one)
	// keeps the quieter door every screen already has: the pill, then the card.
	assert.equal(attach_row([], ""), null, "no screens, no row")
	assert.equal(attach_row([paused("porog", "Porch")], ""), null, "a paused screen is not a door")

	// 1 active — the screen's own name (§7.4), falling back to its id the way the
	// card and the bar name one (`name_of`, `@stores/bar`), the press is that
	// device's, and the row carries that screen's own transport beside it
	// (`cue.js::control_of`): pause it, without attaching.
	assert.deepEqual(attach_row([playing("kitchen", "Kitchen")], ""), {
		say: "Attach to Kitchen",
		act: "attach",
		device: "kitchen",
		control: { say: "Pause", act: "bed" },
	})
	assert.equal(attach_row([playing("kitchen")], "").say, "Attach to kitchen")

	// …and a passive screen standing beside it is not offered: one playing is one press
	assert.deepEqual(attach_row([paused("porog", "Porch"), playing("kitchen", "Kitchen")], ""), {
		say: "Attach to Kitchen",
		act: "attach",
		device: "kitchen",
		control: { say: "Pause", act: "bed" },
	})
})

test("several screens playing are one row and the card's list, never home's second list", () => {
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
	assert.deepEqual(two, { say: "2 screens are playing", act: "card", device: "", control: null })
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

test("attached, the row is the let-go — in the place the holding happened", () => {
	// the owner, 2026-11-27: *"once a screen is attached i can't detach from the
	// same place i just attached?"* — so the row stays, named after the screen,
	// and its one press is `detach()` (`attach_here`'s `detach` branch, below).
	const door = attach_row([playing("kitchen", "Kitchen")], "kitchen")
	assert.equal(door.act, "detach")
	assert.equal(door.say, "Detach from Kitchen")
	// …and home wires that act to the one owner of the pair (`@stores/screen_door`):
	// the claim and the attach are one press's two halves, and the claim is given
	// back by the same press — one module, three surfaces
	assert.match(src, /hold\.press\(attach_door\.act, attach_door\.device\)/)
	assert.match(src, /import \{ screen_door \} from "@stores\/screen_door"/)
	assert.match(
		HOLD,
		/const press = \(act, device = ""\) => \{\s*if \(act === "detach"\) return leave\(\);\s*if \(act === "attach"\) return take\(device\);/,
	)
	assert.match(HOLD, /const leave = \(\) => \{\s*let_go\(\);\s*detach\(\);/)
})

test("the row stands under the identity strip, above the sound's", () => {
	const strips = src.slice(src.indexOf('<div class="strips">'))
	const identity = strips.indexOf("<Identity />")
	const row = strips.indexOf("data-home-attach")
	const sound = strips.indexOf("<SoundPill")
	assert.ok(identity > -1 && row > identity, "the attach row is under *you*")
	assert.ok(row < sound, "…and above the pill, which it is a fact about")
	// a screen that is playing is the whole condition: `cue.js::attach_row` reads
	// the active list, and home re-spells neither the window nor the kinds
	assert.match(src, /\$: attach_door = attach_row\(screens_up, on_screen\);/)
	assert.match(src, /\{#if attach_door\}/)
	assert.doesNotMatch(src, /Date\.now\(\)/, "home re-spells no clock for the list")
	assert.doesNotMatch(src, /BED_KINDS|IMAGE_KINDS|exclusive_of/, "…and no kind table")
})

test("the row's two presses: the name attaches and writes nothing, the transport pauses where it is", () => {
	// **the difference between this row and the card's pick** (the owner: *"the
	// default should be attaching NOT sending what's currently playing on the hand
	// there"*): `Cast.svelte::pick` attaches — it sends too only when a record's own
	// Cast press nominated one (`send_named(want)`). Home's row has no nomination:
	// it joins the screen that is already playing, and takes nothing over.
	const attach_press = src.slice(src.indexOf("function attach_here()"), src.indexOf("function attach_control()"))
	assert.match(
		attach_press,
		/if \(attach_door\.act !== "attach" && attach_door\.act !== "detach"\) return toggle_card\(\);/,
	)
	assert.match(attach_press, /hold\.press\(attach_door\.act, attach_door\.device\)/)
	assert.doesNotMatch(attach_press, /\bcast\(|send_current|send_named/, "…and writes nothing to the wire")
	// **the transport beside it acts at that device, and never claims or attaches**
	// (the owner: *"I want to pause music playing upstairs without attaching"*):
	// the row it was read off goes with the press, so a pause names the second the
	// screen was at (`@stores/screens::press`'s `opts.row`)
	const control_press = src.slice(src.indexOf("function attach_control()"), src.indexOf("$: attach_door"));
	assert.match(control_press, /cast\(attach_door\.device, "present_toggle", \{ row \}\)/)
	assert.match(control_press, /cast\(attach_door\.device, "pause", \{ row \}\)/)
	assert.doesNotMatch(control_press, /\battach\(|\bclaim\(|send_current/, "…and this hand's bar stays its own")
	// **…and the attach press claims the screen**, because `attach` alone is only half
	// of §7.2 on a page that draws a bar: `@stores/screens::claim` is what writes
	// `remote$` off the screen's row. Without it this page's pill would keep drawing
	// the hand's own paused song and its play button would play *here*, while the row
	// (and the owner's model) said the bar was the screen's. The pair lives in one
	// module (and asks the box for its list again first, the owner's 2026-11-27 ask).
	assert.match(src, /const hold = screen_door\(\)/, "the press claims the screen it attaches to")
	assert.match(HOLD, /let_go\(\);\s*refresh_screens\(\);\s*release = claim\(device\);\s*attach\(device\);/)
})

test("a guest door opens no socket: the row is the shell's", () => {
	// `door` is the page served without the shell (`home.js`): there is no card to
	// open and no screen to hear — and `@utils/base`'s rule is that a guest door
	// drags no store and no websocket along with it.
	assert.match(src, /onMount\(\(\) => \{\s*if \(door\) return;\s*const stop_screens = screens\$\.subscribe/)
	assert.match(src, /return \(\) => \{\s*stop_screens\(\);\s*stop_attached\(\);\s*hold\.let_go\(\);/)
})

test("the row is one strip: one line, the strip's own clothes, a 44px tap target", () => {
	// the pill's strip is under it, so the row must not grow with a screen's name:
	// one nowrap line with an ellipsis, and a height the neighbours' vocabulary
	// gives it (`kurji/Player`, `kurji/Scrub`'s 44px) — for the row and for each of
	// its two presses.
	assert.match(src, /<div\s*\n?\s*class="strip line attach"/)
	const css = src.slice(src.indexOf(".strip.attach {"), src.indexOf("</style>"))
	assert.match(css, /min-height: 44px/)
	assert.match(css, /font: inherit/, "the card's ink and size, not a button's")
	assert.match(css, /text-align: left/)
	assert.match(src, /\.strip\.attach \.say \{[^}]*white-space: nowrap/)
	assert.match(src, /\.strip\.attach \.say \{[^}]*text-overflow: ellipsis/)
})

test("home still compiles clean", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "./Home.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => `${w.code}: ${w.message}`).join("; "),
	)
})
