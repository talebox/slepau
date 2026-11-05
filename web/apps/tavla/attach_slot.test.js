/**
 * **The composer row's first slot, mounted and pressed** — the attach clip
 * and the emoji door (`Attach.svelte`), on a hand-rolled DOM.
 *
 * The repo has no DOM lane (`docs/app_testing.md` lane 3 is a plan), and the
 * house's precedent for pressing a real component headlessly is chunk's
 * `comps/field_editor.test.js`: compile the *real* `.svelte` through Svelte's
 * own compiler (`generate: "dom"`), mount it on a few nodes that implement
 * exactly what `svelte/internal` calls, and fire the events a browser would.
 * This file borrows that much and no more — the component under it is small.
 *
 * **What it pins, and why a source read would not do.** The owner's ask is a
 * *behaviour*: on a narrow row the clip's long-press opens the emoji surface,
 * on a wide row a mark of its own does, and a hold **never also fires the
 * clip's tap** (`lib/press.js::long_press` owns the click, or the media
 * picker would open under the emoji surface). A wide/narrow string match
 * proves none of that; a mount and a press does.
 *
 * The emoji surface itself (`@comps/Emojis.svelte`) is stood in for by a
 * one-line component: this cell is about the *door*, not the picker's own
 * contents (`apps/tavla/emoji.test.js` holds the door's rule).
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { registerHooks } from "node:module"
import { compile } from "svelte/compiler"

const root = new URL("../../", import.meta.url) // web/
/** Where the stand-in for `@comps/Emojis.svelte` is pretended to live: under
 *  `web/`, so the compiled stub's own `svelte/internal` import resolves. */
const STUB = new URL("common/comps/emojis_stand_in.svelte", root).href
const STUB_SOURCE = `<div class="emoji-surface" />`

registerHooks({
	resolve(spec, ctx, next) {
		if (spec === "@comps/Emojis.svelte") return { url: STUB, shortCircuit: true }
		return next(spec, ctx)
	},
	load(url, ctx, next) {
		if (url === STUB)
			return {
				format: "module",
				source: compile(STUB_SOURCE, { filename: "Emojis.svelte", generate: "dom" }).js.code,
				shortCircuit: true,
			}
		const file = new URL(url)
		if (!file.pathname.endsWith(".svelte")) return next(url, ctx)
		file.search = ""
		const source = readFileSync(file, "utf8")
		const { js } = compile(source, { filename: file.pathname, generate: "dom" })
		return { format: "module", source: js.code, shortCircuit: true }
	},
})

// ── the smallest document `svelte/internal` can mount on ──────────────
// A node knows its tag, attributes, children and listeners; `fire` is a
// browser event reaching the handlers the compiler registered, in order.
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
	get classList() {
		const node = this
		return { toggle: (name, on) => (node.attributes.class = on ? name : "") }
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
	focus() {}
	/** This node and everything under it, in document order. */
	nodes(out = []) {
		out.push(this)
		for (const child of this.childNodes) child.nodes(out)
		return out
	}
	/** A browser event reaching every handler the compiler registered. */
	fire(type, event = {}) {
		for (const handler of this.listeners.get(type) ?? [])
			handler.call(this, {
				type,
				target: this,
				currentTarget: this,
				preventDefault() {
					this.defaultPrevented = true
				},
				stopPropagation() {},
				...event,
			})
		return event
	}
}

const fake_document = () => {
	const document = {
		createElement: (tag) => new Fake_node(document, tag),
		createElementNS: (_ns, tag) => new Fake_node(document, tag),
		createTextNode: (data) => {
			const node = new Fake_node(document, "#text")
			node.data = String(data)
			return node
		},
	}
	return document
}

/** **The surface is the store's now** (`store/panels.js`), not the component's —
 *  which is the bug these cells were joined by: the phone's back gesture is a
 *  `popstate`, and a flag inside the door was a picker nothing outside could
 *  close. A store outlives a mount, so a mount this lane retires closes it, the
 *  way the surface closes with the door it belongs to — and the store reads the
 *  phone's own predicate at import (`lib/env.js`, whose `touch` asks `window`
 *  once at load), so this lane, having no browser, gets that lane's one fact:
 *  a desk, which no cell here is about. */
globalThis.window = { matchMedia: () => ({ matches: false }) }

const { default: Attach } = await import("./Attach.svelte?dom")
const { close_panel } = await import("./store/panels.js")

/** Mount the real slot over that document at a row width, and hand back what
 *  a hand reads. The width is a prop (the composer's `bind:clientWidth` on the
 *  row), so a cell asks its question directly. */
const mount = (width, props = {}) => {
	const document = fake_document()
	globalThis.document = document
	const target = new Fake_node(document, "body")
	const component = new Attach({ target, props: { width, ...props } })
	const nodes = () => target.nodes()
	return {
		component,
		target,
		nodes,
		by_class: (name) => nodes().find((n) => (n.attributes.class ?? "").split(/\s+/).includes(name)),
		click: (el) => el.fire("click", { defaultPrevented: false }),
		hold: async (el, ms = 520) => {
			// `lib/press.js::LONG_PRESS_MS` is 450; a hold has to outlast it.
			el.fire("pointerdown", { pointerType: "touch" })
			await new Promise((resume) => setTimeout(resume, ms))
		},
	}
}

const surface = (m) => m.by_class("emoji-surface")

test("a narrow clip has no emoji mark, and its long-press opens the surface", async () => {
	const opened = []
	const tapped = []
	const m = mount(375, { on_click: () => tapped.push(1), on_emoji: opened.push.bind(opened) })

	// The row is four boxes: the emoji door is the clip's own second verb, not
	// a fifth mark (`lib/emoji.js`).
	assert.equal(m.by_class("emoji-btn"), undefined, "no emoji mark on a narrow row")
	assert.equal(surface(m), undefined, "and the surface is down until asked for")

	const clip = m.by_class("attach")
	assert.ok(clip, "the clip is the row's first slot")
	await m.hold(clip)
	assert.ok(surface(m), "a hold opens the emoji surface")

	// The click the browser lands on release must not also open the clip's
	// own door — one hold, one surface.
	m.click(clip)
	assert.deepEqual(tapped, [], "the trailing click is swallowed, not the tap's verb")

	// A plain tap is the clip's ordinary door.
	m.component.$destroy()
	close_panel()
	await Promise.resolve()
	const m2 = mount(375, { on_click: () => tapped.push(1) })
	const clip2 = m2.by_class("attach")
	clip2.fire("pointerdown", { pointerType: "touch" })
	clip2.fire("pointerup", {})
	await new Promise((resume) => setTimeout(resume, 4))
	m2.click(clip2)
	assert.deepEqual(tapped, [1], "a tap opens the clip's own door")
	assert.equal(surface(m2), undefined, "…and never the hold's")
})

test("a wide row shows the emoji mark, and it opens the surface by itself", async () => {
	const m = mount(1024)

	const mark = m.by_class("emoji-btn")
	assert.ok(mark, "a wide row has room for the emoji mark")
	assert.equal(surface(m), undefined)

	m.click(mark)
	await Promise.resolve()
	assert.ok(surface(m), "the mark opens the emoji surface")

	// A hold on the clip is not the wide door: the mark is.
	m.component.$destroy()
	close_panel()
	await Promise.resolve()
	const m2 = mount(1024)
	await m2.hold(m2.by_class("attach"))
	assert.equal(surface(m2), undefined, "the wide row's clip has no second verb")
})
