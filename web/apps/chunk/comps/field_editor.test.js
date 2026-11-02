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
 *
 * ## The lane that can type (2026-09-24)
 *
 * SSR renders no control to type into, and the repo has no DOM lane — which is
 * why CH-4's `bind:value` was pinned as a compiled *shape* while the save it
 * feeds was pinned nowhere. That was the hole the owner fell into: the body
 * binding wrote `fields.body = this.value` **in place**, and every snapshot
 * the editor kept (`saved = fields`) aliased the live object. After a note
 * opened,
 * `saved === fields`, so one keystroke mutated the confirmation along with the
 * fields, `dirty()` (a value comparison) stayed false, and `save()` returned at
 * its own gate. Nothing was ever sent — neither by the debounced autosave nor
 * by `flush()`. The preview still followed (Svelte invalidates an object even
 * when its identity hasn't changed), so it *looked* like it worked.
 *
 * So this file brings the smallest DOM that can type: the same component
 * compiled `generate: "dom"`, mounted on a few nodes that implement exactly
 * what `svelte/internal` calls (`createElement`, `createTextNode`,
 * `appendChild`, `insertBefore`, `setAttribute`, `addEventListener`).
 * `Fake_node.type()` is the keystroke: by the time an `input` event fires, the
 * browser has already put the character in the control's `value`, and the
 * handler the component registered reads it off `this.value` — so the write
 * comes first, then every handler the component registered, in order.
 *
 * ## The caret, and the race under it (2026-09-25)
 *
 * Three more pins, from the owner's report that *"sometimes at the end of
 * editing a line the caret will jump down 1 line"*. A pass that changes
 * nothing must write nothing (the body's `bind:value` was unguarded, CH-4, and
 * is now the `keep_value` action — a counting setter proves the pass writes no
 * more). The echo of the writer's own save must not rewrite the control: a
 * view's body carries the format's frame newline (`notci`'s `build`),
 * `fields_of` takes exactly one off, and without that a save echoed back is a
 * *real* value change — the caret to the end, down one line. And a save's
 * confirmation must not disown keystrokes that arrived while it was in flight
 * (or its echo replaces the newer words and `dirty()` then reads them as
 * saved). The fake `db` grew a subscriber registry and a holdable
 * `send_promise` for these: `echo()` pushes a view down a live subscription,
 * `hold_saves()`/`release_save()` put the box's reply where a typing finger
 * can overtake it.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { registerHooks } from "node:module"
import { readFileSync, existsSync } from "node:fs"
import { compile } from "svelte/compiler"
import { bind } from "svelte/internal"
import { tick } from "svelte"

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
/** Live subscribers per resource, so a test can push an echo down one */
globalThis.__field_editor_subs = new Map()
/** The ids the editor retired a draft for (`store.js`'s `draft_answered`) */
globalThis.__field_editor_answered = []
/** Every write the editor has handed the fake box (`db.send_promise`) */
globalThis.__field_editor_sends = []
/** Are saves held for release? (`hold_saves`/`release_save` below) */
globalThis.__field_editor_hold = false
globalThis.__field_editor_pending = []
/**
 * What the fake box answers with, when a test wants a refusal: a non-empty
 * reason makes `send_promise` reject with it (the real door's
 * `([reason]) => …`). `undefined` is the ordinary `Ok`.
 */
globalThis.__field_editor_reject = undefined
/**
 * A fake *box* (`open_box` below), when a test wants one: chunk's own write
 * rules — a birth, a refusal, a fast-forward, a conflict copy — which the
 * editor's reply cannot tell apart from an ordinary `Ok`. `undefined` is the
 * plain door every other cell in this file uses.
 */
globalThis.__field_editor_box = undefined
/** The viewer's claims (`@stores/user`), stubbed like the store next to it */
globalThis.__field_editor_claims = {}
/**
 * Is the save the editor is making still only a promise here — in this
 * device's queue, with no box to name a version? (store.js's `parked`.)
 */
globalThis.__field_editor_parked = false

/**
 * `FieldEditor`'s two seams: `../store` (a socket, a bridge, an island's
 * whole world) and the chrome/notification stores. Nothing here dials, and
 * nothing here mounts. The store double is `data:`-shaped on purpose — it
 * imports nothing, so the loader cannot recursively stub itself.
 */
const STORE = `data:text/javascript,${encodeURIComponent(`
export const db = {
	subscribeTo(resource, opts) {
		const subs = globalThis.__field_editor_subs
		return {
			subscribe(fn) {
				const views = globalThis.__field_editor_views
				const v = views.has(resource)
					? views.get(resource)
					: opts && "init_with" in opts
					  ? opts.init_with
					  : undefined
				fn(v)
				if (!subs.has(resource)) subs.set(resource, new Set())
				subs.get(resource).add(fn)
				return () => subs.get(resource)?.delete(fn)
			},
		}
	},
	maybe_request_update() {},
	// The door a save goes through. The shape is the real db's — one
	// argument, a resource and a value — and the call is recorded, because
	// "did a keystroke reach the box" is the question no render can answer.
	// A test that needs the writer to type *during* the flight holds the
	// reply (hold_saves) and lands it when it says so (release_save).
	send_promise(args) {
		globalThis.__field_editor_sends.push(args)
		if (globalThis.__field_editor_box) return globalThis.__field_editor_box(args)
		const refused = globalThis.__field_editor_reject
		if (refused) return Promise.reject([refused])
		if (globalThis.__field_editor_hold)
			return new Promise((resolve, reject) =>
				globalThis.__field_editor_pending.push({ resolve, reject })
			)
		return Promise.resolve(["ok"])
	},
	status: 0,
}
/**
 * store.js's parked(id) — is this save still only a promise here? The real one
 * reads the shell's journal (pending$) and a socket's own queue; the rule it
 * applies is pinned by itself (pages/fields.test.js), and a test here says
 * which side of it the editor stands on.
 */
export const parked = (id) => globalThis.__field_editor_parked === true
export const actions = { chunks: { search: () => Promise.resolve([]) } }
export const draft_answered = (id) => globalThis.__field_editor_answered.push(id)
export default { db, actions, draft_answered }
`)}`

registerHooks({
	resolve(spec, ctx, next) {
		if (spec === "../store") return next(STORE, ctx)
		if (/stores\/notifications$/.test(spec))
			return next("data:text/javascript,export default { add() {}, addError() {} }", ctx)
		if (/stores\/user$/.test(spec))
			return next(
				"data:text/javascript,export const user_claims = (globalThis.__field_editor_claims ??= {})",
				ctx,
			)
		if (/stores\/status$/.test(spec))
			return next("data:text/javascript,export const setStatus = (v) => v", ctx)
		if (/stores\/chrome$/.test(spec))
			return next("data:text/javascript,export const report = (p) => p", ctx)
		const aliased = alias_of(spec)
		if (aliased) return next((with_extension(aliased.href) ?? aliased).href, ctx)
		return next(spec, ctx)
	},
	load(url, ctx, next) {
		const file = new URL(url)
		if (!file.pathname.endsWith(".svelte")) return next(url, ctx)
		file.search = ""
		const source = readFileSync(file, "utf8")
		const { js } = compile(source, {
			filename: file.pathname,
			// `./FieldEditor.svelte?dom` is the same component for the DOM:
			// a query keeps the two compiles apart in the module cache while
			// still resolving `../store` and the aliases against the real file.
			generate: new URL(url).searchParams.has("dom") ? "dom" : "ssr",
		})
		return { format: "module", source: js.code, shortCircuit: true }
	},
})

const FieldEditor = (await import("./FieldEditor.svelte")).default
const FieldEditor_dom = (await import("./FieldEditor.svelte?dom")).default
// The two rules the component holds out (a `.svelte` cannot be imported here
// without the compiler, and a rule in a component's markup cannot be pinned at
// all): where a typeout lands, and the sentence a refusal stands in.
const { typeout_target } = await import("./typeout.js")
const { refusal_sentence } = await import("./refusal.js")
// The local echo the cards are drawn from — the real module, so a cell can
// read back what the editor saved (`owed.js`)
const { forget, owed_of } = await import("../owed.js")

/**
 * The viewer these tests write as by default: the note's owner. The island is
 * behind the shell's `Gate`, which resolves `/auth/user` before the editor
 * mounts, so `user_claims.user` is always set in the real app; the share
 * tests below move it with `claims()`.
 */
globalThis.__field_editor_claims.user = "john"

/** The note the owner wrote in the raw editor, as the box holds it */
const ID = "riguh_habuf"
const WORDS = "With **no draft and no id** (a fresh editor before the route settles)…"
const view = () => ({
	id: ID,
	props: { title: "New Chunk", parents: [] },
	body: WORDS,
	value_hash: "8811",
	// The box's Edit view names the owner: the level rule reads it
	// (`pages/fields.js`'s `level_of`), and a writer is the note's owner.
	owner: "john",
})
/** What `actions.chunks.new()` opened the editor on (`store.js`) */
const seed = () => ({ title: "New Chunk", body: "", parents: [], access: [] })

const render = (props) => FieldEditor.render(props).html

const title_of = (html) => /<input[^>]*class="title[^"]*"[^>]*value="([^"]*)"/.exec(html)?.[1]

test("a note the box has answered for opens on the box's fields", () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const html = render({ id: ID })
	assert.equal(title_of(html), "New Chunk", "the title field is the view's title")
	// The body is no longer a bound control (the caret guard, 2026-09-25): SSR
	// renders it empty and the `keep_value` action seeds it on mount, so the
	// body's words are read from the mounted control instead.
	const { component, control } = mount({ id: ID })
	assert.equal(control("textarea").value, WORDS, "the body control is the view's body")
	component.$destroy()
})

test("a create's seed does not freeze the editor on the create's fields", () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_answered = []
	// store.js: "the editor opens on those fields at once, and the view
	// replaces them when the box answers". The writer typed nothing here, so
	// there is nothing of theirs to protect — the box's words are the note's.
	const { component, control } = mount({ id: ID, seed: seed() })
	assert.equal(
		control("textarea").value,
		WORDS,
		"the view's body replaces the create's empty one",
	)
	// …and the box has answered for this note, so the create's draft stops
	// being a draft (`store.js`'s `draft_answered`): a seed left standing is
	// how the empty editor stayed empty minutes later (the audit's CH-5).
	assert.deepEqual(globalThis.__field_editor_answered, [ID])
	component.$destroy()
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

test("the title is bound, the body is written only by the guarded action", () => {
	// The caret itself has no lane here — chromium measures no jump for the
	// identical write, and WebKit, the engine the phone and the app use, is
	// not on this machine (the audit, sections 2.3 and 8) — so the compiled
	// shape is the pin: the title keeps Svelte's guarded `bind:value`, and
	// the body has no write of Svelte's at all. Its one writer is the
	// `keep_value` action, whose own guard is what makes a caret move over a
	// value that did not change impossible, whatever engine holds it
	// (2026-09-25).
	const { js } = compile(
		readFileSync(new URL("./FieldEditor.svelte", import.meta.url), "utf8"),
		{ generate: "dom", filename: "FieldEditor.svelte" },
	)
	// The title is bound: `set_input_value` inside Svelte's own
	// `input.value !== …` guard, so the title cannot jump.
	assert.match(js.code, /set_input_value\(input, \/\*fields\*\/ ctx\[\d+\]\.title\)/)
	assert.match(js.code, /input\.value !== \/\*fields\*\/ ctx\[\d+\]\.title/)
	// The body is not: no `set_input_value` for the textarea, and no bare
	// `textarea.value = …` in the fragment's update pass.
	assert.doesNotMatch(js.code, /set_input_value\(textarea/)
	assert.doesNotMatch(js.code, /textarea\.value\s*=/)
	// …it is the action's guarded write, and the guard is the point.
	assert.match(
		js.code,
		/keep_value_action\.update\.call\(null, \/\*fields\*\/ ctx\[\d+\]\.body\)/,
	)
	assert.match(js.code, /if \(node\.value !== next\) node\.value = next;/)
})

// ── the lane that can type ───────────────────────────────────────────────
/**
 * **A node with just enough Node in it.** `svelte/internal`'s DOM runtime
 * asks the document for elements and text, inserts them, sets attributes and
 * registers listeners; the compiler's `p()` asks for the same again. That is
 * the whole list, which is why this can live here instead of behind a
 * dependency the repo does not have (`docs/app_testing.md`'s lane 3 is still
 * a plan, and no DOM shim is installed).
 */
class Fake_node {
	constructor(document, tag) {
		this.ownerDocument = document
		this.tag = tag
		this.childNodes = []
		this.parentNode = null
		this.attributes = {}
		this.listeners = new Map()
		// `set_data` writes `data` on a text node, `set_input_value` writes
		// `value` on a control, `append_styles` writes `textContent` on a
		// style — plain properties, like the element API they stand for.
		this.data = ""
		this.value = ""
		this.textContent = ""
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
	/** `type_edit` focuses the control before it edits — a real browser acts on
	 *  the focused field's own selection. There is no focus here, so this is
	 *  only the one fact that matters: which control `execCommand` acts on. */
	focus() {
		this.ownerDocument.activeElement = this
	}
	/** What the pipeline sets before its command (`pages/type_edit.js`). */
	setSelectionRange(start, end) {
		this.selectionStart = start
		this.selectionEnd = end
	}
	removeEventListener(type, handler) {
		const list = this.listeners.get(type) ?? []
		const at = list.indexOf(handler)
		if (at !== -1) list.splice(at, 1)
	}
	/** This node and everything under it, in document order */
	nodes(out = []) {
		out.push(this)
		for (const child of this.childNodes) child.nodes(out)
		return out
	}
	/**
	 * **A keystroke.** What a browser has already done by the time an `input`
	 * event fires: the control holds the new text, and the listener the
	 * component registered reads it off `this.value` — the binding's own for
	 * the title, the body's `body_input` for the textarea. So the write comes
	 * first, then every handler registered for `input`, in the order they were
	 * registered.
	 */
	type(value) {
		this.value = value
		for (const handler of this.listeners.get("input") ?? [])
			handler.call(this, { type: "input", target: this, currentTarget: this })
	}
	/**
	 * **A tap, or a menu pick.** What `type()` is to `input`, this is to any
	 * other event: the handlers the component registered, in order, with the
	 * event `preventDefault` the `|preventDefault` modifier asks for.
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

/**
 * A document: a `head` to hang styles off, and nothing else a page has.
 *
 * **The one editing command the pipeline asks for.** `type_edit`
 * (`pages/type_edit.js`) selects the range a rule changed and calls
 * `document.execCommand("insertText", …)`; a real browser replaces the
 * selection with the words and fires `beforeinput`/`input` for it — one
 * editing operation, so the field's undo history survives. This stands in for
 * exactly that and no more: it splices the active control's own selection and
 * fires its `input` listeners, which is the whole point — the save path runs
 * from `input`, never from a hand-called debounce. It fakes no *editor*: undo,
 * `beforeinput`, IME and coalescing are the browser's and are held by the
 * pixels lane's `undo.mjs`, not here.
 */
const fake_document = () => {
	const document = {
		head: undefined,
		activeElement: undefined,
		createElement: (tag) => new Fake_node(document, tag),
		createTextNode: (data) => {
			const node = new Fake_node(document, "#text")
			node.data = String(data)
			return node
		},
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

/** Mount the real component over that document, and hand back its controls */
const mount = (props) => {
	const document = fake_document()
	globalThis.document = document
	const target = new Fake_node(document, "body")
	const component = new FieldEditor_dom({ target, props })
	return {
		component,
		control: (tag) => target.nodes().find((node) => node.tag === tag),
		target,
	}
}

/** The text under a node, in document order — a button's label */
const text_of = (node) =>
	[
		String(node.data ?? ""),
		String(node.textContent ?? ""),
		...node.childNodes.map(text_of),
	].join("")

/** The first button whose label contains this text */
const find_button = (target, text) =>
	target.nodes().find((node) => node.tag === "button" && text_of(node).includes(text))

/**
 * The autosave is debounced (`AUTOSAVE_MS`, 500 ms — `FieldEditor.svelte`), so
 * a keystroke reaches the door a beat later. Watched for rather than guessed:
 * the wait ends the moment the write is there, and a write that never comes
 * times out into a legible failure instead of a hang.
 */
const sends_within = async (n, ms = 3000) => {
	const until = Date.now() + ms
	while (globalThis.__field_editor_sends.length < n && Date.now() < until)
		await new Promise((resume) => setTimeout(resume, 25))
	return globalThis.__field_editor_sends
}

/** One turn of the event loop, so a settled promise's handler has run */
const settle = () => new Promise((resume) => setTimeout(resume, 0))

/** Hold every save the fake box is handed (`db.send_promise`) until released */
const hold_saves = () => {
	globalThis.__field_editor_hold = true
	globalThis.__field_editor_pending = []
}

/** Land a held save as the box's `Ok`, and let later saves answer at once */
const release_save = (n = 0) => {
	globalThis.__field_editor_hold = false
	const [pending] = globalThis.__field_editor_pending.splice(n, 1)
	pending?.resolve(["ok"])
}

/**
 * **The box pushing a view down a live subscription** — the echo of an edit,
 * our own or somebody else's. The fake's `subscribeTo` keeps its subscribers,
 * so this is what a real `db` does when the resource changes.
 */
const echo = (resource, v) => {
	globalThis.__field_editor_views.set(resource, v)
	for (const run of globalThis.__field_editor_subs.get(resource) ?? []) run(v)
}

test("a keystroke still tells the parent bound to the fields", () => {
	// **Why the regression was invisible.** `Edit.svelte:706` binds
	// `bind:fields` — `bind(FieldEditor, "fields", …)` — and its preview
	// reads what it holds (`fields?.title`, `fields?.body`, `:170`). Svelte's
	// `safe_not_equal` calls an object changed even when it is the *same*
	// object (`svelte/internal/utils.js`), so a write that reached the live
	// fields in place (the old body binding) invalidated them — and the new
	// object the body's `input` handler assigns invalidates them too. Either
	// way the preview follows the typing: it looks like everything works,
	// while `dirty()` — a value comparison — sees nothing. Pinned because
	// losing this silently is CH-2 over again (a frozen right pane while the
	// editor types).
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const seen = []
	bind(component, "fields", (value) => seen.push(value))
	assert.equal(seen.length, 1, "bind() hands the parent the value it holds")
	control("textarea").type("typed")
	assert.equal(seen.length, 2, "and the in-place write still notifies it")
	// That keystroke armed the autosave. Save it here and now (`flush`), so
	// the debounced one half a second later finds nothing dirty and no write
	// from this component can land in a later test's window.
	component.flush()
	component.$destroy()
})

test("a keystroke is dirty: the save reaches the door", async () => {
	// The owner's report in one line: "writing here doesn't actually change the
	// note". The preview followed the typing (Svelte invalidates an object the
	// binding writes into), so nothing *looked* broken — but `saved` aliased
	// `fields`, `dirty()` compared the object with itself, and `save()`
	// returned at its own gate before a write was ever assembled. This is the
	// assertion that was missing: not the shape of the binding (the test above
	// holds that), but that a person's keystroke makes the editor dirty and a
	// save leaves the editor.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })

	const title = control("input")
	const body = control("textarea")
	assert.ok(title && body, "both editable controls are mounted")
	// Sanity, and what makes the rest a *save* pin: the editor opened on the
	// box's fields, so what follows is a keystroke over a note that is here.
	assert.equal(title.value, "New Chunk")
	assert.equal(body.value, WORDS)

	title.type("New Chunk, renamed")
	body.type(`${WORDS} And one more thing.`)

	const sends = await sends_within(1)
	assert.equal(
		sends.length,
		1,
		"one keystroke must dirty the editor: half a second later the autosave sends",
	)
	assert.equal(sends[0].resource, `chunks/${ID}/patch`)
	assert.deepEqual(JSON.parse(sends[0].value), {
		title: "New Chunk, renamed",
		body: `${WORDS} And one more thing.`,
		parents: [],
		access: [],
		// The version the fields were read at, so this lands as an edit of the
		// note the box answered with — not as a second note.
		base: "8811",
	})

	component.$destroy()
})

test("a keystroke after a confirmed save is dirty again", async () => {
	// The other half of the same mechanism, in the flow a person actually
	// writes in: type, wait for the save, type again. `saved = sent` on
	// success has to confirm a *snapshot* — if it confirmed the live object
	// (the pre-fix shape), the next keystroke would mutate the confirmation
	// too, and the second thought would never be sent.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = control("textarea")

	body.type("pack socks")
	const first = await sends_within(1)
	assert.equal(first.length, 1, "the first keystroke is saved")

	// The reply has landed (`saved = sent`, `typed = false`): nothing is owed,
	// so nothing more is sent.
	await new Promise((resume) => setTimeout(resume, 100))
	assert.equal(
		globalThis.__field_editor_sends.length,
		1,
		"a confirmed save is not saved again",
	)

	body.type("pack socks\nand a map")
	const sends = await sends_within(2)
	const patches = sends.filter((s) => s.resource.endsWith("/patch"))
	assert.equal(
		patches.length,
		2,
		"the second keystroke is dirty again (the version the first save made has no name here — the fake box pushes no echo — so the editor asks for it, and that read is not a save)",
	)
	assert.equal(JSON.parse(patches[1].value).body, "pack socks\nand a map")

	component.$destroy()
})

// ── the caret, and the race under it (2026-09-25) ────────────────────────
/**
 * **The owner's report**: *"sometimes at the end of editing a line the caret
 * will jump down 1 line."* Three mechanisms can move a caret the writer did
 * not move, and these pins hold all three shut.
 *
 * 1. **A pass that changes nothing wrote the control anyway.** The body was
 *    `bind:value`, and Svelte guards that write for a text input
 *    (`if (input.value !== …)`) but not for a textarea: the compiled pass
 *    re-assigned `fields.body` to the control on every update where the
 *    fields had moved — every keystroke. An equal assignment is supposed to
 *    leave the selection alone, and chromium 152 measured no jump (the
 *    audit, §2.3), but the owner's engine is not that one. The body is now
 *    written by the `keep_value` action, whose one rule is *write only when
 *    the value really differs* — which makes a caret move over an unchanged
 *    value impossible on any engine. The pin is behavioural: a counting
 *    `value` setter, a keystroke, the update pass, and not one write back.
 *    Its contrary half is pinned too — somebody else's edit is a real
 *    change, and the action must still land it — so the pin cannot be
 *    satisfied by never writing at all.
 * 2. **The view's body carried the format's frame newline.** A view's `body`
 *    is the value's body *region* and ends with the terminator `build` owes
 *    the last body line, while the writer typed the body without it. So the
 *    echo of every save was a real value change to the control (the caret to
 *    the end, down one line, on an engine that keeps an equal write still).
 *    `pages/fields.js`'s `fields_of` takes exactly one newline off, which
 *    the server's own framing makes byte-neutral; the pin here types, waits
 *    for the save, lands the box's echo of exactly that save, and asks the
 *    control to be untouched.
 * 3. **A save's confirmation disowned keystrokes that arrived while it was
 *    in flight.** `save()`'s success path retired `typed` unconditionally,
 *    so: type, the autosave goes, type one more word, the box confirms the
 *    first words and its echo — carrying the first words alone — replaces
 *    the editor's fields. The newer words vanish from the control (a real
 *    change, so the caret goes to the end, every engine), and `dirty()` then
 *    reads fields and confirmation as equal, so they are never sent. The
 *    confirmation now retires `typed` only when the writer is still on what
 *    it confirmed.
 *
 * Keeping `typed` left one thing standing (2026-09-25 again): the echo *is*
 * the box's confirmation of the save just made, and if the base never moves
 * to it, the next save carries the pre-flight base — a base that no longer
 * names the current value — and `slepau/chunk/src/db/def.rs`'s
 * `fast_forward_with` answers `Ok(None)`: the newer words land as a conflict
 * copy beside the note instead of an edit of it. A view whose fields are
 * exactly what the box confirmed (`saved`) therefore moves `opened`/`base`
 * without adopting its fields, checked before `!typed`. Two pins hold it:
 * the next autosave after the race carries the echoed version's hash as its
 * base (the red pin), and a *stranger's* arrival — fields that are not the
 * confirmation — moves no base, so its save still conflicts honestly.
 */

/** Count every write to a node's `value`, whoever makes it */
const count_writes = (node) => {
	let value = node.value
	let writes = 0
	Object.defineProperty(node, "value", {
		configurable: true,
		get: () => value,
		set(next) {
			writes += 1
			value = next
		},
	})
	return { count: () => writes }
}

test("a pass that changes nothing does not write the body control", async () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	globalThis.__field_editor_hold = false
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	const spy = count_writes(body)

	// What a keystroke is by the time any handler runs: the browser has put
	// the character in the control, and that write is the writer's, not the
	// component's.
	body.type(`${WORDS}!`)
	assert.equal(spy.count(), 1, "the keystroke's own write is the browser's")

	// The update pass Svelte runs for that keystroke — the one that used to
	// write `fields.body` back over the control. `tick()` is the pass.
	await tick()
	assert.equal(body.value, `${WORDS}!`, "the control holds the writer's words")
	assert.equal(
		spy.count(),
		1,
		"the update pass wrote nothing back over a value that did not change",
	)

	component.$destroy()
})

test("a real external change still lands in the body control", async () => {
	// The contrary half, so the pin above cannot be satisfied by never
	// writing at all: somebody else's edit arrives as a view, the editor
	// adopts it, and the control really changes. That is the one caret move
	// that is honest.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	const spy = count_writes(body)

	echo(`chunks/${ID}`, { ...view(), body: "somebody else's words", value_hash: "9900" })
	await tick()

	assert.equal(
		body.value,
		"somebody else's words",
		"the external edit lands in the control",
	)
	assert.equal(spy.count(), 1, "…as the action's one write, not a pass rewriting for free")
	component.$destroy()
})

test("the echo of the writer's own save does not rewrite the control", async () => {
	// **The caret report's likeliest route.** A view's body is the value's
	// body *region* and carries the terminator the format owes the last body
	// line (`notci/src/note.rs`'s `build`), while the editor holds the
	// writer's own text (`fields_of` takes the frame's one newline off).
	// Before that strip, every save's echo was a *real* change to the control
	// — a frame newline the writer never typed — and a real change moves the
	// caret to the end: down one line, on an engine that keeps an equal write
	// still (the owner's engine honours the spec here). The writer types, the
	// save lands, and the box's echo of exactly that save arrives; the
	// control must not be touched.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	globalThis.__field_editor_hold = false
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	const spy = count_writes(body)

	const typed = `${WORDS} and a map`
	body.type(typed)
	await sends_within(1)
	// The reply has landed (`saved = sent`, `typed` retired): nothing newer is
	// held, so the echo below is adopted — as the same fields.
	await tick()

	// What the box echoes: the same body, with `build`'s frame terminator.
	echo(`chunks/${ID}`, { ...view(), body: `${typed}\n`, value_hash: "9944" })
	await tick()

	assert.equal(body.value, typed, "the echo's frame newline is not the writer's text")
	assert.equal(spy.count(), 1, "…and the control was not written for it")
	component.$destroy()
})

test("a save's confirmation does not disown keystrokes from its flight", async () => {
	// The race, in the flow a person writes in: type, the autosave goes, one
	// more word lands while it is in flight, the box confirms the first words,
	// and its echo — the version that save created — arrives without the
	// newer word. The confirmation must not retire `typed` here (the writer
	// is not on what was confirmed any more), so the echo may not replace
	// their words, and what they still hold must reach the door.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	hold_saves()
	const { component, control } = mount({ id: ID })
	const body = control("textarea")

	body.type("pack socks")
	const first = await sends_within(1)
	assert.equal(first.length, 1, "the first words are saved")

	// One more word while the write is in flight.
	body.type("pack socks\nand a map")

	// The box confirms the first save, and then its echo lands — the version
	// the save created, which has the first words only (framed as the format
	// writes a body: the view's region carries the terminator).
	release_save()
	await tick()
	echo(`chunks/${ID}`, { ...view(), body: "pack socks\n", value_hash: "9922" })
	await tick()

	assert.equal(
		body.value,
		"pack socks\nand a map",
		"the echo does not replace the words that arrived while the save was in flight",
	)

	// …and those words are owed: the next autosave carries them, not the text
	// the box echoed over the writer.
	const sends = await sends_within(2)
	assert.equal(sends.length, 2, "the keystroke during the flight is dirty again")
	assert.equal(
		JSON.parse(sends[1].value).body,
		"pack socks\nand a map",
		"the newer words are sent, not the first save's text",
	)

	component.$destroy()
	globalThis.__field_editor_hold = false
})

test("the echo of the confirmed save moves the base, not the writer's words", async () => {
	// **The hole under the fix above.** Keeping `typed` true during a save is
	// what stops the echo from replacing newer words — but that echo *is* the
	// box's confirmation of the save we just made, and the base has to move to
	// it. The base is the version the next save is an edit *of*: left stale, the
	// newer words arrive with a base that no longer names the current value,
	// and `slepau/chunk/src/db/def.rs`'s `fast_forward_with` answers `Ok(None)`
	// — the conflict path (`socket.rs`), which keeps the words as a forked
	// note instead of an edit of the one they are in. So the whole race, end to
	// end: hold the save, type more, resolve it, deliver the echo of what it
	// confirmed, and let the autosave fire. It must carry the echoed version's
	// hash as its base.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	hold_saves()
	const { component, control } = mount({ id: ID })
	const body = control("textarea")

	body.type("pack socks")
	const first = await sends_within(1)
	assert.equal(first.length, 1, "the first words are saved")
	assert.equal(
		JSON.parse(first[0].value).base,
		"8811",
		"the save is an edit of the version that is here",
	)

	// One more word while the write is in flight.
	body.type("pack socks\nand a map")

	// The box confirms the first save, and its echo — the version that save
	// created, carrying the first words alone (framed as the format writes a
	// body region) — lands.
	release_save()
	await tick()
	echo(`chunks/${ID}`, { ...view(), body: "pack socks\n", value_hash: "9922" })
	await tick()

	// …and the newer words, still owed, go as an edit of that echoed version:
	// done to a stale base they would land as a conflict copy instead.
	const sends = await sends_within(2)
	assert.equal(sends.length, 2, "the keystroke during the flight is dirty again")
	assert.equal(
		JSON.parse(sends[1].value).base,
		"9922",
		"the base is the echoed confirmation, not the version the first save raced",
	)
	assert.equal(JSON.parse(sends[1].value).body, "pack socks\nand a map")
	assert.equal(
		body.value,
		"pack socks\nand a map",
		"the writer's newer words are still the control's",
	)

	component.$destroy()
	globalThis.__field_editor_hold = false
})

test("an arrival that is not the confirmation does not move the base", async () => {
	// The contrary half, so the pin above cannot be satisfied by moving the
	// base on *every* view: an arrival while `typed` stands can be somebody
	// else's edit, and advancing the base on it would quietly splice the
	// writer's words over that edit (a save with the current base applies,
	// `fast_forward_with`). Only a view whose fields are exactly the ones the
	// box confirmed (`saved`) is our echo; a stranger's leaves the base where
	// it was, so the next save is the honest conflict copy a stale base earns.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	hold_saves()
	const { component, control } = mount({ id: ID })
	const body = control("textarea")

	body.type("pack socks")
	await sends_within(1)
	body.type("pack socks\nand a map")

	release_save()
	await tick()
	// Somebody else's edit, not our save's echo: different words, a version
	// this editor never held.
	echo(`chunks/${ID}`, { ...view(), body: "somebody else's words\n", value_hash: "9933" })
	await tick()
	assert.equal(
		body.value,
		"pack socks\nand a map",
		"the stranger's words do not replace the words that arrived in flight",
	)

	const sends = await sends_within(2)
	assert.equal(sends.length, 2, "the newer words still go")
	assert.equal(
		JSON.parse(sends[1].value).base,
		"8811",
		"a stranger's arrival is not our confirmation and moves no base",
	)
	assert.equal(
		JSON.parse(sends[1].value).body,
		"pack socks\nand a map",
		"the writer's words are what goes, against the base they were read at",
	)

	component.$destroy()
	globalThis.__field_editor_hold = false
})

test("a create's answer that is not the seed still reaches the base branch", async () => {
	// Ordering insurance for the confirmation case above, which is checked
	// first: a create's view is *not* always the seed's own words (another
	// device got there between the create and its view), and that arrival must
	// still take `else if (!base && hash)` — the writer's words stand and the
	// box's version becomes the base their next save is measured against.
	globalThis.__field_editor_views.delete(`chunks/${ID}`)
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID, seed: seed() })
	const body = control("textarea")

	body.type("the writer's words")
	echo(`chunks/${ID}`, {
		...view(),
		props: { title: "Somebody Else's Title", parents: [] },
		body: "somebody else's words\n",
		value_hash: "9955",
	})
	await tick()
	assert.equal(body.value, "the writer's words", "the writer's words stay")

	const sends = await sends_within(1)
	assert.equal(sends.length, 1, "a keystroke into a create is dirty")
	assert.equal(
		JSON.parse(sends[0].value).base,
		"9955",
		"the view that answered the create is the base",
	)
	assert.equal(JSON.parse(sends[0].value).body, "the writer's words")

	component.$destroy()
})

// ── the version a save made, and a box that will not wait for it ──────────
/**
 * **A box that keeps chunk's own write rules** (`slepau/chunk/src/socket.rs`'s
 * `write_journaled`, `dbchunk::Patch::apply`, `DB::fast_forward_with`), for the
 * two cells below: id unknown + no base → a birth; id known + no base →
 * refused; base matches → apply; **base stale → a conflict copy, the note
 * untouched** — answered with an ordinary `Ok`, so the client cannot tell that
 * write from an edit that landed.
 *
 * `echo: false` is the harsher shape of the same fact: the version a save made
 * is only ever *pushed* to the client (the box's view echo), so a client that
 * needs it can wait forever. The read (`chunks/<id>`) is the door that always
 * answers — and, like the real store, it puts the same view down the
 * subscription the editor is on (`SocketDB.on_message` sets a resource's value
 * on any non-`Err` message).
 */
const open_box = ({ echo = true } = {}) => {
	const box = { notes: new Map(), conflicts: [], seq: 0, echo }
	const view_of = () => {
		const n = box.notes.get(ID)
		if (!n) return undefined
		return {
			id: ID,
			modified: 7,
			props: { title: n.title, parents: [...n.parents] },
			// A view's body is the region *with* the frame's terminator
			// (`pages/fields.js`'s `fields_of` takes it off)
			body: n.body ? `${n.body}\n` : "",
			value_hash: n.hash,
			owner: "john",
		}
	}
	const push = () => {
		const v = view_of()
		if (!v) return
		globalThis.__field_editor_views.set(`chunks/${ID}`, v)
		for (const run of globalThis.__field_editor_subs.get(`chunks/${ID}`) ?? []) run(v)
	}
	/** What the create's write left: the note, and its view on its way */
	box.note = (fields) => {
		box.notes.set(ID, { ...fields, hash: `h${++box.seq}` })
		push()
	}
	box.current = () => box.notes.get(ID)
	box.mute = () => globalThis.__field_editor_views.delete(`chunks/${ID}`)
	globalThis.__field_editor_box = ({ resource, value }) => {
		if (resource === `chunks/${ID}`) {
			const v = view_of()
			if (!v) return Promise.reject(["NotFound"])
			setTimeout(push, 0)
			return Promise.resolve([v])
		}
		const patch = JSON.parse(value)
		const n = box.notes.get(ID)
		if (!n) {
			if (patch.base) return Promise.reject(["NotFound"])
			box.notes.set(ID, {
				title: patch.title,
				body: patch.body ?? "",
				parents: patch.parents ?? [],
				hash: `h${++box.seq}`,
			})
		} else if (!patch.base) {
			return Promise.reject([
				`${ID} is already here, so an edit needs the base it was made ` +
					`against. Nothing was changed.`,
			])
		} else if (patch.base !== n.hash) {
			box.conflicts.push({ base: patch.base, was: n.hash, value: patch })
			return Promise.resolve([{ outcome: "Conflict", id: ID }])
		} else {
			n.title = patch.title ?? n.title
			n.body = patch.body ?? n.body
			n.parents = patch.parents ?? n.parents
			n.hash = `h${++box.seq}`
		}
		if (box.echo) setTimeout(push, 0)
		return Promise.resolve([{ outcome: "Applied", id: ID }])
	}
	return box
}

test("a save's version is asked for before the next patch goes out", async (t) => {
	// **The owner's report** (2026-10-26): a fresh note, a title typed, then one
	// more character — and *"1 conflict copy landed, nothing merged"*
	// (`store.js`'s `views/conflicts` watcher). The base a patch carries is only
	// ever a view's `value_hash`, and a save's own reply names no version: so
	// while the version the last save made still has no name here, the next
	// patch goes out on the version that save replaced — and `fast_forward_with`
	// finds a stale base with a different value, keeps the note and puts the
	// words in a copy beside it. This box never pushes the echo at all.
	const box = open_box({ echo: false })
	t.after(() => (globalThis.__field_editor_box = undefined))
	globalThis.__field_editor_sends = []
	// The create landed and its view reached the editor: the base is the note.
	box.note({ title: "New Chunk", body: "", parents: [] })
	const { component, control } = mount({ id: ID, seed: seed() })
	const title = control("input")

	title.type("Chark")
	await sends_within(1)
	await settle()
	assert.equal(
		box.current().title,
		"Chark",
		"the first save is an edit of the version the view named",
	)

	title.type("Chark ")
	const sends = await sends_within(4)
	await settle()
	assert.deepEqual(box.conflicts, [], "the second save is an edit, not a conflict copy")
	assert.equal(box.current().title, "Chark ", "the note holds the writer's words")
	assert.ok(
		sends.some((s) => s.resource === `chunks/${ID}`),
		"the editor asked the box which version the note is",
	)
	component.$destroy()
})

test("a save with no base yet waits for the box's version and sends", async (t) => {
	// The other half of the same rule, and the one a create makes: the writer
	// types while the create's view is still on its way, so the save names no
	// base — and the box refuses it, because an edit that names no version is an
	// overwrite. The one re-read that follows adopts the version the box names
	// **when it still holds what it last confirmed** (`saved`, the create's own
	// fields); comparing it with `sent` — the writer's newer words — is what
	// made the editor refuse its own keystroke and keep it until another came.
	const box = open_box()
	t.after(() => (globalThis.__field_editor_box = undefined))
	globalThis.__field_editor_sends = []
	box.note({ title: "New Chunk", body: "", parents: [] })
	// …and the view has not arrived: this editor opened on the create's seed
	box.mute()
	const { component, control } = mount({ id: ID, seed: seed() })
	const title = control("input")

	title.type("Chark")
	const sends = await sends_within(3)
	await settle()
	assert.equal(box.current().title, "Chark", "the keystroke reached the note")
	assert.deepEqual(box.conflicts, [], "and it is an edit, not a copy")
	const patches = sends.filter((s) => s.resource.endsWith("/patch"))
	assert.equal(patches.length, 2, "the refused patch, then the one with a base")
	assert.equal(
		JSON.parse(patches[0].value).base,
		undefined,
		"the first names no version: the editor has not been told one",
	)
	assert.match(
		JSON.parse(patches[1].value).base,
		/^h\d+$/,
		"the second names the version the box gave it",
	)
	component.$destroy()
})

// ── the doors that type for you (2026-09-24) ─────────────────────────────
/**
 * **An emoji or a media embed does not care which editor is open.**
 * `Edit.svelte`'s `editor_typeout` routes to the raw textarea's caret, or to
 * `FieldEditor.typeout` — the body's own caret, by the same one rule
 * (`pages/editor.js`'s `splice_selection`, which `editor.test.js` holds by
 * itself). These pin the field door's half: the words land where the caret
 * was, a selection is replaced rather than appended to, the words that just
 * landed come back *selected* (the raw `editor_typeout` grows the caret's
 * end by the insert's length, and this is that same rule), an insert the
 * writer never typed still dirties the editor, and the ordinary autosave
 * carries the new body — which is the whole path `/kurji/<id>` and
 * `(image/<id>)` take now, since the emoji and media buttons left
 * `{#if raw}`.
 *
 * The caret itself has no lane here (fake nodes keep no browser cursor);
 * what *is* pinned is that the control's value and the editor's fields agree
 * after the write, and — since the caret's own pin below — that the
 * `keep_value` action's next update (which runs on the next tick) finds the
 * value equal and writes nothing back, so the caret the write put there is
 * not reset. That is the whole reason the write and the action coexist.
 */

/** The handler `on:focus` compiled into, as a browser would run it */
const focus = (node) => {
	for (const handler of node.listeners.get("focus") ?? [])
		handler.call(node, { type: "focus", target: node, currentTarget: node })
}

/** The body control as a *focused* one, with its caret where a writer left it */
const with_caret = (body, at) => {
	body.selectionStart = at
	body.selectionEnd = at
	focus(body)
	return body
}

test("a typeout lands at the body's caret and the autosave sends it", async () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = with_caret(control("textarea"), 5) // just after "With "
	const EMOJI = "😀"

	component.typeout(EMOJI)

	const expected = `${WORDS.slice(0, 5)}${EMOJI}${WORDS.slice(5)}`
	assert.equal(body.value, expected, "the emoji is in the body, at the caret")
	// The raw door's rule, kept: the insert is the selection afterwards.
	assert.deepEqual(
		[body.selectionStart, body.selectionEnd],
		[5, 5 + EMOJI.length],
		"the emoji comes back selected, as the raw textarea leaves it",
	)

	// Svelte's `bind:value` update runs on the next tick. It writes
	// `fields.body` — the same string the write above already put there — so
	// nothing moves.
	await tick()
	assert.equal(body.value, expected, "the binding's update leaves the write alone")
	assert.deepEqual([body.selectionStart, body.selectionEnd], [5, 5 + EMOJI.length])

	const sends = await sends_within(1)
	assert.equal(sends.length, 1, "an insert is a keystroke: the autosave sends")
	assert.equal(sends[0].resource, `chunks/${ID}/patch`)
	assert.deepEqual(JSON.parse(sends[0].value), {
		title: "New Chunk",
		body: expected,
		parents: [],
		access: [],
		base: "8811",
	})

	component.$destroy()
})

test("a selection in the body is replaced, not appended to", async () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	// Where the writer dragged over "draft" — the one-file media rule turns
	// a selection plus one file into `/kurji/<id>`, and either way the words
	// go *in its place*. This is the emoji's own `typeout`; the media door's
	// `typeout_body` lands the same words by the same splice, on the body.
	const at = WORDS.indexOf("draft")
	body.selectionStart = at
	body.selectionEnd = at + "draft".length
	focus(body)
	const EMBED = "(image/abcd_efgh_ijkl_mnop)"

	component.typeout(EMBED)

	const expected = WORDS.replace("draft", EMBED)
	assert.equal(body.value, expected, "the selection is gone, the embed is where it was")
	assert.deepEqual([body.selectionStart, body.selectionEnd], [at, at + EMBED.length])

	const sends = await sends_within(1)
	assert.equal(JSON.parse(sends[0].value).body, expected)

	component.$destroy()
})

test("a typeout before anyone has touched anything lands at the top of the note", () => {
	// **The honest default.** With neither field focused, the write has begun
	// nowhere: it begins at the top — the title. (It used to go to the body's
	// end, because the body was the only field `typeout` knew.) A field nobody
	// has been in reports its caret at 0, so the text lands at that field's
	// *end*, where reading stopped, not at its start.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const title = control("input")
	const body = control("textarea")

	component.typeout("🙂")

	assert.equal(title.value, "New Chunk🙂", "the words land in the title")
	assert.deepEqual([title.selectionStart, title.selectionEnd], [9, 11])
	assert.equal(body.value, WORDS, "and the body is untouched")
	component.$destroy()
})

test("a typeout lands in the title when the writer is in the title", async () => {
	// The title is an `<input>`: `selectionStart`/`selectionEnd` are the body's
	// own pair, and the words land at that caret, come back selected, and dirty
	// the editor exactly as they do in the body.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const title = with_caret(control("input"), 4) // just after "New "
	const body = control("textarea")

	component.typeout("😀")

	assert.equal(title.value, "New 😀Chunk", "the emoji is in the title, at the caret")
	assert.deepEqual([title.selectionStart, title.selectionEnd], [4, 6])
	assert.equal(body.value, WORDS, "and the body is untouched")

	const sends = await sends_within(1)
	assert.equal(sends.length, 1, "an insert into the title is a keystroke too")
	assert.deepEqual(JSON.parse(sends[0].value), {
		title: "New 😀Chunk",
		body: WORDS,
		parents: [],
		access: [],
		base: "8811",
	})
	component.$destroy()
})

test("a selection in the title is replaced, not appended to", () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const title = control("input")
	title.selectionStart = 0
	title.selectionEnd = 3 // "New"
	focus(title)

	component.typeout("Old")

	assert.equal(title.value, "Old Chunk")
	assert.deepEqual([title.selectionStart, title.selectionEnd], [0, 3])
	component.$destroy()
})

test("the field the writer last focused is where the next emoji lands", () => {
	// Focus is not a one-way door to the body: the last field the writer was
	// in is where the words go, so focusing the title and then the body puts
	// the emoji in the body.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const title = with_caret(control("input"), 4)
	const body = with_caret(control("textarea"), 5)

	component.typeout("😀")

	assert.equal(title.value, "New Chunk", "the title is untouched")
	assert.equal(body.value, `${WORDS.slice(0, 5)}😀${WORDS.slice(5)}`)
	component.$destroy()
})

test("the media door's typeout writes the body, whatever field has focus", () => {
	// `Edit.svelte`'s media door calls `typeout_body` — an embed is body
	// syntax. With the writer's caret in the *title*, the embed still lands in
	// the body: `typeout` (the emoji's own) would have put it in the name.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const title = with_caret(control("input"), 4) // just after "New "
	const body = control("textarea")
	const EMBED = "(image/abcd_efgh_ijkl_mnop)"

	component.typeout_body(EMBED)

	assert.equal(title.value, "New Chunk", "the note's name is untouched")
	assert.equal(
		body.value,
		`${WORDS}${EMBED}`,
		"the embed is body text, at the body's end",
	)
	component.$destroy()
})

test("the media door's embed lands at the body's caret, where the writer is", () => {
	// **A caret is not a missing caret.** The writer is in the body, so the
	// embed goes where they were reading — not to the end of the note (owner,
	// 2026-10-06: *selecting a media to enter in always appends at the end of
	// the body instead of where the cursor is*). The bug was the focus never
	// being named: `typeout_target` read the body as untouched and took its
	// "end of the text" default, whatever the caret said.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const body = with_caret(control("textarea"), 5) // just after "With "
	const EMBED = "(video/abcd_efgh_ijkl_mnop)"

	component.typeout_body(EMBED)

	assert.equal(
		body.value,
		`${WORDS.slice(0, 5)}${EMBED}${WORDS.slice(5)}`,
		"the embed is in the body, at the caret",
	)
	assert.deepEqual(
		[body.selectionStart, body.selectionEnd],
		[5, 5 + EMBED.length],
		"and the words that landed come back selected, as the raw door leaves them",
	)
	component.$destroy()
})

// ── the keys both doors share (pages/keys.js) ──────────────────────────────
/**
 * The field editor's body **is** the note's body, and it binds the same
 * `pages/keys.js` rules the raw textarea does: a Tab indents, a selection
 * wraps, and an Enter on a `- ` line continues the list (the owner's report:
 * Enter did nothing in this door). These cells pin the binding — the
 * component writes `fields` and arms the autosave exactly as a typed
 * character does; `pages/keys.test.js` pins the rule, and the parity of the
 * two doors is a cell of its own in `pages/edit_preview.test.js`.
 */
test("Enter in the body continues the list, and the autosave sends it", async () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	body.value = "- one"
	body.selectionStart = body.selectionEnd = 5

	body.fire("keypress", { key: "Enter" })

	assert.equal(body.value, "- one\n- ", "the bullet continues — the raw door's own rule")
	assert.deepEqual([body.selectionStart, body.selectionEnd], [8, 8])

	const sends = await sends_within(1)
	assert.equal(sends.length, 1, "a key rule is a keystroke: the autosave sends")
	assert.equal(sends[0].resource, `chunks/${ID}/patch`)
	assert.equal(JSON.parse(sends[0].value).body, "- one\n- ")
	component.$destroy()
})

test("an ordered item counts on and an empty one leaves the list, in the body", async () => {
	// The two owner-approved list behaviours reach this door the same way the
	// bullet did — by binding the same rule, not by a second copy.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	body.value = "1. one"
	body.selectionStart = body.selectionEnd = 6

	body.fire("keypress", { key: "Enter" })
	assert.equal(body.value, "1. one\n2. ", "the number counts on from the line's own")

	body.value = "- one\n- "
	body.selectionStart = body.selectionEnd = 8
	body.fire("keypress", { key: "Enter" })
	assert.equal(body.value, "- one\n", "the empty item leaves the list")
	assert.deepEqual([body.selectionStart, body.selectionEnd], [6, 6])

	await sends_within(1)
	component.$destroy()
})

test("Tab in the body indents the block, and Shift+Tab steps it back out", async () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	body.value = "one\ntwo"
	body.selectionStart = 0
	body.selectionEnd = 7

	body.fire("keydown", { key: "Tab" })

	assert.equal(body.value, "\tone\n\ttwo")
	assert.deepEqual([body.selectionStart, body.selectionEnd], [0, 9], "the block stays selected")

	body.fire("keydown", { key: "Tab", shiftKey: true })
	assert.equal(body.value, "one\ntwo", "Shift+Tab steps the same lines back out")

	const sends = await sends_within(1)
	assert.equal(JSON.parse(sends[0].value).body, "one\ntwo")
	component.$destroy()
})

