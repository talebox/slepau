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

import { existsSync, readdirSync, readFileSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { dirname, posix, resolve } from "node:path"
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
	findings.push(...missing_exports())
	return findings
}

/**
 * **The bundler's graph, checked.** Every relative import in the two bundled
 * trees has to land on a file — `node --test` never resolves the module graph,
 * so a moved module used to break `parcel watch` while every cell stayed green
 * (2026-10-26: twice in one merge, `../kurji/stage.js` from `apps/tavla/lib/`
 * and `../../../common/…` from `apps/tavla/MediaBand.svelte`). Comments are
 * blanked first, so a path quoted in prose (`imports.js` explains a lint with
 * one) is not a finding.
 *
 * `[]` is clean. Advisory in the same way as the rest of this file: it prints,
 * and the cell beside it is what makes it fail a suite.
 */
export function unresolved_imports() {
	const findings = []
	const extensions = ["", ".js", ".ts", ".svelte", "/index.js", "/index.ts"]
	for (const [path, raw] of sources()) {
		const src = strip_comments(raw)
		const dir = dirname(fileURLToPath(new URL(path.replace(/^web\//, ""), WEB)))
		const re = /(?:\bfrom\s+|\bimport\(\s*)["']([^"']+)["']/g
		let m
		while ((m = re.exec(src))) {
			const spec = m[1]
			if (!spec.startsWith(".")) continue
			const base = resolve(dir, spec)
			if (!extensions.some((ext) => existsSync(base + ext)))
				findings.push(`${path}: cannot resolve "${spec}"`)
		}
	}
	return findings
}

/**
 * **The names, not just the paths.** `unresolved_imports` above checks that
 * `import { x } from "./y.js"` lands on a *file*; this one checks that `y.js`
 * still *exports* `x`. A deleted export is the same class of break — the
 * bundler cannot link the module, so `parcel watch` dies on the human's live
 * lane while every `node --test` cell stays green (2026-10-26: `zoom.js`
 * dropped `ceiling` and every pixel flow stopped linking at module load).
 * Node's own test run never resolves the graph, so nothing else here sees it.
 *
 * Textual and best-effort, like the rest of this file, and **a blind spot is
 * a skip, never a false error**: a target that says `export * from`, exports
 * a destructured binding (`export const { a } = …`) or that cannot be read
 * answers `null` from `exports_of` and is left alone; only relative imports
 * resolving to a `.js` file are checked (a `.svelte`'s exports are a
 * component shape, a `.ts`'s need a parser). `import type { … }` is not a
 * runtime import and is skipped too. Today's skips, so the next reader knows
 * what the guard is not seeing: `common/utils/utils.js` and
 * `common/utils/gears.js` (they re-export with `export * from`), the islands'
 * `base.js` and chunk's `store.js` (`export const { … } = …`), and every
 * `.svelte`/`.ts` target.
 *
 * `files` is a `{ "web/apps/…/x.js": source }` map for a test fixture; absent,
 * the real tree is walked. `[]` is clean.
 */
export function missing_exports(files = null) {
	const findings = []
	const known = files ? new Map(Object.entries(files)) : null
	const cache = new Map()
	/** A web-relative path's source, or `null` when it is not a file we can read */
	const read = (rel) => {
		if (cache.has(rel)) return cache.get(rel)
		let src = null
		if (known) src = known.get(rel) ?? null
		else {
			const disk = fileURLToPath(new URL(rel.replace(/^web\//, ""), WEB))
			if (existsSync(disk)) src = readFileSync(disk, "utf8")
		}
		cache.set(rel, src)
		return src
	}
	const NAME = String.raw`[A-Za-z_$][\w$]*`
	// `import { a, b as c } from "…"`, a default binding before the braces allowed
	const NAMED = new RegExp(
		String.raw`\bimport\s+(?!type\b)[^;{}'"]*?\{([^}]*)\}\s*from\s*["']([^"']+)["']`,
		"g"
	)
	// A part of `{ a, b as c, type T }` — what it asks the target to export
	const PART = new RegExp(String.raw`^(?:(${NAME})\s+as\s+)?(${NAME})$`)

	for (const [path, raw] of known ?? sources()) {
		const src = strip_comments(raw)
		const dir = posix.dirname(path)
		for (const m of src.matchAll(NAMED)) {
			const spec = m[2]
			if (!spec.startsWith(".")) continue
			const want = posix.normalize(posix.join(dir, spec.split(/[?#]/)[0]))
			if (want.endsWith(".svelte")) continue
			// The target: a `.js` file, by the bare spec or with the extension
			// a bundler would add. Anything else is a blind spot, not a claim.
			let names
			for (const rel of [want, `${want}.js`, `${want}/index.js`]) {
				if (!rel.endsWith(".js")) continue
				const text = read(rel)
				if (text == null) continue
				names = exports_of(text)
				break
			}
			// Unresolvable (the other guard's finding) or a blind spot: no claim
			if (names == null) continue
			const at = src.slice(0, m.index).split("\n").length
			for (const part of m[1].split(",")) {
				const asked = PART.exec(part.trim())
				if (!asked) continue
				const name = asked[1] ?? asked[2]
				if (names.has(name)) continue
				findings.push(
					`${path}:${at}: "${spec}" exports no "${name}" — this import would fail to link`
				)
			}
		}
	}
	return findings
}

/**
 * The names one JS module exports, as far as text can say — a `Set`, or
 * **`null` for "cannot tell"**: the file lists `export * from` (its names
 * live in a file this linter did not follow) or exports a destructured
 * binding whose names are not on the line as written. A caller treats `null`
 * as a skip, never as "exports nothing".
 */
export function exports_of(src) {
	const decl = strip_comments(src)
	if (/\bexport\s*\*\s*(?:as\s+[\w$]+\s*)?from\b/.test(decl)) return null
	if (/\bexport\s+(?:const|let|var)\s*[{\[]/.test(decl)) return null
	const NAME = String.raw`[A-Za-z_$][\w$]*`
	const names = new Set()
	if (/\bexport\s+default\b/.test(decl)) names.add("default")
	const decls = new RegExp(
		String.raw`\bexport\s+(?:(?:async\s+)?function\s*\*?\s*|const\s+|let\s+|var\s+|class\s+|type\s+|interface\s+|enum\s+)(${NAME})`,
		"g"
	)
	for (const m of decl.matchAll(decls)) names.add(m[1])
	const braces = new RegExp(String.raw`\bexport\s*\{([^}]*)\}`, "g")
	for (const m of decl.matchAll(braces))
		for (const part of m[1].split(",")) {
			const asked = new RegExp(String.raw`^(${NAME})(?:\s+as\s+(${NAME}))?$`).exec(part.trim())
			if (asked) names.add(asked[2] ?? asked[1])
		}
	return names
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
	const findings = lint_tree()
	for (const f of findings) console.error(f)
	// Advisory: printed, never fatal. The shell's history seam holds the
	// invariant these lines used to stand in for — see the note at the top.
	process.exit(0)
}
