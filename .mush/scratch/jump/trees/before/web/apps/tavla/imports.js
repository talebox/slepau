/**
 * **The bare-name lint** — a split module that reads a name it never imported.
 *
 * Twice in one day the island booted dead on this class: `store/effort.js`
 * read `current_id` bare (`ReferenceError` at island init, fixed in
 * `12d1ab7a`), and `App.svelte` called `chosen`/`selection_acts`/`key_of`/
 * `toggle`/`leave` with no `lib/selection.js` import at all (`ReferenceError`
 * on the first `Select messages…` click). Neither gate could see it: Svelte
 * compiles a free lowercase identifier as a *global*, and `node --test` never
 * runs a page — so the compiler is happy and the module never loads.
 *
 * So the rule is spelled here, over the split's own files: **a free identifier
 * that another first-party module exports must be imported in the file that
 * reads it.** The consumers are the split's modules (`apps/tavla/*.svelte`,
 * `lib/*.js`, `store.js`, `store/*.js`); the exports come from `lib/*.js`,
 * `store.js`, `store/*.js` and everything under `common/`. Cheap on purpose —
 * files and a set of exports, no Svelte compile of the app, no browser.
 *
 * The sources are read as text, which is why the scan is a *lexer* first:
 * comments, strings and regex literals are blanked before a name is looked
 * for, so a doc comment naming `lib/acts.js::acts_of(msg, …)` is not a use
 * (the trap a comment-stripping-only pass falls into). A `.svelte` file is
 * read as one code image — the scripts' JavaScript and the expressions inside
 * the markup's `{…}` — with tags, text, `<style>` and `<!-- -->` blanked, so
 * `class:notch-clear`, a prop passed as `busy={…}` and `1.5s ease` stay out
 * of it. What a file already owns — its imports, its declarations, props,
 * parameters, `catch` bindings, destructured names, `{#each … as …}` locals
 * and `$`-prefixed store reads — is no finding.
 *
 * `imports.test.js` is the pin: the fixtures and the real tree.
 */

import { readdirSync, readFileSync } from "node:fs"
import { join } from "node:path"
import { fileURLToPath } from "node:url"

/** Same length as `s`, everything blank but the newlines: line numbers stay. */
const blank_of = (s) => s.replace(/[^\n]/g, " ")

/** The index of the `}` matching the `{` at `at` (strings skipped). */
function matching_brace(code, at) {
	let depth = 0
	for (let i = at; i < code.length; i++) {
		const c = code[i]
		if (c === '"' || c === "'" || c === "`") {
			i += 1
			while (i < code.length && code[i] !== c) {
				if (code[i] === "\\") i++
				i++
			}
			continue
		}
		if (c === "{") depth++
		else if (c === "}" && --depth === 0) return i
	}
	return code.length
}

/** The index of the `)` matching the `(` at `at` (strings skipped). */
function matching_paren(code, at) {
	let depth = 0
	for (let i = at; i < code.length; i++) {
		const c = code[i]
		if (c === '"' || c === "'" || c === "`") {
			i += 1
			while (i < code.length && code[i] !== c) {
				if (code[i] === "\\") i++
				i++
			}
			continue
		}
		if (c === "(") depth++
		else if (c === ")" && --depth === 0) return i
	}
	return code.length
}

/**
 * JavaScript as a code image: same length, same newlines, but every comment,
 * string and regex literal is blank. The expressions inside a template
 * literal's `${…}` stay — they are code.
 */
