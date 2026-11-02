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
 *
 * ## The sequence lane (2026-09-25)
 *
 * SSR renders one pass and cannot say *when* a door opened. The owner's
 * report — *"why aren't we waiting for a message before we open the chunk
 * editor (I'm getting a flash of the previous editor's contents/chunk)"* —
 * is a sequence in time, so this file also mounts the page for the DOM (the
 * lane `comps/field_editor.test.js` established: a `?dom` compile, a
 * `Fake_node` document) and drives it: open A, switch to B with B's messages
 * held back, land them one at a time and read what the screen holds at each
 * step. The fake `db` is the same double, extended — it now keeps its live
 * subscribers so a test can land a message late, and records the writes the
 * field save hands it.
 *
 * What the measurements said (before the fix):
 *
 * - **The field door opened on B's *value*.** The page requests
 *   `chunks/<id>/value` itself, and the gate was `value || view || seed`, so
 *   the value — a message the field door does not render — opened the editor;
 *   the *view* (what `fields_of(view)` and the field editor render) had not
 *   arrived.
 * - **The page's `fields` still held A's.** It is bound back from the child
 *   (`bind:fields`) and outlived the editor that filled it; a fresh
 *   `FieldEditor` takes it as its initial prop, over its own `seed ?? …`
 *   default. A note switched to on a value-first answer showed A's title,
 *   body and preview; a **create** after any other note opened on the
 *   previous note's fields outright.
 * - **A mounted `FieldEditor` kept its per-note state.** Its `fields`,
 *   `base`, `typed` survive an `id` change, and with `typed` set (a switch
 *   inside the autosave window) and a base in hand the view branch takes no
 *   branch at all: A's words stayed under B's id — and the next save would
 *   carry them to B.
 *
 * The fix these pins hold: `{#if open}` opens the field door on this note's
 * `view` (or its create `seed`) and the raw door on this note's `value` (the
 * seed keeps a create's instant in both — the pane shows it; it is never the
 * textarea's text); `{#key _id}` remounts the editor subtree per note; the
 * page-level copies (`fields`, `preview_*`, `last_sent_*`) reset with the
 * note; and a switch flushes the field editor being left, so a save typed
 * into A still lands on A.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { registerHooks } from "node:module"
import { readFileSync, existsSync } from "node:fs"
import { compile } from "svelte/compiler"
import { writable, get } from "svelte/store"
import { tick } from "svelte"
import { INSERT_BUDGET } from "../comps/insert.js"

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
/** Live subscriber callbacks per resource, so a test can land a message later */
globalThis.__edit_live = new Map()
/** Every write the fake box was handed (`db.send_promise`) — the field save's door */
globalThis.__edit_sends = []
/**
 * What the fake box answers a field save with, when a test wants a refusal: a
 * non-empty reason makes `send_promise` reject (the real door's
 * `([reason]) => …`). `undefined` is the ordinary `Ok`.
 */
globalThis.__edit_reject = undefined
/**
 * What the fake media door answers a batch with, when a test wants a refusal:
 * an empty list, the shape the real door's `batch_upload` resolves with when
 * every file failed (a per-file failure is swallowed into its own list).
 */
globalThis.__edit_media_refuse = false
/**
 * Every route the page asked for (`routing`'s `navigate`, recorded rather
 * than stubbed away). The editor's own column may not send the writer
 * anywhere — the history rail button used to, and navigating unmounts the
 * editor mid-sentence (owner, 2026-10-05).
 */
globalThis.__edit_navigated = []
globalThis.__edit_settings = writable({
	raw_editor: true,
	explicit_preview: true,
	showing_details: false,
})
globalThis.__edit_editing_id = writable(undefined)
globalThis.__edit_draft = writable(undefined)
globalThis.__edit_touch = writable(false)

/**
 * `Edit.svelte`'s world, stubbed: a `db` that hands each subscription the
 * resource's view (no socket, no bridge), the five stores the page reads, and
 * nothing else. The store double is `data:`-shaped on purpose
 * (`field_editor.test.js`): it imports nothing, so the loader cannot stub
 * itself. It serves `init_with` the way the real store does (the field
 * editor's `views/notes` asks for `[]`) and keeps its subscribers, so
 * `echo` below can land a message the way a socket does.
 */
const STORE = `data:text/javascript,${encodeURIComponent(`
const views = globalThis.__edit_views
const live = globalThis.__edit_live
export const db = {
	subscribeTo(resource, options = {}) {
		globalThis.__edit_subs.push({ resource, options })
		return {
			subscribe(fn) {
				fn(views.has(resource) ? views.get(resource) : options?.init_with)
				if (!live.has(resource)) live.set(resource, new Set())
				live.get(resource).add(fn)
				return () => live.get(resource)?.delete(fn)
			},
		}
	},
	send() {},
	// The field save's door. The call is recorded — "do A's words reach A"
	// is not a render — and the shape is the real db's, a resource and a
	// value.
	send_promise(args) {
		globalThis.__edit_sends.push(args)
		const refused = globalThis.__edit_reject
		if (refused) return Promise.reject([refused])
		return Promise.resolve(["ok"])
	},
	maybe_request_views() {}, maybe_request_update() {}, status: 0,
}
/** A save that has left the device, always: this page stubs no queue */
export const parked = () => false
export const local_settings$ = globalThis.__edit_settings
export const editing_id$ = globalThis.__edit_editing_id
export const draft$ = globalThis.__edit_draft
export const is_touch$ = globalThis.__edit_touch
export const draft_answered = (id) => {
	let draft
	const unsubscribe = globalThis.__edit_draft.subscribe((v) => (draft = v))
	unsubscribe()
	if (draft && draft.id === id) globalThis.__edit_draft.set(undefined)
}
export const actions = {
	chunks: { search: () => Promise.resolve([]), new() {} },
	// **The media door's one write, a batch** — one file or many, the same
	// road (the single-file post is gone from the store). The id is fixed so a
	// cell can name it, the type is the file's own so a cell can drive a kind
	// the page must map (comps/insert.js), a bare {} is the default picture,
	// and the name rides the record because the door pairs a batch's answers
	// back to its files by name.
	media: {
		post_many: (files) =>
			Promise.resolve(
				globalThis.__edit_media_refuse
					? []
					: (Array.isArray(files) ? files : [files]).map((file) => ({
							id: "abcd_efgh_ijkl_mnop",
							name: file?.name,
							meta: { type: file?.type || "image/png" },
						})),
			),
	},
}
export const marks = { mark() {}, flush() {} }
export default { db, local_settings$, editing_id$, draft$, is_touch$, actions, draft_answered, marks }
`)}`

