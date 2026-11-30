/**
 * **The shared client's own cell** — `one_read.js` opens a store-less socket
 * against another app's stream, and `read_row` is the lazy wait a name door
 * makes over it. `apps/kurji/chats.test.js` holds the wiring (`chats.js` goes
 * through this module, its resources and verdict words intact); this file
 * holds the wait's **behaviour** with a fake store, and the unsubscribe that
 * must survive the never-arrives path — the fix a second copy may not lose.
 *
 * The module reaches for `@stores/bridge`/`@stores/socket` at import (parcel's
 * aliases, and a socket wants a WebSocket), so the pure half is read out and
 * evaluated with the one shim it needs (`get`), the trick `utils.test.js` uses
 * for the same reason.
 */
import test from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { writable } from "svelte/store"

/** `svelte/store`'s own read, without the module's import line. */
const get = (store) => {
	let value
	const stop = store.subscribe((v) => (value = v))
	stop()
	return value
}

const src = readFileSync(new URL("./one_read.js", import.meta.url), "utf8").replace(/^import .*$/gm, "")
const { read_row } = await import(
	"data:text/javascript;base64," +
		Buffer.from(`const get = ${get.toString()}\n${src}`).toString("base64")
)

/** A store that counts its watchers, over a plain writable. */
function watched(initial) {
	const base = writable(initial)
	let watching = 0
	return {
		write: (v) => base.set(v),
		get watching() {
			return watching
		},
		subscribe(run) {
			watching++
			const stop = base.subscribe(run)
			return () => {
				watching--
				stop()
			}
		},
	}
}

test("an answer that never comes answers the verdict and lets go", async () => {
	const rows = watched([{ id: "other", title: "Other" }])
	const name = await read_row(rows, (list) => list.find((r) => r.id === "mine")?.title, {
		wait_ms: 20,
		none: null,
	})
	assert.equal(name, null, "the wait's own verdict, not a rejection")
	assert.equal(rows.watching, 0, "the unsubscribe outlives the answer, not the caller")
})

test("an answer stops the read, clears the wait, and is the answer", async () => {
	const rows = watched([{ id: "other", title: "Other" }])
	const answer = read_row(rows, (list) => list.find((r) => r.id === "mine")?.title, {
		wait_ms: 5_000,
		none: null,
	})
	assert.equal(rows.watching, 1, "the subscription is the ask")
	rows.write([{ id: "mine", title: "Groceries" }])
	assert.equal(await answer, "Groceries")
	assert.equal(rows.watching, 0, "an answer lets the read go too")
})

test("a verdict already held is answered without a second read", async () => {
	const rows = watched([{ id: "mine", title: "Night Ferry" }])
	const name = await read_row(rows, (list) => list.find((r) => r.id === "mine")?.title, {
		wait_ms: 5_000,
		none: null,
	})
	assert.equal(name, "Night Ferry")
	assert.equal(rows.watching, 0, "a name already in hand asks nothing — no socket for a copy")
})

test("the verdict words are the caller's: a null answer is an answer", async () => {
	// A list that answered without the row is this door's "not yours" (`null`,
	// `name_in`'s word), never a reason to keep the read standing until the wait.
	const rows = watched([{ id: "other", title: "Other" }])
	const name = await read_row(
		rows,
		(list) => (Array.isArray(list) ? list.find((r) => r.id === "mine")?.title ?? null : undefined),
		{ wait_ms: 5_000, none: null },
	)
	assert.equal(name, null)
	assert.equal(rows.watching, 0)
})
