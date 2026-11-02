import { test } from "node:test"
import assert from "node:assert/strict"
import { honesty_status } from "./honesty.ts"

test("the guest door shows connection state and nothing else", () => {
	const connected = honesty_status({ in_app: false })
	assert.equal(connected.tone, "ok")
	assert.equal(connected.detail, undefined)
	assert.equal(connected.actionable, false)
	assert.equal(connected.busy, false)

	const lost = honesty_status({
		in_app: false,
		socket_status: "Connection lost, reconnecting…",
	})
	assert.equal(lost.tone, "bad")
	assert.equal(lost.label, "Connection lost, reconnecting…")
})

test("a pending state without a bridge is never surfaced", () => {
	// Belt and braces: the browser queues nothing, so it may not imply it does
	const r = honesty_status({
		in_app: false,
		pending: { count: 4, resources: ["chunks/a/value"], state: "offline" },
	})
	assert.equal(r.tone, "ok")
	assert.equal(r.label, "Home ✓")
	assert.equal(r.detail, undefined)
})

test("with no socket and no bridge there is nothing honest to say", () => {
	assert.equal(honesty_status({ watching_socket: false }), undefined)
})

test("signed out is actionable, never a spinner", () => {
	const r = honesty_status({
		in_app: true,
		pending: { count: 2, resources: [], state: "signed_out" },
	})
	assert.equal(r.actionable, true)
	assert.equal(r.busy, false)
	assert.match(r.label, /signed out/i)
	assert.match(r.detail, /2/)
})

test("syncing counts what's left and shows work", () => {
	const r = honesty_status({
		in_app: true,
		pending: { count: 3, resources: [], state: "syncing" },
	})
	assert.equal(r.busy, true)
	assert.equal(r.tone, "busy")
	assert.match(r.label, /3/)
})

test("offline says where the writes are", () => {
	const r = honesty_status({
		in_app: true,
		pending: { count: 2, resources: [], state: "offline" },
	})
	assert.equal(r.tone, "bad")
	assert.equal(r.busy, false)
	// One line, and the journal's count inside it — not a second "2 waiting"
	// detail saying the same fact twice (`@utils/offline`).
	assert.equal(r.label, "Offline — 2 saved here")
	assert.equal(r.detail, undefined)
})

test("offline with nothing held is the box that isn't there", () => {
	const r = honesty_status({
		in_app: true,
		pending: { count: 0, resources: [], state: "offline" },
	})
	assert.equal(r.label, "Offline — the box isn't here.")
	assert.equal(r.detail, undefined)
})

test("in-app and drained reads like the browser; queued writes show a count", () => {
	const drained = honesty_status({
		in_app: true,
		pending: { count: 0, resources: [], state: "ok" },
	})
	assert.equal(drained.tone, "ok")
	assert.equal(drained.label, "Home ✓")

	const queued = honesty_status({
		in_app: true,
		pending: { count: 1, resources: ["chunks/a/value"], state: "ok" },
	})
	assert.equal(queued.tone, "warn")
	assert.match(queued.label, /1/)
})

test("in-app, a dead socket beats a stale 'ok'", () => {
	const r = honesty_status({
		in_app: true,
		socket_status: "Connection lost, reconnecting…",
		pending: { count: 0, resources: [], state: "ok" },
	})
	assert.equal(r.tone, "bad")
	assert.match(r.label, /reconnecting/)
})

// ── the gear is the status, browser door included (robustness 2026-09-06 §5-D6) ──

test("in a plain browser a dropped socket is bad news whoever holds the socket", () => {
	// The shell holds no socket of its own — its islands do, and their loss
	// lands in `socket_status$` all the same. Muting on `watching_socket:
	// false` was how a dead socket had no pixel anywhere (WEB-1).
	for (const watching_socket of [false, true]) {
		const r = honesty_status({
			in_app: false,
			socket_status: "Connection lost, reconnecting…",
			watching_socket,
		})
		assert.equal(r?.tone, "bad", `watching_socket: ${watching_socket}`)
		assert.match(r.label, /reconnecting/)
		assert.equal(r.busy, false, "a lost connection is not work in progress")
	}
})

test("signed out in a browser is actionable words, never a spinner, and beats a dropped socket", () => {
	// The socket can't come back and every write will be refused until a
	// person signs in — so the words are the act, not a status (WEB-4)
	const r = honesty_status({
		in_app: false,
		socket_status: "Signed out — log in again",
		signed_out: true,
	})
	assert.equal(r.tone, "warn")
	assert.equal(r.actionable, true)
	assert.equal(r.busy, false)
	assert.match(r.label, /log in again/i)
	assert.equal(r.detail, undefined, "a browser holds nothing to count")
})
