import test from "node:test"
import assert from "node:assert"
import { ping_effects } from "./resource_ping.js"

test("a media ping refreshes the views room, the timeline and the snapshot", () => {
	assert.deepEqual(ping_effects("media"), {
		views: true,
		timeline: true,
		snapshot: true,
		record: undefined,
	})
})

test("a views ping refreshes the views room alone — no record changed", () => {
	assert.deepEqual(ping_effects("views"), {
		views: true,
		timeline: false,
		snapshot: false,
		record: undefined,
	})
})

test("a per-record ping (media/<id>) routes to that one subscription, not a whole-room refresh", () => {
	assert.deepEqual(ping_effects("media/babab_dabab"), {
		views: false,
		timeline: false,
		snapshot: false,
		record: "media/babab_dabab",
	})
})

test("the tree and an ingest stale the snapshot — places and facts moved", () => {
	assert.deepEqual(ping_effects("tree"), {
		views: false,
		timeline: false,
		snapshot: true,
		record: undefined,
	})
	assert.deepEqual(ping_effects("ingest/blobs"), {
		views: false,
		timeline: false,
		snapshot: true,
		record: undefined,
	})
})

test("an unrelated resource does nothing this store cares about", () => {
	assert.deepEqual(ping_effects("tasks"), {
		views: false,
		timeline: false,
		snapshot: false,
		record: undefined,
	})
	assert.deepEqual(ping_effects(undefined), {
		views: false,
		timeline: false,
		snapshot: false,
		record: undefined,
	})
})
