/**
 * **What the field editor opens on** — rendered headlessly, no browser.
 *
 * The editor is a Svelte component, and the repo has no DOM lane
 * (`docs/app_testing.md`, lane 3 is a plan), so the one thing that made the
 * 2026-09-23 report — *"it shows a completely empty chunk that doesn't have
 * ANY of the content I put in the raw"* — could not be pinned at all. It can:
 * Svelte 4 compiles a component for **SSR** (`generate: "ssr"`), and an SSR
 * component renders in plain node as long as nothing it imports touches the
 * DOM. So this file compiles the *real* `FieldEditor.svelte` through the
 * svelte compiler, hands it a fake `db` and a view, and reads the markup it
 * produces.
 *
 * The render runs the component's `$:` statements exactly once, in order —
 * which is precisely the editor's open path: *what fields does it hold when
 * a view arrives?* That is the question the owner's report is about.
 *
 * ## The two facts these tests pin (2026-09-23, `d4788ddc`)
 *
 * - **`store.js`'s own contract**: a create "opens on the fields it was made
 *   with … **and the view replaces them when the box answers**"
 *   (`store.js`, `actions.chunks.new`). `FieldEditor` broke it: `let typed
 *   = !!seed` made *the seed itself* count as the writer having typed, so
 *   `$: if (view)` took the `else if (!base && hash)` branch and **never**
 *   assigned `fields = fields_of(view)`. The editor kept the create's empty
 *   fields for the life of the island — `draft$` was cleared nowhere — which
 *   is the empty chunk the owner saw. **Fixed here**: `typed` starts false
 *   (a seed is not typing), the view's fields land, and the answered draft
 *   retires (`store.js`'s `draft_answered`).
 * - **The baseline is not the bug**: with no seed the same view *does* open
 *   the editor (test 2). That is why the raw textarea worked and the field
 *   editor did not: only the seed path is frozen.
 *
 * `node --test apps/chunk/comps/field_editor.test.js` — test 2 was the red
 * pin; it and its neighbours are green with the fix.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { registerHooks } from "node:module"
import { readFileSync, existsSync } from "node:fs"
import { compile } from "svelte/compiler"

const root = new URL("../../../", import.meta.url) // web/
const aliases = {
	"@stores/": "common/stores/",
	"@utils/": "common/utils/",
	"@comps/": "common/comps/",
	"@pages/": "common/pages/",
}
const alias_of = (spec) => {
	if (spec.startsWith("/common/")) return new URL(spec.slice(1), root)
	for (const [alias, dir] of Object.entries(aliases))
		if (spec.startsWith(alias)) return new URL(dir + spec.slice(alias.length), root)
	return undefined
}
const with_extension = (href) => {
	for (const ext of [".js", ".ts", "/index.js"]) {
		const file = new URL(href + ext)
		if (existsSync(file)) return file
	}
	return undefined
}

/** The view the box answered with, per resource — what the fake `db` hands out */
globalThis.__field_editor_views = new Map()
/** The ids the editor retired a draft for (`store.js`'s `draft_answered`) */
globalThis.__field_editor_answered = []

/**
 * `FieldEditor`'s two seams: `../store` (a socket, a bridge, an island's
 * whole world) and the chrome/notification stores. Nothing here dials, and
 * nothing here mounts. The store double is `data:`-shaped on purpose — it
 * imports nothing, so the loader cannot recursively stub itself.
 */
const STORE = `data:text/javascript,${encodeURIComponent(`
export const db = {
	subscribeTo(resource, opts) {
		return {
			subscribe(fn) {
				const views = globalThis.__field_editor_views
				const v = views.has(resource)
					? views.get(resource)
					: opts && "init_with" in opts
					  ? opts.init_with
					  : undefined
				fn(v)
				return () => {}
			},
		}
	},
	maybe_request_update() {},
	status: 0,
}
export const actions = { chunks: { search: () => Promise.resolve([]) } }
export const draft_answered = (id) => globalThis.__field_editor_answered.push(id)
export default { db, actions, draft_answered }
`)}`