export function strip(code) {
	let out = ""
	let i = 0
	const n = code.length
	while (i < n) {
		const c = code[i]
		if (c === "/" && code[i + 1] === "/") {
			const start = i
			while (i < n && code[i] !== "\n") i++
			out += blank_of(code.slice(start, i))
			continue
		}
		if (c === "/" && code[i + 1] === "*") {
			const start = i
			i += 2
			while (i < n && !(code[i] === "*" && code[i + 1] === "/")) i++
			i += 2
			out += blank_of(code.slice(start, i))
			continue
		}
		if (c === '"' || c === "'") {
			const start = i
			i++
			while (i < n && code[i] !== c) {
				if (code[i] === "\\") i++
				i++
			}
			i++
			out += blank_of(code.slice(start, i))
			continue
		}
		if (c === "`") {
			i++
			out += " "
			while (i < n && code[i] !== "`") {
				if (code[i] === "\\") {
					out += "  "
					i += 2
					continue
				}
				if (code[i] === "$" && code[i + 1] === "{") {
					const end = matching_brace(code, i + 1)
					out += "  " + strip(code.slice(i + 2, end)) + " "
					i = end + 1
					continue
				}
				out += code[i] === "\n" ? "\n" : " "
				i++
			}
			if (i < n) {
				out += " "
				i++
			}
			continue
		}
		if (c === "/") {
			// a regex literal or a division: the character before says which
			let j = out.length - 1
			while (j >= 0 && /\s/.test(out[j])) j--
			const before = j < 0 ? "" : out[j]
			if (before === "" || "(,=:[!&|?{};+-*%^~<>".includes(before)) {
				const start = i
				i++
				let cls = false
				while (i < n && (cls || code[i] !== "/")) {
					if (code[i] === "\\") i++
					else if (code[i] === "[") cls = true
					else if (code[i] === "]") cls = false
					else if (code[i] === "\n") break
					i++
				}
				i++
				out += blank_of(code.slice(start, i))
				continue
			}
		}
		out += c
		i++
	}
	return out
}

/**
 * A `.svelte` source as one code image: the scripts' JavaScript and the
 * expressions inside the markup's `{…}`; tags, text, `<style>` bodies and
 * `<!-- -->` comments are blank. Same length, same newlines.
 */
