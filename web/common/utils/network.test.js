/**
 * `post_progress` inside a shell.
 *
 * The bridge is feature-detected at module load, so the fake goes in before
 * the import. Everything else about this file's behaviour in a plain browser
 * is unchanged and covered by not existing here: with no bridge it is the same
 * XHR it has always been.
 */

import { test } from "node:test"
import assert from "node:assert/strict"

/** What the shell's transport was asked to send */
const sent = []
/** What it answers next. `bridge.ts` *binds* `fetch`, so swap the answer. */
let answer = () =>
	new Response('{"id":"babab_dabab"}', { status: 200, statusText: "OK" })

globalThis.__talebox__ = {
	version: 1,
	make_socket: () => undefined,
	fetch: async (input, init) => {
		sent.push([input, init])
		return answer()
	},
	pending: async () => ({ count: 0, resources: [], state: "ok" }),
	on_pending: () => () => {},
}

const { post_progress } = await import("./network.ts")

test("in the shell an upload goes through the bridge, not XHR", async () => {
	sent.length = 0
	// XHR would go to the webview's own origin and get index.html with a 200
	globalThis.XMLHttpRequest = function () {
		throw new Error("XHR must not be used inside the shell")
	}

	const bytes = Uint8Array.from([1, 2, 3, 4, 5])
	const file = new Blob([bytes], { type: "image/png" })
	const progress = []

	const answer = await post_progress("/media/media", file, (loaded, total) =>
		progress.push([loaded, total])
	)

	assert.deepEqual(answer, { id: "babab_dabab" }, "the parsed JSON body")
	assert.equal(sent.length, 1)
	const [input, init] = sent[0]
	assert.equal(input, "/media/media")
	assert.equal(init.method, "POST")
	assert.equal(init.body, file, "the Blob itself; the bridge encodes it")
	// Once, at the end: the IPC hands the core a whole body, so a curve would
	// be an animation rather than information
	assert.deepEqual(progress, [[5, 5]])
})

test("a refusal is the same error string the XHR path rejects with", async () => {
	answer = () =>
		new Response("Too big", { status: 413, statusText: "Payload Too Large" })

	// A string, not an Error — the shape `setStatus`/`notifications` render
	let reason
	try {
		await post_progress("/media/media", new Blob(["x"]))
	} catch (err) {
		reason = err
	}
	assert.equal(reason, "413 Too big")
})