test("a selection in the body wraps in its pair, at the raw door's caret", async () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	body.value = "abc"
	body.selectionStart = 0
	body.selectionEnd = 3

	body.fire("keypress", { key: "[" })

	assert.equal(body.value, "[abc]")
	assert.deepEqual(
		[body.selectionStart, body.selectionEnd],
		[1, 4],
		"the caret is inside the pair, as the raw textarea leaves it",
	)
	await sends_within(1)
	component.$destroy()
})

test("a key hack is a real edit: the browser's `input` fires once", async () => {
	// **The save runs from `input`, not from a hand-called debounce.** The hack
	// lands through `type_edit` (`../pages/type_edit.js`), whose `insertText`
	// fires exactly one `input` — that is what makes the edit a real one and
	// keeps the person's undo. `touched()` is no longer called beside the
	// write, so if `input` did not fire there would be no save at all. Counted
	// from a probe listener the event really reaches, then watched to the box
	// like every other keystroke.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	let fired = 0
	body.addEventListener("input", () => fired++)
	body.value = "- one"
	body.selectionStart = body.selectionEnd = 5

	body.fire("keypress", { key: "Enter" })

	assert.equal(body.value, "- one\n- ", "the continuation landed")
	assert.equal(fired, 1, "one editing operation: one `input`, no hand-called save")
	const sends = await sends_within(1)
	assert.equal(sends.length, 1, "and the same autosave a typed character arms")
	assert.equal(JSON.parse(sends[0].value).body, "- one\n- ")
	component.$destroy()
})

