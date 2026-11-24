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

import { rust_const } from "../../common/utils/rust_source.js"
import { AUTHORITY_MS, CUE_STALE_MS, ERRORS, ERROR_WORDS, POSE_WORDS, STAGE_BEAT_MS, STAGE_FRESH_MS } from "./cue.js"
import { ERROR_MS, REEL_MS, STRIP_MS } from "./stage.js"

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")

const SCREENS = read("../../common/stores/screens.js")
const CAST = read("./Cast.svelte")
const CUE = read("./cue.js")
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
	assert.match(branch, /draw_idle\(gen\)/)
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
	assert.match(CAST, /data-cast-error-said/)
	assert.match(CAST, /strip\.error_said/)
	// the sentence is `cue.js`'s, not a second wording in a component
	assert.match(CAST, /import \{[^}]*\} from "\.\/cue\.js"/s)
	// and it is drawn on the hand's strip, not on the picker's rows
	const strip = CAST.slice(CAST.indexOf("data-cast-strip"), CAST.indexOf("data-cast-name-input"))
	assert.match(strip, /data-cast-error-said/)
})

test("the device writes only what it owns, so a beat cannot overwrite a hand's cast", () => {
	// **the store's own rule** (`docs/vidni.md` §7.1): the box records a group's
	// author but cannot police it, so the client *is* the rule — and the 15 s beat
	// is the line that would break it every fifteen seconds
	const echo = SCREENS.slice(
		SCREENS.indexOf("const acted = {"),
		SCREENS.indexOf("if (key === last_echo.key"),
	)
	assert.ok(echo.length > 0, "the store still spells one echo's act")
	// a device's own fields are the bed's clock, a film's clock, its error — and
	// nothing else: no `record`/`kind`/`source`/`index`, no `idle`, no `name`
	for (const field of ["record:", "kind:", "source:", "index:", "idle:", "name:"])
		assert.ok(!echo.includes(field), `the echo does not write \`${field.slice(0, -1)}\``)
	for (const field of ["position:", "duration:", "playing:", "error:"])
		assert.ok(echo.includes(field), `the echo writes \`${field.slice(0, -1)}\``)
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
 * **§7.6's skew paragraph is the box's rule, and the box refuses both ways.**
 * `db/cue.rs::clock_skew` refuses a write more than `CUE_STALE_MS` from the
 * box's clock **on either side** — behind as well as ahead — with a sentence
 * naming the direction and the seconds ("… 3600 s ahead of the box", or
 * "… 3600 s behind the box"). The doc described the ahead half only, which is
 * the half a person reading it would call a bug in their clock; the behind half
 * is a screen that never appears in a picker, so it is the half worth saying.
 * This cell reads the prose because the prose is where a person learns the
 * rule; the numbers it quotes are `db/cue.rs`'s and that file's own tests hold
 * the behaviour.
 */
test("the doc's clock-skew rule is the code's: either side, not ahead-only", () => {
	const from = VIDNI_DOC.indexOf("**Skew, said plainly.**")
	assert.ok(from > 0, "§7.6 still states the skew rule")
	const para = VIDNI_DOC.slice(from, VIDNI_DOC.indexOf("\n- **What a waking screen does", from))
	assert.match(para, /on either side, on both\s+write arms/, "the refusal is symmetric, on stage and pose")
	assert.match(para, /this device's clock is 3600 s ahead of the box/, "the ahead sentence")
	assert.match(para, /3600 s behind the box/, "…and the behind sentence the code also says")
	assert.doesNotMatch(para, /more than\s+two minutes ahead of its own clock/, "the doc says ahead-only again")
})
