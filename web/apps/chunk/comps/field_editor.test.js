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
 * feeds was pinned nowhere. That was the hole the owner fell into: the binding
 * writes `fields.body = this.value` **in place**, and every snapshot the editor
 * kept (`saved = fields`) aliased the live object. After a note opened,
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
 * browser has already put the character in the control's `value`, and Svelte's
 * own binding handler reads it off `this.value` — so the write comes first,
 * then every handler the component registered, in order.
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
/** The ids the editor retired a draft for (`store.js`'s `draft_answered`) */
globalThis.__field_editor_answered = []
/** Every write the editor has handed the fake box (`db.send_promise`) */
globalThis.__field_editor_sends = []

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
	// The door a save goes through. The shape is the real db's — one
	// argument, a resource and a value — and the call is recorded, because
	// "did a keystroke reach the box" is the question no render can answer.
	send_promise(args) {
		globalThis.__field_editor_sends.push(args)
		return Promise.resolve(["ok"])
	},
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
	 * event fires: the control holds the new text, and the listener Svelte
	 * compiled for the binding reads it off `this.value`. So the write comes
	 * first, then every handler registered for `input`, in the order they were
	 * registered — the binding's own, then `on:input={touched}`.
	 */
	type(value) {
		this.value = value
		for (const handler of this.listeners.get("input") ?? [])
			handler.call(this, { type: "input", target: this, currentTarget: this })
	}
}

/** A document: a `head` to hang styles off, and nothing else a page has */
const fake_document = () => {
	const document = {
		head: undefined,
		createElement: (tag) => new Fake_node(document, tag),
		createTextNode: (data) => {
			const node = new Fake_node(document, "#text")
			node.data = String(data)
			return node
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
	}
}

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

test("an in-place write still tells the parent bound to the fields", () => {
	// **Why the regression was invisible.** `Edit.svelte:706` binds
	// `bind:fields` — `bind(FieldEditor, "fields", …)` — and its preview
	// reads what it holds (`fields?.title`, `fields?.body`, `:170`). Svelte's
	// `safe_not_equal` calls an object changed even when it is the *same*
	// object (`svelte/internal/utils.js`), so the binding's own write
	// (`fields.body = this.value`) invalidates `fields` and the preview
	// follows the typing: it looks like everything works, while `dirty()` — a
	// value comparison — sees nothing. Pinned because losing this silently is
	// CH-2 over again (a frozen right pane while the editor types).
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
	assert.equal(sends.length, 2, "the second keystroke is dirty again")
	assert.equal(JSON.parse(sends[1].value).body, "pack socks\nand a map")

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
 * after the write, and that Svelte's own `bind:value` update — which runs on
 * the next tick — writes the same string back. A textarea's `value` setter
 * does nothing when the value is equal (HTML spec), so the caret the write
 * put back is not reset by the update; on a real browser that is the whole
 * reason the write and the binding can coexist.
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
	// go *in its place*.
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

test("a typeout before anyone has touched the body lands at its end", () => {
	// A textarea nobody has focused reports its caret at 0; inserting an
	// emoji at the *start* of a note the writer has not touched yet would be
	// the wrong end of the sentence, so the end is the rule.
	globalThis.__field_editor_views.set(`chunks/${ID}`, view())
	globalThis.__field_editor_sends = []
	const { component, control } = mount({ id: ID })
	const body = control("textarea")

	component.typeout("🙂")

	assert.equal(body.value, `${WORDS}🙂`)
	assert.deepEqual([body.selectionStart, body.selectionEnd], [WORDS.length, WORDS.length + 2])
	component.$destroy()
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
