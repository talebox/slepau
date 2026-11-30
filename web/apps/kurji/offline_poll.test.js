/**
 * **Offline is not a cadence** (`docs/offline.md`): the islands' polls.
 *
 * The owner's logcat, airplane mode on `/app/kurji`: every ~2 s one whole
 * pull (`/kurji/marks`, `/kurji/ingest/runs`, `/kurji/facts/mine`) and one
 * view read, each answered by the core's own `503 Offline`, each logged as
 * `E/Talebox: snapshot "503 …"` — for ever. Two things were wrong: the poll
 * kept the online beat while the box was away, and it raised an error the
 * person must see for a standing state the machine's hue already says.
 *
 * The clock itself is `backoff.test.js`'s; this file holds the wiring — read
 * as text, like `offline.test.js`, because the store reaches Svelte and the
 * shell's aliases at module scope.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { compile } from "svelte/compiler"

const read = (name) => readFileSync(new URL(`./${name}`, import.meta.url), "utf8")

const store = read("store.js")
/** One function's body: from its `export` to the doc comment that follows. */
const body = (src, from, to) => {
	const at = src.indexOf(from)
	assert.ok(at >= 0, `${from} is where we think it is`)
	const end = src.indexOf(to, at)
	assert.ok(end > at, `${to} closes it`)
	return src.slice(at, end)
}
const pull = body(store, "export async function pull_snapshot", "/** The mounting room's move")

test("an automatic ask waits out the no-box clock; a person's never does", () => {
	assert.match(
		store,
		/import \{ make_no_box \} from "\.\.\/\.\.\/common\/utils\/backoff\.js"/,
		"the clock is the pure module's",
	)
	assert.match(store, /const no_box = make_no_box\(\)/)
	assert.match(
		pull,
		/if \(by === "auto" && !no_box\.allowed\(\)\) return/,
		"the poll stands down while the clock says so",
	)
	assert.match(pull, /export async function pull_snapshot\(\{ by = "auto" \} = \{\}\)/)
})

test("a poll that found no box logs nothing, and steps the clock", () => {
	assert.match(pull, /const absent = is_offline\(err\)/, "the core's own 503, by its one marker")
	assert.match(
		pull,
		/if \(absent\) note_no_box\(\)\s*\n\s*else console\.error\("snapshot", err\)/,
		"no snapshot error for a box that isn't there; a real refusal still says why",
	)
	assert.match(pull, /note_answer\(\)\s*\n\t\} catch/, "a landed pull is the clock's reset")
	// …and a narrow read landing while the library is still owed is a box
	// answering: the pull goes now, not on the next ping.
	assert.match(
		store,
		/if \(pull_wanted && !get\(snap\$\)\) pull_snapshot\(\)/,
	)
})

test("a poll that has fallen back still owns its next round", () => {
	// A ping-driven poll would stop dead the moment the wire stopped pinging:
	// the refusal itself owes the next ask, at the grown wait.
	assert.match(
		store,
		/no_box_timer = setTimeout\(\(\) => \{\s*\n\s*no_box_timer = undefined\s*\n\s*if \(pull_wanted\) pull_snapshot\(\)/,
	)
	assert.match(store, /const wait = no_box\.refused\(\)/)
	// One step per round: the pull, the view read and the run ask of one
	// offline breath are one answer, so the ladder keeps its 2 s step.
	assert.match(store, /if \(!no_box\.allowed\(\)\) return\s*\n\tconst wait = no_box\.refused\(\)/)
})

test("the coalesced asks ride the clock too", () => {
	assert.match(store, /if \(pull_wanted && no_box\.allowed\(\)\)\s*\n\s*refresh_facts\(\)/)
	assert.match(store, /if \(pull_wanted && no_box\.allowed\(\)\)\s*\n\s*refresh_runs\(\)/)
})

test("anything answering again is the fast cadence, at once", () => {
	assert.match(store, /on_open\(\) \{\s*\n\s*super\.on_open\(\)\s*\n\s*note_answer\(\)/, "a socket opening")
	assert.match(store, /const back = \(\) => \{[\s\S]*?note_answer\(\)[\s\S]*?db\.wake\(\)/)
	assert.match(store, /on_resume\(back\)/, "the page coming back")
	assert.match(store, /on_wire_back\(back\)/, "the shell's wire coming back")
	assert.match(store, /if \(was_offline && pull_wanted\) pull_snapshot\(\)/, "and a backed-off pull asks now")
})

test("a person's own refresh is not the clock's to hold back", () => {
	for (const page of ["Room.svelte", "Views.svelte"]) {
		const src = read(page)
		assert.match(
			src,
			/pull_snapshot\(\{ by: "person" \}\)/,
			`${page}: the Try again button asks as the person`,
		)
		assert.doesNotThrow(() => compile(src, { generate: "dom", filename: `./${page}` }))
	}
	// …and a view read that lands is a box answering, so the room resets the
	// clock the moment its own read comes back.
	const room = read("Room.svelte")
	assert.match(room, /note_answer,\s*\n\t\tnote_no_box,\s*\n\t\tauto_read,\s*\n\t\} from "\.\/store"/)
	assert.match(room, /note_answer\(\);\s*\n\t\t\/\/ The question on hand/)
})

test("a view read at the online beat is the clock's, a person's is not", () => {
	const room = read("Room.svelte")
	assert.match(store, /export const auto_read = \(\) => no_box\.allowed\(\)/)
	assert.match(room, /async function load_view\(view_id, \{ by = "auto" \} = \{\}\)/)
	assert.match(room, /if \(by === "auto" && !auto_read\(\)\) \{\s*\n\s*load_offline = true;/)
	// The person's own read of a view says what it finds, box or not.
	assert.match(room, /load_view\(route_id, \{ by: "person" \}\)/)
	// …and a failed one is what puts the clock out (`note_no_box`), so a
	// re-mount waits with the poll rather than asking again at 2 s.
	assert.match(room, /note_no_box\(\);\s*\n\t\t\t\} else load_refused/)
	// A pull that lands again is a box answering: the sentence stops standing
	// and the record is read once more — one shot per landing, never a loop.
	assert.match(
		room,
		/\$: if \(load_offline && route_id && \$pull\$\.state === "ready" && asked_after !== \$pull\$\)/,
	)
	assert.match(room, /asked_after = \$pull\$;\s*\n\s*load_view\(route_id\);/)
})

test("the poll is the island's own, and dies with it", () => {
	assert.match(store, /export const stop_asks = \(\) => \{/)
	assert.match(read("Index.svelte"), /stop_asks\(\);\s*\n\t\}\);/)
})

test("chunk's mark is a write, and it keeps no clock of its own", () => {
	const read_js = read("../chunk/read.js")
	// **No clock of its own**: the debounce lives in the shared machine and this
	// file only re-exports the beat, so chunk and tavla cannot keep two.
	assert.match(read_js, /export \{ in_front, MARK_DELAY \} from "[./]*\/?common\/stores\/read\.js"/)
	assert.doesNotMatch(read_js, /MARK_DELAY\s*=\s*\d/)
	assert.doesNotMatch(read_js, /setInterval/)
	// Its failure is silent — the read waits, nothing is said about a box — and
	// the retry lives in the shared machine, not here: a failed mark keeps its
	// place unless something newer is held, and a stopped page keeps nothing.
	assert.doesNotMatch(read_js, /\.catch\(/)
	const machine = read("../../common/stores/read.js")
	assert.match(machine, /\.catch\(\(\) => \{[\s\S]*?held\.set\(key, value\)/)
	assert.match(machine, /if \(!stopped && !held\.has\(key\)\) held\.set\(key, value\)/)
})
