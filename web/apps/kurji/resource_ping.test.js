import test from "node:test"
import assert from "node:assert"
import { ping_effects } from "./resource_ping.js"

// Every row of the rule is pinned whole (`docs/ingest_status.md` §6), so a
// new field can never quietly join the object without a test saying what it
// answers here.

test("a media ping refreshes the views list and the whole snapshot", () => {
	assert.deepEqual(ping_effects("media"), {
		views: true,
		snapshot: true,
		facts: false,
		runs: false,
		record: undefined,
	})
})

test("a views ping refreshes the views list alone — no record changed", () => {
	assert.deepEqual(ping_effects("views"), {
		views: true,
		snapshot: false,
		facts: false,
		runs: false,
		record: undefined,
	})
})

test("a per-record ping (media/<id>) routes to that one subscription, not a whole-room refresh", () => {
	assert.deepEqual(ping_effects("media/babab_dabab"), {
		views: false,
		snapshot: false,
		facts: false,
		runs: false,
		record: "media/babab_dabab",
	})
})

test("a canonical tree move is a whole snapshot — places, machines and the mtime clock", () => {
	assert.deepEqual(ping_effects("tree"), {
		views: false,
		snapshot: true,
		facts: false,
		runs: false,
		record: undefined,
	})
})

test("an ingest is never a snapshot trigger — the blobs leg asks the runs door alone", () => {
	assert.deepEqual(ping_effects("ingest/blobs"), {
		views: false,
		snapshot: false,
		facts: false,
		runs: true,
		record: undefined,
	})
})

test("the naming leg asks the facts pages and the runs door — never the places walk", () => {
	assert.deepEqual(ping_effects("ingest/tree"), {
		views: false,
		snapshot: false,
		facts: true,
		runs: true,
		record: undefined,
	})
})

test("an unrelated resource does nothing this store cares about", () => {
	assert.deepEqual(ping_effects("tasks"), {
		views: false,
		snapshot: false,
		facts: false,
		runs: false,
		record: undefined,
	})
	assert.deepEqual(ping_effects(undefined), {
		views: false,
		snapshot: false,
		facts: false,
		runs: false,
		record: undefined,
	})
	assert.deepEqual(ping_effects("ingest/end"), {
		views: false,
		snapshot: false,
		facts: false,
		runs: false,
		record: undefined,
	})
})
