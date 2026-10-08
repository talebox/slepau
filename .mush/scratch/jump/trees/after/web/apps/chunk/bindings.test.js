/**
 * **A `bind:` that binds nothing** — a source scan, the sibling of
 * `socket_use.test.js`.
 *
 * `bind:fields` on a component is not an assertion: Svelte compiles it to
 * `bind(component, "fields", cb)`, and `svelte/internal`'s `bind()` is a
 * silent no-op unless the child names it in its own props map —
 *
 *     export function bind(component, name, callback) {
 *         const index = component.$$.props[name]
 *         if (index !== undefined) { … }
 *     }
 *
 * so the parent's variable is never written and never read: no warning at
 * compile time, no error at run time, just a binding that does nothing. That
 * is how `Edit.svelte`'s preview came to be permanently empty (audit,
 * 2026-09-23): `bind:fields` on a `FieldEditor` whose props map is
 * `{ id, seed, flush }` — it keeps `fields` to itself.
 *
 * **What counts as a prop** is what `$$.props` holds, and that is a superset
 * of `export let`: an `export function` lands there too (checked: the
 * compiler emits `init(this, options, instance, create_fragment,
 * safe_not_equal, { selected: 0, trigger_new_items: 6 })` for
 * `common/comps/AllSelectable.svelte`, so `Edit.svelte`'s
 * `bind:trigger_new_items` — the media picker's "load more" trigger — is a
 * real binding and this scan must not cry wolf on it). So the rule here is:
 * declared with `export`, as a `let` or a `function`.
 *
 * `bind:this` (a node reference) and bindings on HTML elements (`<input
 * bind:value>`, always self-declared) are not what this is about.
 *
 * The compiler does not catch it, the app does not throw — so this scans.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync, readdirSync, existsSync } from "node:fs"
import { fileURLToPath } from "node:url"
import { parse } from "svelte/compiler"

const app = new URL("./", import.meta.url) // apps/chunk/ (this file's own dir)
const web = new URL("../../", import.meta.url) // web/
const aliases = {
	"@comps/": "common/comps/",
	"@stores/": "common/stores/",
	"@utils/": "common/utils/",
	"@pages/": "common/pages/",
}

const svelte_files = (dir) => {
	const out = []
	for (const e of readdirSync(new URL(dir, app), { withFileTypes: true })) {
		if (e.name === "node_modules") continue
		if (e.isDirectory()) out.push(...svelte_files(`${dir}${e.name}/`))
		else if (e.name.endsWith(".svelte")) out.push(`${dir}${e.name}`)
	}
	return out
}

/** Every AST node, once — `parent`-less, but `references` sets are skipped */
const nodes = (node, out = [], seen = new Set()) => {
	if (!node || typeof node !== "object" || seen.has(node)) return out
	if (node.type && typeof node.type === "string") out.push(node)
	seen.add(node)
	for (const [k, v] of Object.entries(node)) {
		if (k === "start" || k === "end") continue
		if (Array.isArray(v)) v.forEach((n) => nodes(n, out, seen))
		else if (v && typeof v === "object" && v.type) nodes(v, out, seen)
	}
	return out
}

/** Where each `.svelte` import in this file's script points */
const child_of = (file, src, name) => {
	const m = new RegExp(`import\\s+${name}\\s+from\\s+["']([^"']+\\.svelte)["']`).exec(src)
	if (!m) return undefined
	const spec = m[1]
	for (const [alias, dir] of Object.entries(aliases))
		if (spec.startsWith(alias)) return new URL(dir + spec.slice(alias.length), web)
	// A relative import resolves against the *importing file*, not the app root
	return new URL(spec, new URL(file, app))
}

/** The names a component offers a binder: `export let x`, `export function x` */
const props_of = (src) => {
	const { instance } = parse(src)
	const names = new Set()
	for (const node of nodes(instance?.content)) {
		if (node.type !== "ExportNamedDeclaration") continue
		if (!node.declaration) {
			for (const s of node.specifiers ?? []) names.add(s.local?.name)
			continue
		}
		if (node.declaration.type === "FunctionDeclaration" && node.declaration.id)
			names.add(node.declaration.id.name)
		if (node.declaration.type !== "VariableDeclaration") continue
		for (const d of node.declaration.declarations ?? []) {
			if (d.id.type === "Identifier") names.add(d.id.name)
			else for (const p of d.id.properties ?? []) names.add(p.value?.name ?? p.key?.name)
		}
	}
	return names
}

const line_of = (src, offset) => src.slice(0, offset).split("\n").length

test("every `bind:` on a component names something it exports", () => {
	const broken = []
	const unresolved = []
	let checked = 0
	for (const file of svelte_files("./")) {
		const src = readFileSync(new URL(file, app), "utf8")
		for (const node of nodes(parse(src))) {
			if (node.type !== "InlineComponent") continue
			for (const attr of node.attributes ?? []) {
				if (attr.type !== "Binding" || attr.name === "this") continue
				const child = child_of(file, src, node.name)
				const where = `apps/chunk/${file.slice(2)}:${line_of(src, attr.start)}`
				// A child this scan cannot read is a hole in the scan, not a pass
				if (!child || !existsSync(child)) {
					unresolved.push(`${where} — <${node.name} bind:${attr.name}>, no file`)
					continue
				}
				checked++
				if (props_of(readFileSync(child, "utf8")).has(attr.name)) continue
				broken.push(
					`${where} — <${node.name} bind:${attr.name}> but ` +
						`${child.pathname.replace(web.pathname, "web/")} does not export it`,
				)
			}
		}
	}
	assert.deepEqual(unresolved, [], `bindings this scan could not check:\n  ${unresolved.join("\n  ")}`)
	assert.ok(checked >= 5, `the scan found bindings to check (${checked})`)
	assert.deepEqual(broken, [], `bindings that bind nothing:\n  ${broken.join("\n  ")}`)
})
