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
import { identity$ } from "./chrome.js"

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
