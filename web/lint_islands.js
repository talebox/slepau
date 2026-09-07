/**
 * The island lint: no island links into another the way that blanks the page.
 *
 * The shell (`apps/talebox/shell.js`) swaps islands in `show()`, which its
 * click delegator calls beside `navigate()`. `routing`'s `<Link>` and a bare
 * `navigate()` call neither — they push the URL and leave the old island
 * mounted, whose router has no route for the new path and renders nothing.
 * The rule (AGENTS.md, "Shell & island navigation"): a cross-island link is
 * a plain `<a href>` built with `app_href`, and that is what this checks —
 *
 *   - no `<Link to>` / `navigate()` whose literal resolves to another island;
 *   - no `navigate(app_href(…))` / `<Link to={app_href(…)}>` at all — `app_href`
 *     builds a real link for an `<a href>`, and the router can't cross on it;
 *   - no literal `href` into another island — `/app/chunk/…` only exists
 *     inside the shell; `app_href("chunk", "/app/…")` holds through either door.
 *
 * Which prefixes are islands comes from `common/stores/registry.js` (read as
 * text, like registry.test.js does — importing it drags `@utils/base` through
 * an alias node can't follow) and `island_prefix` from `common/utils/base.js`,
 * so a new island is guarded the moment it is registered. Only literals are
 * checked — a `to` computed at runtime is the browser half's job, in
 * `common/routing/Link.svelte`, which refuses a cross-island `to` at dev time
 * with the same RULE. Comments are blanked first: a crossing left commented
 * out (chunk's Drawer) is not a live one.
 *
 * Run over the tree by `build web` (so `agent web`, `build node` and a release
 * refuse first) and by `yarn test` (lint_islands.test.js): `node
 * web/lint_islands.js` prints one `file:line: what — rule` per finding and
 * exits 1, or prints nothing.
 */