test("a key the rule does not own leaves the body alone", () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	body.value = "hello"
	body.selectionStart = body.selectionEnd = 5

	body.fire("keypress", { key: "Enter" })

	assert.equal(body.value, "hello", "a line that is not a list is the browser's")
	component.$destroy()
})

test("a reader's body ignores the keys, as it ignores a typed character", async () => {
	// The fake DOM has no `readonly` to stop a hand-delivered key, so the gate
	// has to be the rule: `may_write` false means neither handler prevents the
	// event nor dirties the editor — no patch is assembled and none is sent.
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([{ user: "nina", access: "Read" }], "john"),
	)
	claims("nina")
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	// A destroyed editor's autosave timer is not actually cancelled; let a
	// previous cell's land first, then ask about this one's keystroke.
	await new Promise((resume) => setTimeout(resume, 600))
	globalThis.__field_editor_sends = []
	const body = control("textarea")
	body.value = "- one"
	body.selectionStart = body.selectionEnd = 5

	body.fire("keypress", { key: "Enter" })
	body.fire("keydown", { key: "Tab" })

	assert.equal(body.value, "- one", "the hand-delivered keys did nothing")
	await new Promise((resume) => setTimeout(resume, 700))
	component.flush()
	await settle()
	assert.deepEqual(globalThis.__field_editor_sends, [], "no patch left the reader's editor")
	component.$destroy()
	claims("john")
})