/**
 * Every component `Edit.svelte` mounts that is not under test, as a stub that
 * compiles both ways: SSR calls its static `$$render`, and the DOM lane
 * `new`s it and reads `$$.fragment` (the berth, `Takeover`, takes that path
 * on every open). The preview lives in the page's own script, and the
 * children would only drag their own worlds in (kurji's store behind the
 * media picker, the user store behind the photo row). `FieldEditor` is the
 * one exception: the DOM lane mounts the *real* one — its contents are half
 * of what this file is about.
 */
const STUB_COMPONENT = `data:text/javascript,${encodeURIComponent(`
const fragment = { c() {}, m() {}, p() {}, d() {}, i() {}, o() {} }
export default class Stub {
	static $$render() { return "" }
	constructor() {
		this.$$ = {
			fragment,
			ctx: [], props: {}, bound: {},
			on_mount: [], on_destroy: [], after_update: [],
		}
	}
	/** A parent may listen to a child (History's close), and $on is what
	 *  Svelte 4 calls to wire that: without it a stub throws on mount. */
	$on() { return () => {} }
	$destroy() {}
	$set() {}
}
`)}`

registerHooks({
	resolve(spec, ctx, next) {
		if (spec === "../store") return next(STORE, ctx)
		if (spec === "../base")
			return next(
				"data:text/javascript,export const BASE = '/web/chunk'; export const at = (p) => p",
				ctx,
			)
		if (spec === "routing")
			return next(
				"data:text/javascript,export const navigate = (to) => { (globalThis.__edit_navigated ??= []).push(to) }",
				ctx,
			)
		if (/stores\/notifications$/.test(spec))
			return next("data:text/javascript,export default { add() {}, addError() {} }", ctx)
		if (/stores\/status$/.test(spec))
			return next("data:text/javascript,export const setStatus = (v) => v", ctx)
		if (/stores\/chrome$/.test(spec))
			return next("data:text/javascript,export const report = (p) => p", ctx)
		if (/stores\/user$/.test(spec))
			return next(
				"data:text/javascript,export const user_claims = (globalThis.__edit_claims ??= {})",
				ctx,
			)
		if (/autosave$/.test(spec))
			return next("data:text/javascript,export const after_rejection = () => ({})", ctx)
		if (spec.startsWith("url:")) return next("data:text/javascript,export default ''", ctx)
		if (spec.endsWith(".svelte")) {
			// The DOM lane mounts the real field editor next to the real page:
			// its contents are the half of the editor the flash showed, and the
			// half a per-note state leak lived in. The panel's shell, `Modal`, is
			// under test too — its two poses are what the history panel wears.
			if (spec.endsWith("FieldEditor.svelte") && ctx.parentURL?.includes("Edit.svelte?dom"))
				return next(new URL("../comps/FieldEditor.svelte?dom", ctx.parentURL).href, ctx)
			if (spec.endsWith("Modal.svelte"))
				return next(
					new URL(
						"common/comps/Modal.svelte" + (ctx.parentURL?.includes("?dom") ? "?dom" : ""),
						root,
					).href,
					ctx,
				)
			// The one component under test; every other `.svelte` is a stub.
			if (!spec.endsWith("Edit.svelte")) return next(STUB_COMPONENT, ctx)
		}
		const aliased = alias_of(spec)
		if (aliased) return next((with_extension(aliased.href) ?? aliased).href, ctx)
		// A relative import with no extension (`./editor`), as a bundler reads
		// it — with any query (`Edit.svelte?dom`, the DOM lane's second compile
		// of the same component) riding along.
		if (spec.startsWith(".") && ctx.parentURL?.startsWith("file:")) {
			const url = new URL(spec, ctx.parentURL)
			const query = url.search
			url.search = ""
			const href = /\.\w+$/.test(url.pathname) ? url.href : with_extension(url.href)?.href
			if (href) return next(href + query, ctx)
		}
		return next(spec, ctx)
	},
	load(url, ctx, next) {
		if (!url.startsWith("file:")) return next(url, ctx)
		const file = new URL(url)
		if (!file.pathname.endsWith(".svelte")) return next(url, ctx)
		// `./Edit.svelte?dom` / `./FieldEditor.svelte?dom` are the same
		// components compiled for the DOM: the query keeps the two compiles
		// apart in the module cache while the file resolves as itself.
		const dom = file.searchParams.has("dom")
		file.search = ""
		const source = readFileSync(file, "utf8")
		const { js } = compile(source, {
			filename: file.pathname,
			generate: dom ? "dom" : "ssr",
		})
		return { format: "module", source: js.code, shortCircuit: true }
	},
})

