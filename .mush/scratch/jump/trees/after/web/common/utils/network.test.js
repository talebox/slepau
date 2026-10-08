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

const { post_progress, fetchE } = await import("./network.ts")
const { work$ } = await import("../stores/chrome.js")
const { get } = await import("svelte/store")

const ok = () => new Response("{}", { status: 200, statusText: "OK" })
const quiet_machine = () => work$.set({ inflight: 0, ticks: 0, remotes: 0, jams: 0 })

test("in the shell an upload goes through the bridge, not XHR", async () => {
	sent.length = 0
	// XHR would go to the webview's own origin and get index.html with a 200
	globalThis.XMLHttpRequest = function () {
		throw new Error("XHR must not be used inside the shell")
	}

	const bytes = Uint8Array.from([1, 2, 3, 4, 5])
	const file = new Blob([bytes], { type: "image/png" })
	const progress = []

	const answer = await post_progress("/kurji/kurji", file, (loaded, total) =>
		progress.push([loaded, total])
	)

	assert.deepEqual(answer, { id: "babab_dabab" }, "the parsed JSON body")
	assert.equal(sent.length, 1)
	const [input, init] = sent[0]
	assert.equal(input, "/kurji/kurji")
	assert.equal(init.method, "POST")
	assert.equal(init.body, file, "the Blob itself; the bridge encodes it")
	// Once, at the end: the IPC hands the core a whole body, so a curve would
	// be an animation rather than information
	assert.deepEqual(progress, [[5, 5]])
})

/**
 * The tick contract's discriminator (docs/ui/chrome.md). The method is the
 * test, because it is the same question the server answers, and because a
 * write added to any island later then reports without anyone wiring it up.
 */
test("a read is silent; a write turns the gear", async () => {
	answer = ok

	quiet_machine()
	await fetchE("/chunk/chunks")
	assert.equal(get(work$).ticks, 0, "'everything is saved' deserves zero pixels")

	for (const method of ["POST", "PUT", "PATCH", "DELETE"]) {
		quiet_machine()
		await fetchE("/chunk/chunks", { method })
		assert.equal(get(work$).ticks, 1, `${method} is an action leaving the island`)
	}
})

test("a read that has to be a POST can say so", async () => {
	answer = ok
	quiet_machine()
	// chunk's search carries a body, so it is a POST — but nothing was saved,
	// and a gear that visits on every search is furniture again.
	await fetchE("/chunk/search", { method: "POST", quiet: true })
	assert.deepEqual(get(work$), { inflight: 0, ticks: 0, remotes: 0, jams: 0 })
})

test("a write the server refuses parks the gear", async () => {
	answer = () => new Response("nope", { status: 500, statusText: "Error" })
	quiet_machine()
	await assert.rejects(() => fetchE("/chunk/chunks", { method: "PUT" }))
	assert.equal(get(work$).jams, 1)
})

test("a refusal is the same error string the XHR path rejects with", async () => {
	answer = () =>
		new Response("Too big", { status: 413, statusText: "Payload Too Large" })

	// A string, not an Error — the shape `setStatus`/`notifications` render
	let reason
	try {
		await post_progress("/kurji/kurji", new Blob(["x"]))
	} catch (err) {
		reason = err
	}
	assert.equal(reason, "413 Too big")
})

test("a refusal keeps its sentence and the answer's own status and headers", async () => {
	answer = () =>
		new Response("slow down", {
			status: 429,
			statusText: "Too Many Requests",
			headers: { "retry-after": "5", "x-ratelimit-after": "5" },
		})

	let e
	try {
		await fetchE("/lanli/about", { query: { b3: "x" } })
	} catch (err) {
		e = err
	}
	// The shape every caller matches on is unchanged…
	assert.equal(String(e), "429 slow down")
	assert.equal(`${e}`, "429 slow down")
	// …and the door's own wait rides along, for the pacing (`lanli.js`)
	assert.equal(e.status, 429)
	assert.equal(e.headers.get("retry-after"), "5")
	assert.equal(e.headers.get("x-ratelimit-after"), "5")
})