// ── the rule that picks the field (pure) ────────────────────────────────
test("a typeout with no field touched begins at the top of the note", () => {
	assert.deepEqual(typeout_target({ title: "New Chunk", body: WORDS }), {
		field: "title",
		caret: [9, 9],
	})
})

test("the field the writer last focused is the one a typeout lands in", () => {
	assert.deepEqual(
		typeout_target({
			title: "New Chunk",
			body: "words",
			focused: "title",
			caret: { title: [4, 4] },
		}),
		{ field: "title", caret: [4, 4] },
	)
	assert.deepEqual(
		typeout_target({
			title: "New Chunk",
			body: "words",
			focused: "body",
			caret: { body: [2, 5] },
		}),
		{ field: "body", caret: [2, 5] },
	)
})

test("a focused field keeps its caret; an untouched one takes it at the end", () => {
	// The body's old `body_focused` rule, generalised: a control nobody has
	// focused reports its caret at 0, and 0 is the wrong end of a sentence the
	// writer is reading. A focused field's caret is honest, even at 0.
	assert.deepEqual(
		typeout_target({
			title: "New Chunk",
			body: "words",
			focused: "body",
			caret: { body: [0, 0] },
		}),
		{ field: "body", caret: [0, 0] },
		"in the body, at its caret — even the start",
	)
	assert.deepEqual(
		typeout_target({ title: "New Chunk", body: "words" }),
		{ field: "title", caret: [9, 9] },
		"nobody touched: the title, at its end",
	)
})