// `formatting.js` reads the shared grammar from the env at load, the way
// Parcel bakes it in — the table goes in first (`formatting.test.js`).
const toml = readFileSync(new URL("../../../../config/regex.toml", import.meta.url), "utf8")
for (const [, name, value] of toml.matchAll(/^(\w+) = ['"](.*)['"]$/gm))
	process.env[`REGEX_${name}`] ??= value

const Edit = (await import("./Edit.svelte")).default

/**
 * The DOM lane's world. `svelte:window` listens on svelte/internal's
 * `globals`, which in node is `globalThis` — so `window` has to exist before
 * the DOM compile is imported (the component destructures `globals.window`
 * at module evaluation) and both listeners have to answer. The preview's
 * `use:` actions (`diagrams`, `resolve_links`) observe through a
 * `MutationObserver`; nothing in this lane asks for a diagram or a resolvable
 * link, so it only has to exist.
 */
globalThis.window = globalThis
globalThis.addEventListener ??= () => {}
globalThis.removeEventListener ??= () => {}
globalThis.MutationObserver ??= class {
	observe() {}
	disconnect() {}
}

const Edit_dom = (await import("./Edit.svelte?dom")).default

/**
 * The viewer the SSR renders are read as: the note's owner. The DOM lane's
 * `reset_world` sets this too; the SSR cells that never call it still need a
 * writer, or the editor they render is (rightly) a reader's.
 */
globalThis.__edit_claims.user = "john"

/**
 * **A node with just enough Node in it** — the lane `comps/field_editor.test.js`
 * established, kept here because the page is what these pins drive. `set_data`
 * writes a text node's `data`, `set_input_value` a control's `value`, the
 * guarded body action a textarea's `value`; `innerHTML` is where `{@html}`
 * lands (`HtmlTag`), modelled as a text child so the pane's own words can be
 * read back — the HTML string *is* the pane's text for these assertions.
 */
class Fake_node {
	constructor(document, tag) {
		this.ownerDocument = document
		this.tag = tag
		this.childNodes = []
		this.parentNode = null
		this.attributes = {}
		this.listeners = new Map()
		this.data = ""
		this.value = ""
		this.textContent = ""
		this.style = {
			_set: new Map(),
			setProperty(name, value) {
				this._set.set(name, value)
			},
			removeProperty(name) {
				this._set.delete(name)
			},
		}
		this.classList = {
			_set: new Set(),
			add(c) {
				this._set.add(c)
			},
			remove(c) {
				this._set.delete(c)
			},
			toggle(c, on) {
				on ? this._set.add(c) : this._set.delete(c)
			},
			contains(c) {
				return this._set.has(c)
			},
		}
		let html = ""
		Object.defineProperty(this, "innerHTML", {
			configurable: true,
			get: () => html,
			set: (next) => {
				html = String(next ?? "")
				for (const child of [...this.childNodes]) this.removeChild(child)
				if (html) this.appendChild(this.ownerDocument.createTextNode(html))
			},
		})
	}
	get nodeName() {
		return this.tag === "#text" ? "#text" : this.tag.toUpperCase()
	}
	get tagName() {
		return this.nodeName
	}
	appendChild(node) {
		node.parentNode = this
		this.childNodes.push(node)
		return node
	}
	insertBefore(node, anchor) {
		const at = anchor ? this.childNodes.indexOf(anchor) : -1
		if (at === -1) return this.appendChild(node)
		node.parentNode = this
		this.childNodes.splice(at, 0, node)
		return node
	}
	removeChild(node) {
		const at = this.childNodes.indexOf(node)
		if (at !== -1) this.childNodes.splice(at, 1)
		node.parentNode = null
		return node
	}
	getAttribute(name) {
		return name in this.attributes ? this.attributes[name] : null
	}
	setAttribute(name, value) {
		this.attributes[name] = String(value)
	}
	removeAttribute(name) {
		delete this.attributes[name]
	}
	addEventListener(type, handler) {
		if (!this.listeners.has(type)) this.listeners.set(type, [])
		this.listeners.get(type).push(handler)
	}
	removeEventListener(type, handler) {
		const list = this.listeners.get(type) ?? []
		const at = list.indexOf(handler)
		if (at !== -1) list.splice(at, 1)
	}
	querySelectorAll() {
		return []
	}
	/** `type_edit` focuses before it edits (the command acts on the focused
	 *  field); there is no focus here, so this records which one that is. */
	focus() {
		this.ownerDocument.activeElement = this
	}
	/** What the pipeline sets before its command (`pages/type_edit.js`). */
	setSelectionRange(start, end) {
		this.selectionStart = start
		this.selectionEnd = end
	}
	/** This node and everything under it, in document order */
	nodes(out = []) {
		out.push(this)
		for (const child of this.childNodes) child.nodes(out)
		return out
	}
	/**
	 * **A keystroke.** The browser has put the character in the control
	 * before the `input` event fires, and the handler reads it off `this.value`
	 * — the field editor's title binding and its `body_input` alike.
	 */
	type(value) {
		this.value = value
		for (const handler of this.listeners.get("input") ?? [])
			handler.call(this, { type: "input", target: this, currentTarget: this })
	}
	/**
	 * **A key, a tap, any other event.** The handlers the component registered
	 * for it, in order, with an event carrying `preventDefault` and whatever
	 * the caller passes (a `key`, a `shiftKey`) — what `type()` is to `input`.
	 */
	fire(type, event = {}) {
		for (const handler of this.listeners.get(type) ?? [])
			handler.call(this, {
				type,
				target: this,
				currentTarget: this,
				preventDefault() {},
				...event,
			})
	}
}

const fake_document = () => {
	const document = {
		head: undefined,
		activeElement: undefined,
		// The page listens for the tab going away (`svelte:document`); a fake
		// document has to be listenable, the way `globalThis` is above.
		addEventListener: () => {},
		removeEventListener: () => {},
		createElement: (tag) => new Fake_node(document, tag),
		createElementNS: (ns, tag) => new Fake_node(document, tag),
		createTextNode: (data) => {
			const node = new Fake_node(document, "#text")
			node.data = String(data)
			return node
		},
		/**
		 * **The one editing command the pipeline asks for** (`pages/type_edit.js`'s
		 * `document.execCommand("insertText", …)`). A real browser replaces the
		 * active control's selection with the words and fires
		 * `beforeinput`/`input` — one editing operation, so the field's undo
		 * survives. This fakes exactly that and nothing else: splice, then fire
		 * the control's own `input` listeners, which is why the save path runs
		 * from `input` and not from a hand-called debounce. Undo, `beforeinput`,
		 * IME and coalescing are the browser's; the pixels lane's `undo.mjs`
		 * holds those against real chromium.
		 */
		execCommand(command, _showUI, value) {
			const el = document.activeElement
			if (!el || command !== "insertText") return false
			const s = el.selectionStart ?? 0
			const e = el.selectionEnd ?? s
			const words = String(value ?? "")
			el.value = el.value.slice(0, s) + words + el.value.slice(e)
			el.selectionStart = el.selectionEnd = s + words.length
			for (const handler of el.listeners.get("input") ?? [])
				handler.call(el, { type: "input", target: el, currentTarget: el })
			return true
		},
		// `append_styles` asks the root for the sheet it already has. Nothing
		// here has one, which is the same as a first mount every time.
		getElementById: () => undefined,
	}
	document.head = new Fake_node(document, "head")
	return document
}

/** Mount the real page over that document, and hand back the screen */
const mount = (props = {}) => {
	const document = fake_document()
	globalThis.document = document
	const target = new Fake_node(document, "body")
	const component = new Edit_dom({ target, props })
	return { component, target }
}

const has_class = (node, name) =>
	String(node.attributes?.class ?? "")
		.split(/\s+/)
		.includes(name)

/** Every text node's data under a node, in document order */
const text_of = (node, out = []) => {
	if (node.tag === "#text") out.push(node.data)
	for (const child of node.childNodes) text_of(child, out)
	return out.join("")
}

/**
 * What the screen holds right now: whether the door is open (the page's own
 * container), the field editor's controls, the raw textarea, and the preview
 * pane's words. This is the "dump the rendered text at each step" the
 * sequence pins assert on — a note's contents can only be somewhere in here.
 */
const shot = (target) => {
	const nodes = target.nodes()
	const title = nodes.find((n) => has_class(n, "title"))
	const textarea = nodes.find((n) => n.tag === "textarea")
	const page = nodes.find((n) => has_class(n, "page"))
	return {
		open: nodes.some((n) => has_class(n, "container")),
		title: title?.value,
		body: textarea?.value,
		preview: page ? text_of(page) : undefined,
	}
}

/** Nothing of the word list is anywhere on the screen (control or pane) */
const shows_none = (screen, ...words) => {
	const dump = JSON.stringify(screen)
	for (const word of words) assert.ok(!dump.includes(word), `'${word}' is on screen: ${dump}`)
}

/** The box pushing a message down a live subscription — an answer arriving */
const echo = (resource, value) => {
	globalThis.__edit_views.set(resource, value)
	for (const run of globalThis.__edit_live.get(resource) ?? []) run(value)
}

/** A clean world: no messages cached, no note open, no draft standing */
const reset_world = () => {
	globalThis.__edit_views.clear()
	globalThis.__edit_live.clear()
	globalThis.__edit_subs.length = 0
	globalThis.__edit_sends.length = 0
	globalThis.__edit_navigated.length = 0
	globalThis.__edit_reject = undefined
	globalThis.__edit_media_refuse = false
	globalThis.__edit_editing_id.set(undefined)
	globalThis.__edit_draft.set(undefined)
	// The default viewer is the note's owner, so a test that types is a
	// writer; the island resolves `/auth/user` before the editor mounts.
	globalThis.__edit_claims.user = "john"
}

/** The notes the sequence opens, and the one the create mints */
const A = "riguh_habuf"
const B = "nivid_barop"
const C = "tinab_lorop"

const view_of = (id, title, body) => ({
	id,
	props: { title, parents: [] },
	body: `${body}\n`,
	value_hash: `${id}-hash`,
	// The Edit view names the owner; the level rule reads it
	// (`pages/fields.js`'s `level_of`). These tests write as that owner.
	owner: "john",
})
const value_of = (id, title, body) => `# ${title}\n\n${body}\n\nid: ${id}\n`
const VIEW_A = view_of(A, "A Title", "A body")
const VALUE_A = value_of(A, "A Title", "A body")
const VIEW_B = view_of(B, "B Title", "B body")
const VALUE_B = value_of(B, "B Title", "B body")

/** Open A — its view and value answered, the editor showing A's own words */
const open_A = async (raw) => {
	settings(raw)
	reset_world()
	globalThis.__edit_views.set(`chunks/${A}`, VIEW_A)
	globalThis.__edit_views.set(`chunks/${A}/value`, VALUE_A)
	globalThis.__edit_editing_id.set(A)
	const mounted = mount()
	await tick()
	return mounted
}

/** The page's own `$draft$`, read the way the tests need it */
const draft_now = () => get(globalThis.__edit_draft)

const ID = "riguh_habuf"
/** The note as the box holds it: the block is real, and a reader never sees it */
const VALUE = "# Trip\n\nPack socks\n\nid: tikat_furim\nparents: nivid_barop\nshare: public read\n"
/** The same note as the box's view carries it: fields, block stripped */
const VIEW = {
	id: ID,
	props: { title: "Trip", parents: ["nivid_barop"] },
	body: "Pack socks\n",
	value_hash: "8811",
	owner: "john",
}
/** What a create opened the editor on (`store.js`'s `actions.chunks.new`) */
const DRAFT = { id: ID, fields: { title: "Trip", body: "Pack socks", parents: ["nivid_barop"] } }

/**
 * The device's settings: the door (`raw_editor`) and the pane
 * (`explicit_preview`) — both the device's own word, neither the width's. The
 * preview defaults to on here so the tests that read the pane read it.
 */
const settings = (raw, preview = true) =>
	globalThis.__edit_settings.set({
		raw_editor: raw,
		explicit_preview: preview,
		showing_details: false,
	})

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
	// !$is_touch$` used to force the field editor onto a phone that had asked
	// for the textarea — the writer's own preference overruled by a resize —
	// which is the bug this pins. The doors are told apart by their markup: the
	// raw door is the only one with the textarea (`FieldEditor` is a stub here).
	settings(true)
	globalThis.__edit_views.set(`chunks/${ID}`, VIEW)
	globalThis.__edit_views.set(`chunks/${ID}/value`, VALUE)
	try {
		globalThis.__edit_touch.set(true)
		assert.match(
			Edit.render({ id: ID }).html,
			/<textarea class="textarea[ "]/,
			"a phone that asked for the raw door is in the raw door",
		)
		globalThis.__edit_touch.set(false)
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
		globalThis.__edit_touch.set(false)
	}
})

