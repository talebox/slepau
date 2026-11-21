/**
 * **The two keypairs a pairing needs**, minted in the browser with the
 * platform's own Ed25519 (`crypto.subtle`) — no dependency, and the same
 * curve the box verifies with (`client::secret::verify`).
 *
 * Two, because they are two different devices:
 *
 * - the **screen's** key (`screen_key`) is the one a mint binds a code to and
 *   an approval enrols. Its public half rides `POST /auth/pair`, and the
 *   `talebox:device` the screen addresses its stage row with is that key's
 *   proquint (`pair.js::device_name`), so *Forget this screen* on a hand can
 *   name the same device auth knows.
 * - the **hand's** key (`hand_key`) signs the approval. It enrols through the
 *   existing `/auth/user/device` door under the session the hand already
 *   holds, which is what makes "only a family member's signature approves" a
 *   fact and not a claim about a cookie.
 *
 * Both are kept in `localStorage` beside the pose's own word. They are
 * **identity** keys — they prove what a device wrote and open nothing — so a
 * store is the right home for them, the same way the app keeps `device.key`;
 * a store that refuses mints a fresh key on the next load and enrols again
 * (one heartbeat, not a new device).
 */
import { hex, unhex } from "./pair.js"

/** Where the hand's signing key is kept. */
export const HAND_STORAGE = "talebox:hand:key"

const where = () => {
	try {
		return globalThis.localStorage
	} catch {
		return null
	}
}

const subtle = () => {
	const s = globalThis.crypto?.subtle
	if (!s) throw new Error("This browser can't mint a key. Try a newer one.")
	return s
}

const read = (storage) => {
	try {
		const raw = where()?.getItem(storage)
		if (!raw) return null
		const key = JSON.parse(raw)
		return key?.public && key?.private ? key : null
	} catch {
		return null
	}
}

const write = (storage, key) => {
	try {
		where()?.setItem(storage, JSON.stringify(key))
	} catch (e) {
		console.warn("talebox: couldn't keep a signing key:", e)
	}
	return key
}

/** A fresh Ed25519 pair, both halves hex: `{public, private}`. The private
 *  half is PKCS#8 — the platform's portable spelling, so a reload can import
 *  it without asking the key to be extractable twice. */
export async function mint_key() {
	const pair = await subtle().generateKey({ name: "Ed25519" }, true, ["sign", "verify"])
	const public_key = hex(await subtle().exportKey("raw", pair.publicKey))
	const private_key = hex(await subtle().exportKey("pkcs8", pair.privateKey))
	return { public: public_key, private: private_key }
}

/** The key kept at `storage`, or a fresh one minted and kept. */
export async function key_at(storage) {
	return read(storage) ?? write(storage, await mint_key())
}

/** The screen's identity key — what a code is bound to. */
export const screen_key = () => key_at("talebox:pair:key")

/** The hand's signing key — what approves. */
export const hand_key = () => key_at(HAND_STORAGE)

/** Hex Ed25519 over `payload`, under a key this file minted. */
export async function sign_with(key, payload) {
	const bytes = unhex(key?.private)
	if (!bytes) throw new Error("That signing key can't be read. Reload and try again.")
	const private_key = await subtle().importKey("pkcs8", bytes, { name: "Ed25519" }, false, [
		"sign",
	])
	const signature = await subtle().sign("Ed25519", private_key, new TextEncoder().encode(payload))
	return hex(signature)
}

/** Does `sig` (hex) verify over `payload` under `public` (hex)? The tests'
 *  half, and the shape `client::secret::verify` answers. */
export async function verify_with(public_hex, payload, sig) {
	const public_bytes = unhex(public_hex)
	const sig_bytes = unhex(sig)
	if (!public_bytes || !sig_bytes) return false
	const key = await subtle().importKey("raw", public_bytes, { name: "Ed25519" }, false, ["verify"])
	return subtle().verify("Ed25519", key, sig_bytes, new TextEncoder().encode(payload))
}
