/**
 * **The pairing pose's rules** (`docs/vidni.md` §7.9) — pure, so a screen left
 * on a wall for an hour can be reasoned about without a browser (`pair.test.js`).
 *
 * The screen shows six characters and a QR; it keeps a private `handle` and
 * polls the box with it; a hand types the six characters and signs. This file
 * is everything about that which is not a pixel (the pixels are `Pair.svelte`)
 * and not a signature (`keys.js`):
 *
 * - **the alphabet** is consonants only, no `I`/`O`/`0`/`1` — the box draws
 *   from it (`slepau/auth/src/pair.rs::ALPHABET`) and this is the same twenty
 *   letters on the page, so a code a person reads is a code the box can match;
 * - **the TTL** is the box's 60 s, and a held pair past it is not a pair: the
 *   screen draws a **new** code rather than a stale one (`still_valid`);
 * - **the QR** carries the code and the box's origin —
 *   `${origin}/app/auth/fed?pair=CODE` — so a phone's camera opens the page
 *   that reads the code (the family page, the only reader of `?pair=`), never
 *   the launcher;
 * - **the signed bytes** are spelled once (`pair_payload`), byte for byte the
 *   same as `auth::pair::payload`, because two spellings of a payload are two
 *   signatures that never verify;
 * - **the kept word** is `localStorage`, like the pose's own (`@stores/pose`),
 *   and a store that refuses is a reload that re-mints, never a blank screen.
 */
import { quint } from "../tavla/lib/ids.js"

/** The box's own 60 s (`slepau/auth/src/pair.rs::PAIR_TTL_MS`). */
export const PAIR_TTL_MS = 60_000

/** Six characters — a person holds them across a room. */
export const CODE_LEN = 6

/** The twenty letters the box draws from: no vowels, no `I`/`O`/`0`/`1`. */
export const ALPHABET = "BCDFGHJKLMNPQRSTVWXZ"

/** **A code as a check** — the alphabet and the length above, so a caller that
 *  asks "is this a code?" (the pixel walk does) cannot spell a fourth alphabet. */
export const CODE_RE = new RegExp(`^[${ALPHABET}]{${CODE_LEN}}$`)

/** Where the mint is kept between loads (the pose's own `talebox:pose` habit). */
export const STORAGE = "talebox:pair"

/**
 * **What a hand typed, as a code the box draws** — upper-cased, spaces and
 * hyphens dropped (`ABC DEF` is `ABCDEF`), and `""` for anything else. The
 * box's `normalize` is the same rule; a hand may type lower case and a screen
 * may draw spaced groups without the two disagreeing.
 */
export function clean_code(value) {
	const s = String(value ?? "")
		.toUpperCase()
		.replace(/[\s-]/g, "")
	if (s.length !== CODE_LEN) return ""
	for (const c of s) if (!ALPHABET.includes(c)) return ""
	return s
}

/** Is there a live pair to draw? `expires` is epoch ms; a clock back from the
 *  future is still a live pair only until it says otherwise. */
export function still_valid(held, now = Date.now()) {
	if (!held || typeof held !== "object") return false
	if (clean_code(held.code) !== String(held.code ?? "")) return false
	if (typeof held.handle !== "string" || held.handle.length < 32) return false
	return Number(held.expires) > Number(now)
}

/** **The one string the QR carries**: the code, the box's own origin, and the
 *  page whose field reads a code. A scan used to land on the app's front door
 *  (`/app`), which reads no `?pair=` at all — a dead end that looked like the
 *  launcher; the family page is the one reader (`code_from_search`). */
export function pair_url(code, origin = globalThis.location?.origin ?? "") {
	const clean = clean_code(code)
	return `${String(origin).replace(/\/$/, "")}/app/auth/fed?pair=${clean}`
}

/** The code a scanned QR asks the hand to pair (`?pair=ABCDEF`), or `""`. */
export function code_from_search(search = globalThis.location?.search ?? "") {
	const at = new URLSearchParams(search).get("pair")
	return clean_code(at ?? "")
}

/** **What a hand signs** — the same bytes `auth::pair::payload` spells. */
export const pair_payload = (device_pub, name, at) =>
	`talebox-pair-v1\n${device_pub}\n${name}\n${Number(at)}`

/** Hex, lower case, no separator — the shape every key and signature in this
 *  tree is read as (`client::secret::verify`). */
export const hex = (bytes) =>
	[...new Uint8Array(bytes)].map((b) => b.toString(16).padStart(2, "0")).join("")

/** Bytes from hex — the inverse, for a key read back out of a store. */
export const unhex = (text) => {
	const s = String(text ?? "")
	if (s.length % 2 || !/^[0-9a-f]*$/i.test(s)) return null
	const out = new Uint8Array(s.length / 2)
	for (let i = 0; i < out.length; i++) out[i] = parseInt(s.slice(i * 2, i * 2 + 2), 16)
	return out
}

/**
 * **This device's name, from the key it minted** — the proquint the picker
 * addresses a cue to, and the one *Forget this screen* names back to auth.
 *
 * `client::secret::device_id` is the first four bytes as a little-endian
 * `u32`, printed as two quints (`posov_nupoj`). Spelling it here means the
 * screen's `talebox:device` **is** its auth key's name, so a hand's row and
 * the roster's row are the same row.
 */
export function device_name(public_hex) {
	const bytes = unhex(public_hex)
	if (!bytes || bytes.length !== 32) return ""
	const n = (bytes[0] | (bytes[1] << 8) | (bytes[2] << 16) | (bytes[3] << 24)) >>> 0
	return `${quint(n >>> 16)}_${quint(n & 0xffff)}`
}

const store = () => {
	try {
		return globalThis.localStorage
	} catch {
		return null
	}
}

/** The pair this screen last minted; `null` when it never did or the store
 *  refuses. A held pair with a dead clock is the caller's to re-mint. */
export function held_pair(where = store()) {
	try {
		const raw = where?.getItem(STORAGE)
		if (!raw) return null
		const held = JSON.parse(raw)
		return held && typeof held === "object" ? held : null
	} catch {
		return null
	}
}

/** Keep the pair this screen is drawing. A refusing store is said, never
 *  swallowed — and a reload will mint again, which is honest. */
export function keep_pair(held, where = store()) {
	try {
		where?.setItem(STORAGE, JSON.stringify(held))
	} catch (e) {
		console.warn("talebox: couldn't keep the pairing code:", e)
	}
	return held
}

/** Forget it — a spent, expired or refused pair leaves nothing behind. */
export function drop_pair(where = store()) {
	try {
		where?.removeItem(STORAGE)
	} catch {
		/* a store that refuses has nothing to forget */
	}
}

