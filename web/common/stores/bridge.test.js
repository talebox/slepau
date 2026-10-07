import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"
import {
	in_app,
	is_pending,
	make_pending_store,
	make_resume_listener,
	on_resume,
	normalize_pending,
	pending$,
	pending_default,
	make_socket,
	fetch as bridge_fetch,
	family_info,
	families,
	switch_family,
} from "./bridge.ts"

const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

test("without a bridge nothing is in-app, nothing is pending", () => {
	assert.equal(in_app, false)
	assert.equal(make_socket, undefined)
	assert.equal(bridge_fetch, undefined)

	let latest
	const unsub = pending$.subscribe((v) => (latest = v))
	unsub()
	assert.deepEqual(latest, { count: 0, resources: [], state: "ok" })
	assert.deepEqual(get(pending$), pending_default())
})

test("a browser holds no family, and no switch to make", async () => {
	// The account page's family section hangs off the list being non-empty;
	// in a browser it must stay away, and `origin.js` must fall back to the
	// page's own origin rather than a box it could never reach.
	assert.equal(await family_info(), undefined)
	assert.deepEqual(await families(), [])
	assert.equal(await switch_family("aa"), undefined)
})

test("a bridge's one-shot state, then its updates, reach the store", async () => {
	let cb
	let unsubscribed = false
	const bridge = {
		version: 1,
		pending: async () => ({ count: 1, resources: ["chunks/a/value"], state: "syncing" }),
		on_pending: (f) => {
			cb = f
			return () => (unsubscribed = true)
		},
	}
	const store = make_pending_store(bridge)

	let latest
	const unsub = store.subscribe((v) => (latest = v))
	await sleep(0)
	assert.deepEqual(latest, {
		count: 1,
		resources: ["chunks/a/value"],
		state: "syncing",
	})

	cb({ count: 0, resources: [], state: "ok", synced_at: 42 })
	assert.deepEqual(latest, {
		count: 0,
		resources: [],
		state: "ok",
		synced_at: 42,
	})

	unsub()
	assert.equal(unsubscribed, true, "the store must release the bridge")
})

test("a bridge that throws or answers garbage leaves the default", async () => {
	const store = make_pending_store({
		pending: () => Promise.reject("nope"),
		on_pending: () => () => {},
	})
	let latest
	const unsub = store.subscribe((v) => (latest = v))
	await sleep(0)
	assert.deepEqual(latest, pending_default())
	unsub()
})

test("without a bridge, coming back is heard by nobody", () => {
	// A plain browser has no shell to freeze and resume it; the caller still
	// gets something to release, so a wiring site never has to branch
	let heard = 0
	const off = on_resume(() => heard++)
	assert.equal(typeof off, "function")
	off()
	assert.equal(heard, 0)
})

test("a bridge's resume edge reaches whoever asked, and releasing releases the bridge's own", () => {
	let fire
	let released = false
	const listener = make_resume_listener({
		on_resume: (f) => {
			fire = f
			return () => (released = true)
		},
	})
	let heard = 0
	const off = listener(() => heard++)
	fire()
	assert.equal(heard, 1)
	off()
	assert.equal(released, true)
})

test("normalize_pending keeps only what it recognizes", () => {
	assert.deepEqual(normalize_pending(undefined), pending_default())
	assert.deepEqual(normalize_pending({ state: "wat", resources: "no" }), {
		count: 0,
		resources: [],
		state: "ok",
	})
	// count falls back to the resource list, negatives never survive
	assert.deepEqual(normalize_pending({ resources: ["a", 2, "b"] }), {
		count: 2,
		resources: ["a", "b"],
		state: "ok",
	})
	assert.equal(normalize_pending({ count: -3 }).count, 0)
	assert.equal(normalize_pending({ count: 2.7 }).count, 2)
	assert.equal(normalize_pending({ synced_at: "soon" }).synced_at, undefined)
	assert.equal(normalize_pending({ synced_at: 10 }).synced_at, 10)
})

test("is_pending matches a resource and anything under it", () => {
	const state = normalize_pending({
		resources: ["chunks/babab_dabab/value", "chunks/kabab_dabab"],
	})
	assert.equal(is_pending(state, "chunks/babab_dabab"), true, "parent of a pending write")
	assert.equal(is_pending(state, "chunks/babab_dabab/value"), true, "exact match")
	assert.equal(is_pending(state, "chunks/kabab_dabab"), true)
	assert.equal(is_pending(state, "chunks/babab"), false, "not a path boundary")
	assert.equal(is_pending(state, ""), false)
	assert.equal(is_pending(undefined, "chunks/babab_dabab"), false)
})
