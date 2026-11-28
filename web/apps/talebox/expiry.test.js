/**
 * **Slice E, without a browser** (`docs/vidni.md` §7.6) — the two promises that
 * keep a screen from doing something nobody asked for, and that tell the hand
 * why nothing happened.
 *
 * The pure rules are `cue.js`'s (`stale`, the closed `ERRORS`, `error_said_of`,
 * the row's `error`) and `stage.js`'s ([`ERROR_MS`]), and `cue.test.js` holds
 * them. What is left is the **wiring**, and a `.js` store has no unit-test host
 * here — so the cells below read the store's source the way `present.test.js`
 * reads a `.svelte`'s: a rule that exists only in a paragraph of the design is
 * exactly the failure this slice was asked to end.
 *
 * The first two cells are the other half of the same discipline: the **numbers
 * and the closed words this page keeps are the box's** (`db/cue.rs`'s), so they
 * are *parsed out of the Rust source* and compared — never re-asserted beside it
 * in a cell that could not tell a drift from a copy.
 *
 * The five facts:
 *
 *   - **a stale row is judged before it is drawn**, and the answer is the
 *     screen's own **idle** — and nothing is written to answer it;
 *   - the **`error` word is written by the device's own act** (the one writer
 *     left) and only from the closed set;
 *   - the **fade to the idle** is [`ERROR_MS`] after the refusal, and the word
 *     stays on the row when the room has gone quiet;
 *   - a **fresh `play`/`present`/`load` clears it**, and `stop`/`release`/`pin`
 *     do not — the sentence is why the room is quiet;
 *   - the **strip draws it**, beside what is over the bed.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { room_source } from "../../common/stores/room_source.js"
import { rust_const } from "../../common/utils/rust_source.js"
import { AUTHORITY_MS, CUE_STALE_MS, ERRORS, ERROR_WORDS, POSE_WORDS, STAGE_BEAT_MS, STAGE_FRESH_MS } from "./cue.js"
import { ERROR_MS, REEL_MS, STRIP_MS } from "./stage.js"

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")

const SCREENS = room_source()
const CAST = read("./ScreensPanel.svelte")
/** **The barrel and its four subjects, as one text** — the cells below hold a
 *  *rule* (`row_of`'s `error` line, `age_of`'s shape), and the split moved
 *  which file writes the rule, never what it says. */
const CUE = ["./cue.js", "./cue_acts.js", "./cue_read.js", "./cue_age.js", "./cue_said.js"].map(read).join("\n")
const BOX = read("../../../slepau/chunk/src/db/cue.rs")
const POSE_STORE = read("../../common/stores/pose.js")
const VIDNI_CORE = read("../../../app/src-tauri/src/core/vidni.rs")

/**
 * **The four windows are the box's own numbers, read out of the box.**
 *
 * A page cannot call into `slepau/chunk` and the box cannot import `web/`, so
 * the copies in `cue.js` are real; what may not happen is one of them drifting
 * in silence. The numbers are therefore **parsed out of the Rust source** and
 * compared here — a cell that re-asserts `2 * 60_000` on both sides is a cell
 * that can never go red, and this one goes red the moment either file is edited
 * alone, saying which side moved.
 */
test("the four windows a screen keeps are the box's own numbers", () => {
	const windows = { STAGE_FRESH_MS, STAGE_BEAT_MS, AUTHORITY_MS, CUE_STALE_MS }
	for (const [name, in_js] of Object.entries(windows)) {
		const in_box = rust_const(BOX, name, "slepau/chunk/src/db/cue.rs")
		assert.equal(
			in_js,
			in_box,
			`${name}: cue.js says ${in_js} ms, db/cue.rs says ${in_box} ms — one window, one owner`,
		)
	}
})

/**
 * **The two closed vocabularies are the box's too** (`db/cue.rs`'s `POSE_WORDS`
 * and `ERRORS`), and the three other places the pose words are written down are
 * compared with it rather than trusted: the wire's copy in `cue.js`, the pose
 * store's list (`@stores/pose`), and the app's own `Word` enum (`core::vidni`,
 * its own cargo workspace with no dependency on `slepau/chunk` — so it can
 * never read the list, only be checked against it).
 */
test("the closed words are the box's, and the browser reads them, not a copy", () => {
	assert.deepEqual(POSE_WORDS, rust_const(BOX, "POSE_WORDS", "slepau/chunk/src/db/cue.rs"), "the pose words drifted from db/cue.rs::POSE_WORDS")
	assert.deepEqual(ERRORS, rust_const(BOX, "ERRORS", "slepau/chunk/src/db/cue.rs"), "the error words drifted from db/cue.rs::ERRORS")
	// the browser's pose store takes the same list from `cue.js` instead of
	// spelling a second one — a fifth copy has nowhere to stand
	assert.match(POSE_STORE, /import \{ POSE_WORDS \} from "\.\.\/\.\.\/apps\/talebox\/cue\.js"/, "pose.js imports no pose words from cue.js — it is spelling its own again")
	assert.match(POSE_STORE, /export const WORDS = POSE_WORDS/, "pose.js spells its own pose words again")
	assert.deepEqual(word_words(VIDNI_CORE), [...POSE_WORDS], "core::vidni's `Word` spells a word db/cue.rs::POSE_WORDS has not got")
})