import { readdirSync, readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { resolve } from "node:path"
import { island_prefix } from "./common/utils/base.js"

const WEB = new URL("./", import.meta.url)

/** The one sentence a crossing is refused with, here and in Link.svelte. */
export const RULE =
	"Cross islands with a plain <a href={app_href(…)}>: <Link> and navigate() only move the URL and leave this island mounted — a blank page."

/** `[{name, prefix}]` for every island the registry lists, longest prefix first. */
export const ISLANDS = (() => {
	const registry = readFileSync(new URL("common/stores/registry.js", WEB), "utf8")
	const names = [...registry.matchAll(/prefix:\s*island_prefix\("(\w+)"\)/g)].map((m) => m[1])
	return names
		.map((name) => ({ name, prefix: island_prefix(name) }))
		.sort((a, b) => b.prefix.length - a.prefix.length)
})()

/** The island whose route space holds `path` — strictly, never a fallback. */
export function island_of(path) {
	const p = path.split(/[?#]/)[0]
	return ISLANDS.find((i) => p === i.prefix || p.startsWith(i.prefix + "/")) ?? null
}

/** Comments blanked to the newlines they held, so lines still count. */
export function strip_comments(src) {
	const blank = (m) => m.replace(/[^\n]/g, "")
	return src
		.replace(/<!--[\s\S]*?-->/g, blank)
		.replace(/\/\*[\s\S]*?\*\//g, blank)
		.replace(/^[ \t]*\/\/[^\n]*/gm, blank)
}

// A literal target: "…", '…', {"…"}, {'…'}, {`…`} — or app_href(, which is a
// crossing by construction. Groups: 1-5 the literal, 6 the app_href marker.
const LITERAL = String.raw`"([^"]*)"|'([^']*)'|\{\s*(?:"([^"]*)"|'([^']*)'|` + "`([^`]*)`" + String.raw`|(app_href)\s*\()`
const LINK = new RegExp(String.raw`<Link\b[^>]*?\bto=(?:` + LITERAL + ")", "g")
const NAVIGATE = new RegExp(
	String.raw`\bnavigate\(\s*(?:"([^"]*)"|'([^']*)'|` + "`([^`]*)`" + String.raw`|(app_href)\s*\()`,
	"g"
)
const HREF = new RegExp(String.raw`\bhref=(?:"([^"]*)"|'([^']*)'|\{\s*(?:"([^"]*)"|'([^']*)'|` + "`([^`]*)`))", "g")

/** The literal head of a match's target: a template keeps what precedes its first `${`. */
const head = (groups) => {
	const lit = groups.find((g) => g != null)
	return lit == null ? null : lit.split("${")[0]
}

/** Where a file stands: its island's name, or a sentence for a place with none. */
function home_of(path) {
	const m = path.match(/(?:^|\/)(apps|common)\/([^/]+)/)
	if (!m || m[1] === "common") return { name: null, says: "a shared component" }
	const island = ISLANDS.find((i) => i.name === m[2])
	return island ? { name: island.name, says: island.name } : { name: null, says: `${m[2]}, which is no island` }
}

/** Every crossing in one source, as `path:line: what — rule` lines. */
export function lint_source(path, source) {
	const src = strip_comments(source)
	const home = home_of(path)
	const line_at = (i) => src.slice(0, i).split("\n").length
	const findings = []
	const crossing = (lit) => {
		const there = lit?.startsWith("/") ? island_of(lit) : null
		return there && there.name !== home.name ? there : null
	}
	const fix = (there, lit) =>
		`app_href("${there.name}", "/app${lit.split(/[?#]/)[0].slice(there.prefix.length)}")`

	for (const m of src.matchAll(LINK)) {
		const at = line_at(m.index + m[0].lastIndexOf("to="))
		if (m[6]) findings.push(`${path}:${at}: <Link to={app_href(…)}> — ${RULE}`)
		else {
			const lit = head(m.slice(1, 6))
			const there = crossing(lit)
			if (there)
				findings.push(
					`${path}:${at}: <Link to="${lit}"> reaches ${there.name} from ${home.says} — ${RULE}`
				)
		}
	}
	for (const m of src.matchAll(NAVIGATE)) {
		const at = line_at(m.index)
		if (m[4]) findings.push(`${path}:${at}: navigate(app_href(…)) — ${RULE}`)
		else {
			const lit = head(m.slice(1, 4))
			const there = crossing(lit)
			if (there)
				findings.push(
					`${path}:${at}: navigate("${lit}") reaches ${there.name} from ${home.says} — ${RULE}`
				)
		}
	}
	for (const m of src.matchAll(HREF)) {
		const lit = head(m.slice(1, 6))
		const there = crossing(lit)
		if (there)
			findings.push(
				`${path}:${line_at(m.index)}: href="${lit}" reaches ${there.name} from ${home.says} — ` +
					`write ${fix(there, lit)}: a literal island path only exists inside the shell, app_href holds through either door.`
			)
	}
	return findings.sort((a, b) => Number(a.split(":")[1]) - Number(b.split(":")[1]))
}

/** Every source under web/apps and web/common that a bundle could hold. */
function* sources(dir = WEB, rel = "web/") {
	for (const e of readdirSync(dir, { withFileTypes: true })) {
		const path = `${rel}${e.name}`
		// Only the two trees Parcel bundles; this file, the generated optics
		// and the tests never reach a page.
		if (rel === "web/" && e.name !== "apps" && e.name !== "common") continue
		if (e.isDirectory()) {
			if (path === "web/common/optics/gen") continue
			yield* sources(new URL(`${e.name}/`, dir), `${path}/`)
		} else if (/\.(svelte|js|ts)$/.test(e.name) && !e.name.endsWith(".test.js")) {
			yield [path, readFileSync(new URL(e.name, dir), "utf8")]
		}
	}
}

/** The whole tree's findings — `[]` is clean. */
export function lint_tree() {
	const findings = []
	for (const [path, src] of sources()) findings.push(...lint_source(path, src))
	return findings
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const findings = lint_tree()
	for (const f of findings) console.error(f)
	process.exit(findings.length ? 1 : 0)
}