// ── the sequence: what the screen holds, step by step ────────────────────

test("the field door waits for the note's own view — a switch shows nothing of the note before", async () => {
	// The owner's flash, measured. A was open; B is switched to; the box
	// answers B's *value* first — a message the field editor does not render at
	// all — and before the fix the page opened the editor on the fields it
	// still held from A: controls and preview both showed the note before.
	const { component, target } = await open_A(false)
	assert.equal(shot(target).title, "A Title", "A is open on A's words")

	// B, with nothing answered for it yet
	globalThis.__edit_editing_id.set(B)
	await tick()
	assert.equal(shot(target).open, false, "no message, no editor")
	shows_none(shot(target), "A Title", "A body")

	// B's value arrives — not the field door's message
	echo(`chunks/${B}/value`, VALUE_B)
	await tick()
	assert.equal(shot(target).open, false, "a note's value is not the field editor's message")
	shows_none(shot(target), "A Title", "A body")

	// B's own view arrives: B's words, in the controls and in the pane
	echo(`chunks/${B}`, VIEW_B)
	await tick()
	assert.deepEqual(shot(target), {
		open: true,
		title: "B Title",
		body: "B body",
		preview: "B Title <p>B body</p>\n",
	})
	component.$destroy()
})

test("the raw door waits for the note's own value — a view fills the pane, never the textarea", async () => {
	const { component, target } = await open_A(true)
	assert.equal(shot(target).body, VALUE_A, "the textarea is A's own value")

	globalThis.__edit_editing_id.set(B)
	await tick()
	assert.equal(shot(target).open, false, "no value, no raw door")
	shows_none(shot(target), "A Title", "A body")

	// B's view arrives first: it is the pane's message, not the textarea's
	echo(`chunks/${B}`, VIEW_B)
	await tick()
	assert.equal(shot(target).open, false, "a view is not the raw door's message")

	// B's value arrives: the raw door's text, and the pane the view gave it
	echo(`chunks/${B}/value`, VALUE_B)
	await tick()
	const screen = shot(target)
	assert.equal(screen.open, true, "the value is the raw door's message")
	assert.equal(screen.body, VALUE_B, "the textarea is B's value, whole")
	assert.ok(screen.preview.includes("B Title"), screen.preview)
	assert.ok(screen.preview.includes("B body"), screen.preview)
	shows_none(screen, "A Title", "A body")
	component.$destroy()
})