test("an embed takes the body whatever has focus — a title never captures one", () => {
	// The emoji follows the caret; an embed does not. `(image/<id>)`,
	// `(video/<id>)` and `/kurji/<id>` are body syntax, so with the title
	// focused at its own caret the target is still the body: at the body's
	// caret when the writer was there, at its end otherwise.
	assert.deepEqual(
		typeout_target({
			title: "New Chunk",
			body: "words",
			focused: "title",
			caret: { title: [4, 4] },
			embed: true,
		}),
		{ field: "body", caret: [5, 5] },
		"the title is ignored: the body, at its end",
	)
	assert.deepEqual(
		typeout_target({
			title: "New Chunk",
			body: "words",
			focused: "body",
			caret: { body: [2, 5] },
			embed: true,
		}),
		{ field: "body", caret: [2, 5] },
		"the body's own caret, and its selection, when the writer is in it",
	)
})

// ── the refusal the writer can see (2026-10-06) ────────────────────────
/** The screen's words, in document order — for reading a banner back */
const screen_words = (target) => text_of(target)

test("a refused save stands in the editor, and a retry saves again", async () => {
	// On a phone the editor *is* the screen and the notification stack is a
	// card behind its plate: the server's own sentence must stand in the
	// editor, saying the words are still here, with one way on.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	globalThis.__field_editor_reject = "no access to this note"
	const { component, target, control } = mount({ id: ID })
	control("input").type("New Chunk, renamed")

	await sends_within(1)
	await settle()
	assert.match(
		screen_words(target),
		/Not saved — no access to this note\. Your words are still here\./,
	)

	// The one way on: save again. This time the box says yes, and the refusal
	// goes with the save that landed.
	globalThis.__field_editor_reject = undefined
	find_button(target, "Try again").fire("click")
	await sends_within(2)
	await tick()
	assert.ok(!screen_words(target).includes("still here"), "a landing save clears it")
	component.$destroy()
})

