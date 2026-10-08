/**
 * The island lint — **advisory**: no island links into another by a spelling
 * that only works in one door.
 *
 * It used to guard a blank page. The shell swapped islands in `show()`, which
 * only its click delegator called, so a `<Link>` or a bare `navigate()` pushed
 * the URL and left the old island mounted with no route for it — nothing
 * rendered until a reload. That is gone: the shell subscribes to one history
 * seam (`apps/talebox/shell.js`, "The history seam") and swaps there, so
 * `navigate()` anywhere *is* a swap, including the `to`s no regex can see.
 *
 * What is left is real but smaller, and it is about *doors*, not the shell:
 *
 *   - a literal `href`/`to` into another island — `/app/chunk/…` is a path
 *     that only exists inside the shell, and on chunk's own door it is a 404;
 *     `app_href("chunk", "/app/…")` is the one spelling that holds in both;
 *   - `navigate(app_href(…))` / `<Link to={app_href(…)}>` — outside the shell
 *     `app_href` returns another app's door (often another origin), which is a
 *     page load and not something a router can push;
 *   - and, inside the shell, an `<a href>` is still the better shape than a
 *     router link: it keeps middle-click, new-tab and "copy link address".
 *
 * None of that is a page that blanks, so none of it stops a build. This
 * prints and exits 0; `build web` and `yarn test` report the lines and carry
 * on. (`git log --` this file for the version that exited 1.)
 *
 * Which prefixes are islands comes from `common/stores/registry.js` (read as
 * text, like registry.test.js does — importing it drags `@utils/base` through
 * an alias node can't follow) and `island_prefix` from `common/utils/base.js`,
 * so a new island is noticed the moment it is registered. Only literals are
 * checked — a `to` computed at runtime is the browser half's job, in
 * `common/routing/Link.svelte`, which says the same RULE at dev time and then
 * navigates anyway. Comments are blanked first: a crossing left commented out
 * (chunk's Drawer) is not a live one.
 */

import { readdirSync, readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { resolve } from "node:path"
import { island_prefix } from "./common/utils/base.js"

const WEB = new URL("./", import.meta.url)

/** The one sentence a crossing is advised with, here and in Link.svelte. */
export const RULE =
	"Cross islands with a plain <a href={app_href(…)}>: it is the only spelling that holds through either door, and it keeps middle-click and new-tab."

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
	// Advisory: printed, never fatal. The shell's history seam holds the
	// invariant these lines used to stand in for — see the note at the top.
	process.exit(0)
}
