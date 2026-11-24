/**
 * **Slice E, without a browser** (`docs/vidni.md` §7.6) — the two promises that
 * keep a screen from doing something nobody asked for, and that tell the hand
 * why nothing happened.
 *
 * The pure rules are `cue.js`'s (`stale`, the closed `ERRORS`, `error_said_of`,
 * the echo's `error`) and `stage.js`'s ([`ERROR_MS`]), and `cue.test.js` holds
 * them. What is left is the **wiring**, and a `.js` store has no unit-test host
 * here — so the cells below read the store's source the way `present.test.js`
 * reads a `.svelte`'s: a rule that exists only in a paragraph of the design is
 * exactly the failure this slice was asked to end.
 *
 * The five facts:
 *
 *   - **a stale cue is judged first**, before any act, and the answer is
 *     `to_home()` — not a `refused` write to a hand's row;
 *   - the **`error` word is written by the screen's one writer** (the echo), and
 *     only from the closed set;
 *   - the **fade home** is [`ERROR_MS`] after the refusal, and the word stays on
 *     the echo when the room has gone home;
 *   - a **fresh `play`/`present`/`load` clears it**, and `stop`/`release`/`pin`
 *     do not — the sentence is why the room is home;
 *   - the **strip draws it**, beside what is over the bed.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { CUE_STALE_MS, ERRORS, ERROR_WORDS } from "./cue.js"
import { ERROR_MS, REEL_MS, STRIP_MS } from "./stage.js"

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8")

const SCREENS = read("../../common/stores/screens.js")
const CAST = read("./Cast.svelte")
const CUE = read("./cue.js")
const STAGE = read("./stage.js")

test("the two numbers are the box's, and the beat has a reason", () => {
	// **two minutes** is `db/cue.rs::CUE_STALE_MS`; the box's own cell holds the
	// same edge (`a_cue_older_than_two_minutes_is_not_a_cue`)
	assert.equal(CUE_STALE_MS, 2 * 60_000)
	assert.match(CUE, /export const CUE_STALE_MS = 2 \* 60_000/)
	// **four seconds** is a person's reading window, not an echo beat: a refusal
	// is a *change*, written and pinged at once, so the strip reads it before the
	// room moves however slow the sampled beat is — and it is half a reel's
	// hold, because a refusal is news, not content
	assert.equal(ERROR_MS, 4_000)
	assert.ok(ERROR_MS < REEL_MS && ERROR_MS > STRIP_MS)
	// …and the closed set is `db/cue.rs::ERRORS`, word for word, with a sentence
	// for each
	assert.deepEqual(Object.keys(ERROR_WORDS).sort(), [...ERRORS].sort())
})

test("a stale cue is judged before any act, and it is answered with the home", () => {
	// the guard is `stale(row)` — the pure rule, never a second spelling of the
	// window in the store
	assert.match(SCREENS, /import \{[^}]*\bstale\b[^}]*\} from "\.\.\/\.\.\/apps\/talebox\/cue\.js"/s)
	assert.match(SCREENS, /if \(stale\(row\)\) \{/)
	// it stands **before** the execute-once guard's own act (the `refused`/pose
	// work) and before `obeyed_at` is marked: a row that is no cue is not an act
	const guard = SCREENS.indexOf("if (stale(row)) {")
	const marked = SCREENS.indexOf("obeyed_at = { at: row.at, from: row.from }")
	assert.ok(guard > 0 && marked > guard, "the staleness rule is judged before the row is obeyed")
	// **nothing is written to the cue row**: no `refuse` and no `put` in the
	// branch, and the branch ends on the home
	const branch = SCREENS.slice(guard, SCREENS.indexOf("// **§7.10's way out", guard))
	assert.doesNotMatch(branch, /refuse\(/, "a stale cue is silence, not a refusal")
	assert.doesNotMatch(branch, /\bput\(/, "the cue row is a hand's; this screen writes none")
	assert.match(branch, /to_home\(\)/, "a waking screen renders its home (§7.5)")
	// …and it is said at `debug`, where a person with a console open can read it
	assert.match(branch, /debug\(/)
})

test("the error is the screen's one writer's, from the closed set, and the room fades home", async () => {
	// the word rides the echo: the stage row's own field, written where the echo
	// is written — never a second writer
	assert.match(SCREENS, /error: stage_error,/)
	assert.match(SCREENS, /^\s*error: stage_error |error: stage_error,$/m)
	// only a word from `cue.js::ERRORS` reaches it (the writer refuses the rest,
	// and so does the box: `db/cue.rs::Stage::parse`)
	assert.match(CUE, /if \(error && ERRORS\.includes\(String\(error\)\)\) row\.error = String\(error\)/)
	// the two sources: a record the box has not got, and the element's refusal
	assert.match(SCREENS, /error: "unknown",/)
	assert.match(SCREENS, /if \(truth\.error\) return failed\(/)
	assert.match(SCREENS, /s\.error\?\.code === "media"/)
	// the beat, and then the home — and the word is *not* cleared by going home
	assert.match(SCREENS, /error_timer = setTimeout\(\(\) => \{[\s\S]*?to_home\(\)[\s\S]*?\}, ERROR_MS\)/)
	// a fresh play/present/load clears it; a stop, a release and a pin leave it
	assert.match(SCREENS, /\["play", "present", "load"\]\.includes\(request\.action\)\) stage_error = ""/)
	assert.doesNotMatch(SCREENS, /stage_error = ""[\s\S]{0,200}(release|pin)/, "a home does not clear the reason")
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