test("a create opens at once on its seed, in both doors — never on the note before", async () => {
	const seed = { title: "C Title", body: "C body", parents: [] }

	// The field door, after another note held the page: A is open, so the
	// page's bound `fields` copy is A's — the object a fresh child took as its
	// own before the fix, over its `seed ?? …` default.
	const field = await open_A(false)
	assert.equal(shot(field.target).title, "A Title")

	// `store.js`'s `actions.chunks.new`: the draft names C and the editor opens
	// on it at once — nothing at all has answered for C
	globalThis.__edit_draft.set({ id: C, fields: seed })
	globalThis.__edit_editing_id.set(C)
	await tick()
	assert.deepEqual(shot(field.target), {
		open: true,
		title: "C Title",
		body: "C body",
		preview: "C Title <p>C body</p>\n",
	})

	// The box answers with C's view: C's fields stand, and the draft retires
	echo(`chunks/${C}`, view_of(C, "C Title", "C body"))
	await tick()
	assert.equal(draft_now(), undefined, "the answered draft is no draft")
	field.component.$destroy()

	// The raw door: the seed keeps the create's instant — the pane shows the
	// writer's own words — but the textarea's text is the note's *value*, and
	// nothing here assembles one out of fields (2026-09-25)
	const raw = await open_A(true)
	globalThis.__edit_draft.set({ id: C, fields: seed })
	globalThis.__edit_editing_id.set(C)
	await tick()
	const screen = shot(raw.target)
	assert.equal(screen.open, true, "a create is an instant in the raw door too")
	assert.equal(screen.body, "", "the seed is not the textarea's text")
	assert.ok(screen.preview.includes("C Title"), screen.preview)
	assert.ok(screen.preview.includes("C body"), screen.preview)
	shows_none(screen, "A Title", "A body")
	raw.component.$destroy()
})

test("a switch mid-sentence carries none of A's words into B, and A's land in A", async () => {
	const { component, target } = await open_A(false)
	// B's view is already cached — the well's card asked the box for the row it
	// drew — which is the switch the old gate never even closed on: the field
	// editor stayed mounted and took its per-note state (`typed`, `base`, the
	// fields) along to B.
	globalThis.__edit_views.set(`chunks/${B}`, VIEW_B)
	const title = target.nodes().find((n) => has_class(n, "title"))
	title.type("A Title, typed into")
	await tick()
	assert.equal(shot(target).title, "A Title, typed into")
	// The switch lands inside the half-second autosave window: no save has gone
	// out yet — the words are only in the editor that is about to leave
	assert.equal(globalThis.__edit_sends.length, 0, "the autosave has not fired")

	globalThis.__edit_editing_id.set(B)
	await tick()
	assert.deepEqual(shot(target), {
		open: true,
		title: "B Title",
		body: "B body",
		preview: "B Title <p>B body</p>\n",
	})
	shows_none(shot(target), "A Title, typed into")

	// …and the words typed into A went to A: one patch, A's fields, A's own
	// base. Left in the mounted child, the next save would have carried them to
	// B — a conflict copy of the wrong note at best.
	const [send] = globalThis.__edit_sends
	assert.equal(send?.resource, `chunks/${A}/patch`, `A's own door: ${JSON.stringify(send)}`)
	assert.deepEqual(JSON.parse(send.value), {
		title: "A Title, typed into",
		body: "A body",
		parents: [],
		access: [],
		base: VIEW_A.value_hash,
	})
	component.$destroy()
})

test("the preview pane is the device's explicit call — not the width's", () => {
	// `explicit_preview` replaced `wants_preview || !$is_touch$`, which forced
	// the pane open on a wide screen and shut on a phone without either asking
	// (owner's ruling, 2026-09-25: the drawer's row is the backdoor from any
	// device, and the width decides nothing). The pane is `display: none`
	// without the `showing_preview` class, so the class is what tells them
	// apart — and the eye that flips the setting is offered on both poses now,
	// because a desktop could not turn the pane off before.
	globalThis.__edit_views.set(`chunks/${ID}`, VIEW)
	globalThis.__edit_views.set(`chunks/${ID}/value`, VALUE)
	const pane_class = () =>
		/<div class="(preview-c[^"]*)"/.exec(Edit.render({ id: ID }).html)?.[1] ?? "(no pane)"
	const pane_up = () => /showing_preview/.test(pane_class())
	try {
		settings(false, false)
		globalThis.__edit_touch.set(false)
		assert.equal(pane_up(), false, `a desktop that never asked shows no pane: ${pane_class()}`)
		globalThis.__edit_touch.set(true)
		assert.equal(
			pane_up(),
			false,
			`and neither does a phone — width decides nothing: ${pane_class()}`,
		)
		assert.match(
			Edit.render({ id: ID }).html,
			/class="preview-btn/,
			"the eye is offered on every screen, not a phone's alone",
		)
		settings(false, true)
		assert.equal(pane_up(), true, `a phone that asked for the pane gets it: ${pane_class()}`)
		globalThis.__edit_touch.set(false)
		assert.equal(pane_up(), true, `and so does a desktop — the same setting: ${pane_class()}`)
	} finally {
		globalThis.__edit_touch.set(false)
	}
})

// ── the rail: what each door's column offers, and where a button may go ─────

/**
 * Open the note in the door asked for, on the device's own settings. Both
 * doors get the same note; the rail is what differs.
 */
const open_ID = async (raw, { preview = false, details = false } = {}) => {
	globalThis.__edit_settings.set({
		raw_editor: raw,
		explicit_preview: preview,
		showing_details: details,
	})
	reset_world()
	globalThis.__edit_views.set(`chunks/${ID}`, VIEW)
	globalThis.__edit_views.set(`chunks/${ID}/value`, VALUE)
	globalThis.__edit_editing_id.set(ID)
	const mounted = mount()
	await tick()
	return mounted
}

/** Every button on the screen, by its title — the rail is what the titles are */
const rail_titles = (target) =>
	target
		.nodes()
		.filter((n) => n.tag === "button" && n.attributes?.title)
		.map((n) => n.attributes.title)

/** Press a button by its title, as a tap would */
const press = (target, title) => {
	const button = target
		.nodes()
		.find((n) => n.tag === "button" && n.attributes?.title === title)
	assert.ok(
		button,
		`a button titled '${title}' is on screen: ${rail_titles(target).join(", ")}`,
	)
	for (const handler of button.listeners.get("click") ?? [])
		handler.call(button, { type: "click", target: button, currentTarget: button })
	return button
}

const on_screen = (target, name) => target.nodes().some((n) => has_class(n, name))

/**
 * **The field door's column keeps none of the block's furniture.** The
 * details card says what the block says (the owner, the stamps, the faces)
 * and `Copy Id` copies the claim — neither has anything to say to a reader
 * of the note, who never sees the block (`docs/notes.md`, "The touch
 * editor"). The card goes with its toggle: a pane with no button to turn it
 * off is a pane nobody can close.
 */
test("the field door's rail is the writer's, not the block's", async () => {
	const { component, target } = await open_ID(false)
	const titles = rail_titles(target)
	for (const gone of ["Toggle Details", "Copy Id"])
		assert.ok(!titles.includes(gone), `'${gone}' belongs to the raw door: ${titles}`)
	for (const kept of ["Insert Emoji", "Insert media", "History"])
		assert.ok(titles.includes(kept), `the column keeps '${kept}': ${titles}`)
	assert.ok(!on_screen(target, "details"), "and no details card stands without one")
	component.$destroy()
})

