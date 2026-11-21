/**
 * **The hand's cast selection, for every kind** (`docs/vidni.md` §7.12) — where
 * the button stands on each surface, and what it does there. The pure rules are
 * `stage.js`/`cue.js` cells; these are the *reachability* ones, and a component's
 * source is the seam the tree already uses for that (`tavla/voices.test.js`,
 * `@utils/media_html.test.js`): a `.svelte` has no unit-test host here, and a
 * button that only exists in a note about the design is the exact failure this
 * slice was asked to end.
 *
 * What is held, in the owner's words — *"let's get what should happen for any
 * media type and how the user in the hand gets to select what to cast"*:
 *
 *   - the act is **one component**, on the record's own surface, and it
 *     **nominates** — it does not cast, and it grows no second picker;
 *   - the surfaces that have one are the ones a record *is*: kurji's viewer
 *     (a picture, a video, a document, a sound — and a chat's picture, which
 *     opens that same viewer), chunk's note page (a note), and the strip the
 *     action mounts inside a note's body (a sound or a video written there);
 *   - nothing is offered by the machine, the home, or the shell's chrome — the
 *     cast surface is the picker, and the item's own act is where §7.10.1 put it.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")

const PRESENT = read("./Present.svelte")
const CAST = read("./Cast.svelte")
const KURJI = read("../kurji/Details.svelte")
const NOTE_PAGE = read("../chunk/pages/Edit.svelte")
const MEDIA_HTML = read("../../common/utils/media_html.js")
const SCREENS = read("../../common/stores/screens.js")

test("the record's own act nominates — it never writes a cue itself", () => {
	// one store write, and no socket: a record's surface does not know which
	// screens are up, so the picker is the only thing that casts
	assert.match(PRESENT, /import \{ drop_nomination, nominate \} from "@stores\/screens"/)
	assert.match(PRESENT, /nominate\(\{ record, kind, title \}\)/)
	assert.doesNotMatch(PRESENT, /\bcast\(/, "the record's surface must not send a cue")
	// it is not on a screen (§1: touch and go, no picker) and not without a record
	assert.match(PRESENT, /\$: hand = \$pose\$ === "hand"/)
	assert.match(PRESENT, /\{#if hand && record\}/)
	// …and leaving the surface takes its own nomination with it, and only its own
	assert.match(PRESENT, /onDestroy\(\(\) => drop_nomination\(record\)\)/)
	// the sentence a press promises is `stage.js`'s, not a second wording
	assert.match(PRESENT, /import \{ cast_of \} from "\.\/stage\.js"/)
	assert.match(PRESENT, /it \$\{deed\.said\}/)
})

test("the nomination is a page-session store beside the queue and the attachment", () => {
	assert.match(SCREENS, /export const nomination\$ = writable\(null\)/)
	assert.match(SCREENS, /export function nominate\(/)
	assert.match(SCREENS, /export function drop_nomination\(/)
	// a surface's teardown must not take a newer surface's nomination with it
	assert.match(SCREENS, /if \(record && nom\.record !== String\(record\)\) return/)
	// nothing about it is a wire field: it is a hand's own half-fact (§7.2)
	assert.doesNotMatch(SCREENS, /nomination\$\.(set|subscribe)\([^)]*JSON\.stringify/)
})

test("kurji's viewer offers the act for whatever it is showing", () => {
	// the viewer is the record's own surface — for a picture, a video, a
	// document or a file it could not read, and for a sound the ring draws
	assert.match(KURJI, /import Present from "\.\.\/talebox\/Present\.svelte"/)
	assert.match(KURJI, /<Present record=\{media\.id\} kind=\{kind\} title=\{media\.name \?\? ""\} \/>/)
	// inside the stage, in the corner the ✕ keeps: the act belongs to the thing
	// being looked at, not to the machine
	assert.match(KURJI, /\.cast-here \{\s*position: absolute;/)
	assert.match(KURJI, /z-index: var\(--z-lift\)/)
})

test("chunk's note page offers the act, and a note is chunk's own word", () => {
	assert.match(NOTE_PAGE, /import Present from "\.\.\/\.\.\/talebox\/Present\.svelte"/)
	assert.match(NOTE_PAGE, /import \{ NOTE \} from "\.\.\/\.\.\/talebox\/cue\.js"/)
	// the note the page is editing, and the note's own kind — never a media probe's
	assert.match(NOTE_PAGE, /<Present record=\{_id\} kind=\{NOTE\} title=\{preview_title \?\? ""\} icon \/>/)
})

test("a sound written into a note's body is reached through the strip the action mounts", () => {
	// the component is handed in, never imported (`@utils/media_html`'s own rule)
	assert.doesNotMatch(MEDIA_HTML, /Present\.svelte/, "media_html must not import the act")
	assert.match(MEDIA_HTML, /Act: spec\?\.Act \?\? null/)
	// mounted beside the strip, with the record's own id and kind — and never on
	// an inert body, where the card is the door and the strip is its picture
	assert.match(MEDIA_HTML, /const id = Act && !inert \? record_id\(src\) : ""/)
	// the note's page is the one caller that hands it in
	assert.match(NOTE_PAGE, /use:media_html=\{\{ Player, Act: Present \}\}/)
	// …and the guest door and the well's card keep dressing with no act at all
	const GUEST = read("../chunk/pages/Preview.svelte")
	assert.match(GUEST, /use:media_html=\{Player\}/)
})

test("the picker says what a press will do, and opens on a nomination", () => {
	// one line, out of `stage.js`, for the record the shell's element holds
	assert.match(CAST, /import \{ cast_of, word_of \} from "\.\/stage\.js"/)
	assert.match(CAST, /data-cast-promise/)
	assert.match(CAST, /held_line/)
	// the nomination opens the same picker, names the record, and says its deed
	assert.match(CAST, /\$: nom = \$nomination\$/)
	assert.match(CAST, /data-cast-nomination/)
	assert.match(CAST, /it \{deed\.said\}/)
	// the verb is the kind's (`cast_of(...).act`), and the wire is C's own two
	assert.match(CAST, /function send_named\(want\)/)
	assert.match(CAST, /act === "play"[\s\S]*?send\("play"/)
	assert.match(CAST, /send\("present", \{ present: want\.record, kind: want\.kind \}\)/)
	// a press spends it, and a picker closed over it spends nothing
	assert.match(CAST, /send_named\(want\)\.then\(\(ok\) => ok && drop_nomination\(\)\)/)
	assert.match(CAST, /open = false;\s*\/\/ a nomination is spent by a press or not at all/)
	// the strip says what is up, off the echo
	assert.match(CAST, /data-cast-over-said/)
})

test("the machine and the home grow no cast chrome", () => {
	// §7.10.1's freeze: nothing joins the cast surface — no new verb, no second
	// picker, nothing on the gear or the room
	for (const path of ["../../common/comps/Machine.svelte", "../../common/comps/Gears.svelte", "./Home.svelte"]) {
		const source = read(path)
		assert.doesNotMatch(source, /Present\.svelte|nomination\$/, path)
		// **D's pin is the picker's, not the machine's** (§7.5): a screen's home is
		// a hand's act from the picker's rows, so the gear and the home grow none
		// of it either
		assert.doesNotMatch(source, /data-cast-pin|data-cast-release|home_said_of/, path)
	}
	// and the verb list is **the closed list, and only D's two words joined it** —
	// a slice that wants a verb argues with this line
	assert.match(CAST, /data-cast-present/)
	const CUE = read("./cue.js")
	const list = CUE.match(/export const VERBS = \[([^\]]*)\]/)
	assert.ok(list, "cue.js spells one closed verb list")
	const verbs = [...list[1].matchAll(/"([a-z]+)"/g)].map((m) => m[1])
	assert.deepEqual(verbs, [
		"load",
		"play",
		"pause",
		"skip",
		"stop",
		"seek",
		"present",
		"dismiss",
		"name",
		"refused",
		"pose",
		"pin",
		"release",
	])
})
