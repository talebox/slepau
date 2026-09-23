/**
 * **Both doors' previews are the same reader's view** — rendered, not read
 * off the source.
 *
 * The owner's report: *"the id / every prop is being shown on the preview on
 * the right (it isn't being stripped like in the field editor)"*. The field
 * door was already a reader's view — it renders `fields_of(view)`'s title and
 * body, the server's own extraction, so no block can be in it. The raw door's
 * branch rendered the textarea's *value* instead, which is the whole note:
 * line 1 as prose and every prop under it. The fix is the one `Edit.svelte`
 * makes: the raw door previews `fields_of(view)` too, exactly as the field
 * door does — a create with no view yet falling back to its seed — through
 * the same renderer, keeping the `(/x/<id>)` → `at('/edit/<id>')` rewriting
 * only the raw branch wants.
 *
 * This file drives the *real* `Edit.svelte` through the lane
 * `comps/field_editor.test.js` established: a module hook compiles the
 * component for SSR, stubs its world (`../store`, the chrome stores, every
 * child component — the preview lives in its own script and none of them is
 * under test), and renders it with a view in the fake `db`. Both doors get
 * the same note and must come out the same: one `<h1>`, one body, and no
 * block line anywhere in the pane.
 *
 * The *diff* stays raw on purpose (`docs/notes.md`) — it is a repair tool
 * and shows the whole truth. The preview never was the metadata's to show.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { registerHooks } from "node:module"
import { readFileSync, existsSync } from "node:fs"
import { compile } from "svelte/compiler"
import { writable } from "svelte/store"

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
globalThis.__edit_views = new Map()
/** Every `subscribeTo` the page made, in order — what the page asked the box for */
globalThis.__edit_subs = []
globalThis.__edit_settings = writable({
	raw_editor: true,
	wants_preview: true,
	showing_details: false,
})
globalThis.__edit_editing_id = writable(undefined)
globalThis.__edit_draft = writable(undefined)
globalThis.__edit_phone = writable(false)

/**
 * `Edit.svelte`'s world, stubbed: a `db` that hands each subscription the
 * resource's view (no socket, no bridge), the five stores the page reads, and
 * nothing else. The store double is `data:`-shaped on purpose
 * (`field_editor.test.js`): it imports nothing, so the loader cannot stub
 * itself.
 */
const STORE = `data:text/javascript,${encodeURIComponent(`
const views = globalThis.__edit_views
export const db = {
	subscribeTo(resource, options) {
		globalThis.__edit_subs.push({ resource, options })
		return { subscribe(fn) { fn(views.get(resource)); return () => {} } }
	},
	send() {}, send_promise() { return Promise.resolve(["ok"]) },
	maybe_request_views() {}, status: 0,
}
export const local_settings$ = globalThis.__edit_settings
export const editing_id$ = globalThis.__edit_editing_id
export const draft$ = globalThis.__edit_draft
export const is_phone$ = globalThis.__edit_phone
export const actions = { chunks: { search: () => Promise.resolve([]), new() {} } }
export default { db, local_settings$, editing_id$, draft$, is_phone$, actions }
`)}`

/**
 * Every component `Edit.svelte` mounts, as an empty SSR component: the
 * preview lives in the page's own script, and the children would only drag
 * their own worlds in (kurji's store behind the media picker, the user
 * store behind the photo row).
 */
const STUB_COMPONENT = `data:text/javascript,export default { $$render: () => '' }`

registerHooks({
	resolve(spec, ctx, next) {
		if (spec === "../store") return next(STORE, ctx)
		if (spec === "../base")
			return next(
				"data:text/javascript,export const BASE = '/web/chunk'; export const at = (p) => p",
				ctx,
			)
		if (spec === "routing")
			return next("data:text/javascript,export const navigate = () => {}", ctx)
		if (/stores\/notifications$/.test(spec))
			return next("data:text/javascript,export default { add() {}, addError() {} }", ctx)
		if (/stores\/status$/.test(spec))
			return next("data:text/javascript,export const setStatus = (v) => v", ctx)
		if (/stores\/chrome$/.test(spec))
			return next("data:text/javascript,export const report = (p) => p", ctx)
		if (/autosave$/.test(spec))
			return next("data:text/javascript,export const after_rejection = () => ({})", ctx)
		if (spec.startsWith("url:")) return next("data:text/javascript,export default ''", ctx)
		// The one component under test; every other `.svelte` is a stub.
		if (spec.endsWith(".svelte") && !spec.endsWith("Edit.svelte"))
			return next(STUB_COMPONENT, ctx)
		const aliased = alias_of(spec)
		if (aliased) return next((with_extension(aliased.href) ?? aliased).href, ctx)
		// A relative import with no extension (`./editor`), as a bundler reads it
		if (spec.startsWith(".") && !/\.\w+$/.test(spec) && ctx.parentURL?.startsWith("file:")) {
			const file = with_extension(new URL(spec, ctx.parentURL).href)
			if (file) return next(file.href, ctx)
		}
		return next(spec, ctx)
	},
	load(url, ctx, next) {
		if (!url.startsWith("file:")) return next(url, ctx)
		const file = new URL(url)
		if (!file.pathname.endsWith("Edit.svelte")) return next(url, ctx)
		file.search = ""
		const source = readFileSync(file, "utf8")
		const { js } = compile(source, { filename: file.pathname, generate: "ssr" })
		return { format: "module", source: js.code, shortCircuit: true }
	},
})

