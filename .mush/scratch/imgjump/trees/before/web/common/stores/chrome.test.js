/**
 * The island → chrome channel is one store, and its whole hazard is a stale
 * write: the chrome would report the last island's numbers as if they were this
 * one's, which is worse than reporting nothing. So publishing is half of a
 * contract, and the other half is mechanical enough to check.
 */

import { test } from "node:test"
import assert from "node:assert/strict"
import { readdirSync, readFileSync } from "node:fs"
import { get } from "svelte/store"
import { identity$, work$, report } from "./chrome.js"

const quiet = () => work$.set({ inflight: 0, ticks: 0, remotes: 0, jams: 0 })

const APPS = new URL("../../apps/", import.meta.url)

function sources(at = APPS, prefix = "") {
	return readdirSync(at, { withFileTypes: true }).flatMap((e) => {
		if (e.isDirectory()) return sources(new URL(`${e.name}/`, at), `${prefix}${e.name}/`)
		return [[`${prefix}${e.name}`, readFileSync(new URL(e.name, at), "utf8")]]
	})
}

test("nothing is published until an island says so", () => {
	assert.equal(get(identity$), null)
})

test("a write that lands is one pitch, and leaves nothing in flight", async () => {
	quiet()
	await report(Promise.resolve("saved"))
	assert.deepEqual(get(work$), { inflight: 0, ticks: 1, remotes: 0, jams: 0 })
})

test("a write that doesn't land jams, and the caller still hears about it", async () => {
	quiet()
	await assert.rejects(
		() => report(Promise.reject("503 nope")),
		// The island's own error handling must be untouched: the chrome is a
		// bystander, not a link in the chain.
		(e) => e === "503 nope"
	)
	assert.equal(get(work$).jams, 1)
	assert.equal(get(work$).inflight, 0)
})

/**
 * The one rule that isn't obvious, and the reason `report` exists at all: a
 * jam is outstanding until *something* clears it, and the write that failed is
 * gone. What proves the trouble is over is the next write that lands.
 */
test("the next write that lands clears the jam, and pays for what it held", async () => {
	quiet()
	await assert.rejects(() => report(Promise.reject("offline")))
	await report(Promise.resolve("saved"))

	const w = get(work$)
	assert.equal(w.jams, 0, "a landed save re-engages the machine")
	assert.equal(w.ticks, 2, "its own pitch, plus the one the jam was holding")
})

test("a backlog of jams clears together \u2014 that is the catch-up whirr", async () => {
	quiet()
	for (const _ of [0, 1, 2]) await assert.rejects(() => report(Promise.reject("x")))
	assert.equal(get(work$).jams, 3)

	await report(Promise.resolve("saved"))
	assert.equal(get(work$).jams, 0)
	assert.equal(get(work$).ticks, 4)
})

test("an island that publishes to the chrome also clears it", () => {
	for (const [path, src] of sources()) {
		if (!/identity\$\.set\(/.test(src)) continue
		assert.match(
			src,
			/identity\$\.set\(null\)/,
			`${path}: clear this on destroy, or the chrome keeps showing it in the next island`
		)
		assert.match(
			src,
			/onDestroy\(/,
			`${path}: the clear belongs in onDestroy \u2014 it is the destroy contract`
		)
	}
})
