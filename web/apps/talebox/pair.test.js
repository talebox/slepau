/**
 * **The pairing pose's rules, without a browser** (`docs/vidni.md` §7.9).
 * The box draws the alphabet and the 60 s TTL (`slepau/auth/src/pair.rs`);
 * this pins the page's half to them — a code a person types, the QR's string,
 * the bytes a hand signs, and the proquint that makes a screen's stage name
 * and its auth device name the same name.
 */
import { test } from "node:test"
import assert from "node:assert/strict"
import { readFileSync } from "node:fs"

import { rust_const } from "../../common/utils/rust_source.js"
import {
	ALPHABET,
	CODE_LEN,
	CODE_RE,
	PAIR_TTL_MS,
	clean_code,
	code_from_search,
	device_name,
	drop_pair,
	hex,
	held_pair,
	keep_pair,
	pair_payload,
	pair_url,
	still_valid,
	unhex,
} from "./pair.js"

const PAIR_RS = "../../../slepau/auth/src/pair.rs"
const BOX = readFileSync(new URL(PAIR_RS, import.meta.url), "utf8")

/** A `localStorage`-shaped store, since Node has none. */
function store() {
	const map = new Map()
	return {
		getItem: (k) => (map.has(k) ? map.get(k) : null),
		setItem: (k, v) => map.set(k, String(v)),
		removeItem: (k) => map.delete(k),
		has: (k) => map.has(k),
		all: () => map,
	}
}

test("a code is the box's twenty letters — no vowels, no I, O, 0 or 1", () => {
	// **The owner is read out of the Rust source, not re-spelled here.** A browser
	// cannot call `slepau/auth`, so this page keeps a copy of the alphabet, the
	// length and the TTL — but a cell that asserts the same literal on both sides
	// can never tell a drift from a copy. Parsed instead, so a letter added to
	// one side alone names both, and the copy is known to be a copy.
	assert.equal(
		ALPHABET,
		rust_const(BOX, "ALPHABET", PAIR_RS),
		`slepau/auth/src/pair.rs::ALPHABET and pair.js's copy disagree: ${ALPHABET}`,
	)
	assert.equal(CODE_LEN, rust_const(BOX, "CODE_LEN", PAIR_RS))
	assert.equal(PAIR_TTL_MS, rust_const(BOX, "PAIR_TTL_MS", PAIR_RS), "the box's own sixty seconds")
	assert.equal(ALPHABET.length, 20, "twenty letters is what a font keeps apart")
	for (const v of "AEIOU") assert.ok(!ALPHABET.includes(v), `no vowel ${v}`)
	for (const v of "IO01") assert.ok(!ALPHABET.includes(v), `no ${v}`)
	// **the pattern is the alphabet and the length**, never a fourth spelling: the
	// pixel walk reads this one (`e2e/pixels/pair.mjs`), where it used to keep its
	// own copy of the twenty letters
	assert.equal(CODE_RE.source, `^[${ALPHABET}]{${CODE_LEN}}$`)
	assert.ok(CODE_RE.test(ALPHABET.slice(0, CODE_LEN)))
	assert.ok(!CODE_RE.test("ABCDEF"), "a vowel is not a code")
	assert.ok(!CODE_RE.test(ALPHABET.slice(0, CODE_LEN - 1)), "five is not six")
	const WALK = readFileSync(new URL("../../e2e/pixels/pair.mjs", import.meta.url), "utf8")
	assert.match(WALK, /import \{[^}]*\bCODE_RE\b[^}]*\} from "\.\.\/\.\.\/apps\/talebox\/pair\.js"/)
	assert.doesNotMatch(WALK, /BCDFGHJKLMNPQRSTVWXZ/, "the walk spells the alphabet again")
})

test("a person may type lower case, spaces or a hyphen", () => {
	assert.equal(clean_code("bcd-fgh"), "BCDFGH")
	assert.equal(clean_code(" bcd fgh "), "BCDFGH")
	assert.equal(clean_code("BCD FGH"), "BCDFGH")
	assert.equal(clean_code("bcdfgh"), "BCDFGH")
	// anything off the alphabet, or the wrong length, is not a code
	assert.equal(clean_code("bC-dF gH"), "BCDFGH")
	assert.equal(clean_code("ABCDEF"), "", "E is a vowel the box never draws")
	assert.equal(clean_code("ABCDE"), "")
	assert.equal(clean_code("ABCDEFG"), "")
	assert.equal(clean_code("ABCDE0"), "", "no digit")
	assert.equal(clean_code("ABCDEI"), "", "no I")
	assert.equal(clean_code(""), "")
	assert.equal(clean_code(null), "")
})

