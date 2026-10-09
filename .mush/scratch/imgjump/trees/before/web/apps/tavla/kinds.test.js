import { test } from "node:test"
import assert from "node:assert/strict"
import { get } from "svelte/store"

import { create_kinds, dims_of, probe } from "./lib/kinds.js"

const settle = () => new Promise((r) => setTimeout(r, 0))

test("a record is asked once, however many messages carry it", async () => {
	const asked = []
	const kinds = create_kinds(async (id) => {
		asked.push(id)
		return { type: "image/png", size: 512 }
	})
	kinds.want("a")
	kinds.want("a")
	kinds.want("") // a chip with no record yet has nothing to ask about
	kinds.want(undefined)
	await settle()
	assert.deepEqual(asked, ["a"])
	assert.deepEqual(get(kinds.kinds$), { a: { type: "image/png", size: 512 } })
	// …and a second view of the same record never asks again.
	kinds.want("a")
	await settle()
	assert.deepEqual(asked, ["a"])
})

test("a refusal is remembered: a box that is down is not asked per message", async () => {
	let asks = 0
	const kinds = create_kinds(async () => {
		asks++
		throw new Error("404")
	})
	kinds.want("a")
	await settle()
	kinds.want("a")
	await settle()
	assert.equal(asks, 1)
	assert.deepEqual(get(kinds.kinds$).a, { failed: true }, "the band reads this as the name's turn")
})

test("two records are two asks, and one refusal doesn't shadow the other", async () => {
	const kinds = create_kinds(async (id) =>
		id === "gone" ? Promise.reject(new Error("404")) : { type: "video/mp4", size: 99 }
	)
	kinds.want("here")
	kinds.want("gone")
	await settle()
	assert.deepEqual(get(kinds.kinds$).here, { type: "video/mp4", size: 99 })
	assert.deepEqual(get(kinds.kinds$).gone, { failed: true })
})

test("the door is the record's own bytes, read as a HEAD", async () => {
	const seen = []
	const real = globalThis.fetch
	globalThis.fetch = async (url, opts) => {
		seen.push([url, opts?.method])
		return {
			ok: true,
			headers: new Map([
				["content-type", "image/gif; charset=binary"],
				["content-length", "4096"],
				["x-doc-pages", "12"],
				["x-media-width", "800"],
				["x-media-height", "480"],
			]),
		}
	}
	try {
		assert.deepEqual(await probe("hobab_dabab_kizuz_bogab"), {
			type: "image/gif",
			size: 4096,
			pages: 12,
			w: 800,
			h: 480,
		})
		assert.deepEqual(seen, [["/kurji/hobab_dabab_kizuz_bogab?raw=true", "HEAD"]])
	} finally {
		globalThis.fetch = real
	}
})

test("the shape a record's own answer carries is what a box is reserved from", () => {
	assert.deepEqual(dims_of({ type: "image/png", w: 800, h: 480 }), { w: 800, h: 480 })
	// Nothing measured, a refusal, junk, a half reading: no shape at all — the
	// fallback's turn (`lib/sizes.js`), never a guessed ratio.
	assert.equal(dims_of(undefined), null)
	assert.equal(dims_of({ failed: true, w: 800, h: 480 }), null)
	assert.equal(dims_of({ type: "image/png" }), null)
	assert.equal(dims_of({ type: "image/png", w: 800 }), null)
	assert.equal(dims_of({ type: "image/png", w: 0, h: 480 }), null)
	assert.equal(dims_of({ type: "image/png", w: NaN, h: 480 }), null)
})

test("a record the box won't serve is a refusal, whatever it said", async () => {
	const real = globalThis.fetch
	globalThis.fetch = async () => ({ ok: false, status: 404, headers: new Map() })
	try {
		await assert.rejects(() => probe("hobab_dabab_kizuz_bogab"), /404/)
	} finally {
		globalThis.fetch = real
	}
})