registerHooks({
	resolve(spec, ctx, next) {
		if (spec === "../store") return next(STORE, ctx)
		if (/stores\/notifications$/.test(spec))
			return next("data:text/javascript,export default { add() {}, addError() {} }", ctx)
		if (/stores\/status$/.test(spec))
			return next("data:text/javascript,export const setStatus = (v) => v", ctx)
		if (/stores\/chrome$/.test(spec))
			return next("data:text/javascript,export const report = (p) => p", ctx)
		const aliased = alias_of(spec)
		if (aliased) return next((with_extension(aliased.href) ?? aliased).href, ctx)
		return next(spec, ctx)
	},
	load(url, ctx, next) {
		if (!url.endsWith(".svelte")) return next(url, ctx)
		const source = readFileSync(new URL(url), "utf8")
		const { js } = compile(source, {
			filename: new URL(url).pathname,
			generate: "ssr",
		})
		return { format: "module", source: js.code, shortCircuit: true }
	},
})

const FieldEditor = (await import("./FieldEditor.svelte")).default

/** The note the owner wrote in the raw editor, as the box holds it */
const ID = "riguh_habuf"
const WORDS = "With **no draft and no id** (a fresh editor before the route settles)…"
const view = () => ({
	id: ID,
	props: { title: "New Chunk", parents: [] },
	body: WORDS,
	value_hash: "8811",
})
/** What `actions.chunks.new()` opened the editor on (`store.js`) */
const seed = () => ({ title: "New Chunk", body: "", parents: [] })

const render = (props) => FieldEditor.render(props).html

const body_of = (html) => /<textarea[^>]*>([\s\S]*?)<\/textarea>/.exec(html)?.[1]
const title_of = (html) => /<input[^>]*class="title[^"]*"[^>]*value="([^"]*)"/.exec(html)?.[1]

test("a note the box has answered for opens on the box's fields", () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const html = render({ id: ID })
	assert.equal(title_of(html), "New Chunk", "the title field is the view's title")
	assert.equal(body_of(html), WORDS, "the body field is the view's body")
})

test("a create's seed does not freeze the editor on the create's fields", () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_answered = []
	const html = render({ id: ID, seed: seed() })
	// store.js: "the editor opens on those fields at once, and the view
	// replaces them when the box answers". The writer typed nothing here, so
	// there is nothing of theirs to protect — the box's words are the note's.
	assert.equal(
		body_of(html),
		WORDS,
		"the view's body replaces the create's empty one",
	)
	// …and the box has answered for this note, so the create's draft stops
	// being a draft (`store.js`'s `draft_answered`): a seed left standing is
	// how the empty editor stayed empty minutes later (the audit's CH-5).
	assert.deepEqual(globalThis.__field_editor_answered, [ID])
})

test("the seeded editor retires the draft the box has answered for", () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_answered = []
	render({ id: ID, seed: seed() })
	assert.deepEqual(
		globalThis.__field_editor_answered,
		[ID],
		"a view for this note retires this note's draft",
	)
})

test("the phone is told not to guess at either editable field", () => {
	// The raw textarea has carried both attributes since forever
	// (`Edit.svelte`); the field editor — the one the phone gets — carried
	// neither, and a soft keyboard capitalising "the words" is the one phone
	// defect on these controls that needs no measurement (the audit's CH-4).
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_answered = []
	const html = render({ id: ID, seed: seed() })
	const tags = [
		/<input[^>]*class="title[^"]*"[^>]*>/.exec(html)?.[0],
		/<textarea[^>]*class="body[^"]*"[^>]*>/.exec(html)?.[0],
	]
	for (const tag of tags) {
		assert.ok(tag, "the control is rendered")
		assert.match(tag, /autocapitalize="off"/)
		assert.match(tag, /autocorrect="off"/)
	}
})

test("both editable controls are bound, not written back by hand", () => {
	// The caret itself has no lane here — chromium measures no jump for the
	// identical write, and WebKit, the engine the phone and the app use, is
	// not on this machine (the audit, sections 2.3 and 8) — so the pin is the
	// shape the audit asked for: `bind:value` on both controls, which compiles
	// to `set_input_value` and the binding's own handler.
	const { js } = compile(
		readFileSync(new URL("./FieldEditor.svelte", import.meta.url), "utf8"),
		{ generate: "dom", filename: "FieldEditor.svelte" },
	)
	assert.match(js.code, /set_input_value\(input, \/\*fields\*\/ ctx\[\d+\]\.title\)/)
	assert.match(js.code, /set_input_value\(textarea, \/\*fields\*\/ ctx\[\d+\]\.body\)/)
	assert.match(js.code, /fields\.body = this\.value/)
})
