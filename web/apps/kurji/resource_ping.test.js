import test from "node:test"
import assert from "node:assert"
import { ping_effects } from "./resource_ping.js"

test("a media ping refreshes both the views room and the timeline", () => {
	assert.deepEqual(ping_effects("media"), { views: true, timeline: true, record: undefined })
})

test("a views ping refreshes the views room alone — the timeline hasn't changed", () => {
	assert.deepEqual(ping_effects("views"), { views: true, timeline: false, record: undefined })
})

test("a per-record ping (media/<id>) routes to that one subscription, not a whole-room refresh", () => {
	assert.deepEqual(ping_effects("media/babab_dabab"), {
		views: false,
		timeline: false,
		record: "media/babab_dabab",
	})
})

test("an unrelated resource does nothing this store cares about", () => {
	assert.deepEqual(ping_effects("tree"), { views: false, timeline: false, record: undefined })
	assert.deepEqual(ping_effects(undefined), { views: false, timeline: false, record: undefined })
})