// `formatting.js` reads the shared grammar from the env at load, the way
// Parcel bakes it in — the table goes in first (`formatting.test.js`).
const toml = readFileSync(new URL("../../../../config/regex.toml", import.meta.url), "utf8")
for (const [, name, value] of toml.matchAll(/^(\w+) = ['"](.*)['"]$/gm))
	process.env[`REGEX_${name}`] ??= value

const Edit = (await import("./Edit.svelte")).default

const ID = "riguh_habuf"
/** The note as the box holds it: the block is real, and a reader never sees it */
const VALUE = "# Trip\n\nPack socks\n\nid: tikat_furim\nparents: nivid_barop\nshare: public read\n"
/** The same note as the box's view carries it: fields, block stripped */
const VIEW = {
	id: ID,
	props: { title: "Trip", parents: ["nivid_barop"] },
	body: "Pack socks\n",
	value_hash: "8811",
}
/** What a create opened the editor on (`store.js`'s `actions.chunks.new`) */
const DRAFT = { id: ID, fields: { title: "Trip", body: "Pack socks", parents: ["nivid_barop"] } }

const settings = (raw) =>
	globalThis.__edit_settings.set({ raw_editor: raw, wants_preview: true, showing_details: false })

/** The preview pane's own markup — the `.page` a reader reads */
const preview_of = (html) => {
	const pane = /<div class="preview[^"]*">/.exec(html)
	assert.ok(pane, `the preview pane is rendered: ${html}`)
	const page = html.indexOf('class="page"', pane.index)
	assert.ok(page > 0, `the page is rendered: ${html}`)
	const open = html.indexOf(">", page) + 1
	return html.slice(open, html.indexOf("</div>", open))
}

test("the raw door's preview is the note's fields, not the textarea's whole text", () => {
	settings(true)
	globalThis.__edit_views.set(`chunks/${ID}`, VIEW)
	// The textarea's own resource: the whole value, block and all (CH-3: the
	// raw editor is the mount's editor and shows it)
	globalThis.__edit_views.set(`chunks/${ID}/value`, VALUE)
	const preview = preview_of(Edit.render({ id: ID }).html)
	assert.match(preview, /<h1>Trip<\/h1>/, "line 1 is the preview's heading")
	assert.match(preview, /<p>Pack socks<\/p>/, preview)
	for (const prop of ["id:", "parents:", "share:", "tikat_furim", "nivid_barop"])
		assert.ok(!preview.includes(prop), `'${prop}' reached the preview: ${preview}`)
})

test("both doors preview the same note the same way", () => {
	// The field door holds the fields: the view's once the box has answered,
	// the create's seed before. SSR cannot bind a mount's fields from the
	// child, so the seed stands in here — same fields, same expression.
	settings(false)
	globalThis.__edit_draft.set(DRAFT)
	const field = preview_of(Edit.render({ id: ID }).html)
	// The raw door holds the whole note unsaved: its fields are the view's
	settings(true)
	const raw = preview_of(Edit.render({ id: ID }).html)
	assert.equal(raw, field, "same title, same body HTML")
	assert.match(field, /<h1>Trip<\/h1>/)
	assert.match(field, /<p>Pack socks<\/p>/)
	// …and no block line is in the pane, whichever door is open
	for (const door of [field, raw])
		assert.ok(!/^(?:id|parents|share):/m.test(door), door)
})

test("the raw door's chunk links keep pointing at the editor", () => {
	// The `(/x/<id>)` → `at('/edit/<id>')` rewriting the raw branch has always
	// done: the field door's `bodyToHtml` points a chunk link at the page, the
	// raw door at this editor. Everything else in the render is shared.
	settings(true)
	globalThis.__edit_views.set(`chunks/${ID}`, {
		...VIEW,
		body: "Pack socks (chunk/babab_dabab)\n",
	})
	const preview = preview_of(Edit.render({ id: ID }).html)
	assert.ok(
		preview.includes("(/edit/babab_dabab)"),
		`the raw door's chunk link is the edit route: ${preview}`,
	)
})

test("a create with no view yet previews its seed, as the field door does", () => {
	settings(true)
	// Nothing has answered for the note yet: no view, and no value either
	globalThis.__edit_views.delete(`chunks/${ID}`)
	globalThis.__edit_views.delete(`chunks/${ID}/value`)
	globalThis.__edit_draft.set(DRAFT)
	const preview = preview_of(Edit.render({ id: ID }).html)
	assert.match(preview, /<h1>Trip<\/h1>/, preview)
	assert.match(preview, /<p>Pack socks<\/p>/, preview)
})

test("the raw door with a value but no view yet shows an empty pane, not the word undefined", () => {
	// The owner's `riguh_habuf`, exactly: an existing note, the raw door, the
	// preview on. Nothing has answered with the note's view — nobody asked for
	// it, the raw door mounts no `FieldEditor` — and no create seeded the editor
	// either, so the pane has neither `fields_of(view)` nor a seed. The body it
	// renders is "" and `raw_body_html("")` is `undefined`; SSR prints
	// `{@html undefined}` verbatim, and a DOM build prints the same word through
	// an `innerHTML` assignment (`p.innerHTML = ctx[0]`; the
	// `[LegacyNullToEmptyString]` coercion maps only null). The pane's empty
	// state is an empty pane.
	settings(true)
	globalThis.__edit_subs.length = 0
	// The note as the box holds it arrives (the page requests `…/value`), but
	// nothing ever asked for the view
	globalThis.__edit_views.set(`chunks/${ID}/value`, VALUE)
	globalThis.__edit_views.delete(`chunks/${ID}`)
	globalThis.__edit_draft.set(undefined)
	const preview = preview_of(Edit.render({ id: ID }).html)
	assert.ok(
		!preview.includes("undefined"),
		`the pane printed the word 'undefined': ${preview}`,
	)
	assert.ok(!preview.includes("null"), `the pane printed the word 'null': ${preview}`)
	assert.equal(preview.trim(), "", `the empty pane is empty: ${preview}`)
})

test("the page creates the note's view subscription, asking when the store has none", () => {
	// The raw door mounts no `FieldEditor` for the child's ask, and the page
	// renders `fields_of(view)` and reads `view.value_hash` for the heal, so the
	// ask has to be the page's own. `"undefined"` asks only when the store holds
	// no view yet; it must not be `false`, because a resource keeps its first
	// subscriber's options (`socket.ts`'s `if (!sub)`), and in the field door a
	// `false` created first would leave the resource with no asker at all.
	// What the socket does with the ask is pinned in `common/stores/socket.test.js`;
	// what the page owns — and what this pins — is making it.
	settings(true)
	globalThis.__edit_subs.length = 0
	globalThis.__edit_views.set(`chunks/${ID}/value`, VALUE)
	Edit.render({ id: ID })
	const view_sub = globalThis.__edit_subs.find((s) => s.resource === `chunks/${ID}`)
	assert.ok(
		view_sub,
		`the page subscribed to the note's view: ${JSON.stringify(globalThis.__edit_subs)}`,
	)
	assert.equal(view_sub.options.request_on, "undefined", "asks when the store has no view")
	assert.equal(view_sub.options.request_on_reconnect, true, "and again on every reconnect (WEB-5)")
})

test("the raw door is not gated by width — a phone opens the setting it asked for", () => {
	// The owner's ruling (2026-09-25): the drawer's row (`comps/Drawer.svelte`)
	// is the backdoor from any device, so `raw` is the setting alone. `&&
	// !$is_phone$` used to force the field editor onto a phone that had asked
	// for the textarea — the writer's own preference overruled by a resize —
	// which is the bug this pins. The doors are told apart by their markup: the
	// raw door is the only one with the textarea (`FieldEditor` is a stub here).
	settings(true)
	globalThis.__edit_views.set(`chunks/${ID}`, VIEW)
	globalThis.__edit_views.set(`chunks/${ID}/value`, VALUE)
	try {
		globalThis.__edit_phone.set(true)
		assert.match(
			Edit.render({ id: ID }).html,
			/<textarea class="textarea[ "]/,
			"a phone that asked for the raw door is in the raw door",
		)
		globalThis.__edit_phone.set(false)
		assert.match(
			Edit.render({ id: ID }).html,
			/<textarea class="textarea[ "]/,
			"and a desktop is in the same door — the width decides nothing",
		)
		settings(false)
		assert.ok(
			!/<textarea/.test(Edit.render({ id: ID }).html),
			"with the setting off, the field door is the one that opens",
		)
	} finally {
		globalThis.__edit_phone.set(false)
	}
})