test("a pair lives until the box's sixty seconds are up, then it is not a pair", () => {
	const at = 1_700_000_000_000
	const held = { code: "BCDFGH", handle: "a".repeat(64), expires: at + PAIR_TTL_MS }
	assert.equal(still_valid(held, at), true)
	assert.equal(still_valid(held, at + PAIR_TTL_MS - 1), true)
	assert.equal(still_valid(held, at + PAIR_TTL_MS), false, "at the edge it is gone")
	assert.equal(still_valid(null, at), false)
	assert.equal(still_valid({ ...held, code: "BCDFG0" }, at), false, "a shape the box can't match")
	assert.equal(still_valid({ ...held, handle: "short" }, at), false)
})

test("the QR carries the code and the box's own origin", () => {
	// **the square lands on the family page, which is the only reader of `?pair=`**
	// — `/app` alone is the launcher and reads nothing (the dead end this cell pins)
	assert.equal(
		pair_url("bcd-fgh", "https://north.example"),
		"https://north.example/app/auth/fed?pair=BCDFGH"
	)
	assert.equal(
		pair_url("BCDFGH", "https://north.example/"),
		"https://north.example/app/auth/fed?pair=BCDFGH"
	)
	assert.equal(pair_url("", "https://north.example"), "https://north.example/app/auth/fed?pair=")
	assert.equal(code_from_search("?pair=bcd-fgh"), "BCDFGH")
	assert.equal(code_from_search("?pair=BCDFG0"), "")
	assert.equal(code_from_search(""), "")
})

test("the signed bytes are the box's own spelling", () => {
	// `auth::pair::payload` spells exactly this; two spellings would be two
	// signatures that never verify.
	assert.equal(
		pair_payload("ab".repeat(32), "Kitchen", 1_700_000_000_000),
		`talebox-pair-v1\n${"ab".repeat(32)}\nKitchen\n1700000000000`,
	)
	assert.notEqual(pair_payload("ab".repeat(32), "Kitchen", 1), pair_payload("ab".repeat(32), "Kitchen", 2))
	assert.notEqual(pair_payload("ab".repeat(32), "Kitchen", 1), pair_payload("cd".repeat(32), "Kitchen", 1))
})

test("a kept pair survives a reload, and forgetting it is honest", () => {
	const where = store()
	const held = { code: "BCDFGH", handle: "a".repeat(64), expires: Date.now() + 60_000 }
	assert.equal(held_pair(where), null, "nothing kept yet")
	assert.deepEqual(keep_pair(held, where), held)
	assert.deepEqual(held_pair(where), held)
	drop_pair(where)
	assert.equal(held_pair(where), null)
	// a store that refuses reads as nothing kept, never as a crash
	assert.equal(held_pair({ getItem: () => { throw new Error("no") } }), null)
})

test("a device's name is the first four bytes of its key, as two quints", () => {
	// **The cross-language vector**: `client::secret::device_id` prints this
	// exact key as `juzav_rarog` (the Rust cell that enrolled it sees the same
	// string). If this drifts, a hand's picker row stops naming the roster's
	// device and *Forget this screen* stops finding it.
	assert.equal(
		device_name("e3b2ce5f5f5d38af4faa09648cc559f4afea4da3cf3273df778e21c335cffab1"),
		"juzav_rarog",
	)
	assert.equal(device_name("00".repeat(32)), "babab_babab", "zero is the house's first word")
	assert.equal(device_name("not a key"), "")
	assert.equal(device_name("ab".repeat(31)), "", "thirty-one bytes is not a key")
})

test("hex is the wire's own lower case, and reads back", () => {
	const bytes = Uint8Array.from([0, 1, 15, 16, 255])
	assert.equal(hex(bytes), "00010f10ff")
	assert.deepEqual([...unhex("00010f10ff")], [...bytes])
	assert.equal(unhex("not hex"), null)
	assert.equal(unhex("abc"), null, "an odd length is not bytes")
})