/** The words `core::vidni`'s `Word` spells — its `as_str` arms and its `parse`
 *  arms, in the order the file says them. */
function word_words(src) {
	const at = src.indexOf("impl Word {")
	assert.ok(at > -1, "core::vidni no longer has an `impl Word`")
	const body = src.slice(at, src.indexOf("\n}\n", at))
	return [...new Set([...body.matchAll(/"([^"]*)"/g)].map((m) => m[1]))]
}

test("a refusal is read before the room moves, and every word has its sentence", () => {
	// **four seconds** is a person's reading window, not an echo beat: a refusal
	// is a *change*, written and read at once, so the strip reads it before the
	// room moves however slow the sampled beat is — and it is half a reel's
	// hold, because a refusal is news, not content
	assert.equal(ERROR_MS, 4_000)
	assert.ok(ERROR_MS < REEL_MS && ERROR_MS > STRIP_MS)
	// …and every closed word has a sentence for a hand
	assert.deepEqual(Object.keys(ERROR_WORDS).sort(), [...ERRORS].sort())
})

test("a stale row is judged before it is drawn, and the answer is the idle", () => {
	// the guard is `stale(row)` — the pure rule, never a second spelling of the
	// window in the store
	assert.match(SCREENS, /import \{[^}]*\bstale\b[^}]*\} from "\.\.\/\.\.\/apps\/talebox\/cue\.js"/s)
	// it stands at the row's first read — a device that *has* drawn something is
	// never taken down by an old row, because the row is state and its own clock
	// is the only judge
	assert.match(SCREENS, /if \(!prev && stale\(next\) && !empty\(next\)\) \{/)
	const guard = SCREENS.indexOf("if (!prev && stale(next) && !empty(next))")
	const drawn = SCREENS.indexOf("draw_show(next.show, gen)")
	assert.ok(guard > 0 && drawn > guard, "the staleness rule is judged before the drawing")
	// **nothing is written to answer it**: a stale row is silence, and the room
	// lands on its own idle (§7.5)
	const branch = SCREENS.slice(guard, SCREENS.indexOf("\n\t}", guard))
	assert.doesNotMatch(branch, /\b(db\.send|press_here|echo)\(/, "a stale row is not answered on the wire")
	assert.match(branch, /draw_idle\(gen, \{ own: true \}\)/, "the stale row's cast is not drawn; the pin takes its channel")
	// …and it is said at `debug`, where a person with a console open can read it
	assert.match(branch, /debug\(/)
})

test("the error is the device's own word, from the closed set, and the room fades to its idle", async () => {
	// the word rides the device's echo: the one writer left (`error: stage_error`)
	assert.match(SCREENS, /error: stage_error,/)
	// only a word from `cue.js::ERRORS` reaches it (the reader refuses the rest,
	// and so does the box)
	assert.match(CUE, /error: ERRORS\.includes\(String\(row\.error \?\? ""\)\) \? String\(row\.error\) : ""/)
	// the two sources: a record the box has not got, and the element's refusal
	assert.match(SCREENS, /error: "unknown",/)
	assert.match(SCREENS, /if \(truth\.error\) return failed\(/)
	assert.match(SCREENS, /s\.error\?\.code === "media"/)
	// the beat, and then the idle — and the word is *not* cleared by going quiet
	assert.match(SCREENS, /error_timer = setTimeout\(\(\) => \{[\s\S]*?press_here\("release"\)[\s\S]*?\}, ERROR_MS\)/)
	// a fresh bed or a fresh show clears it; a `release`/`pin`/`stop` does not
	// one is the declaration (`let stage_error = ""`), and the other two are the
	// drawings that are a new body: a bed, and a show
	assert.equal((SCREENS.match(/stage_error = ""/g) ?? []).length, 3)
	assert.match(SCREENS, /async function start_bed_inner\(bed, gen\) \{[\s\S]{0,400}?\n\tstage_error = ""/)
	assert.match(SCREENS, /async function start_show\(show, gen\) \{\n\tstage_error = ""/)
	assert.doesNotMatch(SCREENS, /function draw_idle\([^)]*\)[\s\S]{0,400}stage_error = ""/, "the idle does not clear it")
})

test("the strip draws why, beside what is over the bed", () => {
	// **the strip is `ScreenRow`'s `panel` shape now** (the owner's *bar too*): the
	// drawing moved, the hooks did not. `strip` is the panel's fold
	// (`cue.js::strip_of_bar`), handed to the row as one fact.
	const ROW = read("./ScreenRow.svelte")
	assert.match(ROW, /data-cast-error-said/)
	assert.match(ROW, /row\.strip\.error_said/)
	// the sentence is `cue.js`'s, not a second wording in a component
	assert.match(CAST, /import \{[^}]*\} from "\.\/cue\.js"/s)
	// and it is drawn on the hand's strip, not on the picker's rows
	const start = ROW.indexOf("data-cast-strip")
	const strip = ROW.slice(start, ROW.indexOf("</p>", start))
	assert.match(strip, /data-cast-error-said/)
})

test("the device writes only what it owns, so a beat cannot overwrite a hand's cast", () => {
	// **the store's own rule** (`docs/vidni.md` §7.1): the box records a group's
	// author but cannot police it, so the client *is* the rule — and the 15 s beat
	// is the line that would break it every fifteen seconds
	const echo = SCREENS.slice(
		SCREENS.indexOf("const acted = {"),
		SCREENS.indexOf("if (!beat && key === last_echo.key"),
	)
	assert.ok(echo.length > 0, "the store still spells one echo's act")
	// **the body guard is the one place the row's own four words appear** (§7.1):
	// `body` names the body the clock was read from — the list and its index, or a
	// lone record — so a sample composed before a `skip`'s answer cannot become
	// the new item's second (`room_race.test.js`). It is the *row's* identity,
	// never a bed field the element owns: carved out here, the rest of the act is
	// the clock and nothing else
	const guard = echo.slice(echo.indexOf("body: wire_body("), echo.indexOf("position:"))
	assert.match(guard, /body: wire_body\(bed\)/)
	const show_guard = echo.slice(echo.indexOf("body: wire_body({"), echo.indexOf("position: film_now.position"))
	assert.match(show_guard, /record: row\.show\?\.record/)
	const clock = echo.replace(/body: wire_body\([\s\S]*?\),/g, "")
	// a device's own fields are the bed's clock, a film's clock, its error — and
	// nothing else: no `record`/`kind`/`source`/`index`, no `idle`, no `name`
	for (const field of ["record:", "kind:", "source:", "index:", "idle:", "name:"])
		assert.ok(!clock.includes(field), `the echo does not write \`${field.slice(0, -1)}\``)
	for (const field of ["position:", "duration:", "sampled_at:", "error:"])
		assert.ok(clock.includes(field), `the echo writes \`${field.slice(0, -1)}\``)
	// **`playing` only when the element's own state changed** (the one-clock pass):
	// a beat that restated it would land *after* a hand's pause — arrival is the
	// order — and start the song again. One guard per element, bed and film.
	assert.match(SCREENS, /if \(wrote_playing !== element_playing\) \{\s*acted\.bed\.playing = element_playing/)
	assert.match(SCREENS, /if \(wrote_film_playing !== film_playing\) \{\s*acted\.show\.playing = film_playing/)
	assert.match(SCREENS, /let wrote_playing = null/)
	assert.match(SCREENS, /let wrote_film_playing = null/)
	// …and the rule is stated where the rule lives
	assert.match(SCREENS, /A device writes only what it owns/)
	assert.match(SCREENS, /the 15 s beat touches nothing but the clock fields/)
	// **the device's own presses are acts like a hand's** (the room's arrows, a
	// film's end, a failure's landing): the one place a device names a hand's
	// field is when it *is* the presser
	assert.match(SCREENS, /function press_here\(verb, opts = \{\}\)/)
	assert.match(SCREENS, /press_here\("skip"\)/, "the room's own arrow")
	assert.match(SCREENS, /press_here\("dismiss"\)/, "a film that played out")
})

const VIDNI_DOC = read("../../../docs/vidni.md")

/**
 * **§7.6's freshness paragraph is the box's rule, and the rule is an age.**
 * The one-clock pass removed `db/cue.rs::clock_skew` and the write refusal it
 * justified: the box stamps every group with **its own** clock on arrival and
 * serves `age_ms`, which this page adds to the time it has held the row
 * (`cue.js::age_of`). The doc said otherwise — "both ends compare the row's
 * `at` with the reader's clock" — and a paragraph that says a screen can be
 * refused for its clock is exactly the drift this cell is for. It reads the
 * prose *and* the box: the prose is where a person learns the rule, the Rust is
 * where the rule lives.
 */
test("the doc's freshness rule is the code's: an age served, never clocks compared", () => {
	const from = VIDNI_DOC.indexOf("**Age, not skew.**")
	assert.ok(from > 0, "§7.6 states freshness as an age")
	const para = VIDNI_DOC.slice(from, VIDNI_DOC.indexOf("\n- **What a waking screen does", from))
	assert.match(para, /`age_ms`/, "the box's age is named")
	assert.match(para, /`heard_at`/, "and the page's own hold beside it")
	assert.match(para, /reader's clock is never compared with a\s+writer's/, "one clock, said plainly")
	assert.doesNotMatch(para, /on either side, on both\s+write arms/, "no refusal paragraph survives")
	// **and the box has no skew refusal left to read**: the comparison and its
	// sentence are gone, and the two fields that replaced it are on the row
	assert.doesNotMatch(BOX, /fn clock_skew/, "db/cue.rs has no clock_skew rule")
	assert.match(BOX, /sampled_at/, "the device's anchor is on the wire")
	assert.match(BOX, /fn json_at/, "and a served row carries its age")
	assert.match(BOX, /age_ms/, "freshness is the row's age")
	// the client's side reads the served age too, never a subtraction of clocks
	assert.match(CUE, /export const age_of = \(row, now = Date\.now\(\)\)/)
	assert.match(CUE, /heard_at/)
})