/**
 * **A pane the field door cannot put away is not shown there.** `showing_details`
 * is a *device* setting (`store.js`'s `local_settings$`), and its only door is
 * the raw editor's own action row (`Edit.svelte`, the `{#if raw}` around
 * `Toggle Details`) — so a device that turned it on in the raw door would wear
 * the card in the field door with no button anywhere to close it (owner,
 * 2026-10-06: *if its the field editor (don't show the details if the raw
 * editor view turned those on) bc the field editor has no way to turn them
 * off*). The gate is `enabled && raw`, and this is the cell for the `&& raw`.
 */
test("the field door stands no pane it has no door for", async () => {
	const field = await open_ID(false, { details: true })
	assert.ok(
		!on_screen(field.target, "details"),
		"the field door shows no details card, whatever the device asked for",
	)
	field.component.$destroy()
	// …and the door that carries the toggle still stands it, or the gate would
	// be a removal dressed as a fix
	const raw = await open_ID(true, { details: true })
	assert.ok(
		on_screen(raw.target, "details"),
		"the raw door, which carries the toggle, still stands the card",
	)
	raw.component.$destroy()
});

/** …and the raw door, which is the mount's editor, keeps all of it */
test("the raw door's rail still holds the block's own buttons", async () => {
	const { component, target } = await open_ID(true, { details: true })
	const titles = rail_titles(target)
	for (const kept of [
		"Toggle Details",
		"Copy Id",
		"History",
		"Insert Emoji",
		"Insert media",
	])
		assert.ok(titles.includes(kept), `the raw door keeps '${kept}': ${titles}`)
	assert.ok(on_screen(target, "details"), "and its card is up when the setting says so")
	component.$destroy()
})

/**
 * **One rule, two bindings — the doors cannot drift.** Enter on a `- ` line
 * continued the list in the raw textarea and did nothing in the field
 * editor's body, because the rules lived inline in one door. They now live
 * once (`pages/keys.js`) and both controls bind them, so this cell drives the
 * same keys at whichever door is open and reads back the same body and
 * caret: unbinding either door fails here. **Both owner-approved list quirks
 * are in the table too** — the ordered number counted on, and an empty item
 * leaving the list — because the field editor gets them only by binding the
 * same rule, and that is a claim to assert, not to assume.
 */
test("both doors answer the same key the same way", async () => {
	const CASES = [
		{ on: "keypress", key: "Enter", v: "- one", at: 5, after: "- one\n- ", caret: [8, 8] },
		{ on: "keypress", key: "Enter", v: "1. one", at: 6, after: "1. one\n2. ", caret: [10, 10] },
		{ on: "keypress", key: "Enter", v: "- one\n- ", at: 8, after: "- one\n", caret: [6, 6] },
		{ on: "keypress", key: "[", v: "abc", at: [0, 3], after: "[abc]", caret: [1, 4] },
		{
			on: "keydown",
			key: "Tab",
			v: "one\ntwo",
			at: [0, 7],
			after: "\tone\n\ttwo",
			caret: [0, 9],
		},
	]
	for (const raw of [false, true]) {
		const where = raw ? "the raw door" : "the field door"
		const { component, target } = await open_ID(raw)
		const area = target.nodes().find((n) => n.tag === "textarea")
		assert.ok(area, `${where}: a textarea to type in`)
		for (const { on, key, v, at, after, caret } of CASES) {
			area.value = v
			const [s0, s1] = Array.isArray(at) ? at : [at, at]
			area.selectionStart = s0
			area.selectionEnd = s1
			area.fire(on, { key })
			assert.equal(area.value, after, `${where}: ${key} on '${v}'`)
			assert.deepEqual(
				[area.selectionStart, area.selectionEnd],
				caret,
				`${where}: ${key} caret on '${v}'`,
			)
		}
		// The key rules arm the half-second autosave. Let it land inside this
		// cell — a destroyed editor's timer is not actually cancelled, and a
		// later cell's `sends_within` must not be answered by this one's.
		await new Promise((resume) => setTimeout(resume, 600))
		component.$destroy()
	}
	globalThis.__edit_sends = []
})

/**
 * **No button in this column takes the writer out of the note.** The history
 * door used to navigate to `/history/:id`, and navigating unmounts the
 * editor — the note you were writing left the screen to show you the note
 * you were writing, and the field editor's half-second debounce went with it
 * (owner, 2026-10-05). It opens the house dialog over the editor instead
 * (`Modal`: the screen on a finger, a left plate on a desk): the panel mounts,
 * no route is asked for, the editor and its words stay, and pressing it again
 * puts it away. Both doors, because the route was both doors' fault.
 */
test("history opens over the editor, and asks for no route — in either door", async () => {
	for (const raw of [false, true]) {
		const { component, target } = await open_ID(raw)
		const where = raw ? "the raw door" : "the field door"
		press(target, "History")
		await tick()
		assert.ok(on_screen(target, "modal"), `${where}: the panel is the house dialog`)
		assert.deepEqual(globalThis.__edit_navigated, [], `${where}: no route was asked for`)
		assert.ok(shot(target).open, `${where}: the editor is still mounted`)
		if (!raw) assert.equal(shot(target).title, "Trip", `${where}: the note is still open`)

		press(target, "History")
		await tick()
		assert.ok(!on_screen(target, "modal"), `${where}: pressed again, it is away`)
		assert.deepEqual(globalThis.__edit_navigated, [], `${where}: still no route`)
		component.$destroy()
	}
})

/**
 * **The pointer peels the panel's pose, and it does so live.** A finger gets
 * the screen (`Modal`'s `full`), a desk a plate hung off the left edge
 * (`Modal`'s `left`) — the width decides neither, because a narrow desktop
 * window is still a desk (owner, 2026-10-06: *is touch device, nothing
 * related to viewport size*). The flip is `is_touch$`'s own `change` (a mouse
 * plugged into a tablet), so the panel must re-pose **without a remount**:
 * the same dialog, a different class. The editor stays behind it either way.
 */
test("the history panel wears the pointer's pose, and re-poses on a flip", async () => {
	const dialog = (target) => target.nodes().find((n) => has_class(n, "modal"))
	try {
		globalThis.__edit_touch.set(false)
		const { component, target } = await open_ID(false)
		for (const [touch, on, off] of [
			[false, "left", "full"],
			[true, "full", "left"],
		]) {
			globalThis.__edit_touch.set(touch)
			if (!dialog(target)) press(target, "History")
			await tick()
			const pose = dialog(target)
			assert.ok(pose, "the panel is the house dialog")
			assert.ok(pose.classList.contains(on), `${touch ? "a finger" : "a desk"} gets '${on}'`)
			assert.ok(!pose.classList.contains(off), `…and not '${off}'`)
			assert.ok(shot(target).open, "the editor is still mounted behind it")
		}
		component.$destroy()
	} finally {
		globalThis.__edit_touch.set(false)
	}
})

