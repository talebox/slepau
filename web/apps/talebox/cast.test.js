/**
 * **The corner act knows what the hand is looking at** (`docs/vidni.md` §7.12) —
 * the owner's third finding, and the deletion the fourth answer asked for:
 *
 * > Couldn't the corner icon itself once u hit present just 'know' what the user
 * > is looking at and present it instead of scattering buttos in every screen to
 * > present their item?
 *
 * So there is no per-item *Present on…* any more. Each surface that **is** a
 * record publishes it while it is mounted (`@stores/subject`), and the shell's
 * corner act presents that — one press to the screen the hand was last on, or
 * the picker on the subject when there is no screen yet. A long-press or the
 * small chevron opens the full panel for the questions a press did not answer.
 *
 * The pure rules are `stage.js`'s cells (`subject_of`, `subject_act`); these are
 * the *reachability* ones, and a component's source is the seam this tree
 * already uses for that (`tavla/voices.test.js`): a `.svelte` has no unit-test
 * host here, and a button that only exists in a note about the design is the
 * exact failure §7.12 was asked to end.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { existsSync, readFileSync } from "node:fs"

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")

const CAST = read("./Cast.svelte")
const SUBJECT = read("../../common/stores/subject.js")
const SCREENS = read("../../common/stores/screens.js")
const CURRI = read("../kurji/Details.svelte")
const ALBUMS = read("../kurji/Albums.svelte")
const NOTE_PAGE = read("../chunk/pages/Edit.svelte")
const MEDIA_HTML = read("../../common/utils/media_html.js")
const STRIP = read("./CastSubject.svelte")

test("the corner act presents the subject, not a scroll through a panel", () => {
	// it reads the one store door beside `nomination$`
	assert.match(CAST, /import \{ subject\$ \} from "@stores\/subject"/)
	assert.match(CAST, /\$: subject = \$subject\$/)
	// **one press**: to the screen this hand was last on (`device`), else the
	// picker *on the subject* — a press with no subject is the panel, as before
	assert.match(CAST, /function act_press\(\)/)
	assert.match(CAST, /if \(device\) \{\s*send_subject\(subject\)/)
	assert.match(CAST, /nominate\(subject\)/)
	// the witness the pixel lane reads: what it knows, and the verb it would be
	for (const attr of ["data-cast-subject", "data-cast-subject-record", "data-cast-subject-kind", "data-cast-subject-title", "data-cast-subject-act"]) {
		assert.match(CAST, new RegExp(attr), attr)
	}
	// **a long-press** (a phone has no hover) is the panel's door — and the same
	// disc puts the card away: the owner met the chevron beside it as *"why are
	// there 2 buttons doing the same thing"*, and the hold already opens the panel,
	// so the second door is gone (`#165`'s chevron, removed 2026-11-25).
	assert.match(CAST, /on:pointerdown=\{act_down\}/)
	assert.match(CAST, /setTimeout\(\(\) => \{\s*pressed_long = true;\s*panel\(\);/, "the long-press opens the panel")
	assert.doesNotMatch(CAST, /class="more"/, "one disc, not a disc and a chevron")
	assert.match(CAST, /if \(open\) \{\s*open = false;/, "the disc closes what it opened")
	// the verb a subject is sent with is `stage.js::subject_act`'s — a `load` for a
	// reel, the kind's own play/present for a record
	assert.match(CAST, /import \{ cast_of, subject_act, word_of \} from "\.\/stage\.js"/)
	assert.match(CAST, /function send_subject\(want\)/)
	assert.match(CAST, /if \(want\.session\) return send\("load", \{ session: want\.session \}\)/)
	// a pin pins what the hand is looking at (§7.5) — the subject first
	assert.match(CAST, /\$: pin_home = \(\(\) => \{\s*if \(subject\)/)
})

test("the subject is one store door, and a surface leaving withdraws only its own", () => {
	assert.match(SUBJECT, /export const subject\$ = writable\(null\)/)
	assert.match(SUBJECT, /export function publish_subject\(owner, claim = \{\}\)/)
	assert.match(SUBJECT, /export function drop_subject\(owner\)/)
	// page-session, like the nomination: never a wire field
	assert.doesNotMatch(SUBJECT, /JSON\.stringify|db\.|subscribeTo/)
	// nothing here is a socket or a component's hope: the resolution is `stage.js`'s
	assert.match(SUBJECT, /import \{ subject_of \} from "\.\.\/\.\.\/apps\/talebox\/stage\.js"/)
	// the nomination now carries a session too — an album is a reel, not a record
	assert.match(SCREENS, /export function nominate\(\{ record = "", kind = "", title = "", session = null \} = \{\}\)/)
	assert.match(SCREENS, /if \(!record && !session\) return null/)
})

test("each record's own surface publishes it while it is open", () => {
	// the note page: the note it *is*, and chunk's own word for a note
	assert.match(NOTE_PAGE, /import \{ drop_subject, publish_subject \} from "@stores\/subject"/)
	assert.match(NOTE_PAGE, /publish_subject\("chunk-note", \{ record: _id, kind: NOTE, title: preview_title \?\? "" \}\)/)
	assert.match(NOTE_PAGE, /drop_subject\("chunk-note"\)/)
	// kurji's one stage: whatever it is showing — picture, video, sound, page
	assert.match(CURRI, /import \{ drop_subject, publish_subject \} from "@stores\/subject"/)
	assert.match(CURRI, /publish_subject\("kurji-view", \{\s*record: media\?\.id \?\? shown\.id,/)
	assert.match(CURRI, /if \(!shown\) drop_subject\("kurji-view"\)/)
	// an open album is a **reel** (the owner's answer 2), not a still
	assert.match(ALBUMS, /import \{ drop_subject, publish_subject \} from "@stores\/subject"/)
	assert.match(ALBUMS, /publish_subject\("kurji-album", \{ session: reel_of\(album\) \}\)/)
	// a note body's own strip publishes the record it plays, only while it plays
	assert.match(STRIP, /\$sound\.id === record/)
	assert.match(STRIP, /publish_subject\(owner, \{ record, kind, title \}\)/)
	assert.match(STRIP, /onDestroy\(\(\) => drop_subject\(owner\)\)/)
})

test("no surface carries a per-item cast button any more — the owner's 'yes definitely'", () => {
	// the component that was on every record is gone, not dead in the tree
	assert.equal(existsSync(new URL("./Present.svelte", import.meta.url)), false, "Present.svelte is deleted")
	for (const [name, source] of [
		["kurji's viewer", CURRI],
		["chunk's note page", NOTE_PAGE],
		["media_html's strip", MEDIA_HTML],
	]) {
		assert.doesNotMatch(source, /data-present-on|Present\.svelte/, `${name} must carry no per-item act`)
	}
	// the body's strip is handed a **Subject**, never an act: it publishes what it
	// plays, it does not grow a second picker
	assert.doesNotMatch(MEDIA_HTML, /Act: spec\?\.Act|new Act\(/, "media_html mounts no act")
	assert.match(MEDIA_HTML, /Subject: spec\?\.Subject \?\? null/)
	assert.match(MEDIA_HTML, /new Subject\(/)
	assert.match(NOTE_PAGE, /use:media_html=\{\{ Player, Subject: CastSubject \}\}/)
	// the guest door and the well's card keep dressing with no subject at all
	const GUEST = read("../chunk/pages/Preview.svelte")
	assert.match(GUEST, /use:media_html=\{Player\}/)
	// …and no surface anywhere still names the deleted act
	for (const path of [
		"../kurji/Room.svelte",
		"../kurji/Albums.svelte",
		"../tavla/Gallery.svelte",
		"../chunk/pages/Edit.svelte",
		"../kurji/Details.svelte",
	]) {
		assert.doesNotMatch(read(path), /Present\.svelte/, path)
	}
})

test("the picker says what a press will do, and opens on a nomination", () => {
	// one line, out of `stage.js`, for the record the shell's element holds
	// one line, out of `stage.js`, for the record the shell's element holds —
	// and since §7.13 the panel says it as the press's own `title`, never a third
	// sentence under a strip that already says where the hand is (`#165`'s trim)
	assert.match(CAST, /title=\{cast_line\}/)
	assert.match(CAST, /held_line/)
	// the nomination opens the same picker, names the record (or the reel), and
	// says its deed — `cast_of`'s sentence, never a second wording
	assert.match(CAST, /\$: nom = \$nomination\$/)
	assert.match(CAST, /data-cast-nomination/)
	assert.match(CAST, /it \{deed\.said\}/)
	assert.match(CAST, /nom\.session \? "a slideshow" : word_of\(nom\.kind\)/)
	// the verb is the kind's (`cast_of(...).act`, or a `load` for a reel), and the
	// wire is C's own two verbs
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
		assert.doesNotMatch(source, /Present\.svelte|nomination\$|subject\$/, path)
		assert.doesNotMatch(source, /data-cast-pin|data-cast-release|home_said_of/, path)
	}
	// and the verb list is **the closed list, and only D's two words joined it** —
	// a slice that wants a verb argues with this line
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
