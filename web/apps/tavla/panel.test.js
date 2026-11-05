/**
 * **A picker's own history entry, driven for real** (`store/panels.js`).
 *
 * The bug these cells were written against (owner, 2026-11-10, the release app
 * on Android): the media picker takes the screen as a modal `dialog`, and the
 * system back gesture — which `MainActivity.kt` answers with the webview's own
 * `goBack()` — popped the *chat's* entry instead. The list came up, the chat
 * stood down under it (`index.scss`: `visibility: hidden; pointer-events:
 * none`), and the picker stayed up in the browser's top layer: painting, dead
 * to every touch (`pointer-events` is inherited, and `:modal` had already made
 * the rest of the document inert), with no way out — a phone has no Escape.
 *
 * So the open state is a store, and a phone stands on **one entry more** while
 * a picker is up (`lib/screens.js::panel_entry`): one back, one pop, the picker
 * closed and the chat still exactly where it was. What is driven here is the
 * store's own behaviour — the push, the pop and the door's way out — on a fake
 * history; the rules that ride the entry are `screens.test.js`'s.
 *
 * The fake is a browser's shape and not an easier one: `history.state` is read
 * live and only changes when a traversal lands, which is why `close_panel`'s
 * `back()` still sees the entry it is standing on.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

/** A phone: `lib/env.js::phone` asks this once, at the store's own import. */
globalThis.window = {
	matchMedia: () => ({ matches: true, addEventListener() {}, removeEventListener() {} }),
}
globalThis.location = { href: "tavla://localhost/app/tavla?c=room" }

/** The entries below the one being pushed: the list, then the chat. */
const stack = [{ tavla_screen: "list" }, { tavla_screen: "chat" }]
let at = 1
const backed = []
globalThis.history = {
	get state() {
		return stack[at]
	},
	pushState(state) {
		stack.splice(at + 1)
		stack.push(state)
		at++
	},
	replaceState(state) {
		stack[at] = state
	},
	back() {
		backed.push(stack[at])
	},
}

const { screen_in } = await import("./lib/screens.js")
const { close_panel, open_panel, panel$, pop_panel } = await import("./store/panels.js")

const panel = () => get(panel$)

test("a picker opens on its own entry, over the chat it was opened from", () => {
	open_panel("media")
	assert.equal(panel(), "media")
	assert.equal(stack.length, 3, "one entry deeper, not two")
	assert.equal(at, 2, "and the push is where the person stands")
	assert.deepEqual(stack[2], { tavla_screen: "chat", tavla_panel: "media" })
	assert.deepEqual(stack[1], { tavla_screen: "chat" }, "the chat's own entry is still beneath it")
	assert.deepEqual(stack[0], { tavla_screen: "list" }, "and the list beneath that")

	// Opened again by a door that re-rendered: one visit, one back.
	open_panel("media")
	assert.equal(stack.length, 3, "a second open of the same panel stacks nothing")
	assert.equal(backed.length, 0, "and opening never pops")

	// A reload landed on the panel's own entry with the store empty again: the
	// next open reuses that entry rather than stacking a second, so a later back
	// never lands on a picker the person already closed.
	pop_panel(null)
	open_panel("media")
	assert.equal(stack.length, 3, "an entry that already carries a panel is reused")
})

test("the back gesture closes the picker and leaves the chat it was over", () => {
	// The traversal lands on the chat's entry: no panel on it, and the chat is
	// still the screen. That is the whole of a pop's effect on a panel.
	pop_panel(stack[1])
	assert.equal(panel(), null, "the picker is closed")
	assert.equal(screen_in(stack[1]), "chat", "and the chat is still on screen — not the list")

	// A pop onto a panel's own entry leaves it up: a reload inside the picker
	// rebuilds the store from the entry the person is standing on.
	pop_panel({ tavla_screen: "chat", tavla_panel: "emoji" })
	assert.equal(panel(), "emoji")

	// …and every entry that is not ours closes it, which is what keeps a picker
	// from outliving the screen it was opened over.
	for (const state of [null, {}, { tavla_screen: "list" }, { overlay: true }]) {
		pop_panel(state)
		assert.equal(panel(), null, `not a panel's entry: ${JSON.stringify(state)}`)
	}
})

test("the picker's own way out pops the one entry it pushed", () => {
	// The ×, a chosen record, a picked emoji: the state goes first (Svelte
	// unmounts the dialog in that flush), then the browser's own back — the road
	// the chat's settings screen and the list's mark already take.
	at = 1
	open_panel("emoji")
	assert.equal(stack.length, 3, "the emoji door opens an entry of its own")
	const before = backed.length
	close_panel()
	assert.equal(panel(), null)
	assert.equal(backed.length, before + 1, "one pop, not a `replaceState` in place")
	close_panel()
	assert.equal(backed.length, before + 1, "idempotent: a second call pops nothing")
})
