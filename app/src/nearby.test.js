/**
 * **The boxes in this house** — the first-run screen's address step
 * (`docs/vidni.md` §7.9), drawn from a faked `nearby()`.
 *
 * A fresh install knows no family, and pairing by code removed the *login*
 * step for a device with no keyboard but not the *address* one: `Pair.svelte`
 * has a box to mint against because the box served the page, and an app has
 * nobody. So `shell.js` asks the network before it asks a person, and this
 * file drives the *real* page over a fake document and a fake bridge — the
 * lane `shell.test.js` established — because what a television shows is three
 * states, and all three are behaviour, not markup:
 *
 *   **found**    one row per box that answered, the family's name and the
 *                host, a native `<button>` each so a remote's D-pad (which is
 *                focus and Enter in a WebView) is the whole control;
 *   **nothing**  a sentence that says nobody answered and that a browser tab
 *                can never discover — with the paste field still under it, the
 *                road that existed before this and still does;
 *   **no seam**  a host that cannot ask (a browser has no UDP) draws no block
 *                at all: the paste is the whole screen, exactly as it was.
 *
 * A picked row is the same act as a paste — `family_set` with an invite blob
 * `{root, at}` — which is the claim the last cell pins: discovery grants
 * nothing, and admission is still the pairing code and a hand's signature.
 *
 * Run by `app check` beside the other `app/src/*.test.js`.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

/** One element, with just what `shell.js` touches */
const make = (id) => {
	const node = {
		id,
		hidden: true,
		textContent: "",
		className: "",
		value: "",
		placeholder: "",
		type: "",
		inputMode: "",
		disabled: false,
		firstChild: null,
		children: [],
		dataset: {},
		listeners: {},
		addEventListener(type, cb) {
			;(node.listeners[type] ??= []).push(cb)
		},
		querySelector: () => null,
		querySelectorAll: () => [],
		appendChild(child) {
			node.children.push(child)
			return child
		},
		focus() {},
	}
	return node
}

/** The answer a box gives the first screen's `shell_state` */
const state = {
	family: { root: null, name: null, at: null, signed_in: false },
	pending: null,
	scan: false,
}

/**
 * **Boot the page once**, against a document and a bridge of this cell's
 * choosing, and hand back what it drew and what it asked. `shell.js` is an
 * IIFE, so a second boot is a second evaluation — which is how the three
 * states are three cells in one file.
 */
function boot({ nearby, no_seam = false } = {}) {
	const parts = new Map()
	const el = (id) => {
		if (!parts.has(id)) parts.set(id, make(id))
		return parts.get(id)
	}
	const lead = make("lead")
	const label = make("label")
	const hint = make("hint")
	const ready_lead = make("ready-lead")
	ready_lead.firstChild = { nodeType: 3, textContent: "Home is " }
	el("step-node").querySelector = (sel) =>
		sel === ".lead" ? lead : sel === "label" ? label : hint
	el("step-ready").querySelector = (sel) => (sel === ".lead" ? ready_lead : null)

	const clicks = []
	globalThis.document = {
		// Every id the shell asks for exists, the way the real page's markup has
		// them: `index.html` is what these ids are, and a fake that returned
		// null would be testing a page nobody ships.
		getElementById: (id) => el(id),
		querySelectorAll: (sel) => (sel === ".node-name" ? [make("name")] : []),
		createElement: (tag) => {
			const child = make(tag)
			child.tag = tag
			return child
		},
		addEventListener: (type, cb) => {
			if (type === "click") clicks.push(cb)
		},
	}
	globalThis.location = { pathname: "/", hash: "", href: "" }
	globalThis.history = { replaceState() {} }
	globalThis.localStorage = { getItem: () => null }

	const calls = []
	const bridge = {
		on_pending() {},
		invoke(cmd, args) {
			calls.push({ cmd, args })
			if (cmd === "shell_state") return Promise.resolve(state)
			if (cmd === "family_set") return Promise.resolve({})
			return Promise.reject(`unexpected command ${cmd}`)
		},
	}
	if (!no_seam) bridge.nearby = () => Promise.resolve(nearby ?? [])
	globalThis.__talebox__ = bridge

	new Function(readFileSync(new URL("./shell.js", import.meta.url), "utf8"))()
	return {
		el,
		calls,
		boxes: () => el("boxes").children,
		click: (target) => {
			for (const handler of clicks) handler({ target })
		},
	}
}

const tick = () => new Promise((resolve) => setImmediate(resolve))
const settle = async () => {
	for (let i = 0; i < 4; i += 1) await tick()
}

const BOX = {
	root: "500f30ba1836c298af0dc2924aa5afee32b682160297d43a11f48131b7cdb68f",
	name: "losab_badub",
	at: ["http://192.168.1.10:4000"],
	port: 4000,
}

test("a box that answered is one row: its family's name and its host", async () => {
	const page = boot({ nearby: [BOX] })
	await settle()
	assert.equal(page.el("nearby").hidden, false, "the block is drawn")
	assert.equal(page.el("nearby-said").hidden, true, "and says nothing over the list")
	const rows = page.boxes()
	assert.equal(rows.length, 1)
	assert.equal(rows[0].tag, "button", "a native button: the D-pad is focus + Enter")
	assert.equal(rows[0].textContent, "losab_badub · 192.168.1.10:4000")
	assert.equal(rows[0].dataset.action, "pick-box")
})

test("picking a row is a paste: family_set takes the blob the row stands for", async () => {
	const page = boot({ nearby: [BOX] })
	await settle()
	page.click(page.boxes()[0])
	await settle()
	const set = page.calls.filter((c) => c.cmd === "family_set")
	assert.equal(set.length, 1, "one pick, one family_set")
	assert.deepEqual(JSON.parse(set[0].args.spec), {
		root: BOX.root,
		at: BOX.at,
	})
})

test("nothing answered: one sentence, and the paste field stays the road", async () => {
	const page = boot({ nearby: [] })
	await settle()
	assert.equal(page.el("nearby").hidden, false)
	assert.equal(page.boxes().length, 0)
	const said = page.el("nearby-said").textContent
	assert.match(said, /No box of this house answered/)
	assert.match(said, /paste the invite link/i)

	// …and the paste still works, which is the fallback the brief keeps
	page.el("node").value = "the-invite-an-admin-sent"
	const submit = page.el("form-node").listeners.submit ?? []
	for (const handler of submit)
		handler({ preventDefault() {}, target: page.el("form-node") })
	await settle()
	const set = page.calls.filter((c) => c.cmd === "family_set")
	assert.equal(set.length, 1)
	assert.equal(set[0].args.spec, "the-invite-an-admin-sent")
})

test("a host that cannot send UDP draws no list at all — the browser's road", async () => {
	const page = boot({ no_seam: true })
	await settle()
	assert.equal(page.el("nearby").hidden, true, "no seam, no block")
	assert.equal(page.boxes().length, 0)
	// The screen a browser tab has always shown: the field, and nothing else
	assert.equal(page.el("node").placeholder, "The invite link, the invite blob, or the 64-hex key")
})

test("the static page carries the block, hidden, so a reader with no JS sees the paste", () => {
	const html = readFileSync(new URL("./index.html", import.meta.url), "utf8")
	assert.ok(html.includes('id="nearby" hidden'), "the block is static and starts hidden")
	assert.ok(html.includes("Boxes in this house"), "with its own words")
	assert.ok(html.includes('id="boxes"'), "and a box per answer")
	assert.ok(
		html.includes('id="form-node"'),
		"the paste form is not deleted: it is the fallback",
	)
})