export function svelte_image(source) {
	const out = Array.from(blank_of(source))
	const cut = (from, to) => {
		for (let k = from; k < to && k < out.length; k++) if (out[k] !== "\n") out[k] = " "
	}
	const put = (from, text) => {
		for (let k = 0; k < text.length && from + k < out.length; k++) out[from + k] = text[k]
	}
	// never code: styles, comments, and the script tags' own markup
	const cuts = []
	for (const m of source.matchAll(/<style[^>]*>[\s\S]*?<\/style>/g)) cuts.push([m.index, m.index + m[0].length])
	for (const m of source.matchAll(/<!--[\s\S]*?-->/g)) cuts.push([m.index, m.index + m[0].length])
	for (const m of source.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/g))
		cuts.push([m.index, m.index + m[0].indexOf(">") + 1], [m.index + m[0].lastIndexOf("<"), m.index + m[0].length])
	for (const [a, b] of cuts) cut(a, b)
	// the scripts' JavaScript
	const scripts = []
	for (const m of source.matchAll(/<script[^>]*>([\s\S]*?)<\/script>/g)) {
		const from = m.index + m[0].indexOf(">") + 1
		scripts.push([from, from + m[1].length])
		put(from, strip(m[1]))
	}
	// `let:` bindings are the tag's, but they are names the markup holds
	for (const m of source.matchAll(/\blet:([A-Za-z_$][\w$]*)/g)) put(m.index + 4, m[1])
	// the markup's `{…}` expressions, and only them
	const inside = (k, list) => list.some(([a, b]) => k >= a && k < b)
	for (let k = 0; k < source.length; k++) {
		if (inside(k, scripts) || inside(k, cuts)) continue
		if (source[k] !== "{") continue
		const end = matching_brace(source, k)
		// a block sigil is no code: `{#each …}`, `{:else}`, `{/if}`, `{@html …}`
		put(k + 1, strip(source.slice(k + 1, end).replace(/^[#/:@]/, " ")))
		k = end
	}
	return out.join("")
}

/** The names a module exports, as the split names them: declarations and the
 *  re-export lists (a facade's, and `export { x } from "./y.js"`). */
export function exports_of(image) {
	const names = []
	for (const m of image.matchAll(/^export\s+(?:async\s+)?(?:const|let|var|function|class)\s+([A-Za-z_$][\w$]*)/gm))
		names.push(m[1])
	for (const m of image.matchAll(/export\s*\{([^}]*)\}/g))
		for (const part of m[1].split(",")) {
			const bits = part.trim().split(/\s+as\s+/)
			const exported = bits[bits.length - 1].trim()
			if (/^[A-Za-z_$][\w$]*$/.test(exported)) names.push(exported)
		}
	return names
}

const KEYWORDS = new Set(
	`if else for while do switch case break continue return function class const let var new delete typeof instanceof in of void this super try catch finally throw yield await async import export from default as extends static get set true false null undefined NaN Infinity with debugger each then`.split(
		" ",
	),
)
const CONTROL = new Set(
	`if for while switch catch return typeof new in of case do else await delete void yield instanceof`.split(" "),
)
const is_id = (s) => /^[A-Za-z_$][\w$]*$/.test(s)
const names_in = (s) => (s.match(/[A-Za-z_$][\w$]*/g) || []).filter((n) => !KEYWORDS.has(n))

/** The names a module already has, so reading one is no finding: its imports,
 *  its declarations (props among them), parameters, `catch` bindings,
 *  destructured names, `$:` assignments and `{#each … as …}` locals. */
export function bound_names(image) {
	const own = new Set()
	// imports: the specifier is blank, the clause is code
	for (const m of image.matchAll(/\bimport\s+([^;]*?)\s+from(?![A-Za-z_$])/g)) {
		const clause = m[1]
		const ns = clause.match(/\*\s*as\s+([A-Za-z_$][\w$]*)/)
		if (ns) own.add(ns[1])
		const braces = clause.match(/\{([^}]*)\}/)
		if (braces)
			for (const p of braces[1].split(",")) {
				const bits = p.trim().split(/\s+as\s+/)
				const local = (bits.length > 1 ? bits[1] : bits[0]).trim()
				if (is_id(local)) own.add(local)
			}
		for (const p of clause.replace(/\{[^}]*\}/, "").split("*")[0].split(",")) {
			const t = p.trim()
			if (is_id(t)) own.add(t)
		}
	}
	// a re-export list binds both sides (`export { x } from "./y.js"`)
	for (const m of image.matchAll(/export\s*\{([^}]*)\}/g))
		for (const p of m[1].split(","))
			for (const t of p.trim().split(/\s+as\s+/)) if (is_id(t.trim())) own.add(t.trim())
	// declarations, destructuring included
	for (const m of image.matchAll(/\b(?:const|let|var|class|function)\s+([A-Za-z_$][\w$]*)/g)) own.add(m[1])
	for (const m of image.matchAll(/\b(?:const|let|var)\s*([{[][\s\S]*?[}\]])\s*=/g))
		for (const n of names_in(m[1])) own.add(n)
	// parameters: a `(…)` that opens a body or an arrow
	for (let i = 0; i < image.length; i++) {
		if (image[i] !== "(") continue
		const end = matching_paren(image, i)
		let j = end + 1
		while (/\s/.test(image[j] ?? "")) j++
		const arrow = image[j] === "=" && image[j + 1] === ">"
		if (!arrow && image[j] !== "{") {
			i = end
			continue
		}
		let p = i - 1
		while (p >= 0 && /\s/.test(image[p])) p--
		const before = image[p] ?? ""
		const word = /[A-Za-z_$]/.test(before) ? (image.slice(0, p + 1).match(/[A-Za-z_$][\w$]*$/)?.[0] ?? "") : ""
		if (before === "." || CONTROL.has(word)) {
			i = end
			continue
		}
		for (const n of names_in(image.slice(i + 1, end))) own.add(n)
		i = end
	}
	// catch bindings
	for (const m of image.matchAll(/catch\s*\(([^)]*)\)/g)) for (const n of names_in(m[1])) own.add(n)
	// svelte: `$: name =`, `{#each … as name, i}` and an awaited `then name`
	for (const m of image.matchAll(/\$:\s*([A-Za-z_$][\w$]*)\s*=/g)) own.add(m[1])
	for (const m of image.matchAll(/\beach\b[^\n{]*?\bas\s+([A-Za-z_$][\w$]*)(?:\s*,\s*([A-Za-z_$][\w$]*))?/g)) {
		own.add(m[1])
		if (m[2]) own.add(m[2])
	}
	for (const m of image.matchAll(/\bthen\s+([A-Za-z_$][\w$]*)/g)) own.add(m[1])
	return own
}

