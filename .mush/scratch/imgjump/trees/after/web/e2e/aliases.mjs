/**
 * The Parcel alias table, for Node (docs/app_testing.md, lane 2).
 *
 * `web/package.json`'s "alias" is how every bundle spells `@stores/…`,
 * `@utils/…` and the rest; `node --test` has no such table, so
 * `node --import ./web/e2e/aliases.mjs` registers one. A lane that loads
 * real modules (`webview.test.js`) gets them; the unit-test convention —
 * dependency-free modules, no resolution tricks — does not change.
 *
 * Two things besides the table, because Parcel does them and Node doesn't:
 * a project-root specifier (`/common/utils/utils`) is rooted at `web/`,
 * and an extensionless import (`./network`, from `utils.js`) gains an
 * extension from the path alone — `.ts`, then `.js`, then `.mjs`.
 *
 * And one shim: `svelte/store` is a real module whose TypeScript surface
 * includes types (`Writable`), and `notifications.ts` imports one in a
 * value position — exactly as written, Node's type stripping keeps it,
 * and the runtime has no such export to link. The shim re-exports the
 * real store unchanged and adds only the type name, as nothing.
 */
import { registerHooks } from "node:module"
import { statSync } from "node:fs"
import { dirname, resolve as resolve_path } from "node:path"
import { fileURLToPath, pathToFileURL } from "node:url"

const WEB = fileURLToPath(new URL("..", import.meta.url))

/** `web/package.json`'s `alias`, `$1` and all */
const ALIASES = {
	"@stores/": "common/stores/",
	"@utils/": "common/utils/",
	"@comps/": "common/comps/",
	"@pages/": "common/pages/",
	"@styles/": "common/optics/styles/",
	"@optics/": "common/optics/",
	"@deps/": "deps/",
}

/** Parcel's exact alias, no glob */
const EXACT = { routing: "common/routing" }

/** The extensions Node, unlike Parcel, insists on */
const EXTENSIONS = [".ts", ".js", ".mjs"]

const is_file = (path) => {
	try {
		return statSync(path).isFile()
	} catch {
		return false
	}
}

/** `path`, `path.<ext>`, or `path/index.<ext>` — whichever is a real file */
const first_file = (path) => {
	for (const candidate of [
		path,
		...EXTENSIONS.map((ext) => path + ext),
		...EXTENSIONS.map((ext) => path + "/index" + ext),
	])
		if (is_file(candidate)) return candidate
	return undefined
}

// The real store, resolved before any hook is in place, so the shim's own
// `export *` has somewhere to land
const REAL_STORE = import.meta.resolve("svelte/store")
const SHIM = new URL("./svelte_store_shim.mjs", import.meta.url)

registerHooks({
	resolve(specifier, context, next) {
		if (specifier === "svelte/store")
			return {
				url: context.parentURL === SHIM.href ? REAL_STORE : SHIM.href,
				shortCircuit: true,
			}
		let path
		if (specifier.startsWith("/")) path = resolve_path(WEB, "." + specifier)
		else if (specifier.startsWith(".") && context.parentURL)
			path = resolve_path(
				dirname(fileURLToPath(context.parentURL)),
				specifier
			)
		else {
			const alias = Object.keys(ALIASES).find((a) => specifier.startsWith(a))
			if (alias)
				path = resolve_path(WEB, ALIASES[alias] + specifier.slice(alias.length))
			else if (EXACT[specifier]) path = resolve_path(WEB, EXACT[specifier])
		}
		if (path) {
			const file = first_file(path)
			if (file) return { url: pathToFileURL(file).href, shortCircuit: true }
		}
		return next(specifier, context)
	},
	load(url, context, next) {
		if (url === SHIM.href)
			return {
				format: "module",
				// `Writable` is the one name a value import needs and the
				// runtime never had; nothing reads the binding.
				source: 'export * from "svelte/store"\nexport const Writable = undefined\n',
				shortCircuit: true,
			}
		return next(url, context)
	},
})
