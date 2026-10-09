/**
 * Files arriving by drag (`lib/drop.js`): the counted drag, and the action
 * that watches it for the chat.
 *
 * **Drag/drop had no cell and no shot**; this is the rule's, without a
 * browser: a fake node records the four listeners the action attaches, and
 * the events are dispatched by hand. What is pinned is the counting (a drag
 * ends with a drop, a leave *or* Escape) and that a drag that carries no files
 * is not the tray's business at all.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { holds_files, dropzone } from "./lib/drop.js"

/** A node that keeps what the action attached, and lets a test fire it. */
function fake_node() {
	const handlers = new Map()
	return {
		addEventListener: (name, fn) => handlers.set(name, fn),
		removeEventListener: (name) => handlers.delete(name),
		fire(name, event) {
			handlers.get(name)(event)
			return event
		},
		held: () => handlers.size,
	}
}

const event = (types = ["Files"], files = [{ name: "a.png" }], extra = {}) => ({
	dataTransfer: { types, files, dropEffect: "" },
	preventDefault() {
		this.default_prevented = true
	},
	...extra,
})

test("only a drag carrying files is a drop target", () => {
	assert.ok(holds_files({ types: ["Files"] }))
	assert.ok(holds_files({ types: ["text/plain", "Files"] }), "files among other things count")
	assert.ok(!holds_files({ types: ["text/plain"] }), "text is not the tray's business")
	assert.ok(!holds_files({ types: [] }))
	assert.ok(!holds_files(null), "a drag with nothing attached is not one either")
})

test("a drag is counted: every enter a leave, and the drop ends it", () => {
	const node = fake_node()
	let seen = []
	dropzone(node, { on_drag: (n) => seen.push(n), on_files: () => {} })

	// Over a child, then over another: entering adds, leaving takes one back —
	// the veil only goes when the last one has left.
	node.fire("dragenter", event())
	node.fire("dragenter", event())
	assert.deepEqual(seen, [1, 2])
	node.fire("dragleave", event(["Files"], [], { relatedTarget: {} }))
	assert.deepEqual(seen, [1, 2, 1])
	node.fire("dragenter", event())
	node.fire("drop", event())
	assert.deepEqual(seen, [1, 2, 1, 2, 0], "the drop ends the drag, wherever the count stood")
})

test("a drag that walks out of the window cannot leave the count standing", () => {
	const node = fake_node()
	let seen = []
	dropzone(node, { on_drag: (n) => seen.push(n), on_files: () => {} })
	node.fire("dragenter", event())
	node.fire("dragenter", event())
	// No `relatedTarget`: nothing on the page took the drag, so it left.
	node.fire("dragleave", event(["Files"], [], { relatedTarget: null }))
	assert.deepEqual(seen, [1, 2, 0], "the veil goes rather than sticking")
})

test("a drop hands the files over, and only a file drag does anything", () => {
	const node = fake_node()
	const got = []
	dropzone(node, { on_files: (files) => got.push(files) })

	const drop = node.fire("drop", event(["Files"], [{ name: "notes.txt" }]))
	assert.ok(drop.default_prevented, "the drop is ours — the browser does not navigate to the file")
	assert.deepEqual(got, [[{ name: "notes.txt" }]])

	const text = node.fire("drop", event(["text/plain"], []))
	assert.ok(!text.default_prevented, "a dragged line of text is left to the page")
	assert.equal(got.length, 1)

	const enter = node.fire("dragenter", event(["text/plain"]))
	assert.ok(!enter.default_prevented, "and so is a text drag entering")
})

test("a file drag says the browser is copying, and the action lets the node go", () => {
	const node = fake_node()
	dropzone(node, {})
	const over = node.fire("dragover", event())
	assert.equal(over.dataTransfer.dropEffect, "copy", "the cursor says what will happen")
	assert.ok(over.default_prevented)
	const text = node.fire("dragover", event(["text/plain"]))
	assert.ok(!text.default_prevented, "a text drag is the page's own")
	assert.equal(text.dataTransfer.dropEffect, "", "and the page's own cursor with it")

	assert.equal(node.held(), 4, "the four drag events are the action's")
	const action = dropzone(node, {})
	action.destroy()
	assert.equal(node.held(), 0, "and it takes them back when it goes")
})