/** The finding rows for one module: each free name that another first-party
 *  module exports, once, at the line it is first read. */
export function bare_names(path, source, exports) {
	const image = path.endsWith(".svelte") ? svelte_image(source) : strip(source)
	const own = bound_names(image)
	// the tokens of an import clause or a re-export list are bindings, not reads
	const bindings = []
	for (const m of image.matchAll(/\bimport\s[^;]*?\bfrom(?![A-Za-z_$])/g)) bindings.push([m.index, m.index + m[0].length])
	for (const m of image.matchAll(/export\s*\{[^}]*\}/g)) bindings.push([m.index, m.index + m[0].length])
	const found = new Map()
	for (const m of image.matchAll(/(\$?)([A-Za-z_$][\w$]*)/g)) {
		const name = m[2]
		const start = m.index
		if (m[1] === "$") continue
		if (image[start - 1] === ".") continue
		if (bindings.some(([a, b]) => start >= a && start < b)) continue
		if (own.has(name) || KEYWORDS.has(name)) continue
		if (!exports.has(name)) continue
		// an object's key or a label (`{ error: … }`), not a name read
		let j = start + m[0].length
		while (image[j] === " ") j++
		if (image[j] === ":") {
			let p = start - 1
			while (p >= 0 && /[ \t]/.test(image[p])) p--
			if (image[p] !== "?") continue
		}
		if (!found.has(name)) {
			const line = image.slice(0, start).split("\n").length
			found.set(name, `${path}:${line}: ${name} (${exports.get(name)})`)
		}
	}
	return [...found.values()]
}

// ── the tree, and its own lint ─────────────────────────────────────
const APP_DIR = fileURLToPath(new URL(".", import.meta.url))
const COMMON_DIR = fileURLToPath(new URL("../../common/", import.meta.url))
const TAVLA = "web/apps/tavla"
const SKIP_DIRS = new Set(["node_modules", ".parcel-cache", "gen"])

/** Every non-test `.js` under `dir`, as `[display path, file]` pairs. */
function js_under(dir, prefix) {
	return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
		const name = prefix ? `${prefix}/${e.name}` : e.name
		if (e.isDirectory()) return SKIP_DIRS.has(e.name) ? [] : js_under(join(dir, e.name), name)
		return e.name.endsWith(".js") && !e.name.endsWith(".test.js") ? [[name, join(dir, e.name)]] : []
	})
}

/** The split's modules: what this lint reads. */
const consumers = () => [
	...readdirSync(APP_DIR)
		.filter((f) => f.endsWith(".svelte"))
		.map((f) => [`${TAVLA}/${f}`, join(APP_DIR, f)]),
	...js_under(join(APP_DIR, "lib"), "lib"),
	[`${TAVLA}/store.js`, join(APP_DIR, "store.js")],
	...js_under(join(APP_DIR, "store"), "store"),
]

/** What may be imported: the split's own modules and all of `common/`. */
const sources = () => [
	...js_under(join(APP_DIR, "lib"), `${TAVLA}/lib`),
	[`${TAVLA}/store.js`, join(APP_DIR, "store.js")],
	...js_under(join(APP_DIR, "store"), `${TAVLA}/store`),
	...js_under(COMMON_DIR, "common"),
]

/** The lint, over the real tree: every bare name the split reads. */
export function lint_imports() {
	const exports = new Map()
	for (const [, file] of sources())
		for (const name of exports_of(strip(readFileSync(file, "utf8"))))
			if (!exports.has(name)) exports.set(name, file.replace(`${APP_DIR}`, "").replace(`${COMMON_DIR}`, "common/"))
	const rows = []
	for (const [path, file] of consumers()) rows.push(...bare_names(path, readFileSync(file, "utf8"), exports))
	return rows
}
