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

const src = readFileSync(new URL("./Home.svelte", import.meta.url), "utf8")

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

test("home still compiles clean", () => {
	const { warnings } = compile(src, { generate: "dom", filename: "./Home.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => `${w.code}: ${w.message}`).join("; "),
	)
})
