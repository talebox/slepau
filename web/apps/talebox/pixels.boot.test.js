/**
 * **The pixel lane's one boot** — a cheap source cell for an untested lane.
 *
 * `web/e2e/pixels/*.mjs` are walks, not units: nothing in `npm test` runs them,
 * so a refactor that leaves a second copy of "boot a page as a device" (or of
 * the lane's poll, `wait_for`) or breaks an export out of `pair.mjs` would only
 * show up forty minutes into a lane that needs a box and a browser. The walks'
 * own sources are the seam this tree already reads for that (`vidni.contract.test.js`,
 * `tavla/voices.test.js`), so this asks the lane directory, not a list of names:
 * every `.mjs` in it, and the boot's spellings must live in `pair.mjs` only —
 * the poll's in `cdp.mjs`, where the page plumbing is.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync, readdirSync } from "node:fs"
import { dirname, join } from "node:path"
import { fileURLToPath } from "node:url"
import { strip_comments } from "../../lint_islands.js"

const here = dirname(fileURLToPath(import.meta.url))
const lane = join(here, "../../e2e/pixels")
const files = readdirSync(lane).filter((f) => f.endsWith(".mjs"))
/** Each walk, comments blanked — prose may name a spelling without carrying it. */
const sources = new Map(files.map((f) => [f, strip_comments(readFileSync(join(lane, f), "utf8"))]))
const code = (f) => sources.get(f) ?? ""

test("the lane's boot is defined once, in pair.mjs", () => {
	assert.ok(sources.size >= 10, `the lane read as ${sources.size} files`)
	const pair = code("pair.mjs")
	assert.match(pair, /export async function be\(/, "pair.mjs no longer exports `be`")
	assert.match(pair, /export async function be_virtual\(/, "pair.mjs no longer exports `be_virtual`")
	for (const f of sources.keys()) {
		if (f === "pair.mjs") continue
		// the virtual flavour: the `getItem` override that writes nothing
		assert.ok(
			!code(f).includes("Storage.prototype.getItem"),
			`${f} carries its own \`getItem\` boot — import \`be_virtual\` from ./pair.mjs`
		)
		// and no fifth spelling under another name
		assert.doesNotMatch(
			code(f),
			/(?:async\s+)?function\s+be(_virtual)?\s*\(|const\s+boot_as\s*=/,
			`${f} defines its own boot helper — import it from ./pair.mjs`
		)
	}
})

test("every walk that boots a page takes it from pair.mjs", () => {
	// derived: whoever calls one of the two flavours names them in an import
	for (const [f, src] of sources) {
		if (f === "pair.mjs") continue
		const calls = [...src.matchAll(/(?<![\w.])(be_virtual|be)\(/g)].map((m) => m[1])
		if (!calls.length) continue
		const imported = /import\s*\{([^}]*)\}\s*from\s*"\.\/pair\.mjs"/.exec(src)?.[1] ?? ""
		for (const name of new Set(calls))
			assert.ok(
				new RegExp(`(?:^|[\\s,])${name}(?:[\\s,]|$)`).test(imported),
				`${f} calls \`${name}\` without importing it from ./pair.mjs`
			)
	}
})

/** Nine walks grew a copy of the poll before it lived in one place: the body
 *  that reads the page's console errors on a timeout is what makes a red lane
 *  diagnosable, and a copy that drifts quietly loses it. Comments are blanked,
 *  so prose may still name it. */
test("the lane's poll is defined once, in cdp.mjs", () => {
	const cdp = code("cdp.mjs")
	assert.match(cdp, /export async function wait_for\(/, "cdp.mjs no longer exports `wait_for`")
	// a declaration in either spelling — not a call, and not `wait_for_sweep`
	const DEFINES = /(?:async\s+)?function\s+wait_for\s*\(|const\s+wait_for\s*=/
	const defines = [...sources].filter(([, src]) => DEFINES.test(src)).map(([f]) => f)
	assert.deepEqual(defines, ["cdp.mjs"], `\`wait_for\` is defined in ${defines.join(", ")}`)
	// and every walk that polls takes it from there. `wait_for_sweep` (seed.mjs)
	// and `wait_for_cell` (zoom.mjs) are other helpers; `page.waitFor` is the
	// CDP call underneath.
	for (const [f, src] of sources) {
		if (f === "cdp.mjs" || !/(?<![\w$])wait_for\(/.test(src)) continue
		const imported = /import\s*\{([^}]*)\}\s*from\s*"\.\/cdp\.mjs"/.exec(src)?.[1] ?? ""
		assert.ok(
			/(?:^|[\s,])wait_for(?:[\s,]|$)/.test(imported),
			`${f} calls \`wait_for\` without importing it from ./cdp.mjs`
		)
	}
})