test("a give-up the socket made is no refusal: nothing stands", async () => {
	// `rejection_of`'s `"resend"`: the socket gave up waiting, the words stay,
	// and the save goes again silently and rightly. The writer is told nothing.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	globalThis.__field_editor_reject = "Request timed out"
	const { component, target, control } = mount({ id: ID })
	control("input").type("New Chunk, renamed")

	await sends_within(1)
	await settle()
	assert.ok(
		!screen_words(target).includes("still here"),
		`a resend says nothing to the writer: ${screen_words(target)}`,
	)
	component.$destroy()
	globalThis.__field_editor_reject = undefined
})

test("the refusal's sentence says the one thing that must not be in doubt", () => {
	assert.equal(
		refusal_sentence("no access to this note"),
		"Not saved — no access to this note. Your words are still here.",
	)
	assert.equal(
		refusal_sentence(undefined),
		"Not saved — the box said no. Your words are still here.",
	)
})

test("FieldEditor.svelte still compiles, both lanes", () => {
	const src = readFileSync(new URL("./FieldEditor.svelte", import.meta.url), "utf8")
	for (const generate of ["ssr", "dom"]) {
		const { warnings } = compile(src, { generate, filename: "FieldEditor.svelte" })
		assert.deepEqual(
			warnings.map((w) => w.message),
			[],
			`the ${generate} lane compiles clean`,
		)
	}
})