/**
 * **A panel is not a page, and a guest does not pad the plate.** `History` is
 * one listing behind two doors, and the page on `/history/:id` scrolls under
 * the island's chrome: `padding-bottom: 40vh` is room for that chrome to
 * scroll past, and the `100vw` notch arithmetic measures the centred column's
 * lean from the viewport's edge. Neither is true of the editor's panel — a
 * plate that stands off the edge and never scrolls past anything, whose own
 * padding is already the margin every row wants — so `embedded` drops both and
 * adds no padding of its own (owner, 2026-10-08: *its container is really
 * chunky … both the popup's padding and its own*). A finger's panel *is* the
 * screen, so there the page's own arithmetic is right again and the sheet owes
 * the phone's insets. The route door keeps every bit of it.
 */
test("the embedded listing adds no padding of its own to the plate", () => {
	const src = readFileSync(new URL("./History.svelte", import.meta.url), "utf8")
	const block = (at) => src.slice(at, src.indexOf("}", at) + 1)
	const embedded = block(src.indexOf(".history.embedded {"))
	assert.ok(embedded.length > 1, "there is an embedded variant")
	assert.ok(!/40vh/.test(embedded), "the plate carries no page-bottom air")
	assert.match(embedded, /padding-top: 0/, "it adds no top padding to the plate")
	assert.match(embedded, /padding-inline: 0/, "nor a side margin")
	assert.match(embedded, /padding-bottom: 0/, "nor a bottom one")
	assert.match(embedded, /--notch-inset:/, "but keeps its own notch arithmetic")
	assert.match(embedded, /overflow-y:\s*auto/, "the listing owns its scroller")
	const coarse = src.slice(src.indexOf("@media (pointer: coarse)"))
	assert.match(
		coarse,
		/\.history\.embedded[\s\S]*?env\(safe-area-inset/,
		"a finger's screen owes the phone's own insets",
	)
	assert.match(src, /\.history \{[\s\S]*?padding-bottom: 40vh/, "the page door keeps it")
})

/**
 * **The refusal the writer can see, in the field door.** `FieldEditor` stands
 * the server's sentence in the editor itself, because on a phone the editor
 * *is* the screen and the island's notification stack (`Notifications.svelte`,
 * mounted by `Index.svelte`) is a card behind its plate. This pins the whole
 * page the writer is looking at, not the child alone: the field door, the
 * sentence in its plate, and the words that are still there.
 */
const sends_within = async (n, ms = 3000) => {
	const until = Date.now() + ms
	while (globalThis.__edit_sends.length < n && Date.now() < until)
		await new Promise((resume) => setTimeout(resume, 25))
	return globalThis.__edit_sends
}

test("a refused save says so in the field door's editor, not only in the stack", async () => {
	const { component, target } = await open_ID(false)
	globalThis.__edit_reject = "no access to this note"
	const title = target.nodes().find((n) => has_class(n, "title"))
	const typed = "Trip, renamed"
	title.type(typed)

	await sends_within(1)
	// One turn for the rejected save's handler to run.
	await new Promise((resume) => setTimeout(resume, 0))
	await tick()
	assert.ok(
		text_of(target).includes("Your words are still here."),
		`the refusal is in the editor: ${text_of(target)}`,
	)
	// …and the words it is about are still in the control it is about.
	assert.equal(shot(target).title, typed, "the refused words are kept, not lost")
	component.$destroy()
	globalThis.__edit_reject = undefined
})

/** The title control with the writer's caret in it — the focus the page reads */
const caret_in_title = (target, at) => {
	const title = target.nodes().find((n) => has_class(n, "title"))
	assert.ok(title, "the field editor's title is on screen")
	title.selectionStart = at
	title.selectionEnd = at
	for (const handler of title.listeners.get("focus") ?? [])
		handler.call(title, { type: "focus", target: title, currentTarget: title })
	return title
}

/** Choose one file by dropping it on the editor, as a drag would */
const drop_one = (target) => {
	const container = target.nodes().find((n) => has_class(n, "container"))
	assert.ok(container, "the editor's plate is on screen")
	const event = { type: "drop", dataTransfer: { files: [{}] }, preventDefault() {} }
	for (const handler of container.listeners.get("drop") ?? [])
		handler.call(container, event)
}

/** Let the media write's promise chain land (post → selected → typeout) */
const a_turn = () => new Promise((resume) => setTimeout(resume, 0))

/**
 * Paste one file into the editor, as a screenshot from the clipboard
 * arrives. The `paste` event bubbles from whichever control has the writer's
 * caret, so the door is the container's own listener — the field editor's
 * body carries none.
 */
const paste_one = (target, files = [{}]) => {
	const container = target.nodes().find((n) => has_class(n, "container"))
	assert.ok(container, "the editor's plate is on screen")
	const event = {
		type: "paste",
		clipboardData: { files },
		preventDefault() {},
		stopPropagation() {},
	}
	for (const handler of container.listeners.get("paste") ?? [])
		handler.call(container, event)
}

/**
 * Paste **words** into the editor. Over the note's guard they are a file, so
 * the rule makes one and attaches it (`comps/insert.js::INSERT_BUDGET`);
 * this is the paste whose words a refused record owes back.
 */
const paste_words = (target, text) => {
	const container = target.nodes().find((n) => has_class(n, "container"))
	assert.ok(container, "the editor's plate is on screen")
	const event = {
		type: "paste",
		clipboardData: { files: [], types: ["text/plain"], getData: () => text },
		preventDefault() {},
		stopPropagation() {},
	}
	for (const handler of container.listeners.get("paste") ?? [])
		handler.call(container, event)
}

/**
 * **The emoji follows the caret; an embed does not.** The media write used to
 * follow the caret too, so choosing an image with the title (a note's *name*)
 * focused wrote `(image/<id>)` into the name — nobody's intent, and the
 * opposite of what `body_selection` tells the same media door. These cells
 * pin both halves of the rule through the door a phone actually gets.
 */
test("an image chosen with the title focused lands in the body, not the name", async () => {
	const { component, target } = await open_ID(false)
	const title = caret_in_title(target, 4) // the writer is renaming the note
	const body = target.nodes().find((n) => n.tag === "textarea")
	const before = body.value

	drop_one(target)
	await a_turn()
	await tick()

	assert.equal(
		body.value,
		`${before}(image/abcd_efgh_ijkl_mnop)`,
		"the embed is body syntax, at the body's end",
	)
	assert.equal(title.value, "Trip", "the note's name is untouched")
	component.$destroy()
})

test("one image over a body selection writes the route into the body", async () => {
	const { component, target } = await open_ID(false)
	// The title holds the focus, but the *body's* selection is what the
	// one-file route asks about and replaces (`FieldEditor.body_selection`).
	const title = caret_in_title(target, 4)
	const body = target.nodes().find((n) => n.tag === "textarea")
	const at = body.value.indexOf("socks")
	body.selectionStart = at
	body.selectionEnd = at + "socks".length
	const route = "/kurji/abcd_efgh_ijkl_mnop"
	const expected = `${body.value.slice(0, at)}${route}${body.value.slice(at + 5)}`

	drop_one(target)
	await a_turn()
	await tick()

	assert.equal(body.value, expected, "the route replaces the body's selection")
	assert.equal(title.value, "Trip", "and the name is untouched")
	component.$destroy()
})

/**
 * **A pasted screenshot reaches the field door.** The raw textarea has its
 * own `paste` binding and always could; the field editor's body had none, so
 * the owner's *"I can't paste charts or files in the notes? it just pastes
 * the id?"* (2026-10-06) was the field door silently letting the browser try
 * to paste bytes into a text control. The same road a drop takes —
 * `add_media_from_files` → the rule — now answers a paste wherever the caret
 * is.
 */
test("a pasted file reaches the field door's body", async () => {
	const { component, target } = await open_ID(false)
	const body = target.nodes().find((n) => n.tag === "textarea")
	const before = body.value

	paste_one(target)
	await a_turn()
	await tick()

	assert.equal(
		body.value,
		`${before}(image/abcd_efgh_ijkl_mnop)`,
		"the pasted file's embed lands in the field door's body",
	)
	component.$destroy()
})

/**
 * **The whole road, not just the door**: a pasted csv is a table in the
 * field door's body, not the bare id the old ternary would have written. The
 * rule's own kinds are held kind-by-kind in `comps/insert.test.js`; this is
 * the page proving it is wired, file facts and all.
 */
test("a pasted csv is a table in the field door's body", async () => {
	const { component, target } = await open_ID(false)
	const body = target.nodes().find((n) => n.tag === "textarea")
	const before = body.value
	const csv = "name,age\nAnn,3\n"
	const file = {
		name: "report.csv",
		size: csv.length,
		type: "text/csv",
		text: async () => csv,
	}

	paste_one(target, [file])
	await a_turn()
	await tick()

	assert.equal(
		body.value,
		`${before}| name | age |\n| --- | --- |\n| Ann | 3 |`,
		"the pasted csv's table lands, not its id",
	)
	component.$destroy()
})

/**
 * **A refused record owes the paste's words back** (`common/clipboard.js`'s
 * `insert` leg, which tavla keeps in `lib/attach.js::give_back`). An
 * over-guard paste is the person's words turned into a file; if the upload
 * door refuses that file, the note must get the words, not a silence — the
 * door's `post_many` resolves with what landed, so an absent record *is* the
 * refusal (`batch_upload` swallows the failure).
 */
test("a refused upload of an over-guard paste owes the words back", async () => {
	const { component, target } = await open_ID(true)
	const body = target.nodes().find((n) => n.tag === "textarea")
	assert.ok(body, "the raw door's own textarea is on screen")
	const before = body.value
	// **A line over the budget**, because what this cell is about is the
	// *filing*: a paste that fits is the browser's own and never reaches the
	// upload door at all (`comps/insert.js::INSERT_BUDGET`).
	const words = Array.from({ length: INSERT_BUDGET.lines + 1 }, (_, i) => `line ${i + 1}`).join("\n")

	globalThis.__edit_media_refuse = true
	paste_words(target, words)
	await a_turn()
	await tick()

	assert.ok(
		body.value.includes(words),
		`the refused paste's words are back: ${JSON.stringify(body.value)}`,
	)
	assert.equal(body.value.split(words).length - 1, 1, "…the words once, not twice")
	assert.ok(body.value.length > before.length, "…and the note grew rather than emptied")
	component.$destroy()
})

test("a reader's raw door is readonly and offers no writing door", async () => {
	// The raw door is the other mount of the same rule: a reader may read and
	// copy the whole note — the block included, that is the door's nature — and
	// no keystroke, paste, drop or typeout is theirs.
	globalThis.__edit_settings.set({
		raw_editor: true,
		explicit_preview: false,
		showing_details: false,
	})
	reset_world()
	globalThis.__edit_views.set(`chunks/${ID}`, {
		...VIEW,
		props: { ...VIEW.props, access: [{ user: "nina", access: "Read" }] },
	})
	globalThis.__edit_views.set(`chunks/${ID}/value`, VALUE)
	globalThis.__edit_editing_id.set(ID)
	globalThis.__edit_claims.user = "nina"
	const { component, target } = mount()
	await tick()

	const textarea = target.nodes().find((n) => n.tag === "textarea")
	assert.ok(textarea, "the raw textarea is on screen")
	// Svelte writes `readonly` as the control's property (not a DOM attribute)
	assert.equal(textarea.readOnly, true, "a reader cannot type")
	for (const title of ["Insert Emoji", "Insert media"]) {
		assert.ok(
			!target.nodes().some((n) => (n.attributes.title ?? "").includes(title)),
			`a reader gets no ${title} door`,
		)
	}

	// Hand-delivered anyway: the gate is the rule, not the browser. A
	// destroyed editor's autosave is not actually cancelled (`debounce_clear`
	// clears the generator, not its timeout — `@utils/timeout`), so a previous
	// cell's 500 ms timer can land here; let it land first, then clear.
	await new Promise((resume) => setTimeout(resume, 600))
	globalThis.__edit_sends = []
	textarea.type("nina was here")
	await new Promise((resume) => setTimeout(resume, 700))
	assert.deepEqual(
		globalThis.__edit_sends,
		[],
		"a reader's keystroke never reaches the box",
	)
	component.$destroy()
})

test("the raw door's hacks are real edits, not a scripted value write", () => {
	// **The device-shaped proof is the pixels lane's `undo.mjs`** (real
	// chromium, a real Ctrl+Z: the person's typing survives the hack). This is
	// the source-shaped guard beside it — the raw door hands a rule's answer to
	// the pipeline (`type_edit`), and the wholesale `set_editor` write
	// (`.value =` plus a re-seated caret) that ended the field's undo is gone.
	const src = readFileSync(new URL("./Edit.svelte", import.meta.url), "utf8")
	assert.match(src, /import \{ type_edit \} from "\.\/type_edit\.js"/, "the pipeline is imported")
	assert.ok(
		(src.match(/type_edit\(/g) ?? []).length >= 3,
		"the two keys and the typeout all land through it"
	)
	assert.doesNotMatch(src, /function set_editor/, "the scripted write is gone")
	assert.doesNotMatch(src, /update_value_debounce\(next\)/, "so is the hand-called save")
})

test("Edit.svelte still compiles, and no export goes unused", () => {
	const src = readFileSync(new URL("./Edit.svelte", import.meta.url), "utf8")
	const { warnings } = compile(src, { generate: "dom", filename: "Edit.svelte" })
	assert.ok(
		!warnings.some((w) => w.code === "unused-export-let"),
		warnings.map((w) => w.message).join("; "),
	)
})
