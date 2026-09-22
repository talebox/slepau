/**
 * WEB-3: a failed island import must leave the user a sentence, not a slab.
 *
 * `mount_with` is `show()`'s whole mount, with the svelte root and the
 * announce injected; the import is the one thing on that path that can
 * reject, and these reject it. A DOM small enough to read stands in for the
 * host: the assertions are about what ends up in it.
 *
 * The tail is the same host from the other end (SHELL-9). A cold deep link
 * paints `shell.html`'s one quiet line into `#island` while the module is
 * still arriving, and svelte *appends* its root to the target — so a
 * successful mount has to clear the host first, or the sentence stays under
 * the island. `strand()` always did; `mount_with` now does too.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { mount_with, STRANDED, stranded_words } from "./stranded.js"

/** just enough element to hold a sentence and a button */
function element(tag) {
	const el = {
		tag,
		children: [],
		text: "",
		handlers: {},
		className: "",
		style: {},
		get textContent() {
			return this.text + this.children.map((c) => c.textContent).join("")
		},
		set textContent(v) {
			this.text = v
			this.children = []
		},
		append(...nodes) {
			this.children.push(...nodes)
		},
		replaceChildren(...nodes) {
			this.children = nodes
		},
		addEventListener(kind, f) {
			this.handlers[kind] = f
		},
		click() {
			this.handlers.click?.()
		},
		remove() {
			this.parent?.replaceChildren(...this.parent.children.filter((c) => c !== this))
		},
		find(tag) {
			for (const c of this.children) {
				if (c.tag === tag) return c
				const deep = c.find?.(tag)
				if (deep) return deep
			}
		},
	}
	return el
}

function host() {
	const h = element("main")
	h.ownerDocument = {
		createElement(tag) {
			const el = element(tag)
			el.parent = h
			return el
		},
	}
	return h
}

const entry = { name: "kurji", hue_offset: 30 }

/** the deps, with everything that touches the page recorded */
function deps(over = {}) {
	const seen = { announced: [], reloads: 0, roots: 0 }
	return {
		seen,
		root: () => {
			seen.roots++
			return { $destroy() {} }
		},
		announce: (e) => seen.announced.push(e),
		online: () => true,
		reload: () => seen.reloads++,
		...over,
	}
}

test("an import that resolves mounts the root, and the host carries no words", async () => {
	const h = host()
	const d = deps()
	const island = await mount_with(h, entry, async () => ({ default: class {} }), d)
	assert.equal(d.seen.roots, 1)
	assert.deepEqual(d.seen.announced, [entry])
	assert.equal(island.entry, entry)
	assert.ok(!island.stranded)
	assert.equal(h.textContent, "")
})

test("an import that rejects strands the host with the sentence, not a rejection", async () => {
	const h = host()
	const d = deps()
	const island = await mount_with(
		h,
		entry,
		() => Promise.reject(new TypeError("Failed to fetch dynamically imported module")),
		d
	)
	assert.equal(d.seen.roots, 0, "no root to build")
	assert.ok(island.stranded, "the island says what it is")
	assert.equal(island.entry, entry, "…and which island it stands for, so show() dedupes on it")
	assert.ok(h.textContent.includes(STRANDED.fresh), `the sentence is on the page: ${h.textContent}`)
	assert.deepEqual(d.seen.announced, [entry], "the machine poses as the island the URL names")
})

test("the reload affordance reloads", async () => {
	const h = host()
	const d = deps()
	await mount_with(h, entry, () => Promise.reject(new Error("offline")), d)
	const button = h.find("button")
	assert.ok(button, "a button to tap")
	button.click()
	assert.equal(d.seen.reloads, 1)
})

test("offline is told as offline", async () => {
	const h = host()
	const d = deps({ online: () => false })
	await mount_with(h, entry, () => Promise.reject(new Error("offline")), d)
	assert.ok(h.textContent.includes(STRANDED.offline))
	assert.ok(!h.textContent.includes(STRANDED.fresh))
})

test("the stranded island keeps the destroy contract: destroy clears the host", async () => {
	const h = host()
	const island = await mount_with(h, entry, () => Promise.reject(new Error("gone")), deps())
	assert.notEqual(h.textContent, "")
	island.destroy()
	assert.equal(h.textContent, "", "nothing of it is left for the next island to stack on")
})

test("a cold host is cleared before the island mounts (SHELL-9)", async () => {
	const h = host()
	// `shell.html`'s first paint: the quiet line that stands in for the island
	// until its module arrives.
	const cold = h.ownerDocument.createElement("p")
	cold.textContent = "Loading…"
	h.replaceChildren(cold)
	assert.equal(h.textContent, "Loading…", "the cold line is on the host to begin with")
	const island = await mount_with(h, entry, async () => ({ default: class {} }), deps())
	assert.equal(h.textContent, "", "the standing line goes before the root appends to the host")
	assert.ok(!island.stranded, "and the island it was standing in for is the one that mounted")
})

test("shell.html's cold line sits inside #island", () => {
	const html = readFileSync(new URL("../../apps/talebox/shell.html", import.meta.url), "utf8")
	const island = html.match(/<main id="island">([\s\S]*?)<\/main>/)
	assert.ok(island, "<main id=\"island\"> is still the mount point")
	assert.match(
		island[1],
		/<p class="cold">[^<]+<\/p>/,
		"it holds one quiet sentence, and the mount replaces it",
	)
})

test("the words are one short line each", () => {
	for (const online of [true, false]) {
		const words = stranded_words(online)
		assert.ok(words.length < 60, words)
		assert.ok(!/\n/.test(words))
	}
})
