/**
 * **The two keypairs a pairing mints** (`docs/vidni.md` §7.9) — the screen's
 * identity and the hand's signature, on the platform's own Ed25519. The box
 * verifies with `client::secret::verify`, so the bytes are the wire's own:
 * raw 32-byte public keys and 64-byte signatures, hex.
 */
import { test } from "node:test"
import assert from "node:assert/strict"

import { device_name, hex, unhex } from "./pair.js"

/** A `localStorage`-shaped store, since Node has none. */
function store() {
	const map = new Map()
	return {
		getItem: (k) => (map.has(k) ? map.get(k) : null),
		setItem: (k, v) => map.set(k, String(v)),
		removeItem: (k) => map.delete(k),
	}
}

globalThis.localStorage = store()
const { HAND_STORAGE, hand_key, key_at, mint_key, screen_key, sign_with, verify_with } =
	await import("./keys.js")

test("a minted key is a real Ed25519 pair, raw and hex", async () => {
	const key = await mint_key()
	assert.match(key.public, /^[0-9a-f]{64}$/, "32 bytes, hex")
	assert.match(key.private, /^[0-9a-f]+$/, "PKCS#8, hex")
	assert.notEqual(key.public, key.private)
	assert.equal(unhex(key.public).length, 32)
})

test("a hand's signature verifies under its public half, and only over its bytes", async () => {
	const key = await mint_key()
	const payload = "talebox-pair-v1\n" + "ab".repeat(32) + "\nKitchen\n1700000000000"
	const sig = await sign_with(key, payload)
	assert.match(sig, /^[0-9a-f]{128}$/, "64 bytes, hex")
	assert.equal(await verify_with(key.public, payload, sig), true)
	assert.equal(await verify_with(key.public, payload + "!", sig), false)
	assert.equal(await verify_with((await mint_key()).public, payload, sig), false)
	assert.equal(await verify_with("not a key", payload, sig), false)
})

test("the screen's key and the hand's key are kept, and are not each other", async () => {
	const screen = await screen_key()
	assert.deepEqual(await screen_key(), screen, "a reload is the same device")
	const hand = await hand_key()
	assert.notEqual(hand.public, screen.public)
	assert.ok(localStorage.getItem(HAND_STORAGE), "the hand's key is kept where the constant says")
	// an unreadable stored key is minted again rather than crashing the pose
	localStorage.setItem("talebox:pair:key", "{not json")
	assert.notEqual((await key_at("talebox:pair:key")).public, "")
})