// ── the share row (the parents' own chips) ──────────────────────────────
/** The viewer's claims, reset per test — the stub's object is shared */
const claims = (user) => {
	for (const key of Object.keys(globalThis.__field_editor_claims))
		delete globalThis.__field_editor_claims[key]
	if (user) globalThis.__field_editor_claims.user = user
}

/** The box's view with a share set on it (an `owner` too, for the fence) */
const shared_view = (access, owner = "john") => ({
	...view(),
	owner,
	props: { ...view().props, access },
})

test("the chip row names every reader, in the parents' own row", () => {
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([
			{ user: "nina", access: "Admin" },
			{ user: "nina", access: "Write" },
			{ user: "nina", access: "Read" },
			{ user: "poca", access: "Read" },
		]),
	)
	claims("john")
	const html = render({ id: ID, seed: seed() })
	// **The shares live in the same `.chips` row the parents do** — no new
	// panel, no new section (`comps/FieldEditor.svelte`)
	const chips = /<div class="chips[^"]*">([\s\S]*?)<\/div>/.exec(html)?.[1]
	assert.ok(chips, "the chip row is rendered")
	assert.match(chips, /\+ parent/)
	assert.match(chips, /\+ share/)
	// One row per reader, collapsed from the box's expanded set …
	assert.match(chips, />nina</)
	assert.match(chips, />poca</)
	assert.doesNotMatch(chips, /chip-level[^>]*>w</, "one level per user, the highest")
	// … each with a real level button, and the same `×` a parent gets
	assert.match(chips, /class="chip-level/)
	assert.match(chips, /class="chip-x/)
})

/**
 * **The row's collapse, in the stub world.** `offsetWidth` is the one thing a
 * browser has that these nodes do not, so the test lays one on them (a plain
 * property) and a `ResizeObserver` whose callback it can fire by hand. That is
 * enough to watch the component measure, cut the shares' tail behind a `+N`
 * chip, and put it back — and, without the change, there is no observer at all
 * to fire, which is the red pin.
 */
test("the row collapses its shares' tail behind a +N chip, and taps it open", async () => {
	class Fake_ro {
		constructor(cb) {
			this.cb = cb
			globalThis.__field_editor_ro = this
		}
		observe(node) {
			this.node = node
		}
		disconnect() {
			this.gone = true
		}
	}
	globalThis.ResizeObserver = Fake_ro
	globalThis.__field_editor_ro = undefined
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view(
			[
				{ user: "anna", access: "Read" },
				{ user: "bob", access: "Read" },
				{ user: "cat", access: "Read" },
				{ user: "public", access: "Read" },
			],
			"john",
		),
	)
	claims("john")
	const { component, target } = mount({ id: ID, seed: seed() })
	const by_key = (key) =>
		target.nodes().find((node) => node.getAttribute("data-key") === key)
	const row = target
		.nodes()
		.find((node) => (node.getAttribute("class") ?? "").split(/\s+/).includes("chips"))
	const ro = globalThis.__field_editor_ro
	assert.ok(ro, "the row watches its own width (`ResizeObserver`)")
	// A hand-laid row: three names, public last and never hidden, the adders
	row.clientWidth = 300
	by_key("share:anna").offsetWidth = 100
	by_key("share:bob").offsetWidth = 100
	by_key("share:cat").offsetWidth = 100
	by_key("share:public").offsetWidth = 60
	by_key("seed:parent").offsetWidth = 80
	by_key("seed:share").offsetWidth = 80
	ro.cb()
	await tick()
	// No name fits beside `public` and a stand-in, so every collapsible name
	// hides and the count stands where the cut falls
	assert.equal(by_key("share:anna"), undefined, "the first name is behind the cut")
	assert.ok(by_key("share:public"), "public never hides")
	const more = find_button(target, "+3")
	assert.ok(more, "the +N chip stands where the cut falls")
	// The stand-in stands before `public`, which is rightmost (the markup's
	// order is all the stub has — no CSS)
	assert.ok(
		row.childNodes.indexOf(more) < row.childNodes.indexOf(by_key("share:public")),
		"the cut falls before public",
	)
	// A tap shows the real chips, wrapped; a tap again puts them back
	more.fire("click")
	await tick()
	assert.ok(by_key("share:anna"), "every name is on the row when it is open")
	assert.ok(find_button(target, "−3"), "the chip stays to put them back")
	find_button(target, "−3").fire("click")
	await tick()
	assert.equal(by_key("share:anna"), undefined, "a tap again collapses the row")
	component.$destroy()
	assert.ok(ro.gone, "the observer is torn down with the row")
	delete globalThis.ResizeObserver
})

test("a row the layout wrapped hides one more name, until it is one line", async () => {
	// **The row's own layout has the last word.** `fit_run` fits chips by their
	// measured widths; where the arithmetic is wrong for this row — a width it
	// read too early, a font, a margin — the row takes a second line, and a
	// second line is the one thing the collapse exists to prevent (owner,
	// 2026-10-06: *wasn't the point of the wrap and + to NOT make another
	// row?*). Two chips at two heights is the row saying so; one more name goes
	// behind the cut, and the pass is repeated until one line holds.
	class Fake_ro {
		constructor(cb) {
			this.cb = cb
			globalThis.__field_editor_ro = this
		}
		observe(node) {
			this.node = node
		}
		disconnect() {
			this.gone = true
		}
	}
	globalThis.ResizeObserver = Fake_ro
	globalThis.__field_editor_ro = undefined
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view(
			[
				{ user: "anna", access: "Read" },
				{ user: "bob", access: "Read" },
				{ user: "public", access: "Read" },
			],
			"john",
		),
	)
	claims("john")
	const { component, target } = mount({ id: ID, seed: seed() })
	const by_key = (key) =>
		target.nodes().find((node) => node.getAttribute("data-key") === key)
	const row = target
		.nodes()
		.find((node) => (node.getAttribute("class") ?? "").split(/\s+/).includes("chips"))
	const ro = globalThis.__field_editor_ro
	row.clientWidth = 500
	by_key("share:anna").offsetWidth = 100
	by_key("share:bob").offsetWidth = 100
	by_key("share:public").offsetWidth = 60
	by_key("seed:parent").offsetWidth = 80
	by_key("seed:share").offsetWidth = 80
	ro.cb()
	await tick()
	// The arithmetic fits both names on a 500px row: no cut, no stand-in
	assert.ok(by_key("share:anna") && by_key("share:bob"), "both names fit")
	assert.equal(find_button(target, "+1"), undefined, "nothing stands behind a cut")
	// The laid-out row disagrees: two chips at two heights
	by_key("share:anna").offsetTop = 0
	by_key("share:bob").offsetTop = 40
	ro.cb()
	await tick()
	assert.equal(by_key("share:bob"), undefined, "the second name goes behind the cut")
	assert.ok(find_button(target, "+1"), "and the +N chip says how many")
	assert.ok(by_key("share:public"), "public never hides")
	// The verdict belongs to that width, and another width is read again
	row.clientWidth = 900
	ro.cb()
	await tick()
	assert.ok(by_key("share:bob"), "a wider row shows the name again")
	component.$destroy()
	assert.ok(ro.gone, "the observer is torn down with the row")
	delete globalThis.ResizeObserver
})

test("adding a name through + share saves the set it names", async () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, shared_view([], "john"))
	claims("john")
	globalThis.__field_editor_sends = []
	const { component, target } = mount({ id: ID })
	// Open the share picker — the same floating picker the parent chip uses
	find_button(target, "+ share").fire("click")
	await tick()
	const input = target.nodes().find((node) => node.tag === "input" && node.value === "")
	assert.ok(input, "the picker's input is up")
	// A name nobody has mentioned: free text, offered as itself
	input.type("poca")
	await tick()
	find_button(target, "poca").fire("mousedown")
	component.flush()
	const sends = await sends_within(1)
	assert.equal(sends.length, 1, "the picker's pick made the editor dirty")
	assert.deepEqual(JSON.parse(sends[0].value).access, [
		{ user: "poca", access: "Read" },
	])
	component.$destroy()
})

test("a tap on the level changes what the chip grants", async () => {
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([{ user: "nina", access: "Read" }], "john"),
	)
	claims("john")
	globalThis.__field_editor_sends = []
	const { component, target } = mount({ id: ID })
	// The level is a real button — a thumb taps it, it is never hover-only
	const level = target
		.nodes()
		.find((node) => (node.attributes.class ?? "").split(/\s+/).includes("chip-level"))
	assert.ok(level, "the level control is rendered")
	assert.equal(text_of(level), "r", "the chip opens on the level it holds")
	level.fire("click")
	component.flush()
	const sends = await sends_within(1)
	assert.deepEqual(JSON.parse(sends[0].value).access, [
		{ user: "nina", access: "Write" },
	])
	component.$destroy()
})

test("a reader without the right sees the shares as words", () => {
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([{ user: "nina", access: "Read" }], "john"),
	)
	claims("nina")
	const html = render({ id: ID, seed: seed() })
	// nina has Read, not Admin: no `×`, no level button, no `+ share`
	assert.doesNotMatch(html, /chip-level/)
	assert.doesNotMatch(html, /\+ share/)
	assert.match(html, /nina · r/)
	// …and she is told once that the note is not hers to change, rather than
	// discovering it by being refused (the whole editor is locked: no `+ parent`
	// either, and both writing controls carry `readonly`)
	assert.doesNotMatch(html, /\+ parent/)
	assert.match(html, /Only john can change this note\./)
})

test("body_selection hands the media door the body's selection", () => {
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const body = control("textarea")
	// Never focused: no selection, so the one-file rule takes the embed
	// branch instead of the `/kurji/<id>` one.
	assert.deepEqual(component.body_selection(), [0, 0])
	body.selectionStart = 2
	body.selectionEnd = 7
	assert.deepEqual(component.body_selection(), [2, 7])
	component.$destroy()
})

// ── the reader's readonly editor (2026-10-06) ─────────────────────────────
// A member with only Read on a note could type into every control and met
// `Not saved — AuthError` for it — two banners of it. The box's fence
// (`dbchunk.rs::try_clone_to`) is right; the screen was offering a write it
// would refuse. Read is now readonly, Write keeps the title and the body and
// loses the chip row, and Admin/the owner keep everything.

test("a reader's editor is readonly, with one sentence saying why", () => {
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([{ user: "nina", access: "Read" }], "john"),
	)
	claims("nina")
	const html = render({ id: ID, seed: seed() })
	const title = /<input[^>]*class="title[^"]*"[^>]*>/.exec(html)?.[0]
	const body = /<textarea[^>]*class="body[^"]*"[^>]*>/.exec(html)?.[0]
	assert.match(title, /\breadonly\b/, "the title takes no keystroke")
	assert.match(body, /\breadonly\b/, "the body takes no keystroke")
	// The row is words too: no ×, no level, no picker
	assert.doesNotMatch(html, /chip-x/)
	assert.doesNotMatch(html, /chip-level/)
	assert.doesNotMatch(html, /\+ parent/)
	assert.doesNotMatch(html, /\+ share/)
	// Told once, in the house's voice, naming the owner
	assert.match(html, /Only john can change this note\./)
	assert.equal(
		html.split("Your words are still here.").length - 1,
		0,
		"no refusal is in the editor before one is owed",
	)
})

test("a reader's keystroke never reaches the door", async () => {
	// The fake DOM has no `readonly` to stop the hand-delivered keystroke, so
	// the gate has to be the rule, not the browser: no patch is assembled and
	// none is sent, by the autosave or by a flush.
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([{ user: "nina", access: "Read" }], "john"),
	)
	claims("nina")
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	// A destroyed editor's autosave is not actually cancelled
	// (`debounce_clear` clears the generator, not its timeout —
	// `@utils/timeout`), so a previous cell's 500 ms timer can land in this
	// one's window. Let it land first: the send log is shared, and this cell
	// asks about its own keystroke.
	await new Promise((resume) => setTimeout(resume, 600))
	globalThis.__field_editor_sends = []
	control("input").type("Nina was here")
	control("textarea").type("and here too")
	await new Promise((resume) => setTimeout(resume, 700))
	component.flush()
	await settle()
	assert.deepEqual(
		globalThis.__field_editor_sends,
		[],
		"a reader's editor sends no patch",
	)
	component.$destroy()
})

test("a writer keeps the title and the body, and loses the chip row", async () => {
	// `w` is the note's *writing* — title and body — and not its parents or
	// shares, which `try_clone_to` refuses by name ("parents dont match",
	// "access doesn't match"). So the chip row is read-only for a Write holder:
	// no picker, no `×`, and no line either — the row's dimming is the whole of
	// what the shade says (owner, 2026-10-06: *no row lines for write access,
	// just the dimmed*), so this cell names no sentence.
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([{ user: "nina", access: "Write" }], "john"),
	)
	claims("nina")
	const html = render({ id: ID, seed: seed() })
	assert.doesNotMatch(html, /\breadonly\b/, "the title and body are the writer's")
	assert.doesNotMatch(html, /\+ parent/, "no parent picker")
	assert.doesNotMatch(html, /chip-x/, "no chip removes anything")

	// …and a keystroke really does reach the box, as a patch
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	control("input").type("Nina's own title")
	const sends = await sends_within(1)
	assert.equal(sends.length, 1, "the writer's keystroke is saved")
	assert.equal(sends[0].resource, `chunks/${ID}/patch`)
	component.$destroy()
})

test("an Admin may move the chip row, as the owner may", () => {
	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([{ user: "nina", access: "Admin" }], "john"),
	)
	claims("nina")
	const admin = render({ id: ID, seed: seed() })
	assert.doesNotMatch(admin, /Only john can change/, "an Admin chips in")
	assert.match(admin, /\+ parent/)
	assert.match(admin, /\+ share/)
	assert.match(admin, /chip-level/)

	globalThis.__field_editor_views.set(
		`chunks/${ID}`,
		shared_view([], "john"),
	)
	claims("john")
	const owner = render({ id: ID, seed: seed() })
	assert.match(owner, /\+ parent/)
	assert.match(owner, /\+ share/)
})

test("one refusal is said once: the editor's banner, never the stack too", async () => {
	// The owner's screenshot showed the same sentence twice — the in-editor
	// banner and the notification card behind it. The field editor's one voice
	// is the banner (`refuse`); the raw door's refusal still has the stack.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	globalThis.__field_editor_reject = "AuthError"
	const { component, target, control } = mount({ id: ID })
	control("input").type("renamed")
	await sends_within(1)
	await settle()
	assert.equal(
		screen_words(target).split("Your words are still here.").length - 1,
		1,
		"the sentence stands in the editor exactly once",
	)
	// …and there is no second voice: the editor never pushes the sentence to
	// the notification stack (which the phone draws as a card behind this
	// plate, so the writer saw two).
	const src = readFileSync(new URL("./FieldEditor.svelte", import.meta.url), "utf8")
	assert.doesNotMatch(src, /notifications\.addError/, "the stack says nothing here")
	assert.match(src, /refused = reason;/, "the banner is set, once")
	component.$destroy()
	globalThis.__field_editor_reject = undefined
})

// ── a session with no box (the owner's phone, offline) ───────────────────
/**
 * **A box that isn't there, and a journal that is.** What the app's own doors
 * do offline: a write answers the way `commands.rs::queue` does — the journal
 * took it, and in the app that is the `Ok` — while a read of the note is
 * `Offline` because the core's cache has nothing to answer with
 * (`commands.rs::read`; a cache that *does* hold the note takes the same road,
 * with a version instead of a refusal).
 *
 * The queue coalesces the way `client/src/journal.rs::Log::push_at` does: one
 * entry per resource, the newest value, and the oldest base kept.
 */
const open_offline_box = () => {
	const box = { queue: new Map(), writes: [], reads: 0 }
	globalThis.__field_editor_box = ({ resource, value }) => {
		if (resource === `chunks/${ID}`) {
			box.reads += 1
			return Promise.reject(["Offline"])
		}
		box.writes.push({ resource, fields: JSON.parse(value) })
		box.queue.set(resource, value)
		return Promise.resolve([{ outcome: "Queued" }])
	}
	return box
}

/** The queue's one patch for this note, parsed */
const queued_patch_of = (box) =>
	[...box.queue.entries()].map(([, value]) => JSON.parse(value))

/** Waits for the journal to have taken `n` patches (the debounce is half a second) */
const writes_within = async (box, n, ms = 4000) => {
	const until = Date.now() + ms
	while (box.writes.length < n && Date.now() < until)
		await new Promise((resume) => setTimeout(resume, 25))
	return box.writes
}

test("three edits with no box are one patch, and the cards are told", async (t) => {
	// **The owner's report, offline** (2026-10-26): *"it seems like it only
	// saved the first edit I made after opening the editor"*. After the first
	// save the editor wants a version before its next patch (`unconfirmed`), and
	// offline nothing answers that read — so the save was dropped where it
	// stood, silently, and the journal kept the first edit alone.
	//
	// With the write still in this device's own queue (`parked`), the base is
	// still the version of record: every edit is the same patch against the
	// same base, `Log::push_at` coalesces them, and what travels is the last of
	// each field — which `pages/fields.js`'s `patch_of` sends whole for exactly
	// this reason.
	const box = open_offline_box()
	globalThis.__field_editor_parked = true
	t.after(() => {
		globalThis.__field_editor_box = undefined
		globalThis.__field_editor_parked = false
		forget(ID)
	})
	globalThis.__field_editor_sends = []
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	const { component, control } = mount({ id: ID })
	const title = control("input")
	const body = control("textarea")

	title.type("Packing")
	await writes_within(box, 1)
	body.type("socks")
	await writes_within(box, 2)
	title.type("Packing list")
	await writes_within(box, 3)
	await settle()

	assert.equal(box.writes.length, 3, "every edit reached the door")
	assert.equal(box.queue.size, 1, "one note, one queued patch")
	assert.deepEqual(
		queued_patch_of(box)[0],
		{
			title: "Packing list",
			body: "socks",
			parents: [],
			access: [],
			// The box's own version, never a hash of what was typed
			base: "8811",
		},
		"the queue carries the last of each field, measured on the version of record",
	)
	assert.equal(box.reads, 0, "no read was asked of a box that isn't there")

	// …and the cards behind this editor are told, with no socket to tell them
	assert.equal(owed_of(ID).fields.title, "Packing list")
	assert.equal(owed_of(ID).fields.body, "socks")
	component.$destroy()
})

test("a save with a box is still an edit of the version the box named", async (t) => {
	// **The control, and it must stay green**: the guard above is about a save
	// that has not left the device. With a box that answers, nothing changes —
	// one edit is one patch, on the version the view named, and it lands on the
	// note rather than beside it.
	const box = open_box()
	t.after(() => (globalThis.__field_editor_box = undefined))
	globalThis.__field_editor_sends = []
	box.note({ title: "New Chunk", body: "", parents: [] })
	const { component, control } = mount({ id: ID, seed: seed() })
	const title = control("input")

	title.type("Chark")
	const sends = await sends_within(1)
	await settle()
	const patches = sends.filter((s) => s.resource === `chunks/${ID}/patch`)
	assert.equal(patches.length, 1, "one edit, one patch")
	assert.equal(JSON.parse(patches[0].value).base, "h1", "on the version the view named")
	assert.equal(box.current().title, "Chark", "the words landed on the note")
	assert.deepEqual(box.conflicts, [], "and not in a copy beside it")
	component.$destroy()
})
